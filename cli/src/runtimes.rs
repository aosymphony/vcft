//! THE RUNTIME CLASSES of a Podman engine of this host — the OCI runtimes a
//! container can be created with (`create container --runtime <name>`):
//! `list runtimes`, `show runtime`, `add runtime`, `remove runtime`.
//!
//! - A class is a name and the paths its binary is looked for at: Podman's
//!   own table (crun, runc, kata, runsc, youki, krun …) and the
//!   `[engine.runtimes]` tables of the engine's `containers.conf` files, a
//!   later file before an earlier one.
//! - `add runtime` writes ONE drop-in of its own
//!   (`containers.conf.d/50-vcft-runtime-<name>.conf`: the caller's for
//!   `podman:///user`, the host's for `podman:///system`); `remove runtime`
//!   deletes that file and no other: a class another file or Podman itself
//!   names is not vcft's to remove.
//! - Another host's engine (`podman://<host>`) keeps its classes in files of
//!   that host: they are read and set there, and refused here with that
//!   reason.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use vcft_podman::uri::Mode;

use crate::msgs;
use crate::ops::{bad, done, engine_of, engines_of, refuse, registry, say, Ctx, Done};
use crate::out;

/// The directories a binary of Podman's own classes is looked for in.
const BIN_DIRS: &[&str] = &["/usr/bin", "/usr/sbin", "/usr/local/bin", "/usr/local/sbin", "/sbin", "/bin"];

/// PODMAN'S OWN CLASSES (its built-in `[engine.runtimes]`): the name and the
/// binaries it is looked for as, in [`BIN_DIRS`].
const BUILT_IN: &[(&str, &[&str])] = &[
    ("crun", &["crun"]),
    ("crun-vm", &["crun-vm"]),
    ("crun-wasm", &["crun-wasm"]),
    ("runc", &["runc"]),
    ("runj", &["runj"]),
    ("kata", &["kata-runtime", "kata-qemu", "kata-fc"]),
    ("runsc", &["runsc"]),
    ("youki", &["youki"]),
    ("krun", &["krun"]),
    ("ocijail", &["ocijail"]),
];

/// One runtime class of an engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    /// where its binary is looked for, in this order
    pub paths: Vec<String>,
    /// the first of them that is a file
    pub binary: Option<String>,
    /// `podman` (its own table) or the file that names it
    pub source: String,
    /// vcft's own drop-in names it (`remove runtime` takes it off)
    pub added: bool,
}

/// How a class isolates a container, by its name and its binary's name.
pub fn isolation(name: &str, binary: Option<&str>) -> &'static str {
    let b = binary.and_then(|p| Path::new(p).file_name()).and_then(|f| f.to_str()).unwrap_or("");
    let is = |w: &str| name.contains(w) || b.contains(w);
    if is("kata") || is("firecracker") {
        "a virtual machine per sandbox (Kata)"
    } else if is("runsc") || is("gvisor") {
        "a user-space kernel (gVisor)"
    } else if is("krun") || is("crun-vm") {
        "a virtual machine (KVM)"
    } else if is("wasm") {
        "a WebAssembly runtime"
    } else if ["crun", "runc", "youki", "runj", "ocijail"].iter().any(|w| name == *w || b == *w) {
        "namespaces and cgroups of the host's kernel"
    } else {
        "not known to vcft"
    }
}

/// THE `[engine.runtimes]` TABLE of one containers.conf text: each name and
/// its paths, in the file's order (an array may span lines; what is no such
/// line is not read).
pub fn parse(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut inside = false;
    let mut open: Option<(String, String)> = None;
    for raw in text.lines() {
        let line = uncommented(raw);
        let line = line.trim();
        if let Some((name, mut acc)) = open.take() {
            acc.push_str(line);
            if line.contains(']') {
                out.push((name, strings(&acc)));
            } else {
                open = Some((name, acc));
            }
            continue;
        }
        if line.starts_with('[') {
            inside = line.trim_matches(|c| c == '[' || c == ']').trim() == "engine.runtimes";
            continue;
        }
        if !inside {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let name = k.trim().trim_matches('"').trim_matches('\'').to_string();
        let v = v.trim();
        if name.is_empty() || !v.starts_with('[') {
            continue;
        }
        if v.contains(']') {
            out.push((name, strings(v)));
        } else {
            open = Some((name, v.to_string()));
        }
    }
    out
}

/// A line without its comment (a `#` outside a string).
fn uncommented(line: &str) -> String {
    let mut quote: Option<char> = None;
    let mut out = String::new();
    for c in line.chars() {
        match (quote, c) {
            (None, '#') => break,
            (None, '"') | (None, '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
        out.push(c);
    }
    out
}

/// The quoted strings of an array's text.
fn strings(array: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut quote: Option<char> = None;
    let mut cur = String::new();
    for c in array.chars() {
        match quote {
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
            Some(q) if c == q => {
                out.push(std::mem::take(&mut cur));
                quote = None;
            }
            Some(_) => cur.push(c),
        }
    }
    out
}

/// Where an engine's configuration is: the files read (in Podman's order,
/// the later before the earlier) and the directory of vcft's own drop-ins.
pub struct Conf {
    pub files: Vec<PathBuf>,
    pub drop_ins: PathBuf,
}

/// The `*.conf` files of a drop-in directory, by name.
fn conf_d(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "conf") && p.is_file()).collect();
    v.sort();
    v
}

/// The configuration of a local engine: `root` is the host's root (`/`),
/// `user` the caller's configuration directory for the rootless engine
/// (`$XDG_CONFIG_HOME` or `$HOME/.config`), `None` for the host's own.
pub fn conf(root: &Path, user: Option<&Path>) -> Conf {
    let etc = root.join("etc/containers");
    let mut files = vec![root.join("usr/share/containers/containers.conf"), etc.join("containers.conf")];
    files.extend(conf_d(&etc.join("containers.conf.d")));
    let drop_ins = match user {
        Some(u) => {
            let own = u.join("containers");
            files.push(own.join("containers.conf"));
            files.extend(conf_d(&own.join("containers.conf.d")));
            own.join("containers.conf.d")
        }
        None => etc.join("containers.conf.d"),
    };
    Conf { files, drop_ins }
}

/// The caller's configuration directory.
fn user_config() -> PathBuf {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    env("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env("HOME").unwrap_or_else(|| "/".into())).join(".config"))
}

/// vcft's drop-in of a class.
pub fn drop_in(c: &Conf, name: &str) -> PathBuf {
    c.drop_ins.join(format!("50-vcft-runtime-{name}.conf"))
}

/// The text of vcft's drop-in.
pub fn drop_in_text(name: &str, path: &str) -> String {
    format!("# written by `aoex vcft add runtime`; `aoex vcft remove runtime --name {name}` deletes it\n[engine.runtimes]\n{name} = [\"{path}\"]\n")
}

/// THE CLASSES of an engine: Podman's own whose binary is there (looked for
/// under `root`), and every class its files name — by name; a later file's
/// paths replace an earlier one's.
pub fn classes(root: &Path, c: &Conf) -> Vec<Class> {
    let mut by: BTreeMap<String, Class> = BTreeMap::new();
    for (name, bins) in BUILT_IN {
        let paths: Vec<String> = bins.iter().flat_map(|b| BIN_DIRS.iter().map(move |d| format!("{d}/{b}"))).collect();
        by.insert(name.to_string(), Class { name: name.to_string(), paths, binary: None, source: "podman".into(), added: false });
    }
    for f in &c.files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        for (name, paths) in parse(&text) {
            let added = *f == drop_in(c, &name);
            by.insert(name.clone(), Class { name, paths, binary: None, source: f.display().to_string(), added });
        }
    }
    let there = |p: &str| root.join(p.trim_start_matches('/')).is_file();
    by.into_values()
        .map(|mut k| {
            k.binary = k.paths.iter().find(|p| there(p)).cloned();
            k
        })
        .filter(|k| k.binary.is_some() || k.source != "podman")
        .collect()
}

/// A class's name as a file name takes it: lower-case letters, digits, `.`,
/// `_`, `-`, a letter or digit first.
pub fn name_ok(name: &str) -> bool {
    let mut cs = name.chars();
    cs.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) && name.len() <= 64 && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// What a class's binary says of itself (`<binary> --version`, its first line).
fn version(binary: &str) -> Option<String> {
    let o = std::process::Command::new(binary).arg("--version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&o.stdout).lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

/// A local Podman engine's configuration, or the reason it has none here.
fn local(mode: Mode) -> Result<Conf, String> {
    match mode {
        Mode::User => Ok(conf(Path::new("/"), Some(&user_config()))),
        Mode::System => Ok(conf(Path::new("/"), None)),
        Mode::Remote => Err("the runtime classes of another host's engine are in that host's files — list and set them there (aoex vcft … --engine podman:///user on that node)".into()),
    }
}

fn row(engine: &str, default: &str, k: &Class) -> Value {
    json!({ "engine": engine, "name": k.name, "binary": k.binary, "paths": k.paths, "isolation": isolation(&k.name, k.binary.as_deref()), "default": k.name == default, "source": k.source, "added": k.added, "usable": k.binary.is_some() })
}

pub fn list(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let mut rows = Vec::new();
    let mut skipped = Vec::new();
    let named = target.is_some_and(|t| !t.trim().is_empty());
    for e in engines_of(&reg, target)? {
        // every engine that is a Podman engine of this host; a named one that is not is refused
        let Some(x) = vcft_podman::Engine::new(&e.uri, crate::ops::tools()) else {
            if named {
                return Err(refuse(ctx, &e.uri, "runtime classes are read for Podman engines"));
            }
            continue;
        };
        match local(x.mode) {
            Ok(c) => {
                let default = x.info().map(|i| i.runtime).unwrap_or_default();
                rows.extend(classes(Path::new("/"), &c).iter().map(|k| row(&e.uri, &default, k)));
            }
            Err(why) if named => return Err(refuse(ctx, &e.uri, &why)),
            Err(_) => skipped.push(e.uri.clone()),
        }
    }
    say(msgs::SUMMARY, &[("target", "list runtimes"), ("summary", &format!("{} runtime class(es){}", rows.len(), if skipped.is_empty() { String::new() } else { format!("; not read here (another host's engine): {}", skipped.join(", ")) }))]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mark = |v: &Value, k: &str| if v[k].as_bool().unwrap_or(false) { "yes".to_string() } else { "-".to_string() };
    let text = out::table(&["ENGINE", "NAME", "DEFAULT", "BINARY", "ISOLATION", "SOURCE"], &rows.iter().map(|r| vec![s(r, "engine"), s(r, "name"), mark(r, "default"), r["binary"].as_str().unwrap_or("- (not installed)").to_string(), s(r, "isolation"), s(r, "source")]).collect::<Vec<_>>());
    ctx.report(&json!({ "runtimes": rows, "not_read": skipped }), &text);
    Ok(())
}

pub fn show(ctx: &Ctx, target: Option<&String>, name: &str) -> Done {
    let reg = registry()?;
    let (e, x) = engine_of(&reg, target)?;
    let c = local(x.mode).map_err(|why| refuse(ctx, &e.uri, &why))?;
    let name = name.trim();
    let Some(k) = classes(Path::new("/"), &c).into_iter().find(|k| k.name == name) else {
        return Err(refuse(ctx, &e.uri, &format!("no runtime class {name} (aoex vcft list runtimes --engine {})", e.uri)));
    };
    let default = x.info().map(|i| i.runtime).unwrap_or_default();
    let mut v = row(&e.uri, &default, &k);
    // its checks: the binary is there, may be run, and answers
    let executable = k.binary.as_deref().is_some_and(|b| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(b).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    });
    let ver = k.binary.as_deref().filter(|_| executable).and_then(version);
    let checks = json!([
        { "check": "binary", "ok": k.binary.is_some(), "detail": k.binary.clone().unwrap_or_else(|| format!("none of {}", k.paths.join(", "))) },
        { "check": "executable", "ok": executable, "detail": if executable { "may be run" } else { "not a file that may be run" } },
        { "check": "version", "ok": ver.is_some(), "detail": ver.clone().unwrap_or_else(|| "it does not answer --version".into()) },
    ]);
    v["version"] = json!(ver);
    v["checks"] = checks.clone();
    let mut text = format!("{}  runtime class {}\n  isolation  {}\n  default    {}\n  source     {}\n  paths      {}\n", e.uri, k.name, isolation(&k.name, k.binary.as_deref()), if k.name == default { "yes" } else { "no" }, k.source, k.paths.join(", "));
    for ch in checks.as_array().into_iter().flatten() {
        text.push_str(&format!("  {:<10} {} — {}\n", ch["check"].as_str().unwrap_or(""), if ch["ok"].as_bool().unwrap_or(false) { "ok" } else { "FAILED" }, ch["detail"].as_str().unwrap_or("")));
    }
    say(msgs::SUMMARY, &[("target", &format!("{}/runtime/{}", e.uri, k.name)), ("summary", &format!("{}; {}", isolation(&k.name, k.binary.as_deref()), k.binary.clone().unwrap_or_else(|| "not installed".into())))]);
    ctx.report(&v, text.trim_end());
    Ok(())
}

pub fn add(ctx: &Ctx, target: Option<&String>, name: &str, path: &str) -> Done {
    let reg = registry()?;
    let (e, x) = engine_of(&reg, target)?;
    let uri = format!("{}/runtime/{}", e.uri, name.trim());
    let c = local(x.mode).map_err(|why| refuse(ctx, &e.uri, &why))?;
    let (name, path) = (name.trim(), path.trim());
    if !name_ok(name) {
        return Err(bad("name", name, "lower-case letters, digits, '.', '_' and '-', a letter or digit first"));
    }
    if !path.starts_with('/') || path.contains('"') || path.contains('\n') {
        return Err(bad("binary", path, "the absolute path of the runtime's binary"));
    }
    {
        use std::os::unix::fs::PermissionsExt;
        if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
            return Err(refuse(ctx, &uri, &format!("{path} is no file that may be run")));
        }
    }
    let f = drop_in(&c, name);
    let known = classes(Path::new("/"), &c).into_iter().find(|k| k.name == name);
    if let Some(k) = known.as_ref().filter(|k| !k.added && k.source != "podman") {
        return Err(refuse(ctx, &uri, &format!("{} names this class already — change it there", k.source)));
    }
    let before = match &known {
        Some(k) if k.added => "registered",
        Some(_) => "podman's own",
        None => "absent",
    };
    if ctx.dry {
        say(msgs::SUMMARY, &[("target", &uri), ("summary", &format!("would write {} ({name} = {path}); now {before}; nothing written", f.display()))]);
        ctx.report(&json!({ "ok": true, "dry_run": true, "command": ctx.command, "target": uri, "state": before, "would_write": f.display().to_string(), "binary": path }), &format!("{uri}: would write {}", f.display()));
        return Ok(());
    }
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(&c.drop_ins)?;
        fndn_prim::durable::atomic_write(&f, drop_in_text(name, path).as_bytes(), 0o644)
    };
    write().map_err(|er| refuse(ctx, &uri, &format!("{}: {er}", f.display())))?;
    done(ctx, &uri, before, "registered", &format!("{path} in {}", f.display()), json!({ "binary": path, "file": f.display().to_string(), "isolation": isolation(name, Some(path)) }))
}

pub fn remove(ctx: &Ctx, target: Option<&String>, name: &str) -> Done {
    let reg = registry()?;
    let (e, x) = engine_of(&reg, target)?;
    let name = name.trim();
    let uri = format!("{}/runtime/{name}", e.uri);
    let c = local(x.mode).map_err(|why| refuse(ctx, &e.uri, &why))?;
    if !name_ok(name) {
        return Err(bad("name", name, "the name of a runtime class"));
    }
    let f = drop_in(&c, name);
    if !f.is_file() {
        let why = match classes(Path::new("/"), &c).into_iter().find(|k| k.name == name) {
            Some(k) if k.source == "podman" => "it is Podman's own class, not one vcft added".to_string(),
            Some(k) => format!("{} names it, not vcft — take it out there", k.source),
            None => format!("no runtime class {name}"),
        };
        return Err(refuse(ctx, &uri, &why));
    }
    // the engine's default runtime is never taken off
    if x.info().is_ok_and(|i| i.runtime == name) {
        return Err(refuse(ctx, &uri, "it is the engine's default runtime"));
    }
    if ctx.dry {
        say(msgs::SUMMARY, &[("target", &uri), ("summary", &format!("would delete {}; containers created with it would not start any more; nothing deleted", f.display()))]);
        ctx.report(&json!({ "ok": true, "dry_run": true, "command": ctx.command, "target": uri, "state": "registered", "would_delete": f.display().to_string() }), &format!("{uri}: would delete {}", f.display()));
        return Ok(());
    }
    std::fs::remove_file(&f).map_err(|er| refuse(ctx, &uri, &format!("{}: {er}", f.display())))?;
    done(ctx, &uri, "registered", "absent", &format!("{} deleted", f.display()), json!({ "file": f.display().to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: list runtimes, show runtime
    #[test]
    fn the_runtimes_table_of_a_containers_conf_is_read() {
        let text = "# a comment\n[containers]\nlog_driver = \"k8s-file\"\n\n[engine]\nruntime = \"crun\"\n\n[engine.runtimes]\ncrun = [\"/opt/crun/bin/crun\"] # ours\n\"kata\" = [\n  \"/usr/bin/kata-runtime\",\n  '/opt/kata/bin/kata-runtime', # second\n]\nnot_an_array = \"x\"\n\n[engine.volume_plugins]\nfoo = [\"/x\"]\n";
        assert_eq!(parse(text), vec![("crun".to_string(), vec!["/opt/crun/bin/crun".to_string()]), ("kata".to_string(), vec!["/usr/bin/kata-runtime".to_string(), "/opt/kata/bin/kata-runtime".to_string()])]);
        assert!(parse("[engine]\nruntimes = 1\n").is_empty());
        assert_eq!(parse(&drop_in_text("gv", "/usr/local/bin/runsc")), vec![("gv".to_string(), vec!["/usr/local/bin/runsc".to_string()])]);
        // a # inside a path is no comment
        assert_eq!(parse("[engine.runtimes]\nx = [\"/a#b\"]\n")[0].1, vec!["/a#b".to_string()]);
    }

    // tests: list runtimes, add runtime, remove runtime
    #[test]
    fn the_classes_are_podmans_installed_ones_and_the_files_a_later_file_first() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let put = |p: &str, text: &str| {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        put("usr/bin/crun", "");
        put("opt/kata/bin/kata-runtime", "");
        put("etc/containers/containers.conf", "[engine.runtimes]\nkata = [\"/opt/kata/bin/kata-runtime\"]\nghost = [\"/nowhere/ghost\"]\n");
        let user = root.join("home/.config");
        let c = conf(root, Some(&user));
        assert_eq!(c.drop_ins, user.join("containers/containers.conf.d"));
        let names = |c: &Conf| classes(root, c).into_iter().map(|k| (k.name, k.binary, k.added)).collect::<Vec<_>>();
        // podman's own crun (installed), not its runc (absent); the file's kata and its ghost (named, not there)
        assert_eq!(names(&c), vec![("crun".into(), Some("/usr/bin/crun".into()), false), ("ghost".into(), None, false), ("kata".into(), Some("/opt/kata/bin/kata-runtime".into()), false)]);
        // vcft's drop-in: a class of its own, and one that replaces podman's crun
        put("usr/local/bin/runsc", "");
        std::fs::create_dir_all(&c.drop_ins).unwrap();
        std::fs::write(drop_in(&c, "gv"), drop_in_text("gv", "/usr/local/bin/runsc")).unwrap();
        std::fs::write(drop_in(&c, "crun"), drop_in_text("crun", "/opt/kata/bin/kata-runtime")).unwrap();
        let c = conf(root, Some(&user));
        let all = classes(root, &c);
        let gv = all.iter().find(|k| k.name == "gv").unwrap();
        assert!(gv.added && gv.binary.as_deref() == Some("/usr/local/bin/runsc") && gv.source.ends_with("50-vcft-runtime-gv.conf"));
        let crun = all.iter().find(|k| k.name == "crun").unwrap();
        assert!(crun.added && crun.paths == ["/opt/kata/bin/kata-runtime"]);
        // the host's own engine does not read the caller's files
        let sys = conf(root, None);
        assert_eq!(sys.drop_ins, root.join("etc/containers/containers.conf.d"));
        assert!(classes(root, &sys).iter().all(|k| k.name != "gv"));
    }

    // tests: show runtime, add runtime
    #[test]
    fn a_class_says_how_it_isolates_and_a_name_is_a_file_name() {
        assert_eq!(isolation("crun", Some("/usr/bin/crun")), "namespaces and cgroups of the host's kernel");
        assert_eq!(isolation("kata", Some("/usr/bin/kata-runtime")), "a virtual machine per sandbox (Kata)");
        assert_eq!(isolation("gv", Some("/usr/local/bin/runsc")), "a user-space kernel (gVisor)");
        assert_eq!(isolation("crun-wasm", None), "a WebAssembly runtime");
        assert_eq!(isolation("krun", None), "a virtual machine (KVM)");
        assert_eq!(isolation("mine", Some("/opt/x/thing")), "not known to vcft");
        for ok in ["kata", "gv-2", "runsc.v1", "0x"] {
            assert!(name_ok(ok), "{ok}");
        }
        for bad in ["", "-x", "Kata", "a/b", "a b", "../x", &"x".repeat(65)] {
            assert!(!name_ok(bad), "{bad}");
        }
    }
}
