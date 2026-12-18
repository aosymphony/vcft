//! WHAT RUNS IN A CONTAINER — its operating system, its packages and its
//! application in their exact versions, each with where it was read: its
//! own files, copied out by the engine (os-release; the databases of dpkg,
//! apk and rpm) — nothing runs in the container. The application is the
//! program the container starts: its version is that of the package that
//! owns it, else what the image declares of itself. What neither says is
//! unknown, with the reason — never guessed from a name or a tag. The last
//! answer of each container and image is kept in the estate
//! (`vcft/software/<id>.json`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::container::{copy_out, read_tar};
use crate::ops::{engine_failed, registry, resolve, Ctx, Done, On};
use crate::{events, out};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub arch: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Software {
    /// "Alpine Linux v3.21"; empty = unknown
    pub os: String,
    pub os_version: String,
    pub os_reason: String,
    /// the program it starts
    pub program: String,
    pub application: String,
    pub application_version: String,
    /// the package <p> · the image's label <l> · the image's variable <v>
    pub application_source: String,
    pub application_reason: String,
    /// dpkg · apk · rpm; empty = not read (`packages_reason`)
    pub packages_source: String,
    pub packages_reason: String,
    pub packages: Vec<Package>,
    pub seen: String,
}

pub const NOT_READ: &str = "not read yet — `aoex vcft detect software` reads it";

fn file(id: &str) -> Option<std::path::PathBuf> {
    let id = id.trim_start_matches("sha256:");
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| crate::estate::vcft_dir().join("software").join(format!("{id}.json")))
}

fn kept(id: &str) -> Option<Software> {
    serde_json::from_str(&std::fs::read_to_string(file(id)?).ok()?).ok()
}

fn keep(id: &str, s: &Software) -> Result<(), String> {
    let p = file(id).ok_or("it has no id")?;
    let d = p.parent().unwrap_or(&p);
    std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    let tmp = d.join(format!(".{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string(s).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| format!("{}: {e}", p.display()))
}

/// The container's own answer, else its image's; the second says which.
fn known(container: &str, image: &str) -> Option<(Software, &'static str)> {
    kept(container).map(|s| (s, "container")).or_else(|| kept(image).map(|s| (s, "image")))
}

/// For `show container` and `show image`: never without its source.
pub fn public(container: &str, image: &str) -> Value {
    let Some((s, of)) = known(container, image) else {
        return json!({ "os": "unknown", "application": "unknown", "reason": NOT_READ });
    };
    let or = |v: &str| if v.is_empty() { "unknown".to_string() } else { v.to_string() };
    json!({
        "os": or(&s.os), "os_version": s.os_version, "os_source": if s.os.is_empty() { "" } else { "os-release" }, "os_reason": s.os_reason,
        "program": s.program, "application": or(&s.application), "application_version": or(&s.application_version), "application_source": s.application_source, "application_reason": s.application_reason,
        "packages": s.packages.len(), "packages_source": s.packages_source, "packages_reason": s.packages_reason, "read_from": of, "seen": s.seen,
    })
}

/// One line for the text forms.
pub fn line(v: &Value) -> String {
    let t = |k: &str| v[k].as_str().unwrap_or("");
    if !t("reason").is_empty() {
        return format!("unknown — {}", t("reason"));
    }
    let app = if t("application") == "unknown" { format!("application unknown ({})", t("application_reason")) } else { format!("{} {} (from {})", t("application"), t("application_version"), t("application_source")) };
    format!("{}{}; {app}; read from the {} at {}", t("os"), if t("os") == "unknown" { format!(" ({})", t("os_reason")) } else { String::new() }, t("read_from"), t("seen"))
}

// ── what the files say ─────────────────────────────────────────────────

type Files = BTreeMap<String, Vec<u8>>;

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// (its name, its version) of an os-release file.
fn os_release(t: &str) -> (String, String) {
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(|v| v.trim().trim_matches(['"', '\'']).to_string()).unwrap_or_default();
    let name = get("PRETTY_NAME");
    (if name.is_empty() { [get("NAME"), get("VERSION_ID")].join(" ").trim().to_string() } else { name }, get("VERSION_ID"))
}

/// The stanzas of a dpkg status file.
fn dpkg(t: &str) -> Vec<Package> {
    t.split("\n\n")
        .filter_map(|s| {
            let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": ")).unwrap_or("").trim().to_string();
            // a removed package keeps its stanza (deinstall ok config-files)
            let there = !s.contains("\nStatus: ") || get("Status").ends_with(" installed");
            (there && !get("Package").is_empty()).then(|| Package { name: get("Package"), version: get("Version"), arch: get("Architecture") })
        })
        .collect()
}

/// apk's database: the packages, and the files each owns.
fn apk(t: &str) -> (Vec<Package>, BTreeMap<String, String>) {
    let (mut l, mut own, mut dir) = (Vec::new(), BTreeMap::new(), String::new());
    let mut p = Package::default();
    for line in t.lines().chain([""]) {
        match line.split_once(':') {
            Some(("P", v)) => p.name = v.into(),
            Some(("V", v)) => p.version = v.into(),
            Some(("A", v)) => p.arch = v.into(),
            Some(("F", v)) => dir = v.into(),
            Some(("R", v)) => {
                own.insert(plain(&format!("/{dir}/{v}")), p.name.clone());
            }
            _ if line.is_empty() && !p.name.is_empty() => l.push(std::mem::take(&mut p)),
            _ => {}
        }
    }
    (l, own)
}

/// A path as both a merged and a split /usr have it.
fn plain(p: &str) -> String {
    let p = p.strip_prefix("/usr").filter(|r| r.starts_with("/bin/") || r.starts_with("/sbin/") || r.starts_with("/lib")).unwrap_or(p);
    p.replacen("//", "/", 1)
}

/// The program a container starts: (its word, or why none is named).
/// Shells, inits and an image's own start script only start another one.
fn program(words: &[String]) -> Result<String, String> {
    const STARTERS: &[&str] = &["sh", "bash", "dash", "ash", "zsh", "busybox", "tini", "dumb-init", "catatonit", "su-exec", "gosu", "exec", "env", "nice"];
    for w in words {
        let base = w.rsplit('/').next().unwrap_or(w);
        if w == "-c" {
            return Err("a shell's command line starts it".into());
        }
        if w.starts_with('-') || w.contains('=') || STARTERS.contains(&base) || base.ends_with(".sh") || base.contains("entrypoint") {
            continue;
        }
        return Ok(w.clone());
    }
    Err(if words.is_empty() { "it names no program".into() } else { format!("{} starts whatever it is given", words[0]) })
}

/// Where a program's word may be: itself, or in each directory of PATH.
fn places(program: &str, path: &str) -> Vec<String> {
    if program.starts_with('/') {
        return vec![plain(program)];
    }
    path.split(':').map(|d| plain(&format!("{}/{program}", d.trim_end_matches('/')))).collect()
}

/// The version the image declares of its program: its variable
/// `<PROGRAM>_VERSION` (mysqld: MYSQL_VERSION, postgres: PG_VERSION).
fn variable(program: &str, env: &[String]) -> Option<(String, String)> {
    let base = program.rsplit('/').next().unwrap_or(program).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_ascii_uppercase().replace('-', "_");
    let names = [base.as_str(), base.trim_end_matches("_SERVER"), base.trim_end_matches('D'), if base == "POSTGRES" { "PG" } else { &base }];
    names.iter().find_map(|n| {
        let var = format!("{n}_VERSION");
        let v = env.iter().find_map(|e| e.strip_prefix(&var)?.strip_prefix('='))?;
        (!v.is_empty()).then(|| (v.to_string(), format!("the image's variable {var}")))
    })
}

/// The OCI label of the version of the software an image packages — not
/// the one it has from its base (the operating system's own version).
fn label(labels: &BTreeMap<String, String>, os_version: &str) -> Option<(String, String)> {
    let l = "org.opencontainers.image.version";
    labels.get(l).filter(|v| !v.is_empty() && *v != os_version).map(|v| (v.clone(), format!("the image's label {l}")))
}

/// The regular files under a path, by their name below it; none = not there.
fn files(on: &On, path: &str, want: &dyn Fn(&str) -> bool) -> Files {
    let mut f = Files::new();
    let r = copy_out(on, path, |r| {
        read_tar(r, 512 << 20, &|e| e.kind == "file" && want(&e.name), |e, d| {
            if let Some(d) = d.filter(|d| d.len() as u64 == e.size) {
                f.insert(e.name, d);
            }
        }, 256 << 20)
    });
    if r == Ok(true) { f } else { Files::new() }
}

/// The packages of an rpm database, read by this host's rpm in a copy.
fn rpm(db: &Files) -> Result<(Vec<Package>, BTreeMap<String, String>), String> {
    let dir = crate::estate::vcft_dir().join("software").join(format!(".rpm-{}", std::process::id()));
    let r = (|| {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (n, d) in db {
            std::fs::write(dir.join(n.rsplit('/').next().unwrap_or(n)), d).map_err(|e| e.to_string())?;
        }
        let ask = |q: &str| -> Result<String, String> {
            let o = std::process::Command::new("rpm").arg("--dbpath").arg(&dir).args(["-qa", "--qf", q]).env("LC_ALL", "C").output().map_err(|e| format!("this host's rpm: {e}"))?;
            let t = text(&o.stdout);
            if o.status.success() && !t.trim().is_empty() { Ok(t) } else { Err(format!("this host's rpm does not read its database: {}", crate::estate::last_line(&text(&o.stderr)))) }
        };
        let l = ask("%{NAME}\t%{VERSION}-%{RELEASE}\t%{ARCH}\n")?;
        let own = ask("[%{=NAME}\t%{FILENAMES}\n]")?;
        Ok((
            l.lines().filter_map(|l| { let mut w = l.split('\t'); Some(Package { name: w.next()?.into(), version: w.next()?.into(), arch: w.next()?.into() }) }).filter(|p| p.name != "gpg-pubkey").collect(),
            own.lines().filter_map(|l| l.split_once('\t')).map(|(n, f)| (plain(f), n.to_string())).collect(),
        ))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// Read it all from a container's files.
fn read(on: &On, words: &[String], path: &str, env: &[String], labels: &BTreeMap<String, String>) -> Result<Software, String> {
    let mut s = Software { seen: events::now(), ..Default::default() };
    // the engine must copy at all: what is not there is then known not to be
    copy_out(on, "/etc", |_| Ok(false)).or_else(|e| if e.contains("no such") || e.contains("could not find") || e.contains("not exist") { Ok(false) } else { Err(e) })?;
    let os = ["/usr/lib/os-release", "/etc/os-release"].iter().find_map(|p| files(on, p, &|_| true).into_values().next());
    match os {
        Some(t) => (s.os, s.os_version) = os_release(&text(&t)),
        None => s.os_reason = "it has no os-release file".into(),
    }
    let mut own: BTreeMap<String, String> = BTreeMap::new();
    let deb = files(on, "/var/lib/dpkg", &|n| n.ends_with("dpkg/status") || n.contains("/status.d/") || n.ends_with(".list"));
    for (n, d) in &deb {
        if let Some(p) = n.rsplit('/').next().and_then(|f| f.strip_suffix(".list")) {
            let p = p.split(':').next().unwrap_or(p);
            own.extend(text(d).lines().map(|f| (plain(f), p.to_string())));
        } else if !n.ends_with(".md5sums") {
            s.packages.extend(dpkg(&text(d)));
            s.packages_source = "dpkg".into();
        }
    }
    if s.packages_source.is_empty() {
        if let Some(d) = ["/lib/apk/db/installed", "/usr/lib/apk/db/installed"].iter().find_map(|p| files(on, p, &|_| true).into_values().next()) {
            let (l, o) = apk(&text(&d));
            (s.packages, own, s.packages_source) = (l, o, "apk".into());
        }
    }
    if s.packages_source.is_empty() {
        // an image may have an empty one at one place and its own at the other
        for p in ["/var/lib/rpm", "/usr/lib/sysimage/rpm"] {
            let db = files(on, p, &|n| !n.ends_with(".lock"));
            if db.is_empty() {
                continue;
            }
            match rpm(&db) {
                Ok((l, o)) => {
                    (s.packages, own, s.packages_source, s.packages_reason) = (l, o, "rpm".into(), String::new());
                    break;
                }
                Err(e) => s.packages_reason = e,
            }
        }
    }
    if s.packages_source.is_empty() && s.packages_reason.is_empty() {
        s.packages_reason = "it has no package database vcft reads (dpkg, apk, rpm)".into();
    }
    s.packages.sort_by(|a, b| a.name.cmp(&b.name));
    let p = program(words);
    s.program = p.clone().unwrap_or_default();
    let pkg = places(&s.program, path).iter().find_map(|f| own.get(f)).and_then(|n| s.packages.iter().find(|x| x.name == *n));
    let base = s.program.rsplit('/').next().unwrap_or("").to_string();
    let title = labels.get("org.opencontainers.image.title").cloned().unwrap_or_default();
    (s.application, s.application_version, s.application_source) = if let Some(x) = pkg {
        (x.name.clone(), x.version.clone(), format!("the package {}", x.name))
    } else if let Some((v, from)) = variable(&s.program, env) {
        (base, v, from)
    } else if let Some((v, from)) = label(labels, &s.os_version).filter(|_| !title.is_empty() || !base.is_empty()) {
        (if title.is_empty() { base } else { title }, v, from)
    } else {
        s.application_reason = format!("{}, and the image declares no version", p.map_or_else(|e| e, |p| format!("no package owns {p}")));
        Default::default()
    };
    Ok(s)
}

// ── the commands ───────────────────────────────────────────────────────

/// What a its object flag names: (it, is it an image, its container id, its image id).
fn named(ctx: &Ctx, target: Option<&String>) -> Result<(On, bool, String, String), u8> {
    let reg = registry()?;
    let image = target.is_some_and(|t| t.contains("/image/"));
    if !image {
        if let Some(r) = crate::container::files_not_offered(ctx, target) {
            r?;
        }
    }
    let on = resolve(&reg, target, if image { "image" } else { "container" })?;
    let no = |e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, if image { "image" } else { "container" }, &on.name, &e);
    let (c, i) = if image { (String::new(), on.engine.image(&on.name).map_err(no)?.id) } else { on.engine.container(&on.name).map(|d| (d.id, d.image_id)).map_err(no)? };
    Ok((on, image, c, i))
}

pub fn detect(ctx: &Ctx, target: Option<&String>) -> Done {
    let (on, image, cid, iid) = named(ctx, target)?;
    if ctx.dry {
        return crate::ops::preview(ctx, &on.engine, &on.uri, &[], "", "its os-release and package databases would be copied out and read; nothing was read");
    }
    let no = |e: String| crate::ops::refuse(ctx, &on.uri, &format!("unknown — {e}"));
    let inspect = |kind: &str, name: &str| -> Result<Value, String> {
        let t = on.engine.call(&[kind.to_string(), "inspect".into(), name.to_string()]).map_err(|e| e.message)?;
        serde_json::from_str::<Value>(&t).map(|v| v[0]["Config"].clone()).map_err(|e| e.to_string())
    };
    let words = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
    let of_image = inspect("image", &iid).map_err(no)?;
    let cfg = if image { of_image.clone() } else { inspect("container", &on.name).map_err(no)? };
    // podman gives a container's entrypoint as one word or as a list
    let mut start = words(&cfg["Entrypoint"]);
    start.extend(cfg["Entrypoint"].as_str().filter(|e| !e.is_empty()).map(|e| e.split_whitespace().map(str::to_string).collect::<Vec<_>>()).unwrap_or_default());
    start.extend(words(&cfg["Cmd"]));
    let path = words(&cfg["Env"]).iter().find_map(|e| e.strip_prefix("PATH=").map(str::to_string)).unwrap_or_else(|| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    let labels: BTreeMap<String, String> = serde_json::from_value(of_image["Labels"].clone()).unwrap_or_default();
    // an image's files are copied out of a container of it that never starts
    let tmp = format!("vcft-detect-{}", std::process::id());
    let at = On { uri: on.uri.clone(), entry: on.entry.clone(), engine: on.engine.clone(), name: if image { tmp.clone() } else { on.name.clone() } };
    if image {
        on.engine.call(&["create", "--pull=never", "--network=none", "--name", &tmp, &iid, "none"].map(String::from)).map_err(|e| no(e.message))?;
    }
    let r = read(&at, &start, &path, &words(&of_image["Env"]), &labels);
    if image {
        let _ = on.engine.call(&["rm", "-f", "-v", &tmp].map(String::from));
    }
    let s = r.map_err(no)?;
    keep(if image { &iid } else { &cid }, &s).map_err(no)?;
    let v = public(&cid, &iid);
    events::record(&ctx.command, &on.uri, "ok", &line(&v));
    answer(ctx, &on, &s, &v);
    Ok(())
}

pub fn list(ctx: &Ctx, target: Option<&String>) -> Done {
    let (on, _, cid, iid) = named(ctx, target)?;
    answer(ctx, &on, &known(&cid, &iid).map(|k| k.0).unwrap_or_default(), &public(&cid, &iid));
    Ok(())
}

fn answer(ctx: &Ctx, on: &On, s: &Software, v: &Value) {
    let mut t = format!("{}: {}", on.uri, line(v));
    if !s.packages_source.is_empty() {
        t.push_str(&format!("\n{} packages, from its {} database\n{}", s.packages.len(), s.packages_source, out::table(&["NAME", "VERSION", "ARCH"], &s.packages.iter().map(|p| vec![p.name.clone(), p.version.clone(), p.arch.clone()]).collect::<Vec<_>>())));
    } else if !s.packages_reason.is_empty() {
        t.push_str(&format!("\npackages: unknown — {}", s.packages_reason));
    }
    ctx.report(&json!({ "uri": on.uri, "software": v, "packages": s.packages }), &t);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    // tests: detect software, list software
    #[test]
    fn the_databases_are_read_as_they_are() {
        assert_eq!(os_release("NAME=\"Alpine Linux\"\nVERSION_ID=3.21.3\nPRETTY_NAME=\"Alpine Linux v3.21\"\n"), ("Alpine Linux v3.21".into(), "3.21.3".into()));
        assert_eq!(os_release("NAME=Wolfi\nVERSION_ID=20230201\n").0, "Wolfi 20230201");
        let d = dpkg("Package: nginx\nStatus: install ok installed\nArchitecture: amd64\nVersion: 1.27.5-1~bookworm\n\nPackage: gone\nStatus: deinstall ok config-files\nVersion: 1\n");
        assert_eq!(d, vec![Package { name: "nginx".into(), version: "1.27.5-1~bookworm".into(), arch: "amd64".into() }]);
        let (l, own) = apk("C:Q1\nP:nginx\nV:1.27.5-r1\nA:x86_64\nF:usr/sbin\nR:nginx\n\nP:zlib\nV:1.3-r2\nA:x86_64\n\n");
        assert_eq!((l.len(), l[1].version.as_str()), (2, "1.3-r2"));
        assert_eq!(own[&places("nginx", "/usr/local/bin:/usr/sbin")[1]], "nginx");
    }

    #[test]
    fn the_program_is_named_or_its_reason_is() {
        assert_eq!(program(&w("/docker-entrypoint.sh nginx -g")).unwrap(), "nginx");
        assert_eq!(program(&w("tini -- /usr/bin/java -jar x")).unwrap(), "/usr/bin/java");
        assert!(program(&w("/bin/sh -c x")).unwrap_err().contains("shell"));
        assert!(program(&w("/bin/sh")).is_err());
    }

    #[test]
    fn a_version_is_what_the_image_declares_and_never_its_bases() {
        let l = |v: &str| BTreeMap::from([("org.opencontainers.image.version".to_string(), v.to_string())]);
        assert_eq!(variable("python3", &w("PYTHON_VERSION=3.13.1")).unwrap().0, "3.13.1");
        assert_eq!(variable("/usr/sbin/mysqld", &w("GOSU_VERSION=1 MYSQL_VERSION=8.4")).unwrap().1, "the image's variable MYSQL_VERSION");
        assert_eq!(variable("app", &w("GOSU_VERSION=1")), None);
        assert_eq!(label(&l("2.1"), "24.04").unwrap().0, "2.1");
        assert_eq!(label(&l("24.04"), "24.04"), None);
    }
}
