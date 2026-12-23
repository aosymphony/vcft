//! THE IMAGE RULES — what an image must have before a container starts from
//! it: a signature made with a key of the rule (docs/md/image-rules.md).
//!
//! A rule is for a source: a registry, a repository or one image, `*` = every
//! one; the most exact rule is in force. An image no rule is for starts as it
//! did, and nothing is asked for it. The rules are the estate's (a file in
//! vcft's directory of the estate store); one that cannot be read refuses
//! every start — it never means "no rules".
//!
//! Checked are the starts vcft makes: run, start, restart, update, stacks and
//! pods, on Podman and Docker. A way back (rollback, revert, an update put
//! back) brings back what ran before and is never held up by a rule.

use std::path::PathBuf;

use fndn_prim::secret::SecretRef;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_images::registry::Client;
use vcft_images::signature::{self, Evidence};
use vcft_podman::{uri, Engine};

use crate::ops::{self, bad, need, refuse, registry, resolve, say, Ctx, Done};
use crate::ext::Lack;
use crate::{events, msgs, out};

/// What happens with an image that does not have what its rule wants.
pub const ACTIONS: [&str; 3] = ["refuse", "warn", "allow"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Rule {
    pub source: String,
    /// the public keys (PEM); a signature by one of them is enough
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// refuse · warn · allow
    pub unsigned: String,
    /// the same for known vulnerabilities
    #[serde(default = "allow")]
    pub vulnerable: String,
    /// from this severity on
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub severity: String,
    /// how old the scan's vulnerability database may be
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scan_age: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub at: String,
}

fn allow() -> String {
    "allow".into()
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Rules {
    #[serde(default)]
    rules: Vec<Rule>,
}

fn file() -> PathBuf {
    crate::estate::vcft_dir().join("image-rules.yaml")
}

/// The rules, the most exact first.
pub fn rules() -> Result<Vec<Rule>, String> {
    let f = file();
    crate::estate::store_there()?;
    let t = match std::fs::read_to_string(&f) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", f.display())),
    };
    let mut r: Rules = serde_yaml::from_str(&t).map_err(|e| format!("{}: {e}", f.display()))?;
    r.rules.sort_by(|a, b| b.source.len().cmp(&a.source.len()).then(a.source.cmp(&b.source)));
    Ok(r.rules)
}

/// Is a rule for this image (its full reference)?
pub fn is_for(source: &str, full: &str) -> bool {
    source == "*" || full == source || full.strip_prefix(source).is_some_and(|r| r.starts_with(['/', ':', '@']))
}

/// The source as the images' full references name it.
pub fn source(s: &str) -> Result<String, String> {
    let s = s.trim().trim_start_matches("oci://").trim_start_matches("docker://").trim_end_matches('/');
    let s = s.strip_suffix("/*").unwrap_or(s);
    if s == "*" || s.is_empty() {
        return if s.is_empty() { Err("which images".into()) } else { Ok("*".into()) };
    }
    if !uri::is_reference(s) {
        return Err(format!("{s}: not a registry, a repository or an image"));
    }
    // a registry alone has a dot, a port or is localhost; a repository
    // without a registry is Docker Hub's (`library/ubuntu`, `ubuntu:24.04`)
    let (first, repo) = s.split_once('/').unwrap_or((s, ""));
    let (host, port) = first.split_once(':').unwrap_or((first, ""));
    let registry = host.contains('.') || host == "localhost" || (!port.is_empty() && (!repo.is_empty() || port.len() > 3 && port.chars().all(|c| c.is_ascii_digit())));
    Ok(match (registry, s.contains('/')) {
        (true, _) => s.into(),
        (false, true) => format!("docker.io/{s}"),
        (false, false) => format!("docker.io/library/{s}"),
    })
}

/// An image as an engine holds it.
pub struct Image {
    /// the reference the container is made from
    pub name: String,
    pub digests: Vec<String>,
}

impl Image {
    /// On Podman, by its reference or its id.
    pub fn of(engine: &Engine, name: &str) -> Result<Image, String> {
        let d = engine.image(name).map_err(|e| e.message)?;
        let by_name = uri::is_reference(name) && !d.id.trim_start_matches("sha256:").starts_with(name.trim_start_matches("sha256:"));
        let shown = if by_name { name.to_string() } else { d.repo_tags.first().cloned().unwrap_or_else(|| name.to_string()) };
        let mut digests = vec![d.digest, format!("sha256:{}", d.id.trim_start_matches("sha256:"))];
        digests.extend(d.repo_digests.iter().filter_map(|r| r.rsplit_once('@')).map(|(_, g)| g.to_string()));
        Ok(Image::new(&shown, digests))
    }

    pub fn new(name: &str, mut digests: Vec<String>) -> Image {
        digests.retain(|d| crate::image::is_digest(d));
        digests.sort();
        digests.dedup();
        Image { name: uri::full_reference(name), digests }
    }
}

fn evidence_file(i: &Image) -> PathBuf {
    ops::data_dir("", "vcft/signatures").join(format!("{}.json", i.digests.first().map(|d| d.replace(':', "-")).unwrap_or_default()))
}

/// WHO SIGNED THE IMAGE: the number of the key, or why none did. What was
/// found before is checked again, the registry asked when it does not do.
fn signed(i: &Image, keys: &[String]) -> Result<usize, String> {
    if keys.is_empty() {
        return Err("its rule names no key".into());
    }
    let f = evidence_file(i);
    let kept: Option<Evidence> = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(Ok(k)) = kept.map(|e| signature::check(&e, &i.digests, keys)) {
        return Ok(k);
    }
    let (repo, tag, _) = uri::reference(&i.name);
    if repo.starts_with("localhost/") {
        return Err("it was made here and is in no registry, where its signature would be".into());
    }
    let e = Client::new(&fndn_http::Http::blocking(), &repo).evidence(&i.digests, &tag).map_err(|e| format!("its signatures are not read: {e}"))?;
    let k = signature::check(&e, &i.digests, keys)?;
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&f, serde_json::to_string(&e).unwrap_or_default());
    Ok(k)
}

/// What the image of a start lacks by its rule; rules or an image that cannot
/// be read are a lack too.
fn lacking(image: impl FnOnce() -> Result<Image, String>) -> Vec<Lack> {
    let not_read = |text: String| vec![Lack { text, action: "refuse".into() }];
    let all = match rules() {
        Ok(a) if a.is_empty() => return Vec::new(),
        Ok(a) => a,
        Err(e) => return not_read(format!("the image rules are not read: {e}")),
    };
    let i = match image() {
        Ok(i) => i,
        Err(e) => return not_read(format!("its image is not read, so its rule is not known: {e}")),
    };
    let Some(r) = all.iter().find(|r| is_for(&r.source, &i.name)) else { return Vec::new() };
    let signature = (r.unsigned != "allow").then(|| signed(&i, &r.keys).err()).flatten().map(|why| (&r.unsigned, why));
    let scan = (r.vulnerable != "allow").then(|| crate::scan::check(&i, r).err()).flatten().map(|why| (&r.vulnerable, why));
    signature.into_iter().chain(scan).map(|(a, why)| Lack { text: format!("the image {}: {why} (image rule {})", i.name, r.source), action: a.clone() }).collect()
}

/// BEFORE A CONTAINER STARTS: the image's rule, if there is one. `Err` = the
/// start is refused (said and recorded): what an edition registered decides
/// that (ext.rs); else a lack is a warning.
pub fn before_start(ctx: &Ctx, target: &str, image: impl FnOnce() -> Result<Image, String>) -> Result<(), u8> {
    let l = lacking(image);
    if let Some(why) = crate::ext::registered().image_gate.and_then(|g| g(&l)) {
        return Err(refuse(ctx, target, &why));
    }
    for x in l {
        say(msgs::IMAGE_WARNING, &[("reason", &x.text)]);
        if !ctx.dry {
            events::record(&ctx.command, target, "warned", &x.text);
        }
    }
    Ok(())
}

/// Before a container of this Podman engine starts from an image.
pub fn podman(ctx: &Ctx, target: &str, engine: &Engine, name: &str) -> Result<(), u8> {
    before_start(ctx, target, || Image::of(engine, name))
}

/// An engine where the rules are not checked says so, once there are rules.
pub fn not_here(path: &str, target: Option<&String>) {
    let starts = matches!(path, "start container" | "restart container" | "restart workload" | "update workload" | "scale workload" | "start pod" | "restart pod");
    let Some(t) = target.map(|t| t.trim()).filter(|t| starts && t.contains("://")) else { return };
    if t.starts_with("podman") || t.starts_with("docker") || rules().is_ok_and(|r| r.is_empty()) {
        return;
    }
    say(msgs::IMAGE_NOT_CHECKED, &[("target", t)]);
}

// ── the rules' commands ────────────────────────────────────────────────

fn public(r: &Rule) -> Value {
    json!({ "source": r.source, "keys": r.keys.iter().map(|k| signature::fingerprint(k)).collect::<Vec<_>>(), "unsigned": r.unsigned, "vulnerable": r.vulnerable, "severity": r.severity, "scan_age": r.scan_age, "by": r.by, "at": r.at })
}

pub fn list(ctx: &Ctx) -> Done {
    let all = rules().map_err(|e| crate::update::failed(ctx, &file().display().to_string(), &e))?;
    let rows: Vec<Vec<String>> = all.iter().map(|r| vec![r.source.clone(), r.unsigned.clone(), if r.vulnerable == "allow" { r.vulnerable.clone() } else { format!("{} ({}, {})", r.vulnerable, r.severity, r.scan_age) }, r.keys.iter().map(|k| signature::fingerprint(k)).collect::<Vec<_>>().join(" "), r.by.clone(), r.at.clone()]).collect();
    let text = if all.is_empty() { "no image rules: every image starts".to_string() } else { out::table(&["IMAGES OF", "NOT SIGNED", "VULNERABLE", "KEYS", "BY", "SINCE"], &rows) };
    ctx.report(&json!({ "file": file(), "rules": all.iter().map(public).collect::<Vec<_>>() }), &text);
    Ok(())
}

/// Change the rules under a lock: two changes at once keep both.
fn change(ctx: &Ctx, what: &str, f: impl FnOnce(&mut Vec<Rule>) -> Result<(), u8>) -> Done {
    let no = |e: String| crate::update::failed(ctx, what, &e);
    let _held = crate::registry::hold().map_err(no)?;
    let mut all = rules().map_err(no)?;
    f(&mut all)?;
    if ctx.dry {
        return Ok(());
    }
    let p = file();
    let write = || -> Result<(), String> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        estm_lib::store::write_atomic(&p, &serde_yaml::to_string(&Rules { rules: all }).map_err(|e| e.to_string())?)
    };
    write().map_err(no)
}

/// What a rule says of known vulnerabilities: the action, the severity, the scan's age.
pub type Limit<'a> = [Option<&'a String>; 3];

pub fn add(ctx: &Ctx, target: Option<&String>, keys: &[String], unsigned: Option<&String>, limit: Limit) -> Done {
    let t = need(target, "the images' source", "a registry (quay.io), a repository (docker.io/library), an image, or * = every one")?;
    let s = source(t).map_err(|e| bad("target", t, &e))?;
    let mut pem = Vec::new();
    for k in keys.iter().map(|k| k.trim()).filter(|k| !k.is_empty()) {
        let text = std::fs::read_to_string(k).map_err(|e| bad("key", k, &format!("a file of a public key (PEM): {e}")))?;
        signature::public_key(&text).map_err(|e| bad("key", k, &e))?;
        pem.push(text);
    }
    let value = |v: Option<&String>, or: &str| v.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()).unwrap_or_else(|| or.into());
    let (u, vulnerable, severity, scan_age) = (value(unsigned, "refuse"), value(limit[0], "allow"), value(limit[1], "critical"), value(limit[2], "7d"));
    for (flag, v, of) in [("unsigned", &u, &ACTIONS[..]), ("vulnerable", &vulnerable, &ACTIONS[..]), ("severity", &severity, &crate::scan::SEVERITIES[..4])] {
        if !of.contains(&v.as_str()) {
            return Err(bad(flag, v, &of.join(" · ")));
        }
    }
    fndn_prim::value::Duration::parse(&scan_age).map_err(|_| bad("scan-age", &scan_age, "a duration (1d, 7d)"))?;
    let rule = Rule { source: s.clone(), keys: pem, unsigned: u.clone(), vulnerable: vulnerable.clone(), severity: severity.clone(), scan_age: scan_age.clone(), by: events::caller(), at: events::now() };
    let shown = public(&rule);
    let does = match (u.as_str(), rule.keys.is_empty()) {
        ("allow", _) => format!("the images of {s} need no signature"),
        (_, true) => format!("no key: every image of {s} counts as not signed ({u})"),
        _ => format!("an image of {s} without a signature of its key(s): {u}"),
    } + &if vulnerable == "allow" { String::new() } else { format!("; not scanned within {scan_age}, or with a vulnerability from {severity} on: {vulnerable}") } + if [&u, &vulnerable].contains(&&"refuse".to_string()) && crate::ext::registered().image_gate.is_none() { " — this open source build warns; the closed source build refuses" } else { "" };
    change(ctx, &s, |all| {
        all.retain(|r| r.source != s);
        all.push(rule);
        Ok(())
    })?;
    if !ctx.dry {
        say(msgs::IMAGE_RULE, &[("source", &s), ("done", &does)]);
        events::record(&ctx.command, &s, "ok", &does);
    }
    ctx.report(&json!({ "ok": true, "dry_run": ctx.dry, "rule": shown }), &format!("{}{does}", if ctx.dry { "DRY RUN — nothing was changed: " } else { "" }));
    Ok(())
}

pub fn remove(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = need(target, "the rule's source", "`aoex vcft list image-rules` shows them")?;
    let s = source(t).map_err(|e| bad("target", t, &e))?;
    change(ctx, &s, |all| {
        let n = all.len();
        all.retain(|r| r.source != s);
        if all.len() == n { Err(refuse(ctx, &s, "there is no image rule for it")) } else { Ok(()) }
    })?;
    if !ctx.dry {
        say(msgs::IMAGE_RULE, &[("source", &s), ("done", "removed")]);
        events::record(&ctx.command, &s, "ok", "image rule removed");
    }
    ctx.report(&json!({ "ok": true, "dry_run": ctx.dry, "source": s }), &format!("{}the rule for the images of {s} {}", if ctx.dry { "DRY RUN — " } else { "" }, if ctx.dry { "would be removed" } else { "is removed" }));
    Ok(())
}

// ── sign image, verify image ───────────────────────────────────────────

fn held(ctx: &Ctx, target: Option<&String>) -> Result<(ops::On, Image), u8> {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    on.engine.image(&on.name).map_err(|e| ops::engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let i = Image::of(&on.engine, &on.name).map_err(|e| refuse(ctx, &on.uri, &e))?;
    Ok((on, i))
}

pub fn verify(ctx: &Ctx, target: Option<&String>, key: Option<&String>) -> Done {
    let (on, i) = held(ctx, target)?;
    let (keys, by) = match key.map(|k| k.trim()).filter(|k| !k.is_empty()) {
        Some(k) => {
            let t = std::fs::read_to_string(k).map_err(|e| bad("key", k, &format!("a file of a public key (PEM): {e}")))?;
            signature::public_key(&t).map_err(|e| bad("key", k, &e))?;
            (vec![t], "the key given".to_string())
        }
        None => match rules().map_err(|e| refuse(ctx, &on.uri, &e))?.into_iter().find(|r| is_for(&r.source, &i.name)) {
            Some(r) if !r.keys.is_empty() => (r.keys, format!("the image rule {}", r.source)),
            _ => return Err(bad("key", "", "a public key: no image rule has one for this image")),
        },
    };
    match signed(&i, &keys) {
        Ok(k) => {
            let f = signature::fingerprint(&keys[k]);
            ctx.report(&json!({ "ok": true, "signed": true, "target": on.uri, "image": i.name, "digests": i.digests, "key": f, "by": by }), &format!("{}: signed with the key {f} ({by})", i.name));
            Ok(())
        }
        Err(why) => {
            ctx.report(&json!({ "ok": false, "signed": false, "target": on.uri, "image": i.name, "digests": i.digests, "reason": why, "by": by }), "");
            say(msgs::FAILED, &[("command", &ctx.command), ("target", &on.uri), ("reason", &format!("{why} ({by})"))]);
            Err(1)
        }
    }
}

pub fn sign(ctx: &Ctx, target: Option<&String>, key: Option<&String>) -> Done {
    let (on, i) = held(ctx, target)?;
    let k = key.map(|k| k.trim()).filter(|k| !k.is_empty()).ok_or_else(|| bad("key", "", "a reference of the private key: file:/abs/path, safe://…, env:NAME"))?;
    let (repo, tag, _) = uri::reference(&i.name);
    let r = SecretRef::parse(k).map_err(|e| bad("key", k, &e.to_string()))?;
    if repo.starts_with("localhost/") {
        return Err(refuse(ctx, &on.uri, "a signature stands beside the image in its registry: push the image and sign its name there"));
    }
    // the index, where the tag has one: what another host pulls by the tag
    let http = fndn_http::Http::blocking();
    let c = Client::new(&http, &repo);
    let no = |e: String| crate::update::failed(ctx, &on.uri, &e);
    let Some(whole) = c.documents(&i.digests, if tag.is_empty() { &i.digests[0] } else { &tag }).map_err(no)?.last().map(|d| vcft_images::sha256(d.as_bytes())) else {
        return Err(refuse(ctx, &on.uri, &format!("the registry has no {} or another one than is here: push it first", i.name)));
    };
    if ctx.dry {
        return ops::preview(ctx, &on.engine, &on.uri, &[], "", &format!("{repo}@{whole} would be signed with the key {} and the signature put beside it", r.shown()));
    }
    let pem = r.resolve("vcft", "sign image").map_err(|e| no(e.to_string()))?;
    let sig = signature::sign(&repo, &whole, pem.text().unwrap_or("")).map_err(|e| bad("key", &r.shown(), &e))?;
    let at = c.attach(&whole, &sig).map_err(no)?;
    say(msgs::IMAGE_SIGNED, &[("image", &i.name), ("digest", &whole), ("place", &at)]);
    events::record_with(&ctx.command, &on.uri, "ok", &format!("signed {whole}"), json!({ "digest": whole, "signature": at }));
    ctx.report(&json!({ "ok": true, "target": on.uri, "image": i.name, "digest": whole, "signature": at }), &format!("{} signed ({whole})", i.name));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: create image-rule, delete image-rule, list image-rules
    #[test]
    fn a_rule_is_for_the_images_under_its_source() {
        for (given, want) in [("docker.io/library/", "docker.io/library"), ("ubuntu:24.04", "docker.io/library/ubuntu:24.04"), ("grafana/grafana", "docker.io/grafana/grafana"), ("quay.io", "quay.io"), ("127.0.0.1:5000", "127.0.0.1:5000"), ("localhost", "localhost"), ("quay.io/team/*", "quay.io/team"), ("*", "*")] {
            assert_eq!(source(given).as_deref(), Ok(want), "{given}");
        }
        assert!(source("").is_err() && source("a;b").is_err());
        let full = "docker.io/library/ubuntu:24.04";
        assert!(is_for("*", full) && is_for("docker.io", full) && is_for("docker.io/library/ubuntu", full) && is_for(full, full));
        assert!(!is_for("docker.io/lib", full) && !is_for("quay.io", full) && !is_for("docker.io/library/ubuntu:24", full));
    }

    // tests: start container, run container, verify image
    #[test]
    fn an_image_made_here_has_no_signature_anywhere() {
        let i = Image::new("localhost/web:1", vec!["sha256:0f49f331d9212aff11b932863be4eb01cdf962969aa86dab7d1ee21ac6f5f52b".into()]);
        assert!(signed(&i, &["x".into()]).unwrap_err().contains("made here"));
        assert!(Image::new("web", vec![String::new(), "x".into()]).digests.is_empty());
    }
}
