//! THE ESTATE'S COMMANDS of vcft: the one-time move of a node's own
//! registry into the estate's (`import platforms`) and `check`'s second
//! half, every container held to its class's rules (docs/md/estate.md).

use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use vcft_lib_core::{self as core, surface::FAMILY};

use crate::estate;
use crate::ops::{say, Ctx, Done};
use crate::registry::{self, Entry, Registry};
use crate::{classes, events, msgs};

/// A node's own registry file (before the estate store): the setting
/// vcft.engines.file under $AO_HOME.
pub fn own_registry() -> PathBuf {
    let v = core::setting(&FAMILY, "vcft.engines.file").filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "config/vcft/engines.yaml".into());
    let p = PathBuf::from(v.trim());
    if p.is_absolute() {
        p
    } else {
        core::ao_home_dir().join(p)
    }
}

/// What becomes of one platform of a node's own registry in the estate's:
/// `Ok(Ok(entry))` to write, `Ok(Err(why))` = nothing to write, `Err(why)` = a conflict.
pub fn plan_entry(e: &Entry, node: &str, account: &str, reach: Option<&str>, estate_reg: &Registry) -> Result<Result<Entry, String>, String> {
    let mut n = e.clone();
    n.auto = false;
    let own = match e.uri.as_str() {
        "podman:///system" => Some(format!("{}://{node}/system", estate::NODE_SCHEME)),
        "podman:///user" => Some(format!("{}://{node}/user?account={account}", estate::NODE_SCHEME)),
        _ => None,
    };
    if let Some(u) = own {
        n.uri = u;
        if e.labels.is_empty() {
            return Ok(Err(format!("{} is the node's own Podman — a platform by itself in the estate ({})", e.uri, n.uri)));
        }
        n.name = registry::default_name(&n.uri);
    } else {
        n.reach = match reach {
            Some(r) => r.to_string(),
            None if estate::loopback_authority(&e.uri) || e.uri.contains(":///") => node.to_string(),
            None => e.reach.clone(),
        };
    }
    if let Some(have) = estate_reg.engines.iter().find(|x| x.uri == n.uri) {
        if have.reach == n.reach {
            return Ok(Err(format!("{} is in the estate's registry already (as {})", n.uri, have.name)));
        }
        return Err(format!(
            "{} is in the estate's registry already, reached from {} — here it is reached from {}: two platforms at one address; register this node's under another address",
            n.uri,
            if have.reach.is_empty() { "any node" } else { &have.reach },
            if n.reach.is_empty() { "any node" } else { &n.reach }
        ));
    }
    if estate_reg.engines.iter().any(|x| x.name == n.name) {
        n.name = format!("{}-{node}", n.name);
    }
    Ok(Ok(n))
}

/// The credentials files of a platform in a directory: its `<slug>.env` and
/// the TLS files beside it (`<slug>.*`), and the client certificate of an
/// engine reached by its own client (`<scheme>/…`).
fn cred_files(dir: &Path, uri: &str) -> Vec<PathBuf> {
    let slug = crate::platform::slug(uri);
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == format!("{slug}.env") || n.starts_with(&format!("{slug}.")))).collect();
    if let Some((scheme, _)) = uri.split_once("://") {
        let sub = dir.join(scheme);
        v.extend(std::fs::read_dir(&sub).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_file()));
    }
    v.sort();
    v
}

fn copy_0600(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        let _ = std::fs::set_permissions(d, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    }
    let data = std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
    fndn_prim::durable::atomic_write(to, &data, 0o600).map_err(|e| format!("{}: {e}", to.display()))
}

/// `import platforms [--node <node>] [--reach <node>]`.
pub fn import_platforms(ctx: &Ctx, target: Option<&String>, reach: Option<&String>) -> Done {
    let fail = |reason: String| {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &estate::this_node()), ("reason", &reason)]);
        1u8
    };
    let store = match estate::store_there() {
        Ok(Some(s)) => s,
        Ok(None) => return Err(fail("this estate has no store — a single node's platforms are its own inventory's already (`aoex estm import registry --from vcft` takes over its old registry); nothing to import (the setting estm.estate.store, AO_ESTATE_STORE)".into())),
        Err(e) => return Err(fail(e)),
    };
    let me = estate::this_node();
    if let Some(t) = target.map(|t| t.trim()).filter(|t| !t.is_empty() && *t != me) {
        say(msgs::ELSEWHERE, &[("target", t), ("node", t), ("reason", "a node's own registry and credentials are files of that node")]);
        return Err(2);
    }
    let reach = reach.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
    if let Some(r) = &reach {
        if estate::node(r).is_none() {
            say(msgs::BAD_VALUE, &[("flag", "reach"), ("value", r), ("reason", "no node of this estate (`aoex vvft list nodes`)")]);
            return Err(1);
        }
    }
    let file = own_registry();
    let own: Registry = match std::fs::read_to_string(&file) {
        Ok(t) if !t.trim().is_empty() => serde_yaml::from_str(&t).map_err(|e| fail(format!("{}: does not parse: {e}", file.display())))?,
        Ok(_) => Registry::default(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Registry::default(),
        Err(e) => return Err(fail(format!("{}: {e}", file.display()))),
    };
    let old_creds = core::ao_home_dir().join("config/vcft/credentials");
    let new_creds = crate::platform::cred_dir();
    let account = estate::daemons_account();
    let _held = if ctx.dry { None } else { Some(registry::hold().map_err(fail)?) };
    let mut reg = registry::load().map_err(fail)?;
    let (mut written, mut skipped, mut conflicts, mut copies) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for e in &own.engines {
        match plan_entry(e, &me, &account, reach.as_deref(), &reg) {
            Ok(Ok(n)) => {
                for f in cred_files(&old_creds, &e.uri) {
                    let rel = f.strip_prefix(&old_creds).unwrap_or(&f).to_path_buf();
                    let to = new_creds.join(&rel);
                    if !to.exists() {
                        copies.push((f, to));
                    }
                }
                written.push(json!({ "from": e.uri, "uri": n.uri, "name": n.name, "reach": n.reach }));
                reg.engines.push(n);
            }
            Ok(Err(why)) => skipped.push(json!({ "uri": e.uri, "reason": why })),
            Err(why) => conflicts.push(json!({ "uri": e.uri, "reason": why })),
        }
    }
    let copied: Vec<Value> = copies.iter().map(|(f, t)| json!({ "from": f, "to": t })).collect();
    let summary = json!({ "command": ctx.command, "node": me, "from": file, "store": store, "written": written, "skipped": skipped, "conflicts": conflicts, "copied": copied, "dry_run": ctx.dry });
    let text = |verb: &str| {
        let mut l: Vec<String> = written.iter().map(|w| format!("{verb} {} → {}{}", w["from"].as_str().unwrap_or(""), w["uri"].as_str().unwrap_or(""), w["reach"].as_str().filter(|r| !r.is_empty()).map(|r| format!(" (reach {r})")).unwrap_or_default())).collect();
        l.extend(copied.iter().map(|c| format!("{verb} copy {} → {} (0600)", c["from"].as_str().unwrap_or(""), c["to"].as_str().unwrap_or(""))));
        l.extend(skipped.iter().map(|s| format!("skipped {}: {}", s["uri"].as_str().unwrap_or(""), s["reason"].as_str().unwrap_or(""))));
        l.extend(conflicts.iter().map(|s| format!("CONFLICT {}: {}", s["uri"].as_str().unwrap_or(""), s["reason"].as_str().unwrap_or(""))));
        if l.is_empty() {
            l.push(format!("nothing to import from {}", file.display()));
        }
        l.join("\n")
    };
    if ctx.dry {
        say(8120, &[("command", "aoex vcft import platforms"), ("summary", &format!("{} platform(s) would be written into {}, {} credentials file(s) copied", written.len(), store.display(), copied.len()))]);
        ctx.report(&summary, &format!("DRY RUN —\n{}", text("would write")));
        return if conflicts.is_empty() { Ok(()) } else { Err(1) };
    }
    for (f, t) in &copies {
        copy_0600(f, t).map_err(fail)?;
    }
    if !written.is_empty() {
        registry::save(&reg).map_err(fail)?;
    }
    say(msgs::PLATFORMS_IMPORTED, &[("count", &written.len().to_string()), ("skipped", &skipped.len().to_string()), ("conflicts", &conflicts.len().to_string())]);
    events::record(&ctx.command, &me, if conflicts.is_empty() { "ok" } else { "failed" }, &format!("{} platform(s) imported, {} skipped, {} conflict(s)", written.len(), skipped.len(), conflicts.len()));
    ctx.report(&summary, &text("wrote"));
    if conflicts.is_empty() {
        Ok(())
    } else {
        Err(1)
    }
}

/// `check`: the self-test, then every container held to its class's rules.
pub fn check(ctx: &Ctx, tree: &clap::Command) -> Done {
    let (ok, mut v, text) = core::check_said(&FAMILY, tree);
    let (rows, unreached, _) = match crate::container::collect(None, &[], &Default::default()) {
        Ok(x) => x,
        Err(_) => (Vec::new(), vec![json!({ "engine": "", "reason": "the platform registry is not read" })], 0),
    };
    let mut found = Vec::new();
    for r in &rows {
        for f in classes::findings(r) {
            let target = r["uri"].as_str().unwrap_or("").to_string();
            let class = r["class"].as_str().unwrap_or("").to_string();
            say(msgs::CLASS_FINDING, &[("target", &target), ("class", &class), ("finding", &f)]);
            found.push(json!({ "target": target, "class": class, "node": r["node"], "finding": f }));
        }
    }
    let note = if unreached.is_empty() { String::new() } else { format!("; {} platform(s) not reached", unreached.len()) };
    say(msgs::CLASSES_CHECKED, &[("count", &rows.len().to_string()), ("findings", &found.len().to_string()), ("unreached", &note)]);
    v["containers_checked"] = json!(rows.len());
    v["container_findings"] = json!(found);
    v["unreached"] = json!(unreached);
    let more = found.iter().map(|f| format!("{} ({}): {}", f["target"].as_str().unwrap_or(""), f["class"].as_str().unwrap_or(""), f["finding"].as_str().unwrap_or(""))).collect::<Vec<_>>();
    let text = if more.is_empty() { format!("{text}\n{} container(s) held to their classes' rules: no finding", rows.len()) } else { format!("{text}\n{}", more.join("\n")) };
    ctx.report(&v, &text);
    if ok {
        Ok(())
    } else {
        Err(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn what_is_kept_is_on_the_disk_before_it_has_its_name() {
        let d = std::env::temp_dir().join(format!("ao-vcft-estate_ops-durable-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let before = fndn_prim::durable::written_here();
        std::fs::write(d.join("from"), "x").unwrap();
        copy_0600(&d.join("from"), &d.join("to")).unwrap();
        assert!(fndn_prim::durable::written_here() > before, "not written through fndn_prim::durable");
        let _ = std::fs::remove_dir_all(&d);
    }

    // tests: import platforms
    #[test]
    fn a_nodes_own_platforms_become_the_estates() {
        let estate = Registry { engines: vec![Entry { uri: "kubernetes://kubevirt-lab:16443".into(), name: "kubevirt-lab".into(), ..Entry::default() }], ..Registry::default() };
        let e = |uri: &str, labels: &[(&str, &str)]| Entry { uri: uri.into(), name: registry::default_name(uri), labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>(), ..Entry::default() };
        // the node's own Podman without labels: a platform by itself
        assert!(plan_entry(&e("podman:///system", &[]), "ao02", "aoadm", None, &estate).unwrap().is_err());
        // with labels: its estate URI
        let n = plan_entry(&e("podman:///user", &[("class", "service")]), "ao02", "aoadm", None, &estate).unwrap().unwrap();
        assert_eq!((n.uri.as_str(), n.name.as_str()), ("podman+node://ao02/user?account=aoadm", "ao02-aoadm"));
        // a platform on the loopback: reached from this node
        let n = plan_entry(&e("incus://127.0.0.1:19110", &[]), "ao01", "aoadm", None, &estate).unwrap().unwrap();
        assert_eq!(n.reach, "ao01");
        // another one: every node, or --reach
        assert_eq!(plan_entry(&e("docker://h1:2376", &[]), "ao01", "aoadm", None, &estate).unwrap().unwrap().reach, "");
        assert_eq!(plan_entry(&e("docker://h1:2376", &[]), "ao01", "aoadm", Some("ao03"), &estate).unwrap().unwrap().reach, "ao03");
        // there already: skipped; the same address from another node: a conflict
        assert!(plan_entry(&e("kubernetes://kubevirt-lab:16443", &[]), "ao01", "aoadm", None, &estate).unwrap().is_err());
        assert!(plan_entry(&e("kubernetes://kubevirt-lab:16443", &[]), "ao01", "aoadm", Some("ao01"), &estate).is_err());
        // a name taken: the node's name beside it
        let named = Entry { name: "kubevirt-lab".into(), ..e("kubernetes://other:6443", &[]) };
        assert_eq!(plan_entry(&named, "ao01", "aoadm", None, &estate).unwrap().unwrap().name, "kubevirt-lab-ao01");
    }

    #[test]
    fn the_credentials_of_a_platform_are_its_files_and_its_engines_client_certificate() {
        let d = tempfile::tempdir().unwrap();
        let slug = crate::platform::slug("kubernetes://kubevirt-lab:16443");
        for f in [format!("{slug}.env"), format!("{slug}.ca.pem"), "other.env".to_string()] {
            std::fs::write(d.path().join(f), "x").unwrap();
        }
        std::fs::create_dir_all(d.path().join("incus")).unwrap();
        std::fs::write(d.path().join("incus/client.crt"), "x").unwrap();
        let k = cred_files(d.path(), "kubernetes://kubevirt-lab:16443");
        assert_eq!(k.len(), 2, "{k:?}");
        let i = cred_files(d.path(), "incus://incus-lab:19110");
        assert_eq!(i.iter().filter(|p| p.ends_with("incus/client.crt")).count(), 1);
        let to = d.path().join("out/x.env");
        copy_0600(&d.path().join("other.env"), &to).unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
