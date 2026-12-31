//! A CONTAINER, A POD OR A STACK MOVED TO ANOTHER HOST (`migrate container`,
//! `migrate pod`, `migrate stack` — a compose stack: all its containers in
//! one move, stopped here from the last to the first, started there in the
//! order of its definition, which goes along): made there again from the definition podman keeps of it —
//! the one a failover starts it from (failover.rs) — and taken off here. It
//! is stopped here and started there: its processes start anew, its memory
//! and its open connections are not carried.
//!
//! The order keeps it whole:
//!
//! 1. read here what it is made of; every reason against the move is named
//! 2. asked there, changing nothing: the names, the ports, the directories
//! 3. made there, not started (its image, networks, volumes), and compared
//!    with the one here: a setting it lost refuses the move — it still runs here
//! 4. stopped here; its volumes of this host's disk copied (`--copy-storage`)
//! 5. started there: it must run, and be healthy where it has a health check,
//!    within `--timeout`
//! 6. removed here (its volumes stay here). What fails before that takes back
//!    what was made there and starts it here again
//!
//! THE OTHER HOST is another engine this node reaches (podman://kvm2), or
//! another node's own Podman (`podman+node://…`): that node does its steps
//! itself (`receive container`, handed over by the node API), the definition
//! and the copied data going through the estate store.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_podman::recreate::{self, Change};
use vcft_podman::{plan, uri, Engine};

use crate::estate::{self, this_node};
use crate::failover::{self, Definition, For};
use crate::ops::{self, bad, refuse, registry, Ctx, Done};
use crate::registry::{Entry, Registry};
use crate::{events, update};

/// What a move writes down for the other side (`move.json`, 0600: a
/// definition holds variables).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Move {
    kind: String,
    name: String,
    /// it runs here: it is to run there
    running: bool,
    /// its name in the estate's failover state, when it fails over
    failover: String,
    definition: Definition,
}

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

fn name_of(made: &Value) -> String {
    s(made, "/Name").trim_start_matches('/').to_string()
}

/// A file's name of a volume or an image: what is no letter or digit is `_`,
/// its place in the list before it keeps two apart.
fn file_of(what: &str, i: usize, name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') { c } else { '_' }).collect();
    format!("{what}-{i}-{}.tar", &safe[..safe.len().min(80)])
}

// ── the other side ─────────────────────────────────────────────────────

enum There {
    /// an engine this node reaches itself
    Reached(Box<Entry>, Engine),
    /// another node's own Podman: that node does the steps
    Node(String, String),
}

impl There {
    fn uri(&self) -> &str {
        match self {
            There::Reached(e, _) => &e.uri,
            There::Node(_, u) => u,
        }
    }
}

/// THE ENGINE ON THE OTHER HOST: an engine's URI as given; `host:<name>` =
/// the same engine of that node of the estate, else the one registered
/// Podman engine of that host.
pub fn engine_on(reg: &Registry, from: &str, host: &str) -> Result<String, String> {
    let h = host.trim().trim_end_matches('/');
    if h.contains("://") {
        return Ok(h.to_string());
    }
    let h = h.strip_prefix("host:").unwrap_or(h);
    if h.is_empty() {
        return Err("--host names the host it goes to: host:<name>, or the engine's URI there".into());
    }
    if let Some((_, part)) = failover::part_of(from) {
        if h == this_node() || estate::node(h).is_some() {
            return Ok(failover::engine_uri(h, &part));
        }
    }
    let of_host = |e: &&Entry| e.uri.starts_with("podman://") && !estate::loopback_authority(&e.uri) && (e.name == h || host_of(&e.uri) == h);
    let found: Vec<&Entry> = reg.engines.iter().filter(of_host).collect();
    match found.as_slice() {
        [one] => Ok(one.uri.clone()),
        [] => Err(format!("no engine of host:{h} is known: no node of the estate and no registered Podman engine (`aoex vcft list engines`)")),
        many => Err(format!("host:{h} has {} engines: name the one — {}", many.len(), many.iter().map(|e| e.uri.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

pub(crate) fn host_of(uri: &str) -> String {
    let a = uri.split_once("://").map(|(_, r)| r).unwrap_or("").split(['/', '?']).next().unwrap_or("");
    let a = a.rsplit('@').next().unwrap_or(a);
    match a.rsplit_once(':') {
        Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !h.contains(':') => h.to_string(),
        _ => a.to_string(),
    }
}

/// Where a move's files lie: the estate store for another node (both reach
/// it), else this node's own data.
fn moves_dir(shared: bool) -> Result<PathBuf, String> {
    match shared {
        true => estate::store_there()?.map(|s| s.join("vcft/moves")).ok_or_else(|| "this estate has no store (the setting estm.estate.store): another node's engine is reached through it".into()),
        false => Ok(ops::data_dir("", "vcft").join("moves")),
    }
}

fn write(dir: &Path, name: &str, v: &impl Serialize) -> Result<(), String> {
    let t = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    let p = dir.join(name);
    fndn_prim::durable::atomic_write(&p, &t, 0o600).map_err(|e| format!("{}: {e}", p.display()))
}

fn read<T: for<'a> Deserialize<'a>>(dir: &Path, name: &str) -> Result<T, String> {
    let p = dir.join(name);
    let t = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_slice(&t).map_err(|e| format!("{}: {e}", p.display()))
}

// ── what speaks against it ─────────────────────────────────────────────

/// Where programs leave what nobody misses.
const PASSING: &[&str] = &["/run", "/var/run", "/tmp", "/var/tmp", "/var/cache", "/var/log", "/dev", "/proc", "/sys", "/etc/hosts", "/etc/hostname", "/etc/resolv.conf", "/etc/mtab", "/root/.cache"];

/// What a container wrote into its own layer (`podman diff --format json`):
/// the paths a move would lose.
pub fn own_changes(diff: &str, mounts: &[String]) -> Vec<String> {
    let v: Value = serde_json::from_str(diff).unwrap_or(Value::Null);
    let mut all: BTreeSet<String> = ["changed", "added", "deleted"].iter().flat_map(|k| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default()).filter_map(|p| p.as_str().map(str::to_string)).collect();
    let under = |p: &str, d: &str| p == d || p.strip_prefix(d).is_some_and(|r| r.starts_with('/'));
    all.retain(|p| !PASSING.iter().any(|d| under(p, d)) && !mounts.iter().any(|d| under(p, d)));
    // a directory is listed as changed with what changed in it
    let list: Vec<String> = all.iter().cloned().collect();
    // … and with a mount point or a passing directory made in it
    let parent = |p: &str| list.iter().any(|x| x != p && under(x, p)) || mounts.iter().map(String::as_str).chain(PASSING.iter().copied()).any(|m| m != p && under(m, p));
    list.iter().filter(|p| !parent(p)).cloned().collect()
}

/// The ports a container publishes: (port of the host, protocol).
fn published(made: &Value) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (inner, l) in made.pointer("/HostConfig/PortBindings").and_then(Value::as_object).into_iter().flatten() {
        let proto = inner.split_once('/').map(|(_, p)| p).unwrap_or("tcp");
        out.extend(l.as_array().into_iter().flatten().filter_map(|b| s(b, "/HostPort").parse().ok()).filter(|p| *p > 0).map(|p| (p, proto.to_string())));
    }
    out
}

/// Is a port one of a row's published ones (`0.0.0.0:8080-8081->80-81/tcp`)?
pub(crate) fn taken(row: &str, port: u32, proto: &str) -> bool {
    let Some((outer, inner)) = row.split_once("->") else { return false };
    if inner.rsplit('/').next() != Some(proto) {
        return false;
    }
    let ports = outer.rsplit(':').next().unwrap_or("");
    let (a, b) = ports.split_once('-').unwrap_or((ports, ports));
    matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if (a..=b).contains(&port))
}

/// ASKED THERE, changing nothing: what speaks against the move there.
fn check(entry: &Entry, e: &Engine, here: bool, m: &Move) -> Result<Vec<String>, String> {
    let d = &m.definition;
    let mut no = if m.kind == "stack" { crate::stack::against_arrival(e, &entry.uri, &m.name, &d.stack)? } else { Vec::new() };
    let there = e.containers().map_err(|x| x.message)?;
    for c in d.containers.iter().map(name_of) {
        if there.iter().any(|t| t.name == c) {
            no.push(format!("a container {c} is there already"));
        }
    }
    if m.kind == "pod" && update::raw(e, "pod", &m.name).is_ok() {
        no.push(format!("a pod {} is there already", m.name));
    }
    for v in &d.copied {
        if e.volume(v).is_ok() {
            no.push(format!("a volume {v} is there already: it is not written over"));
        }
    }
    for c in &d.containers {
        for (p, proto) in published(c) {
            if let Some(t) = there.iter().find(|t| t.state == "running" && t.ports.iter().any(|r| taken(r, p, &proto))) {
                no.push(format!("the port {p}/{proto} is taken there by {}", t.name));
            }
        }
        for x in recreate::read(&failover::words(c)).map(|m| m.all("secret").iter().map(|x| x.split(',').next().unwrap_or("").to_string()).collect::<Vec<_>>()).unwrap_or_default() {
            if e.call(&["secret".into(), "exists".into(), x.clone()]).is_err() {
                no.push(format!("the secret {x} is not there"));
            }
        }
    }
    for (n, v) in &d.networks {
        if !matches!(s(v, "/driver"), "" | "bridge") && e.call(&["network".into(), "exists".into(), n.clone()]).is_err() {
            no.push(format!("the network {n} ({}) is not there", s(v, "/driver")));
        }
    }
    if let Ok(i) = e.info() {
        for image in d.images.iter().filter(|x| !s(x, "/Architecture").is_empty() && !i.arch.is_empty() && s(x, "/Architecture") != i.arch) {
            no.push(format!("the image is for {}, the host is {}", s(image, "/Architecture"), i.arch));
        }
    }
    // the shared directories it uses, at the same place
    let mi = if here { failover::mountinfo() } else { String::new() };
    let dirs: BTreeSet<String> = d.containers.iter().flat_map(|c| c.get("Mounts").and_then(Value::as_array).cloned().unwrap_or_default()).filter(|x| s(x, "/Type") == "bind").map(|x| s(&x, "/Source").to_string()).collect();
    for p in dirs {
        match failover::filesystem(&mi, &p) {
            Some((t, _)) if vvft_failover::SHARED.contains(&t.as_str()) && Path::new(&p).exists() => {}
            Some((t, at)) => no.push(format!("the directory {p} is not the shared one there ({t} at {at})")),
            None => no.push(format!("whether the directory {p} is there is not known from here")),
        }
    }
    no.dedup();
    Ok(no)
}

/// ITS IMAGES THERE: a copied one loaded, the others pulled by digest.
fn images_there(ctx: &Ctx, entry: &Entry, e: &Engine, dir: &Path, m: &mut Move) -> Result<(), String> {
    for (i, name) in m.definition.copied_images.iter().enumerate() {
        let full = uri::full_reference(name);
        if !e.image_exists(&full) {
            e.call(&plan::load(&dir.join(file_of("image", i, name)).display().to_string())).map_err(|x| format!("the image {name}: {}", x.message))?;
        }
    }
    for (i, made) in m.definition.containers.iter().enumerate() {
        let Some(pull) = m.definition.pulls.get(i).filter(|p| p.contains('@')).cloned() else { continue };
        if !e.image_exists(&pull) {
            let (repo, digest) = pull.split_once('@').unwrap_or((&pull, ""));
            crate::image::pull_verified(ctx, entry, e, repo, digest).map_err(|_| format!("the image {pull} is not to be had there"))?;
        }
        // its name goes along, where that name is free there
        let name = uri::full_reference(s(made, "/ImageName"));
        if name.contains('@') {
            continue;
        }
        if !e.image_exists(&name) {
            e.call(&plan::tag(&pull, &name)).map_err(|x| format!("the image {name}: {}", x.message))?;
        }
        if let (Ok(a), Ok(b)) = (e.image(&name), e.image(&pull)) {
            if a.id == b.id {
                m.definition.pulls[i] = name;
            }
        }
    }
    Ok(())
}

fn take_back(e: &Engine, undo: &[Vec<String>]) -> Result<(), String> {
    let left: Vec<String> = undo.iter().rev().filter_map(|c| e.call(c).err().filter(|x| x.kind != vcft_podman::ErrorKind::NotFound).map(|x| x.message)).collect();
    if left.is_empty() {
        Ok(())
    } else {
        Err(left.join("; "))
    }
}

/// MADE THERE, not started, and compared with the one here.
fn make(ctx: &Ctx, entry: &Entry, e: &Engine, dir: &Path, m: &mut Move) -> Result<(), String> {
    images_there(ctx, entry, e, dir, m)?;
    let mut undo = Vec::new();
    let made = (|| {
        if m.kind == "stack" {
            crate::stack::networks_there(e, &m.definition.stack, &mut undo)?;
        }
        failover::networks_and_volumes(e, &m.definition, "move", &mut undo)?;
        if m.kind == "stack" {
            let pulls = m.definition.containers.iter().map(name_of).zip(m.definition.pulls.iter().cloned()).collect();
            crate::stack::make_there(e, &m.name, &m.definition.stack, &pulls, &mut undo)?;
        } else {
            failover::make(ctx, entry, e, &m.kind, &m.name, &m.definition, &[], &mut undo)?;
        }
        let change = Change { image: "moved".into(), ..Change::default() };
        for old in &m.definition.containers {
            let n = name_of(old);
            let new = update::raw(e, "container", &n).map_err(|x| x.message)?;
            let mut lost = recreate::lost(old, &new, &change);
            // a pod's containers are in the namespaces of another infra container there
            if m.kind == "pod" {
                lost.retain(|l| !l.contains("Mode was \"container:"));
            }
            if !lost.is_empty() {
                return Err(format!("{n} would not be the same there: {}", lost.join("; ")));
            }
        }
        Ok(())
    })();
    match made {
        Ok(()) => write(dir, "undo.json", &undo).inspect_err(|_| {
            let _ = take_back(e, &undo);
        }),
        Err(why) => Err(match take_back(e, &undo) {
            Ok(()) => why,
            Err(left) => format!("{why}; not taken back there: {left}"),
        }),
    }
}

/// The names of what runs, in the order it starts.
fn runs(m: &Move) -> Vec<String> {
    m.definition.containers.iter().filter(|c| s(c, "/State/Status") == "running").map(name_of).collect()
}

/// What starts it — there after the move, here again when it is taken back.
fn start_calls(m: &Move) -> Vec<Vec<String>> {
    match m.kind.as_str() {
        "pod" => vec![plan::pod_act("start", &m.name)],
        "stack" => runs(m).iter().map(|n| plan::start(n)).collect(),
        _ => vec![plan::start(&m.name)],
    }
}

/// What stops it here: a stack from its last to its first.
fn stop_calls(m: &Move) -> Vec<Vec<String>> {
    let secs = |c: &Value| c.pointer("/Config/StopTimeout").and_then(Value::as_u64);
    match m.kind.as_str() {
        "pod" => vec![plan::pod_act("stop", &m.name)],
        "stack" => m.definition.containers.iter().rev().filter(|c| s(c, "/State/Status") == "running").map(|c| plan::stop(&name_of(c), secs(c).unwrap_or(10))).collect(),
        _ => vec![plan::stop(&m.name, m.definition.containers.iter().filter_map(secs).max().unwrap_or(10))],
    }
}

/// What takes it off here.
fn gone_calls(m: &Move) -> Vec<Vec<String>> {
    match m.kind.as_str() {
        "pod" => vec![plan::pod_rm(&m.name, true)],
        "stack" => m.definition.containers.iter().rev().map(|c| plan::rm(&name_of(c), true)).collect(),
        _ => vec![plan::rm(&m.name, true)],
    }
}

/// STARTED THERE: the copied volumes filled first.
fn start(entry: &Entry, e: &Engine, dir: &Path, m: &Move, limit: Duration) -> Result<String, String> {
    for (i, v) in m.definition.copied.iter().enumerate() {
        e.call(&plan::volume_import(v, &dir.join(file_of("volume", i, v)).display().to_string())).map_err(|x| format!("the volume {v}: {}", x.message))?;
    }
    if !m.running {
        return Ok("created".into());
    }
    let mut state = String::new();
    for c in &start_calls(m) {
        e.call(c).map_err(|x| if m.kind == "stack" { format!("{}: {}", c.last().map(String::as_str).unwrap_or(""), x.message) } else { x.message })?;
        // a stack's next one starts when this one is well
        if m.kind == "stack" {
            let n = c.last().cloned().unwrap_or_default();
            state = update::wait(e, &n, limit, 0).map_err(|w| format!("{n}: {w}"))?;
        }
    }
    if m.kind == "stack" {
        crate::stack::arrived(e, &entry.uri, &m.name, &m.definition.stack)?;
    } else {
        for c in m.definition.containers.iter().filter(|c| s(c, "/State/Status") == "running").map(name_of) {
            state = update::wait(e, &c, limit, 0).map_err(|w| format!("{c}: {w}"))?;
        }
    }
    if !m.failover.is_empty() {
        failover::set_marked(&m.failover, true);
    }
    Ok(state)
}

/// ONE STEP on the engine the move goes to — by this process, or by the
/// other node's (`receive container`). One at a time: a step that a caller
/// gave up waiting for ends before the next one begins.
fn step(ctx: &Ctx, entry: &Entry, e: &Engine, here: bool, dir: &Path, what: &str, limit: Duration) -> Result<Value, String> {
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(dir.join("lock")).map_err(|x| format!("{}: {x}", dir.display()))?;
    lock.lock().map_err(|x| format!("{}: {x}", dir.display()))?;
    match what {
        "check" => Ok(json!({ "refused": check(entry, e, here, &read(dir, "move.json")?)? })),
        "make" => {
            make(ctx, entry, e, dir, &mut read(dir, "move.json")?)?;
            Ok(json!({}))
        }
        "start" => Ok(json!({ "state": start(entry, e, dir, &read(dir, "move.json")?, limit)? })),
        "undo" => {
            if dir.join("undo.json").exists() {
                let m: Move = read(dir, "move.json")?;
                take_back(e, &read::<Vec<Vec<String>>>(dir, "undo.json")?)?;
                // check found none of that name kept there: what is, is this move's
                if m.kind == "stack" {
                    crate::stack::forget(&entry.uri, &m.name)?;
                }
                if !m.failover.is_empty() {
                    failover::set_marked(&m.failover, false);
                }
                let _ = std::fs::remove_file(dir.join("undo.json"));
            }
            Ok(json!({}))
        }
        w => Err(format!("--step {w}: check, make, start or undo")),
    }
}

/// `receive container`: a move's step on this node, asked by the node the
/// container moves from.
pub fn receive(ctx: &Ctx, target: Option<&String>, id: Option<&String>, what: Option<&String>, timeout: Option<&String>) -> Done {
    let reg = registry()?;
    let (entry, e) = ops::engine_of(&reg, target)?;
    let id = id.map(|i| i.trim().to_string()).unwrap_or_default();
    if !estate::name_ok(&id) || id.starts_with('.') {
        return Err(bad("move", &id, "a move's name, as the node it comes from gave it"));
    }
    let limit = update::limit(timeout)?;
    let what = what.map(|w| w.trim().to_string()).unwrap_or_default();
    let no = |why: &str| {
        ctx.report(&json!({ "ok": false, "reason": why }), "");
        refuse(ctx, &entry.uri, why)
    };
    let dir = moves_dir(true).map_err(|w| no(&w))?.join(&id);
    if ctx.dry && what != "check" {
        return ops::preview(ctx, &e, &entry.uri, &[], "", &format!("the step {what} of the move {id} would be made here"));
    }
    match step(ctx, &entry, &e, true, &dir, &what, limit) {
        Ok(mut v) => {
            v["ok"] = json!(true);
            if what == "start" {
                events::record(&ctx.command, &entry.uri, "ok", &format!("the move {id} arrived"));
            }
            ctx.report(&v, &format!("{}: {what} done", entry.uri));
            Ok(())
        }
        Err(why) => Err(no(&why)),
    }
}

// ── the move ───────────────────────────────────────────────────────────

pub struct Given<'a> {
    pub target: Option<&'a String>,
    pub host: Option<&'a String>,
    pub copy: bool,
    pub discard: bool,
    pub timeout: Option<&'a String>,
}

/// The move's files, gone with it.
pub(crate) struct Files(pub(crate) PathBuf, pub(crate) bool);

impl Drop for Files {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

pub fn migrate(ctx: &Ctx, kind: &str, g: &Given) -> Done {
    let reg = registry()?;
    let on = ops::resolve(&reg, g.target, kind)?;
    let limit = update::limit(g.timeout)?;
    let no = |why: String| refuse(ctx, &on.uri, &why);
    let host = g.host.cloned().unwrap_or_default();
    let to = engine_on(&reg, &on.entry.uri, &host).map_err(|w| bad("host", &host, &w))?;
    let place = |u: &str| failover::part_of(u).map(|(n, p)| format!("{n}/{p}")).unwrap_or_else(|| u.trim_end_matches('/').to_string());
    if place(&to) == place(&on.entry.uri) {
        return Err(no(format!("it is on {} already", on.entry.uri)));
    }
    let there = match estate::node_engine(&to).filter(|n| n.node != this_node()) {
        Some(n) => There::Node(n.node, n.uri),
        None => ops::podman(&reg, &to).map(|(a, b)| There::Reached(Box::new(a), b))?,
    };
    // what it is made of, and what speaks against the move here
    let part = failover::part_of(&on.entry.uri).map(|(_, p)| p).unwrap_or_default();
    let (d, fit, ..) = failover::gather(ctx, kind, &on, &part, For::Move { copy: g.copy }).map_err(|why| no(why.join("; ")))?;
    if kind == "container" {
        if let Some(p) = d.containers.first().map(|c| s(c, "/Pod")).filter(|p| !p.is_empty()) {
            return Err(no(format!("it is in the pod {}: `aoex vcft migrate pod` moves the pod", pod_name(&on.engine, p))));
        }
    }
    let mut against = if kind == "stack" { crate::stack::against_move(&d.stack, &d.containers.iter().map(name_of).collect::<Vec<_>>()).map_err(no)? } else { Vec::new() };
    for c in d.containers.iter() {
        let labels: BTreeMap<String, String> = c.pointer("/Config/Labels").and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default();
        if let Some(p) = labels.get("com.docker.compose.project").or(labels.get("io.podman.compose.project")).filter(|p| !p.is_empty() && kind != "stack") {
            against.push(format!("{} is of the stack {p}: `aoex vcft migrate stack` moves the stack", name_of(c)));
        }
        if s(c, "/State/Status") == "paused" {
            against.push(format!("{} is paused: resume it first", name_of(c)));
        }
        let class = crate::classes::class_of(&on.entry, &labels, &name_of(c), s(c, "/ImageName"));
        let node = estate::node_engine(there.uri()).map(|n| n.node).unwrap_or_default();
        if let Some(class) = class.filter(|_| !node.is_empty()) {
            let rule = crate::classes::nodes_rule(&class);
            if !crate::classes::node_allowed(&rule, &node) {
                against.push(format!("{}: estm.class.{class}.nodes ({rule}) does not allow {node}", name_of(c)));
            }
        }
        if !g.discard {
            let mounts: Vec<String> = c.get("Mounts").and_then(Value::as_array).into_iter().flatten().map(|m| s(m, "/Destination").to_string()).collect();
            let diff = on.engine.call(&["diff".into(), "--format".into(), "json".into(), name_of(c)]).map_err(|x| no(format!("what {} wrote into its own layer is not read: {}", name_of(c), x.message)))?;
            let own = own_changes(&diff, &mounts);
            if !own.is_empty() {
                let shown = own.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                against.push(format!("{} wrote into its own layer, which does not move: {shown}{} — keep it in a volume, or --discard-changes says it may go", name_of(c), if own.len() > 5 { format!(" and {} more", own.len() - 5) } else { String::new() }));
            }
        }
    }
    // a copied volume is copied while nothing writes to it: its other users would go on
    if !d.copied.is_empty() {
        let mine: Vec<String> = d.containers.iter().map(name_of).collect();
        let all = on.engine.containers().map_err(|x| no(format!("which containers use its volumes is not known: {}", x.message)))?;
        for v in &d.copied {
            let others: Vec<String> = ops::volume_users(&on.engine, v, &all).map_err(no)?.iter().filter(|c| c.state != "exited" && c.state != "created" && !mine.contains(&c.name)).map(|c| c.name.clone()).collect();
            if !others.is_empty() {
                against.push(format!("the volume {v} is written to by {} too: a copy made meanwhile is not whole, and the two would go apart — stop it first", others.join(", ")));
            }
        }
    }
    // the suite's placement rules
    let node = estate::node_engine(there.uri()).map(|n| n.node).unwrap_or_else(|| host_of(there.uri()));
    let me = vvft_failover::rules::Placed { id: on.uri.clone(), name: on.name.clone(), labels: d.containers.first().and_then(|c| serde_json::from_value(c.pointer("/Config/Labels")?.clone()).ok()).unwrap_or_default(), node: String::new() };
    if let Some(c) = crate::placement::known().check(&me, &node) {
        let detail = s(&c, "/detail").to_string();
        if c["ok"] == true {
            ops::say(crate::msgs::SUMMARY, &[("target", &on.uri), ("summary", &detail)]);
        } else {
            against.push(detail);
        }
    }
    if !against.is_empty() {
        return Err(no(against.join("; ")));
    }
    let labelled = d.containers.first().is_some_and(|c| c.pointer("/Config/Labels").and_then(|l| serde_json::from_value::<BTreeMap<String, String>>(l.clone()).ok()).is_some_and(|l| vvft_failover::marked(&l)));
    let id = failover::id_of(kind, &part, &on.name);
    let fails_over = failover::gate_here(&id, labelled).is_some();
    let to_node = failover::part_of(there.uri()).filter(|(_, p)| *p == part).map(|(n, _)| n);
    if fails_over && to_node.is_none() {
        return Err(no("it fails over between the nodes of the estate: it moves to the same engine of another node only".into()));
    }
    let running = d.containers.iter().any(|c| s(c, "/State/Status") == "running");
    let m = Move { kind: kind.into(), name: on.name.clone(), running, failover: if fails_over { id.clone() } else { String::new() }, definition: d };
    // the files of the move
    let name = format!("{}-{}-{}", this_node(), std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let dir = moves_dir(matches!(there, There::Node(..))).map_err(no)?.join(&name);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| no(format!("{}: {e}", dir.display())))?;
    let mut files = Files(dir.clone(), false);
    write(&dir, "move.json", &m).map_err(no)?;
    let ask = |what: &str| -> Result<Value, String> {
        match &there {
            There::Reached(entry, e) => step(ctx, entry, e, failover::part_of(&entry.uri).is_some(), &dir, what, limit),
            There::Node(node, uri) => {
                let argv: Vec<String> = ["receive", "container", "--engine", uri, "--move", &name, "--step", what, "--timeout", &format!("{}s", limit.as_secs()), "--output", "json"].iter().map(|x| x.to_string()).collect();
                let a = estate::forward(node, &argv)?;
                let v: Value = serde_json::from_str(a.stdout.trim()).unwrap_or(Value::Null);
                match (a.code, v["ok"].as_bool()) {
                    (0, Some(true)) => Ok(v),
                    _ => Err(format!("on {node}: {}", v["reason"].as_str().map(str::to_string).unwrap_or_else(|| estate::last_line(&a.stderr)))),
                }
            }
        }
    };
    let refused: Vec<String> = ask("check").map_err(no)?["refused"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
    if !refused.is_empty() {
        return Err(no(format!("on {}: {}", there.uri(), refused.join("; "))));
    }
    let moved_to = uri::object_uri(there.uri(), kind, &on.name);
    let carried = [(&m.definition.copied, "volume"), (&m.definition.copied_images, "image")].iter().filter(|(l, _)| !l.is_empty()).map(|(l, w)| format!("{} {w}(s) copied ({})", l.len(), l.join(", "))).collect::<Vec<_>>().join(", ");
    let (stopped, gone) = (stop_calls(&m), gone_calls(&m));
    if ctx.dry {
        let mut calls = Vec::new();
        calls.extend(m.definition.copied_images.iter().enumerate().map(|(i, n)| plan::save(n, &dir.join(file_of("image", i, n)).display().to_string())));
        calls.extend(running.then(|| stopped.clone()).into_iter().flatten());
        calls.extend(m.definition.copied.iter().enumerate().map(|(i, v)| plan::volume_export(v, &dir.join(file_of("volume", i, v)).display().to_string())));
        calls.extend(gone);
        return ops::preview(ctx, &on.engine, &on.uri, &calls, if running { "running" } else { "not running" }, &format!("it would be made on {} from its definition{}{}", there.uri(), if running { ", stopped here and started there" } else { "" }, if carried.is_empty() { String::new() } else { format!("; {carried}") }));
    }
    // MADE THERE while it still runs here
    for (i, n) in m.definition.copied_images.iter().enumerate() {
        on.engine.call(&plan::save(n, &dir.join(file_of("image", i, n)).display().to_string())).map_err(|x| no(format!("the image {n}: {}", x.message)))?;
    }
    let begun = if fails_over { failover::moving(&id, to_node.as_deref().unwrap_or(""), labelled).map_err(no)? } else { None };
    let node = to_node.unwrap_or_default();
    let settle = |arrived: bool| failover::moved(&begun, &node, arrived);
    if let Err(why) = ask("make") {
        let _ = ask("undo");
        let _ = settle(false);
        return Err(update::failed(ctx, &on.uri, &format!("it stays here: {why}")));
    }
    // STOPPED HERE, STARTED THERE
    let policies: Vec<(String, String)> = m.definition.containers.iter().filter_map(|c| policy_of(c).map(|p| (name_of(c), p))).collect();
    let began = Instant::now();
    let ran = (|| -> Result<String, String> {
        // from here on nothing starts it here by itself: should this host fail
        // now, its next boot must not bring up a second one
        for (n, _) in &policies {
            let _ = on.engine.call(&plan::restart_policy(n, "no"));
        }
        if running {
            for c in &stopped {
                on.engine.call(c).map_err(|x| format!("it is not stopped: {}", x.message))?;
            }
        }
        for (i, v) in m.definition.copied.iter().enumerate() {
            on.engine.call(&plan::volume_export(v, &dir.join(file_of("volume", i, v)).display().to_string())).map_err(|x| format!("the volume {v}: {}", x.message))?;
        }
        ask("start").map(|v| s(&v, "/state").to_string())
    })();
    let state = match ran {
        Ok(s) => s,
        Err(why) => {
            let mut said = why;
            if let Err(left) = ask("undo") {
                files.1 = true;
                said.push_str(&format!("; what was made on {} is not taken back ({left}) — delete it there before it is started here", there.uri()));
                // two copies must not run: it is started here only when the other one is gone
                return Err(update::failed(ctx, &on.uri, &said));
            }
            let _ = settle(false);
            for (n, p) in &policies {
                if let Err(x) = on.engine.call(&plan::restart_policy(n, p)) {
                    said.push_str(&format!("; {n}'s restart policy {p} is not set again: {}", x.message));
                }
            }
            if running {
                let left: Vec<String> = start_calls(&m).iter().filter_map(|c| on.engine.call(c).err().map(|x| x.message)).collect();
                said.push_str(&if left.is_empty() { "; it runs here again".to_string() } else { format!("; AND IT DOES NOT START HERE: {}", left.join("; ")) });
            }
            return Err(update::failed(ctx, &on.uri, &said));
        }
    };
    let away = began.elapsed().as_secs_f64();
    let mut notes = fit.notes.clone();
    if let Err(x) = settle(true) {
        notes.push(format!("the estate was not told that it runs on {node} now: {x}"));
    }
    // TAKEN OFF HERE, with what an update set aside; its volumes stay
    let former = update::previous(&on.name);
    let mut stays = false;
    for c in gone.into_iter().chain((kind == "container" && on.engine.container_exists(&former)).then(|| plan::rm(&former, false))) {
        if let Err(x) = on.engine.call(&c).map_err(|x| x.message) {
            let of = if kind == "stack" { c.last().cloned().unwrap_or_default() } else { on.name.clone() };
            if update::raw(&on.engine, if kind == "stack" { "container" } else { kind }, &of).is_ok() {
                stays = true;
                notes.push(format!("it is stopped here but not removed ({x}): `aoex vcft delete {kind}` removes it"));
            }
        }
    }
    if kind == "stack" && !stays {
        // the definition went along; the one before it stays nowhere
        crate::stack::networks_away(&on.engine, &m.definition.stack);
        match crate::stack::forget(&on.entry.uri, &on.name) {
            Ok(()) => notes.push("the definition before this one did not go along: `rollback stack` has none there until its next change".into()),
            Err(x) => notes.push(format!("what this node keeps of the stack is not removed: {x}")),
        }
    }
    if !m.definition.copied.is_empty() {
        notes.push(format!("its volumes stay here too: {}", m.definition.copied.join(", ")));
    }
    let detail = [vec![format!("moved to {moved_to}")], if running { vec![format!("down for {away:.1} s")] } else { vec![] }, if carried.is_empty() { vec![] } else { vec![carried.clone()] }, notes.clone()].concat().join("; ");
    ops::done(ctx, &on.uri, if running { "running" } else { "not running" }, &state, &detail, json!({ "moved_to": moved_to, "down_seconds": if running { json!((away * 10.0).round() / 10.0) } else { Value::Null }, "copied_volumes": m.definition.copied, "copied_images": m.definition.copied_images, "notes": notes }))
}

/// A container's restart policy as `podman update --restart` takes it; none
/// where nothing starts it by itself.
fn policy_of(c: &Value) -> Option<String> {
    let p = s(c, "/HostConfig/RestartPolicy/Name");
    let n = c.pointer("/HostConfig/RestartPolicy/MaximumRetryCount").and_then(Value::as_u64).unwrap_or(0);
    match p {
        "" | "no" => None,
        "on-failure" if n > 0 => Some(format!("{p}:{n}")),
        _ => Some(p.into()),
    }
}

fn pod_name(e: &Engine, id: &str) -> String {
    update::raw(e, "pod", id).ok().map(|p| s(&p, "/Name").to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| id.chars().take(12).collect())
}


#[cfg(test)]
mod tests {
    use super::*;

    // tests: migrate container, migrate pod
    #[test]
    fn what_a_container_wrote_into_its_layer_is_named_and_what_passes_is_not() {
        let diff = r#"{"changed":["/etc","/srv","/var","/var/log"],"added":["/etc/app.conf","/run/app.pid","/tmp/x","/srv/data","/var/log/app.log"],"deleted":["/opt/old"]}"#;
        assert_eq!(own_changes(diff, &["/srv/data".into()]), ["/etc/app.conf", "/opt/old"]);
        assert!(own_changes(r#"{"changed":["/var"],"added":["/var/lib"]}"#, &["/var/lib".into()]).is_empty(), "a mount point");
        assert!(own_changes("{}", &[]).is_empty() && own_changes("", &[]).is_empty());
        assert_eq!(own_changes(r#"{"added":["/running"]}"#, &[]), ["/running"], "a path is whole words");
    }

    // tests: migrate container, migrate pod
    #[test]
    fn a_restart_policy_is_read_as_it_is_set_again() {
        let c = |name: &str, n: u64| json!({ "HostConfig": { "RestartPolicy": { "Name": name, "MaximumRetryCount": n } } });
        assert_eq!(policy_of(&c("always", 0)).as_deref(), Some("always"));
        assert_eq!(policy_of(&c("on-failure", 3)).as_deref(), Some("on-failure:3"));
        assert_eq!(policy_of(&c("on-failure", 0)).as_deref(), Some("on-failure"));
        assert!(policy_of(&c("no", 0)).is_none() && policy_of(&c("", 0)).is_none() && policy_of(&json!({})).is_none());
    }

    // tests: migrate container, migrate pod, receive container
    #[test]
    fn a_published_port_is_taken_by_the_row_that_has_it() {
        assert!(taken("0.0.0.0:8080->80/tcp", 8080, "tcp"));
        assert!(taken("0.0.0.0:8080-8090->80-90/tcp", 8085, "tcp"));
        assert!(!taken("0.0.0.0:8080->80/tcp", 8080, "udp") && !taken("0.0.0.0:8080->80/tcp", 80, "tcp") && !taken("80/tcp", 80, "tcp"));
        let made = json!({ "HostConfig": { "PortBindings": { "80/tcp": [{ "HostIp": "", "HostPort": "8080" }], "53/udp": [{ "HostPort": "5353" }], "9/tcp": null } } });
        let mut p = published(&made);
        p.sort();
        assert_eq!(p, [(5353, "udp".to_string()), (8080, "tcp".to_string())]);
    }

    // tests: migrate container, migrate pod, receive container
    #[test]
    fn the_host_is_a_registered_engines_or_a_uri() {
        let e = |u: &str, n: &str| Entry { uri: u.into(), name: n.into(), ..Entry::default() };
        let mut reg = Registry::default();
        reg.engines = vec![e("podman://kvm1", "one"), e("podman://ops@kvm2:2222", "two"), e("docker://kvm3", "d")];
        let from = "podman://kvm1";
        assert_eq!(engine_on(&reg, from, "host:kvm2").unwrap(), "podman://ops@kvm2:2222");
        assert_eq!(engine_on(&reg, from, "two").unwrap(), "podman://ops@kvm2:2222");
        assert_eq!(engine_on(&reg, from, "podman://kvm9/").unwrap(), "podman://kvm9");
        assert!(engine_on(&reg, from, "host:kvm3").unwrap_err().contains("no engine of host:kvm3"));
        assert!(engine_on(&reg, from, "").is_err());
        assert_eq!(host_of("podman://ops@kvm2:2222"), "kvm2");
        assert_ne!(file_of("volume", 0, "a/b"), file_of("volume", 1, "a_b"));
    }
}
