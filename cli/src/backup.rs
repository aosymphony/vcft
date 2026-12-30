//! BACKUP AND RESTORE OF CONTAINERS, VOLUMES AND PODS (docs/md/backups.md) —
//! prot writes and reads the backups (`aoex prot backup`, `restore`,
//! `recovery list`); vcft only says what belongs to a container and makes it
//! again: its definition, its image by digest (the image itself when no
//! registry has it) and its volumes, taken while every container that uses
//! them is paused or stopped.
//!
//! A restore never writes over anything: a container, a pod or a volume that
//! is there refuses it, and what a failed restore made is taken away again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_podman::recreate::{self, Change, Made};
use vcft_podman::{plan, uri, Engine};

use crate::container::text;
use crate::ops::{self, bad, preview, registry, resolve, say, Ctx, Done, On};
use crate::update::{failed, raw, wait};
use crate::{events, image, msgs, out};

const RECORD: &str = "container.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Part {
    name: String,
    running: bool,
    /// podman's own record of the container, and of its image
    made: Value,
    image: Value,
    /// its image's archive here; empty = a registry has it
    archive: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    /// container · pod · volume
    kind: String,
    name: String,
    uri: String,
    at: String,
    consistency: String,
    #[serde(default)]
    pod: Value,
    containers: Vec<Part>,
    /// name → its archive here
    volumes: BTreeMap<String, String>,
    /// directories of the host a container uses: not in the backup
    left_out: Vec<String>,
}

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

fn mounts<'a>(made: &'a Value, ty: &'a str) -> impl Iterator<Item = &'a Value> {
    made.get("Mounts").and_then(Value::as_array).into_iter().flatten().filter(move |m| s(m, "/Type") == ty)
}

fn words(made: &Value) -> Vec<String> {
    made.get("CreateCommand").or(made.pointer("/Config/CreateCommand")).and_then(Value::as_array).into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect()
}

fn call(e: &Engine, a: &[String]) -> Result<String, String> {
    e.call(a).map_err(|x| x.message)
}

fn to(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

// ── prot ───────────────────────────────────────────────────────────────

fn prot(args: &[&str]) -> Result<String, String> {
    let done = fndn_prim::call::Call::program(fndn_prim::call::program_of("ao")).arg("prot").args(args).run();
    match done.exit() {
        Some(e) if e.success() => Ok(e.stdout_text()),
        Some(e) => {
            let t = e.stderr_text() + &e.stdout_text();
            let why = t.lines().rev().find(|l| l.contains("FAILED") || l.contains("rror")).or_else(|| t.lines().last()).unwrap_or("no message");
            Err(format!("aoex prot {}: {}", args[0], why.trim()))
        }
        None => Err(format!("aoex prot {} did not run: {done:?}", args[0])),
    }
}

/// The recovery points of a chain, the oldest first.
fn points(chain: &str) -> Result<Vec<Value>, String> {
    let t = prot(&["recovery", "list", "--source", chain, "--output", "json"])?;
    t.lines().rev().find_map(|l| serde_json::from_str::<Vec<Value>>(l.trim()).ok()).or_else(|| serde_json::from_str(t.trim()).ok()).ok_or_else(|| "aoex prot recovery list: its answer is not read".into())
}

fn chains() -> PathBuf {
    ops::data_dir("", "prot/chains/container")
}

/// Whose the chain `<name>` is: the URI of the object whose backup made it.
fn owner_file(name: &str) -> PathBuf {
    chains().join(".of").join(name)
}

/// The chain given, else the object's own under prot's chains: `<name>`, and
/// for an object of the same name on ANOTHER engine `<name>@<engine>` — two
/// containers of one name are two containers.
fn chain_of(given: Option<&String>, kind: &str, on: &On) -> String {
    match text(given) {
        c if c.is_empty() => {
            let n = if kind == "container" { on.name.clone() } else { format!("{kind}-{}", on.name) };
            let other = std::fs::read_to_string(owner_file(&n)).is_ok_and(|o| !o.trim().is_empty() && o.trim() != on.uri);
            let e: String = on.entry.uri.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
            chains().join(if other { format!("{n}@{e}") } else { n }).display().to_string()
        }
        c => c,
    }
}

/// The chain's owner written down by its first backup.
fn owned_by(chain: &str, uri: &str) -> Result<(), String> {
    let c = Path::new(chain);
    let (Some(n), true) = (c.file_name().and_then(|n| n.to_str()), c.parent() == Some(chains().as_path())) else { return Ok(()) };
    let f = owner_file(n);
    if f.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(f.parent().unwrap_or(&f)).map_err(|e| format!("{}: {e}", f.display()))?;
    fndn_prim::durable::atomic_write(&f, uri.as_bytes(), 0o644).map_err(|e| format!("{}: {e}", f.display()))
}

/// A container's, a volume's or a pod's URI, or `<name>`, `volume/<name>`, `pod/<name>`.
fn kind_of(t: &str) -> (&'static str, String) {
    match ["volume", "pod"].into_iter().find(|k| t.contains(&format!("/{k}/")) || t.starts_with(&format!("{k}/"))) {
        Some(k) => (k, t.strip_prefix(&format!("{k}/")).unwrap_or(t).to_string()),
        None => ("container", t.to_string()),
    }
}

/// A directory of this run's own, gone with it. Its lock is held as long as
/// the run lives: a directory whose lock is free was left by one that died.
struct Place(PathBuf, #[allow(dead_code)] std::fs::File);
impl Place {
    fn new(what: &str) -> Result<Place, String> {
        use std::os::unix::fs::DirBuilderExt;
        let base = ops::data_dir("", "vcft/backup");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&base).map_err(|e| format!("{}: {e}", base.display()))?;
        let p = base.join(format!("{what}.{}", std::process::id()));
        // the lock lies beside it: it is not part of what is backed up
        let f = base.join(format!("{what}.{}.lock", std::process::id()));
        let said = |e: std::io::Error| format!("{}: {e}", p.display());
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&f).map_err(said)?;
        lock.try_lock().map_err(|e| format!("{}: {e}", f.display()))?;
        let _ = std::fs::remove_dir_all(&p);
        std::fs::DirBuilder::new().mode(0o700).create(&p).map_err(said)?;
        Ok(Place(p, lock))
    }
    /// Which containers this run holds still, on which engine — beside it.
    fn held(&self) -> PathBuf {
        self.0.with_extension(format!("{}.held", std::process::id()))
    }
    fn at(&self, f: &str) -> String {
        self.0.join(f).display().to_string()
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_file(self.held());
        let _ = std::fs::remove_file(self.0.with_extension(format!("{}.lock", std::process::id())));
    }
}

/// AFTER A RUN THAT DIED (killed, the host restarted): the containers it held
/// still go on, its directory goes. Only one whose lock is free.
fn sweep(reg: &crate::registry::Registry) {
    let base = ops::data_dir("", "vcft/backup");
    for f in std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "lock")) {
        let Ok(l) = std::fs::OpenOptions::new().write(true).open(&f) else { continue };
        if l.try_lock().is_err() {
            continue;
        }
        let place = f.with_extension("");
        let held = f.with_extension("held");
        let mut went_on = true;
        if let Some(h) = std::fs::read(&held).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()) {
            let engine = ops::engine_of(reg, Some(&s(&h, "/engine").to_string())).ok();
            for n in h["names"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                let done = engine.as_ref().map(|(_, e)| match e.container(n) {
                    // only one that is still as the run left it
                    Ok(d) if matches!((s(&h, "/go_on"), d.state.as_str()), ("unpause", "paused") | ("start", "exited" | "stopped")) => e.call(&to(&[s(&h, "/go_on"), n])).map(|_| ()).map_err(|x| x.message),
                    Ok(_) => Ok(()),
                    Err(x) if x.kind == vcft_podman::ErrorKind::NotFound => Ok(()),
                    Err(x) => Err(x.message),
                });
                if let Some(Err(why)) = &done {
                    say(msgs::FAILED, &[("command", s(&h, "/go_on")), ("target", n), ("reason", why)]);
                }
                went_on &= matches!(done, Some(Ok(())));
            }
        }
        if went_on {
            let _ = std::fs::remove_dir_all(&place);
            let _ = std::fs::remove_file(&held);
            let _ = std::fs::remove_file(&f);
        }
    }
}

// ── backup ─────────────────────────────────────────────────────────────

/// The containers held still; they go on when this goes.
struct Held<'a> {
    engine: &'a Engine,
    go_on: &'static str,
    names: Vec<String>,
}
impl Drop for Held<'_> {
    fn drop(&mut self) {
        for n in &self.names {
            if let Err(e) = self.engine.call(&to(&[self.go_on, n])) {
                say(msgs::FAILED, &[("command", self.go_on), ("target", n), ("reason", &e.message)]);
            }
        }
    }
}

/// Every running container that uses one of these volumes held still.
fn hold<'a>(e: &'a Engine, engine: &str, place: &Place, volumes: &BTreeMap<String, String>, consistency: &str) -> Result<Held<'a>, String> {
    let (act, go_on) = if consistency == "stop" { ("stop", "start") } else { ("pause", "unpause") };
    let mut h = Held { engine: e, go_on, names: Vec::new() };
    if consistency == "crash" {
        return Ok(h);
    }
    for v in volumes.keys() {
        for id in call(e, &to(&["ps", "--quiet", "--filter", &format!("volume={v}"), "--filter", "status=running"]))?.split_whitespace() {
            if !h.names.iter().any(|n| n == id) {
                // written down before it is done: a run that dies here is made good by the next one
                let names: Vec<&str> = h.names.iter().map(String::as_str).chain([id]).collect();
                fndn_prim::durable::atomic_write(&place.held(), json!({ "engine": engine, "go_on": go_on, "names": names }).to_string().as_bytes(), 0o600).map_err(|x| format!("{}: {x}", place.held().display()))?;
                call(e, &to(&[act, id])).map_err(|w| format!("the container {id} could not be held still for a consistent backup ({w}); --consistency stop stops it, crash takes it as it runs"))?;
                h.names.push(id.to_string());
            }
        }
    }
    Ok(h)
}

/// What belongs to the object; the volumes' archives are named, not written.
fn record(on: &On, kind: &str, consistency: &str) -> Result<Record, String> {
    let e = &on.engine;
    let mut r = Record { kind: kind.into(), name: on.name.clone(), uri: on.uri.clone(), at: events::now(), consistency: consistency.into(), ..Record::default() };
    let members = match kind {
        "volume" => {
            call(e, &to(&["volume", "inspect", &on.name]))?;
            r.volumes.insert(on.name.clone(), String::new());
            Vec::new()
        }
        "pod" => {
            r.pod = raw(e, "pod", &on.name).map_err(|x| x.message)?;
            let infra = s(&r.pod, "/InfraContainerID").to_string();
            r.pod.get("Containers").and_then(Value::as_array).into_iter().flatten().filter(|c| s(c, "/Id") != infra).map(|c| s(c, "/Name").to_string()).collect()
        }
        _ => vec![on.name.clone()],
    };
    for name in members {
        let made = raw(e, "container", &name).map_err(|x| x.message)?;
        recreate::read(&words(&made)).map_err(|w| format!("{name}: {w} — what made it (a compose file, a unit, another program) makes it again; back up its volumes"))?;
        for m in mounts(&made, "volume") {
            r.volumes.insert(s(m, "/Name").into(), String::new());
        }
        r.left_out.extend(mounts(&made, "bind").map(|m| s(m, "/Source").to_string()));
        let image = raw(e, "image", s(&made, "/Image")).map_err(|x| x.message)?;
        let own = uri::full_reference(s(&made, "/ImageName")).starts_with("localhost/") || s(&image, "/Digest").is_empty();
        r.containers.push(Part { running: s(&made, "/State/Status") == "running", archive: if own { format!("image-{}.tar", r.containers.len()) } else { String::new() }, name, made, image });
    }
    r.left_out.sort();
    r.left_out.dedup();
    for (n, f) in r.volumes.iter_mut().enumerate().map(|(n, (_, f))| (n, f)) {
        *f = format!("volume-{n}.tar");
    }
    Ok(r)
}

fn said(r: &Record) -> String {
    let mut t = format!("{} container(s), {} volume(s)", r.containers.len(), r.volumes.len());
    if !r.left_out.is_empty() {
        t += &format!("; NOT in it: the host's directories {} (aoex prot backup takes them)", r.left_out.join(", "));
    }
    t
}

pub fn backup(ctx: &Ctx, kind: &str, source: Option<&String>, chain: Option<&String>, consistency: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, source, kind)?;
    let c = match text(consistency) {
        c if c.is_empty() => "auto".to_string(),
        c if matches!(c.as_str(), "auto" | "stop" | "crash") => c,
        c => return Err(bad("consistency", &c, "auto · stop · crash")),
    };
    let given = !text(chain).is_empty();
    let chain = chain_of(chain, kind, &on);
    let no = |why: String| failed(ctx, &on.uri, &why);
    let r = record(&on, kind, &c).map_err(no)?;
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &r.volumes.iter().map(|(v, f)| plan::volume_export(v, f)).collect::<Vec<_>>(), "", &format!("{} would be backed up into {chain}", said(&r)));
    }
    sweep(&reg);
    let run = || -> Result<(), String> {
        let place = Place::new(&format!("{kind}-{}", on.name))?;
        if !given {
            owned_by(&chain, &on.uri)?;
        }
        for p in r.containers.iter().filter(|p| !p.archive.is_empty()) {
            call(&on.engine, &plan::save(s(&p.made, "/ImageName"), &place.at(&p.archive)))?;
        }
        let held = hold(&on.engine, &on.entry.uri, &place, &r.volumes, &c)?;
        for (v, f) in &r.volumes {
            call(&on.engine, &plan::volume_export(v, &place.at(f)))?;
        }
        drop(held);
        std::fs::write(place.at(RECORD), serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        prot(&["backup", "--source-type", "fs", "--source", &place.0.display().to_string(), "--target-type", "fs", "--target", &chain, "--target-copy-policy", "none", "--mode", "full", "--retention", "off"]).map(|_| ())
    };
    run().map_err(no)?;
    let id = points(&chain).map_err(no)?.last().map(|p| s(p, "/package_id").to_string()).unwrap_or_default();
    say(msgs::BACKED_UP, &[("target", &on.uri), ("chain", &chain), ("id", &id), ("what", &said(&r))]);
    events::record(&ctx.command, &on.uri, "ok", &format!("{chain}#{id}: {}", said(&r)));
    ctx.report(&json!({ "ok": true, "target": on.uri, "chain": chain, "package_id": id, "containers": r.containers.iter().map(|p| &p.name).collect::<Vec<_>>(), "volumes": r.volumes.keys().collect::<Vec<_>>(), "left_out": r.left_out, "summary": said(&r) }), &format!("{} backed up: {chain}#{id}", on.uri));
    Ok(())
}

pub fn list(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let t = text(target);
    let dirs: Vec<String> = if t.is_empty() {
        let mut l: Vec<String> = std::fs::read_dir(chains()).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path().display().to_string()).collect();
        l.sort();
        l
    } else {
        let (kind, t) = kind_of(&t);
        vec![chain_of(None, kind, &resolve(&reg, Some(&t), kind)?)]
    };
    let (mut rows, mut l) = (Vec::new(), Vec::new());
    for d in dirs.iter().filter(|d| Path::new(d).exists()) {
        for mut p in points(d).map_err(|e| failed(ctx, d, &e))? {
            let of = Path::new(d).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            rows.push(vec![of.clone(), s(&p, "/package_id").into(), s(&p, "/created_at").chars().take(19).collect(), d.clone()]);
            p["of"] = json!(of);
            l.push(p);
        }
    }
    ctx.report(&json!({ "backups": l }), &if rows.is_empty() { "no backup".into() } else { out::table(&["OF", "PACKAGE", "AT", "CHAIN"], &rows) });
    Ok(())
}

// ── restore ────────────────────────────────────────────────────────────

/// What a restore makes, and how it is taken away again.
struct Making<'a> {
    on: &'a On,
    from: String,
    undo: Vec<Vec<String>>,
}

impl Making<'_> {
    fn make(&mut self, a: &[String], undo: Vec<String>) -> Result<(), String> {
        call(&self.on.engine, a)?;
        self.undo.push(undo);
        Ok(())
    }
    fn away(&mut self) {
        for c in self.undo.drain(..).rev() {
            let _ = self.on.engine.call(&c);
        }
    }

    /// The image a container ran: here, from the backup, or from its registry by its digest.
    fn image(&self, ctx: &Ctx, p: &Part, place: &Place) -> Result<String, String> {
        let (e, id, name) = (&self.on.engine, s(&p.image, "/Id"), s(&p.made, "/ImageName"));
        if !e.image_exists(id) {
            if p.archive.is_empty() {
                image::pull_verified(ctx, &self.on.entry, e, name.split('@').next().unwrap_or(name), s(&p.image, "/Digest")).map_err(|_| format!("the image {name} ({}) is not to be had", s(&p.image, "/Digest")))?;
            } else {
                call(e, &plan::load(&place.at(&p.archive)))?;
            }
        }
        let same = |r: &str| e.image(r).is_ok_and(|i| i.id.trim_start_matches("sha256:") == id.trim_start_matches("sha256:"));
        // the name it had, when that is still the same image
        [name, id].into_iter().find(|r| !r.is_empty() && same(r)).map(str::to_string).ok_or_else(|| format!("the image {name} is another one now and {id} is not here"))
    }

    /// Everything of the record under `name`; `alone` = without a network or a port.
    fn all(&mut self, ctx: &Ctx, r: &Record, place: &Place, name: &str, alone: bool) -> Result<Vec<String>, String> {
        let (same, e) = (name == r.name, self.on.engine.clone());
        let part = |n: &str| if same { n.to_string() } else if n == r.name { name.to_string() } else { beside(name, n) };
        for (v, f) in &r.volumes {
            let n = part(v);
            if e.volume(&n).is_ok() {
                return Err(format!("a volume {n} is there: restore under another name, or delete it first"));
            }
            self.make(&plan::volume_create(&n, &[("ao.restored-from".into(), self.from.clone())]), plan::volume_rm(&n, true))?;
            call(&e, &plan::volume_import(&n, &place.at(f)))?;
        }
        if r.kind == "pod" {
            let mut w = words(&r.pod);
            w.retain(|x| x != "pod");
            w.push("image".into());
            let mut m = recreate::read(&w).map_err(|x| format!("the pod: {x}"))?;
            m.opts.retain(|(n, _)| !matches!(n.as_str(), "name" | "replace" | "infra-name" | "pod-id-file") && !(alone && matches!(n.as_str(), "publish" | "network" | "ip" | "mac-address" | "network-alias")));
            let mut a = to(&["pod", "create", "--name", name]);
            a.extend(m.opts.into_iter().map(|(n, v)| v.map(|v| format!("--{n}={v}")).unwrap_or(format!("--{n}"))));
            if alone {
                a.push("--network=none".into());
            }
            self.make(&a, plan::pod_rm(name, true))?;
        }
        let mut names = Vec::new();
        for p in &r.containers {
            let image = self.image(ctx, p, place)?;
            let mut made = recreate::read(&words(&p.made))?;
            let mut now = p.made.clone();
            now["Pod"] = json!(name);
            if !same {
                renamed(&mut made, &mut now, &part);
            }
            if r.kind != "pod" && alone {
                made.opts.retain(|(n, _)| !matches!(n.as_str(), "pod" | "pod-id-file" | "network" | "ip" | "ip6" | "mac-address" | "network-alias" | "publish" | "publish-all"));
            }
            if alone {
                // a directory of the host is read, never written: its writes go to a layer that is thrown away
                for (n, v) in made.opts.iter_mut().filter_map(|(n, v)| Some((n, v.as_mut()?))) {
                    let p: Vec<&str> = v.split(':').collect();
                    if n == "volume" && p.len() > 1 && p[0].starts_with(['/', '.']) {
                        *v = format!("{}:{}:O", p[0], p[1]);
                    } else if n == "mount" && v.contains("type=bind") {
                        *v += ",ro=true";
                    }
                }
            }
            let none = |v: &str| (alone && r.kind != "pod").then(|| if v.is_empty() { Vec::new() } else { vec![v.to_string()] });
            let change = Change { image, labels: vec![format!("ao.restored-from={}", self.from)], publish: none(""), networks: none("none"), ..Change::default() };
            let n = part(&p.name);
            if e.container_exists(&n) {
                return Err(format!("a container {n} is there: restore under another name, or delete it first"));
            }
            let next = recreate::next(&made, &now, &p.image, &change, &n);
            crate::update::create(&e, &next)?;
            self.undo.push(plan::rm(&n, true));
            names.push(n);
        }
        Ok(names)
    }
}

/// The name of a part beside the one backed up; an unnamed volume's (64
/// digits) is shortened, a given one stays whole: two may begin alike.
fn beside(name: &str, n: &str) -> String {
    let unnamed = n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit());
    format!("{name}-{}", if unnamed { &n[..12] } else { n })
}

/// The volumes' names in podman's record of a container.
fn renamed(made: &mut Made, now: &mut Value, part: &dyn Fn(&str) -> String) {
    let old: Vec<String> = mounts(now, "volume").map(|m| s(m, "/Name").to_string()).collect();
    for (_, v) in made.opts.iter_mut().filter(|(n, _)| n == "volume" || n == "mount") {
        let Some(x) = v.as_mut() else { continue };
        for o in &old {
            if let Some(rest) = x.strip_prefix(&format!("{o}:")) {
                *x = format!("{}:{rest}", part(o));
                break;
            }
            *x = x.split(',').map(|k| if k == format!("source={o}") || k == format!("src={o}") { format!("source={}", part(o)) } else { k.to_string() }).collect::<Vec<_>>().join(",");
        }
    }
    for m in now.get_mut("Mounts").and_then(Value::as_array_mut).into_iter().flatten() {
        if s(m, "/Type") == "volume" {
            m["Name"] = json!(part(s(m, "/Name")));
        }
    }
}

/// The backup unpacked by prot, and its record.
fn unpacked(chain: &str, id: &str) -> Result<(Place, Record), String> {
    let place = Place::new("restore")?;
    prot(&["restore", "--source", chain, "--target", &place.0.display().to_string(), "--package-id", id])?;
    let t = std::fs::read_to_string(place.at(RECORD)).map_err(|_| format!("{chain}#{id} is no backup of a container, a volume or a pod"))?;
    let r = serde_json::from_str(&t).map_err(|e| format!("{chain}#{id}: {e}"))?;
    Ok((place, r))
}

/// The recovery point asked for, else the newest.
fn point(chain: &str, id: Option<&String>) -> Result<String, String> {
    let l = points(chain)?;
    match text(id) {
        i if i.is_empty() => l.last().map(|p| s(p, "/package_id").to_string()).ok_or_else(|| format!("{chain} holds no backup")),
        i => l.iter().any(|p| s(p, "/package_id") == i).then_some(i.clone()).ok_or_else(|| format!("{chain} holds no backup {i}")),
    }
}

pub fn restore(ctx: &Ctx, kind: &str, target: Option<&String>, chain: Option<&String>, id: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, kind)?;
    let given = !text(chain).is_empty();
    let chain = chain_of(chain, kind, &on);
    let no = |why: String| failed(ctx, &on.uri, &why);
    let id = point(&chain, id).map_err(no)?;
    let from = format!("{chain}#{id}");
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &[], "", &format!("the {kind} would be restored from {from}"));
    }
    let (place, r) = unpacked(&chain, &id).map_err(no)?;
    if r.kind != kind {
        return Err(no(format!("{from} is a backup of a {}", r.kind)));
    }
    if !given && r.uri != on.uri {
        return Err(no(format!("{from} is a backup of {}, not of {}: name the chain (--source {chain}) if it is the one meant", r.uri, on.uri)));
    }
    let mut m = Making { on: &on, from: from.clone(), undo: Vec::new() };
    let mut run = || -> Result<String, String> {
        let names = m.all(ctx, &r, &place, &on.name, false)?;
        // beside the one backed up nothing starts: its ports may be in use
        let start: Vec<&String> = names.iter().zip(&r.containers).filter(|(_, p)| p.running && on.name == r.name).map(|(n, _)| n).collect();
        for n in &start {
            call(&on.engine, &plan::start(n))?;
            wait(&on.engine, n, std::time::Duration::from_secs(120), 0).map_err(|w| format!("{n}: {w}"))?;
        }
        Ok(format!("{} container(s), {} volume(s); {} started", names.len(), r.volumes.len(), start.len()))
    };
    match run() {
        Ok(t) => {
            say(msgs::RESTORED, &[("target", &on.uri), ("from", &from), ("what", &t)]);
            events::record(&ctx.command, &on.uri, "ok", &format!("from {from}: {t}"));
            ctx.report(&json!({ "ok": true, "target": on.uri, "from": from, "summary": t }), &format!("{} restored from {from}: {t}", on.uri));
            Ok(())
        }
        Err(why) => {
            m.away();
            Err(no(format!("{why}; nothing of it is left")))
        }
    }
}

/// THE RESTORE TEST: the backup made into a container without a network,
/// started, checked and taken away.
pub fn verify(ctx: &Ctx, target: Option<&String>, chain: Option<&String>, id: Option<&String>, check: Option<&String>) -> Done {
    let reg = registry()?;
    let (kind, t) = kind_of(&text(target));
    let on = resolve(&reg, Some(&t), kind)?;
    let given = !text(chain).is_empty();
    let chain = chain_of(chain, kind, &on);
    let no = |why: String| failed(ctx, &on.uri, &why);
    let id = point(&chain, id).map_err(no)?;
    let from = format!("{chain}#{id}");
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &[], "", &format!("{from} would be restored without a network, started, checked and taken away"));
    }
    let (place, r) = unpacked(&chain, &id).map_err(no)?;
    if !given && r.uri != on.uri {
        return Err(no(format!("{from} is a backup of {}, not of {}: name the chain (--source {chain}) if it is the one meant", r.uri, on.uri)));
    }
    let mut m = Making { on: &on, from: from.clone(), undo: Vec::new() };
    let e = &on.engine;
    let mut run = || -> Result<String, String> {
        let names = m.all(ctx, &r, &place, &format!("vcft-test-{}", std::process::id()), true)?;
        let mut t = Vec::new();
        for n in &names {
            call(e, &plan::start(n))?;
            t.push(wait(e, n, std::time::Duration::from_secs(120), 0).map_err(|w| format!("{n}: {w}"))?);
        }
        let c = text(check);
        if let Some(n) = names.first().filter(|_| !c.is_empty()) {
            let said = call(e, &to(&["exec", n, "sh", "-c", &c])).map_err(|w| format!("the check failed: {w}"))?;
            t.push(format!("the check passed{}", said.lines().next().map(|l| format!(" ({l})")).unwrap_or_default()));
        }
        Ok(format!("{} volume(s) read back; {}", r.volumes.len(), if t.is_empty() { "no container".into() } else { t.join(", ") }))
    };
    let done = run();
    m.away();
    let t = done.map_err(|w| no(format!("{from} does not restore: {w}")))?;
    say(msgs::RESTORE_TESTED, &[("from", &from), ("what", &t)]);
    events::record(&ctx.command, &on.uri, "ok", &format!("{from}: {t}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "from": from, "summary": t }), &format!("{from} restores: {t}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: restore container, restore volume, restore pod, backup container, backup volume, backup pod, verify backup, list backups
    #[test]
    fn beside_the_one_backed_up_the_volumes_have_their_own_names() {
        let mut now = json!({ "Mounts": [{ "Type": "volume", "Name": "data" }, { "Type": "bind", "Source": "/srv" }] });
        let mut m = recreate::read(&to(&["podman", "run", "-v", "data:/d:ro", "--mount", "type=volume,src=data,dst=/e", "-v", "/srv:/srv", "x"])).unwrap();
        renamed(&mut m, &mut now, &|n| format!("new-{n}"));
        assert_eq!(m.all("volume"), ["new-data:/d:ro", "/srv:/srv"]);
        assert_eq!(m.all("mount"), ["type=volume,source=new-data,dst=/e"]);
        assert_eq!(now["Mounts"][0]["Name"], "new-data");
        assert_ne!(beside("x", "the-shop_database_volume_a"), beside("x", "the-shop_database_volume_b"));
        assert_eq!(beside("x", &"a1".repeat(32)), "x-a1a1a1a1a1a1");
    }
}
