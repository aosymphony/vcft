//! CONTAINER FAILOVER (docs/md/failover.md): a node fails, the containers,
//! pods and stacks declared for failover are started again on a surviving
//! node — and never run twice. The same model as VM failover, on the same
//! core: the estate's one failover state, its store and its rules are the
//! shared core's (op/vvft lib/failover, crate vvft-failover); a host is
//! declared failed, fenced and its workloads placed by the estate's host
//! watch (`aoex vvft watch hosts`) — VMs and containers in one decision.
//! vcft keeps what is its own:
//!
//! - what may fail over ([`fit`]): shared storage, an image every node
//!   pulls, nothing that podman or systemd would start by itself at a boot
//! - the definition kept in the estate store (`vcft/failover/defs/`): podman's
//!   own record of the containers, their images by digest, the pod's, the
//!   stack's definition, the volumes and networks to make again
//! - the node's container watch (`watch failovers`): it starts what the
//!   state gives its node, puts down a copy that is another host's, follows
//!   the host watch when that one puts this node's workloads down
//! - the gate: `start container` and `start pod` ask the state first
//!
//! A container of an orchestrator (Kubernetes, OpenShift, OKD, K3s) is
//! rescheduled by its orchestrator: vcft never starts a second copy.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_podman::recreate::{self, Change};
use vcft_podman::{plan, uri, Engine};
use vvft_failover::{decide, HostState, Standing, State, Workload};

use crate::estate::{this_node, NODE_SCHEME};
use crate::ops::{bad, need, refuse, registry, say, Ctx, Done};
use crate::registry::Entry;
use crate::{events, msgs, out};

/// The licence's feature (op/ao specs/catalogs/editions.yaml): an
/// enterprise feature, like VM failover.
pub const FEATURE: &str = "container-failover";

pub fn allowed() -> Result<(), String> {
    fndn_prim::call::licence::feature(FEATURE, "container failover")
}

// ── where things are ───────────────────────────────────────────────────

/// Where the estate's failover state is kept: vcft.failover.store (the same
/// directory as the host watch's vvft.failover.store), else the estate store.
fn root() -> Result<vvft_failover::Root, String> {
    let named = vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, "vcft.failover.store").map(|v| v.trim().to_string()).unwrap_or_default();
    let estate = if named.is_empty() { crate::estate::store_there()? } else { None };
    vvft_failover::Root::of(&named, estate)
}

/// The estate's failover state — the shared one (`vvft/failover`).
pub fn dir() -> Result<PathBuf, String> {
    Ok(root()?.path.join(vvft_failover::STATE_DIR))
}

/// vcft's own part of it: the definitions and the container watches' beats.
fn own_dir() -> Result<PathBuf, String> {
    Ok(root()?.path.join(vvft_failover::CONTAINER_DIR))
}

/// The state is one for all nodes, or nothing is decided from it.
pub fn one_for_all() -> Result<(), String> {
    let r = root()?;
    let real = r.path.canonicalize().unwrap_or_else(|_| r.path.clone());
    r.one_for_all(crate::estate::nodes().len(), filesystem(&mountinfo(), &real.to_string_lossy()))
}

pub fn read() -> Result<State, String> {
    vvft_failover::read_at(&dir()?)
}

pub fn change<T>(why: &str, mut f: impl FnMut(&mut State) -> Result<T, String>) -> Result<T, String> {
    one_for_all()?;
    vvft_failover::change_at(&dir()?, why, &this_node(), &events::now, &mut f)
}

/// How long a host may be silent (vcft.failover.after, the same time as the
/// host watch's vvft.failover.after): a container watch's beat older than
/// that is not running; the watch's round is a fifteenth of it.
fn after() -> Duration {
    let v = vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, "vcft.failover.after").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| "90s".into());
    Duration::from_secs(fndn_prim::value::Duration::parse(&v).map(|d| d.as_secs()).unwrap_or(90).clamp(5, 3600))
}

/// The local file of the failover containers this node runs (`start
/// container` asks the state for them).
fn marked_file() -> PathBuf {
    crate::ops::data_dir("", "vcft").join("failover-marked")
}

fn marked_here() -> BTreeSet<String> {
    std::fs::read_to_string(marked_file()).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

pub fn set_marked(id: &str, on: bool) {
    let mut m = marked_here();
    if on {
        m.insert(id.to_string());
    } else {
        m.remove(id);
    }
    let f = marked_file();
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = fndn_prim::durable::atomic_write(&f, m.into_iter().map(|l| l + "\n").collect::<String>().as_bytes(), 0o640);
}

/// The containers this node's watch put down by itself (the host watch said
/// so): started again when the node is in and the majority heard.
fn stopped_file() -> PathBuf {
    crate::ops::data_dir("", "vcft").join("failover-stopped")
}

fn down_file() -> PathBuf {
    command_spec::access_token::ao_data_here().join(vvft_failover::DOWN_FILE)
}

/// The mount table; a test names another one.
pub fn mountinfo() -> String {
    match std::env::var("AO_VCFT_MOUNTINFO") {
        Ok(f) => std::fs::read_to_string(f).unwrap_or_default(),
        Err(_) => fndn_source_access::reach::mountinfo_text().unwrap_or_default(),
    }
}

// ── a workload's name in the estate ────────────────────────────────────

/// The engine part of a node: `system`, `user?account=<a>`.
pub fn part_of(entry_uri: &str) -> Option<(String, String)> {
    if let Some(n) = crate::estate::node_engine(entry_uri) {
        let part = if n.part == "system" { "system".to_string() } else { format!("user?account={}", n.account) };
        return Some((n.node, part));
    }
    match entry_uri.trim_end_matches('/') {
        "podman:///system" => Some((this_node(), "system".into())),
        "podman:///user" => Some((this_node(), format!("user?account={}", vcft_podman::session::account()))),
        _ => None,
    }
}

/// The estate's key of a failover workload: `<kind>/<part>/<name>`.
pub fn id_of(kind: &str, part: &str, name: &str) -> String {
    format!("{kind}/{part}/{name}")
}

/// A node's engine for a part, as a URI.
pub fn engine_uri(node: &str, part: &str) -> String {
    format!("{NODE_SCHEME}://{node}/{part}")
}

/// The workload's URI on the node that runs it.
pub fn uri_of(node: &str, w: &Workload) -> String {
    uri::object_uri(&engine_uri(node, &w.part), &w.kind, &w.name)
}

/// The kind a target names: `…/pod/<name>`, `…/stack/<name>`, else a container.
pub fn kind_of(target: &str) -> &'static str {
    let path = match crate::estate::node_engine(target) {
        Some(n) => n.path,
        None => target.split_once("://").map(|(_, r)| r.split_once('/').map(|(_, p)| p.to_string()).unwrap_or_default()).unwrap_or_else(|| target.to_string()),
    };
    let path = path.trim_start_matches("system/").trim_start_matches("user/");
    if path.starts_with("pod/") {
        "pod"
    } else if path.starts_with("stack/") {
        "stack"
    } else {
        "container"
    }
}

// ── what is kept ───────────────────────────────────────────────────────

/// THE DEFINITION a failover workload is made from on another node — never
/// the dead node's state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Definition {
    pub kind: String,
    pub name: String,
    pub part: String,
    /// the node it was kept on, and when
    pub node: String,
    pub at: String,
    /// podman's own record of each container (`container inspect`), in order
    pub containers: Vec<Value>,
    /// the image each runs (`image inspect`), and the reference by digest it is pulled by
    pub images: Vec<Value>,
    pub pulls: Vec<String>,
    /// the pod's (`pod inspect`)
    pub pod: Value,
    /// the stack's definition as vcft keeps it (compose, quadlet, kube)
    pub stack: Value,
    /// the volumes and networks it uses: made again where they are not
    pub volumes: BTreeMap<String, Value>,
    pub networks: BTreeMap<String, Value>,
    /// its volumes that start empty on another node
    pub starts_empty: Vec<String>,
    /// a move's (migrate container): its volumes on the host's disk, and its
    /// images no registry has — both copied with it
    pub copied: Vec<String>,
    pub copied_images: Vec<String>,
}

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

pub fn words(made: &Value) -> Vec<String> {
    made.pointer("/Config/CreateCommand").or(made.get("CreateCommand")).and_then(Value::as_array).into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect()
}

/// The definition kept in the store; its file's name (a new name for a new content).
fn keep(id: &str, d: &Definition) -> Result<String, String> {
    let text = serde_json::to_string_pretty(d).map_err(|e| e.to_string())?;
    let h = fnv(&text);
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    let name = format!("{safe}-{h:016x}.json");
    let p = own_dir()?.join("defs").join(&name);
    if !p.exists() {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        // a definition holds variables: the daemons' account's only
        fndn_prim::durable::atomic_write(&p, text.as_bytes(), 0o600).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(name)
}

fn fnv(t: &str) -> u64 {
    t.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

pub fn definition(w: &Workload) -> Result<Definition, String> {
    let p = own_dir()?.join("defs").join(&w.definition);
    let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

// ── a planned move (migrate container, migrate pod) ────────────────────

/// A PLANNED MOVE of a failover container: said to the estate before it, so
/// that the gate and the container watch there let it in; settled by
/// [`moved`]. `None` = it does not fail over.
pub fn moving(id: &str, to: &str, labelled: bool) -> Result<Option<String>, String> {
    if !labelled && !marked_here().contains(id) {
        return Ok(None);
    }
    if !watch_runs(to) {
        return Err(format!("the container watch does not run on {to} (`aoex vcft watch failovers`): a failover container does not go there"));
    }
    change("a planned move begins", |s| decide::begin_move(s, id, &this_node(), to))?;
    Ok(Some(id.to_string()))
}

/// The planned move ended: the estate has it on `to` now, or where it was.
pub fn moved(begun: &Option<String>, to: &str, arrived: bool) -> Result<(), String> {
    let Some(id) = begun else { return Ok(()) };
    change("a planned move ended", |s| {
        if let Some(w) = s.containers.get_mut(id).filter(|w| w.to == to) {
            if arrived {
                w.from = std::mem::replace(&mut w.host, to.to_string());
                w.moved_why = "migrated".into();
            }
            w.to.clear();
        }
        Ok(())
    })?;
    if arrived {
        set_marked(id, false);
    }
    Ok(())
}

// ── may it fail over ───────────────────────────────────────────────────

/// What the definition is taken for: a failover (the host is gone: nothing
/// of it can be read then), or a planned move (both hosts are there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Failover { empty_ok: bool },
    Move { copy: bool },
}

/// What `add failover` and `migrate container` find.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fit {
    /// why it may not (each reason with what to do)
    pub refused: Vec<String>,
    /// what its host must have (`fs.<mount>`)
    pub needs: Vec<String>,
    /// its volumes that would start empty
    pub starts_empty: Vec<String>,
    /// a move's: the volumes and the images copied with it
    pub copied: Vec<String>,
    pub copied_images: Vec<String>,
    pub notes: Vec<String>,
}

/// The filesystem a path is on: (its type, its mount point).
pub fn filesystem(mountinfo: &str, path: &str) -> Option<(String, String)> {
    fndn_source_access::reach::covering_info(path, &fndn_source_access::reach::parse_mountinfo(mountinfo)).map(|m| (m.fstype.clone(), m.point.clone()))
}

/// A directory of the host: shared, or the reason why not.
fn host_dir(path: &str, mountinfo: &str, f: &mut Fit) {
    match filesystem(mountinfo, path) {
        Some((t, at)) if vvft_failover::SHARED.contains(&t.as_str()) => f.needs.push(vvft_failover::feature("fs", &at)),
        Some((t, at)) => f.refused.push(format!("the directory {path} is on this host's disk ({t} at {at}): no other host has it — put it on CephFS or another shared filesystem every node mounts at the same path")),
        None => f.refused.push(format!("where the directory {path} is mounted is not known: it is not taken as shared")),
    }
}

/// A named volume: on shared storage (a local volume with `type=nfs|ceph…`
/// options, made again with them on the next host), or it starts empty, or
/// it is refused.
fn volume(name: &str, inspect: &Value, how: For, f: &mut Fit) {
    let driver = s(inspect, "/Driver");
    let ty = s(inspect, "/Options/type");
    let shared = (driver.is_empty() || driver == "local") && matches!(ty, "nfs" | "nfs4" | "ceph" | "cifs" | "smb3");
    if shared {
        return;
    }
    if !driver.is_empty() && driver != "local" {
        f.notes.push(format!("the volume {name} has the driver {driver}: every node must have it"));
        return;
    }
    if let For::Move { copy } = how {
        match copy {
            true => f.copied.push(name.to_string()),
            false => f.refused.push(format!("the volume {name} is on this host's disk: --copy-storage copies it with the move")),
        }
    } else if how == (For::Failover { empty_ok: true }) {
        f.starts_empty.push(name.to_string());
    } else {
        f.refused.push(format!("the volume {name} is on this host's disk: on another host it would start empty — --starts-empty says that is meant; else a volume on shared storage (podman volume create --opt type=nfs --opt device=… or on CephFS)"));
    }
}

/// The restart policies podman acts on by itself at a boot.
fn restarts_by_itself(policy: &str) -> bool {
    matches!(policy.split(':').next().unwrap_or(""), "always" | "unless-stopped")
}

/// MAY THIS CONTAINER FAIL OVER, OR MOVE — podman's record of it, its image's, its
/// volumes' (pure: the node is asked before).
pub fn fit_container(made: &Value, image: &Value, volumes: &BTreeMap<String, Value>, mountinfo: &str, how: For, in_stack: bool, f: &mut Fit) {
    let name = s(made, "/Name").trim_start_matches('/');
    let policy = recreate::restart_policy(made);
    let moves = matches!(how, For::Move { .. });
    // a move removes it where it was: nothing starts it there at a boot
    if restarts_by_itself(&policy) && !moves {
        f.refused.push(format!("{name}: its restart policy is {policy}: podman would start it at a boot beside the copy on another host — `aoex vcft update container --restart on-failure` (or no); the node's container watch starts it"));
    }
    if let Some(u) = made.pointer("/Config/Labels/PODMAN_SYSTEMD_UNIT").and_then(Value::as_str).filter(|_| !in_stack) {
        f.refused.push(if moves { format!("{name}: systemd makes it here (the unit {u}): its unit moves it — put the quadlet on the other host and take it off this one") } else { format!("{name}: systemd starts it (the unit {u}), at a boot too — bring it up as a stack (apply stack) whose quadlet has no [Install] section, and fail the stack over") });
    }
    if !in_stack {
        match recreate::read(&words(made)) {
            Err(w) => f.refused.push(format!("{name}: {w} — what made it (a compose file, a unit) makes it again{}", if moves { " on the other host" } else { ": fail its stack over" })),
            Ok(m) if moves && m.on("rm") => f.refused.push(format!("{name}: it was started with --rm: it goes with its stop, so nothing could be put back — run it anew on the other host")),
            Ok(_) => {}
        }
    }
    if made.pointer("/HostConfig/Devices").and_then(Value::as_array).is_some_and(|d| !d.is_empty()) {
        f.refused.push(format!("{name}: a device of this host is passed to it: it stays on the host — take it off"));
    }
    for m in made.get("Mounts").and_then(Value::as_array).into_iter().flatten() {
        match s(m, "/Type") {
            "bind" => host_dir(s(m, "/Source"), mountinfo, f),
            "volume" => {
                let n = s(m, "/Name");
                volume(n, volumes.get(n).unwrap_or(&Value::Null), how, f);
            }
            _ => {}
        }
    }
    let reference = s(made, "/ImageName");
    let digests: Vec<&str> = image.get("RepoDigests").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if uri::full_reference(reference).starts_with("localhost/") || digests.is_empty() {
        if how == (For::Move { copy: true }) {
            f.copied_images.push(reference.to_string());
        } else if moves {
            f.refused.push(format!("{name}: the image {reference} is on this host only: --copy-storage copies it with the move, or push it to a registry"));
        } else {
            f.refused.push(format!("{name}: the image {reference} is on this host only: push it to a registry every node pulls from (arti, a registry of the estate)"));
        }
    }
    if !made.pointer("/HostConfig/PortBindings").and_then(Value::as_object).is_none_or(|p| p.is_empty()) && !f.notes.iter().any(|n| n.starts_with("published ports")) {
        f.notes.push("published ports are published on the address of the host it runs on".into());
    }
}

/// The reference by digest a container's image is pulled by on another host.
pub fn pull_of(made: &Value, image: &Value) -> String {
    let reference = uri::full_reference(s(made, "/ImageName"));
    let repo = reference.split('@').next().unwrap_or(&reference);
    let repo = match repo.rsplit_once(':') {
        Some((r, tag)) if !tag.contains('/') => r,
        _ => repo,
    };
    let digests: Vec<&str> = image.get("RepoDigests").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    digests.iter().find(|d| d.split('@').next() == Some(repo)).or(digests.first()).map(|d| d.to_string()).unwrap_or(reference.clone())
}

/// MAY THIS STACK FAIL OVER — its kept definition (compose, quadlet, kube).
pub fn fit_stack(stack: &Value, mountinfo: &str, empty_ok: bool, f: &mut Fit) {
    let kind = s(stack, "/kind");
    let files: BTreeMap<String, String> = stack.get("files").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    match kind {
        "compose" => {
            for x in stack.pointer("/compose/services").and_then(Value::as_array).into_iter().flatten() {
                let r = s(x, "/restart");
                if restarts_by_itself(r) {
                    f.refused.push(format!("the service {}: restart: {r} — podman would start it at a boot beside the copy on another host: on-failure (or no)", s(x, "/name")));
                }
                let image = s(x, "/image");
                if uri::full_reference(image).starts_with("localhost/") {
                    f.refused.push(format!("the service {}: the image {image} is on this host only: push it to a registry every node pulls from", s(x, "/name")));
                }
                for o in x.get("options").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    if let Some(src) = o.strip_prefix("--volume=").and_then(|v| v.split(':').next()).filter(|p| p.starts_with('/')) {
                        host_dir(src, mountinfo, f);
                    }
                }
            }
            for v in stack.pointer("/compose/volumes").and_then(Value::as_array).into_iter().flatten() {
                let create: Vec<&str> = v.get("create").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
                let ty = create.iter().find_map(|o| o.strip_prefix("--opt=type=").or_else(|| o.strip_prefix("type="))).unwrap_or("");
                let inspect = json!({ "Driver": "local", "Options": { "type": ty } });
                volume(s(v, "/name"), if create.is_empty() { &Value::Null } else { &inspect }, For::Failover { empty_ok }, f);
            }
        }
        "quadlet" => {
            for (n, t) in &files {
                if t.lines().any(|l| l.trim() == "[Install]") {
                    f.refused.push(format!("the quadlet {n} has an [Install] section: systemd starts it at a boot beside the copy on another host — take the section off, the node's container watch starts it"));
                }
                for v in t.lines().filter_map(|l| l.trim().strip_prefix("Volume=")) {
                    match v.split(':').next() {
                        Some(src) if src.starts_with('/') => host_dir(src, mountinfo, f),
                        Some(src) if !src.is_empty() && !src.ends_with(".volume") && !empty_ok => f.refused.push(format!("the quadlet {n}: the volume {src} is on this host's disk — --starts-empty, or a volume on shared storage")),
                        Some(src) if !src.is_empty() && !src.ends_with(".volume") => f.starts_empty.push(src.to_string()),
                        _ => {}
                    }
                }
                if n.ends_with(".volume") && !t.lines().any(|l| matches!(l.trim(), "Type=nfs" | "Type=nfs4" | "Type=ceph" | "Type=cifs")) {
                    match empty_ok {
                        true => f.starts_empty.push(n.trim_end_matches(".volume").to_string()),
                        false => f.refused.push(format!("the quadlet {n} is a volume on this host's disk — --starts-empty, or Type=nfs (or ceph) with its Device=")),
                    }
                }
                for i in t.lines().filter_map(|l| l.trim().strip_prefix("Image=")) {
                    if uri::full_reference(i.trim()).starts_with("localhost/") {
                        f.refused.push(format!("the quadlet {n}: the image {i} is on this host only: push it to a registry every node pulls from"));
                    }
                }
            }
        }
        "kube" => {
            let t = files.get("kube.yaml").cloned().unwrap_or_default();
            let policies: Vec<&str> = t.lines().filter_map(|l| l.trim().strip_prefix("restartPolicy:")).map(str::trim).collect();
            if policies.is_empty() || policies.contains(&"Always") {
                f.refused.push("its pods' restartPolicy is Always (the default): podman would start them at a boot beside the copy on another host — restartPolicy: OnFailure (or Never)".into());
            }
            for p in t.lines().filter_map(|l| l.trim().strip_prefix("path:")).map(|p| p.trim().trim_matches(['"', '\''])) {
                if p.starts_with('/') {
                    host_dir(p, mountinfo, f);
                }
            }
            if t.contains("persistentVolumeClaim") {
                match empty_ok {
                    true => f.starts_empty.push("its persistent volume claims".into()),
                    false => f.refused.push("its persistent volume claims are podman volumes on this host's disk — --starts-empty, or hostPath on a shared filesystem".into()),
                }
            }
        }
        k => f.refused.push(format!("a stack of the kind {k:?} is not known")),
    }
}

// ── add, remove ────────────────────────────────────────────────────────

fn summary(target: &str, what: &str) {
    say(msgs::SUMMARY, &[("target", target), ("summary", what)]);
}

fn sorry(ctx: &Ctx, target: &str, e: &str) -> u8 {
    say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", e)]);
    if !ctx.dry {
        events::record(&ctx.command, target, "failed", e);
    }
    1
}

/// A container of an orchestrator: it reschedules, vcft never doubles it.
pub fn orchestrated(target: &str) -> Option<&'static str> {
    vcft_lib_core::providers::of(target).filter(|p| p.ty == vcft_lib_core::providers::Type::Orchestrator).map(|p| p.title)
}

/// What add failover is given.
pub struct Given<'a> {
    pub target: Option<&'a String>,
    pub priority: Option<&'a String>,
    pub ready: Option<&'a String>,
    pub within: Option<&'a String>,
    pub address: Option<&'a String>,
    pub starts_empty: bool,
}

fn text(o: Option<&String>) -> String {
    o.map(|v| v.trim().to_string()).unwrap_or_default()
}

/// The words of `--address`: `host` (the default) · `route`.
pub fn address(a: &str) -> Result<String, String> {
    match a {
        "" | "host" => Ok("host".into()),
        "route" => Ok("route".into()),
        x if x.starts_with("floating:") => Err("a floating address that moves with the container is not built: host (its ports on the address of the host it runs on) or route (a proxy's upstream follows the container-started event)".into()),
        _ => Err("host · route".into()),
    }
}

/// What a workload is made of on its node now: the definition, and what it
/// asks for. `Err` = refused, with every reason.
pub fn gather(ctx: &Ctx, kind: &str, on: &crate::ops::On, part: &str, how: For) -> Result<(Definition, Fit, u64, u64, bool), Vec<String>> {
    let e = &on.engine;
    let one = |x: String| vec![x];
    let raw = |what: &str, n: &str| crate::update::raw(e, what, n).map_err(|x| vec![format!("{what} {n}: {}", x.message)]);
    let mut d = Definition { kind: kind.into(), name: on.name.clone(), part: part.into(), node: this_node(), at: events::now(), ..Definition::default() };
    let mut f = Fit::default();
    // the mounts of this host say nothing of another host's directories
    let mi = if part.is_empty() { String::new() } else { mountinfo() };
    let moves = matches!(how, For::Move { .. });
    let members: Vec<String> = match kind {
        "pod" => {
            d.pod = raw("pod", &on.name)?;
            let infra = s(&d.pod, "/InfraContainerID").to_string();
            let policy = s(&d.pod, "/RestartPolicy");
            if restarts_by_itself(policy) && !moves {
                f.refused.push(format!("the pod's restart policy is {policy}: podman would start it at a boot beside the copy on another host — on-failure (or no)"));
            }
            if let Err(w) = recreate::read(&{
                let mut w = words(&d.pod);
                w.retain(|x| x != "pod");
                w.push("image".into());
                w
            }) {
                f.refused.push(format!("the pod: {w}"));
            }
            d.pod.get("Containers").and_then(Value::as_array).into_iter().flatten().filter(|c| s(c, "/Id") != infra).map(|c| s(c, "/Name").to_string()).collect()
        }
        "stack" => {
            d.stack = crate::stack::kept_definition(&on.entry.uri, &on.name).ok_or_else(|| one("vcft did not bring it up (apply stack does): its definition is not kept here".into()))?;
            if d.stack.get("down").and_then(Value::as_bool) == Some(true) {
                f.notes.push("it is down now: it is started on another host only when it runs".into());
            }
            // a move takes its containers as they are; the definition's own words are a failover's
            if !moves {
                fit_stack(&d.stack, &mi, how == (For::Failover { empty_ok: true }), &mut f);
            }
            crate::stack::containers_of(on).map_err(one)?
        }
        _ => vec![on.name.clone()],
    };
    let (mut cpus, mut mem, mut running) = (0u64, 0u64, false);
    for n in &members {
        let made = raw("container", n)?;
        crate::ops::not_owned(ctx, &on.uri, &made.pointer("/Config/Labels").and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default()).map_err(|_| one(format!("{n} belongs to an AO family")))?;
        let image = raw("image", s(&made, "/Image"))?;
        let mut vols = BTreeMap::new();
        for m in made.get("Mounts").and_then(Value::as_array).into_iter().flatten().filter(|m| s(m, "/Type") == "volume") {
            let v = raw("volume", s(m, "/Name")).unwrap_or(Value::Null);
            vols.insert(s(m, "/Name").to_string(), v);
        }
        fit_container(&made, &image, &vols, &mi, how, kind == "stack", &mut f);
        for net in made.pointer("/NetworkSettings/Networks").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
            if net != "podman" && !d.networks.contains_key(&net) {
                if let Ok(v) = raw("network", &net) {
                    if !matches!(s(&v, "/driver"), "" | "bridge") {
                        f.notes.push(format!("the network {net} ({}) must be there on the next host", s(&v, "/driver")));
                    }
                    d.networks.insert(net, v);
                }
            }
        }
        let hc = |k: &str| made.pointer(&format!("/HostConfig/{k}")).and_then(Value::as_u64).unwrap_or(0);
        let c = if hc("NanoCpus") > 0 { hc("NanoCpus").div_ceil(1_000_000_000) } else if hc("CpuQuota") > 0 && hc("CpuPeriod") > 0 { hc("CpuQuota").div_ceil(hc("CpuPeriod")) } else { 0 };
        cpus += c;
        mem += hc("Memory") >> 20;
        running |= s(&made, "/State/Status") == "running";
        let reference = s(&made, "/ImageName").to_string();
        d.pulls.push(if f.copied_images.contains(&reference) { uri::full_reference(&reference) } else { pull_of(&made, &image) });
        d.volumes.extend(vols);
        d.containers.push(made);
        d.images.push(image);
    }
    if kind == "stack" && members.is_empty() && d.stack.get("down").and_then(Value::as_bool) != Some(true) {
        f.notes.push("none of its containers is there now".into());
    }
    if cpus == 0 && mem == 0 && !moves {
        f.notes.push("it has no CPU or memory limit: the workload manager keeps no room for it on the next host".into());
    }
    f.needs.sort();
    f.needs.dedup();
    d.starts_empty = f.starts_empty.clone();
    d.copied = f.copied.clone();
    d.copied_images = f.copied_images.clone();
    if !f.refused.is_empty() {
        return Err(f.refused);
    }
    let up = running || (kind == "stack" && d.stack.get("down").and_then(Value::as_bool) != Some(true));
    Ok((d, f, cpus, mem, up))
}

pub fn add_failover(ctx: &Ctx, g: &Given) -> Done {
    let t = need(g.target, "the container, pod or stack", "<engine-uri>/<name>, <engine-uri>/pod/<name>, <engine-uri>/stack/<name> — a node's Podman: podman+node://<node>/system/web")?.to_string();
    if let Some(o) = orchestrated(&t) {
        return Err(refuse(ctx, &t, &format!("its orchestrator ({o}) starts it again on another node by itself: vcft never starts a second copy — `aoex vcft status failover` shows it")));
    }
    allowed().map_err(|e| refuse(ctx, &t, &e))?;
    let p = text(g.priority);
    let p = if p.is_empty() { "0".to_string() } else { p };
    let prio: i64 = p.parse().ok().filter(|n| (-1000..=1000).contains(n)).ok_or_else(|| bad("priority", &p, "a number from -1000 to 1000"))?;
    let check = text(g.ready);
    if !check.is_empty() {
        vvft_failover::ready::parse(&check, "exec").map_err(|e| bad("ready", &check, &e))?;
    }
    let w = text(g.within);
    let w = if w.is_empty() { "10m".to_string() } else { w };
    let secs = fndn_prim::value::Duration::parse(&w).map_err(|e| bad("ready-within", &w, &e.to_string()))?.as_secs().max(1);
    let addr = address(&text(g.address)).map_err(|e| bad("address", &text(g.address), &e))?;
    let kind = kind_of(&t);
    let reg = registry()?;
    let on = crate::ops::resolve(&reg, Some(&t), kind)?;
    let Some((node, part)) = part_of(&on.entry.uri).filter(|(n, _)| *n == this_node()) else {
        return Err(refuse(ctx, &on.uri, "container failover is for the containers of the estate's nodes' own Podman (podman+node://<node>/system, podman+node://<node>/user?account=<account>), run on that node"));
    };
    dir().map_err(|e| refuse(ctx, &on.uri, &e))?;
    if crate::estate::node(&node).is_none() {
        return Err(refuse(ctx, &on.uri, "this node is not written in the estate store (`aoex vvft add node`)"));
    }
    let (def, fit, cpus, mem, running) = gather(ctx, kind, &on, &part, For::Failover { empty_ok: g.starts_empty }).map_err(|why| refuse(ctx, &on.uri, &why.join("; ")))?;
    let id = id_of(kind, &part, &on.name);
    let class = def.containers.first().map(|c| crate::classes::class_of(&on.entry, &c.pointer("/Config/Labels").and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default(), s(c, "/Name"), s(c, "/ImageName")).unwrap_or_default()).unwrap_or_default();
    if class == "infra" {
        return Err(refuse(ctx, &on.uri, "an infrastructure container (class infra) is AO's own: its own cluster keeps it (the login cluster, Ceph)"));
    }
    if ctx.dry {
        let mut lines = vec![format!("the estate would keep its definition: {} container(s), images by digest {}", def.containers.len(), def.pulls.join(", "))];
        lines.extend(fit.notes.iter().cloned());
        return crate::ops::preview(ctx, &on.engine, &on.uri, &[], if running { "running" } else { "not running" }, &format!("it would be started on another host when {node} fails (priority {prio}); {}", lines.join("; ")));
    }
    let file = keep(&id, &def).map_err(|e| sorry(ctx, &on.uri, &e))?;
    let rec = Workload { name: on.name.clone(), host: node.clone(), run: running, priority: prio, class: class.clone(), labels: def.containers.first().and_then(|c| serde_json::from_value(c.pointer("/Config/Labels")?.clone()).ok()).unwrap_or_default(), cpus, memory_mib: mem, needs: fit.needs.clone(), definition: file, ready: check.clone(), ready_secs: secs, kind: kind.into(), part: part.clone(), address: addr.clone(), starts_empty: fit.starts_empty.clone(), ..Workload::default() };
    change(&format!("{} {} fails over", kind, on.name), |st| {
        if let Some(o) = st.containers.get(&id).filter(|o| o.free || o.host != node) {
            return Err(format!("the estate has it on {}", if o.free { "no host (it waits)" } else { &o.host }));
        }
        let keep_state = st.containers.get(&id).cloned();
        st.containers.insert(id.clone(), Workload { start: keep_state.as_ref().is_some_and(|k| k.start), ..rec.clone() });
        Ok(())
    })
    .map_err(|e| refuse(ctx, &on.uri, &e))?;
    set_marked(&id, true);
    events::record_with(&ctx.command, &on.uri, "ok", &format!("fails over, priority {prio}"), json!({ "id": id }));
    let mut said = format!("it is started on another host when {node} fails — from its definition kept in the estate: its image by digest, its settings, its volumes on shared storage; its memory and open connections are lost");
    match addr.as_str() {
        "route" => said.push_str("; its clients find it by the route its proxy keeps: the event container-started names the host it runs on now"),
        _ => said.push_str("; its published ports are on the address of the host it runs on"),
    }
    if !fit.starts_empty.is_empty() {
        said.push_str(&format!("; these volumes start EMPTY on another host: {}", fit.starts_empty.join(", ")));
    }
    if check.is_empty() {
        said.push_str("; no check says whether it is recovered (--ready): it is only known to be started");
    }
    for n in &fit.notes {
        said.push_str(&format!("; {n}"));
    }
    if !watch_runs(&node) {
        said.push_str("; the container watch does not run on this node (`aoex vcft watch failovers`): a node's watch starts what it is given");
    }
    summary(&on.uri, &said);
    ctx.report(&json!({ "ok": true, "command": ctx.command, "target": on.uri, "id": id, "kind": kind, "priority": prio, "class": class, "cpus": cpus, "memory_mib": mem, "needs": fit.needs, "address": addr, "starts_empty": fit.starts_empty, "ready_check": check, "ready_within_seconds": secs, "notes": fit.notes, "images": def.pulls }), &format!("{}: {said}", on.uri));
    Ok(())
}

pub fn remove_failover(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = need(target, "the container, pod or stack", "<engine-uri>/<name>, <engine-uri>/pod/<name>, <engine-uri>/stack/<name>")?.to_string();
    let kind = kind_of(&t);
    let reg = registry()?;
    let on = crate::ops::resolve(&reg, Some(&t), kind)?;
    let Some((node, part)) = part_of(&on.entry.uri) else {
        return Err(refuse(ctx, &on.uri, "container failover is for the containers of the estate's nodes' own Podman"));
    };
    let id = id_of(kind, &part, &on.name);
    let st = read().map_err(|e| sorry(ctx, &on.uri, &e))?;
    let Some(r) = st.containers.get(&id) else {
        set_marked(&id, false);
        return Err(refuse(ctx, &on.uri, "it does not fail over"));
    };
    if r.free || r.host != node {
        return Err(refuse(ctx, &on.uri, &format!("the estate has it on {}: taken off here, this copy could start beside that one — remove it there", if r.free { "no host (it waits)" } else { &r.host })));
    }
    if ctx.dry {
        return crate::ops::preview(ctx, &on.engine, &on.uri, &[], "fails over", "it would stay down when its host fails");
    }
    change("removed", |st| Ok(st.containers.remove(&id).is_some())).map_err(|e| sorry(ctx, &on.uri, &e))?;
    set_marked(&id, false);
    events::record(&ctx.command, &on.uri, "ok", "fails over no more");
    summary(&on.uri, "it stays down when its host fails");
    ctx.report(&json!({ "ok": true, "command": ctx.command, "target": on.uri, "id": id }), &format!("{}: stays down when its host fails", on.uri));
    Ok(())
}

// ── list, status, verify ───────────────────────────────────────────────

/// The beat of a node's container watch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beat {
    pub node: String,
    pub seq: u64,
    pub at: String,
    /// the failover workloads that run there
    pub running: Vec<String>,
    /// it put its workloads down by itself (the host watch said so)
    pub down: bool,
}

fn beat_file(node: &str) -> Result<PathBuf, String> {
    Ok(own_dir()?.join("beats").join(format!("{node}.json")))
}

fn beat_of(node: &str) -> Option<Beat> {
    serde_json::from_str(&std::fs::read_to_string(beat_file(node).ok()?).ok()?).ok()
}

/// Does the node's container watch run (its beat moved within `after`)?
pub fn watch_runs(node: &str) -> bool {
    beat_file(node).is_ok_and(|f| vvft_failover::fresh(&f, after()))
}

/// What a container is doing, in one word (the words of VM failover).
fn word(st: &State, w: &Workload, running: &BTreeSet<String>, id: &str) -> &'static str {
    if w.free || st.host_state(&w.host) == HostState::Fenced {
        if w.run { "pending" } else { "off" }
    } else if st.host_state(&w.host) == HostState::Fencing {
        "unfenced"
    } else if w.start {
        "starting"
    } else if !w.recovering.is_empty() {
        "recovering"
    } else if running.contains(id) {
        "running"
    } else {
        "off"
    }
}

fn running_now() -> BTreeSet<String> {
    crate::estate::nodes().into_iter().filter(|n| watch_runs(&n.node)).filter_map(|n| beat_of(&n.node)).flat_map(|b| b.running).collect()
}

pub fn list_failovers(ctx: &Ctx) -> Done {
    let st = read().map_err(|e| sorry(ctx, "estate", &e))?;
    let running = running_now();
    let mut rows: Vec<Value> = st
        .containers
        .iter()
        .map(|(id, w)| json!({ "id": id, "kind": w.kind, "name": w.name, "host": if w.free { "" } else { &w.host }, "state": word(&st, w, &running, id), "priority": w.priority, "class": w.class, "address": w.address, "starts_empty": w.starts_empty, "from": w.from, "moved_why": w.moved_why, "reason": w.waits, "ready": w.ready, "uri": uri_of(&w.host, w) }))
        .collect();
    rows.sort_by_key(|r| (-r["priority"].as_i64().unwrap_or(0), r["name"].as_str().unwrap_or("").to_string()));
    let t = |r: &Value, k: &str| r[k].as_str().map(str::to_string).unwrap_or_else(|| r[k].to_string());
    let text = if rows.is_empty() { "no container fails over (`aoex vcft add failover --container <container>`)".into() } else { out::table(&["KIND", "NAME", "HOST", "STATE", "PRIORITY", "CLASS", "ADDRESS", "FROM", "WHY"], &rows.iter().map(|r| ["kind", "name", "host", "state", "priority", "class", "address", "from", "reason"].iter().map(|k| t(r, k)).collect()).collect::<Vec<_>>()) };
    summary("estate", &format!("{} failover container(s), pod(s) and stack(s)", rows.len()));
    ctx.report(&json!({ "failovers": rows }), &text);
    Ok(())
}

/// THE HOSTS AND THE CONTAINERS — and the orchestrators, which reschedule by
/// themselves. Whether the estate absorbs the loss of each host is the host
/// watch's question (`aoex vvft status failover`: VMs and containers together).
pub fn status_failover(ctx: &Ctx) -> Done {
    let st = read().map_err(|e| sorry(ctx, "estate", &e))?;
    let running = running_now();
    let mut rows = Vec::new();
    for n in crate::estate::nodes() {
        let mine: Vec<(&String, &Workload)> = st.containers_of(&n.node).filter(|(_, w)| w.run).collect();
        let h = st.hosts.get(&n.node);
        rows.push(json!({
            "host": n.node, "state": st.host_state(&n.node).word(), "since": h.map(|h| h.since.clone()), "evidence": h.map(|h| h.evidence.clone()),
            "container_watch": if watch_runs(&n.node) { "on" } else { "off" }, "down": beat_of(&n.node).is_some_and(|b| b.down),
            "containers": mine.len(), "running": mine.iter().filter(|(id, _)| running.contains(*id)).count(),
        }));
    }
    let orchestrators: Vec<Value> = registry()
        .map(|r| r.listed())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| orchestrated(&e.uri).map(|o| json!({ "platform": e.name, "uri": e.uri, "failover": "orchestrator", "by": o })))
        .collect();
    let waits = st.containers.iter().filter(|(id, w)| word(&st, w, &running, id) == "pending").count();
    let c = |v: &Value| match v {
        Value::Null => "-".to_string(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "yes".into() } else { "no".into() },
        o => o.to_string(),
    };
    let mut text = out::table(&["HOST", "STATE", "CONTAINER WATCH", "PUT DOWN", "CONTAINERS", "RUNNING"], &rows.iter().map(|r| ["host", "state", "container_watch", "down", "containers", "running"].iter().map(|k| c(&r[*k])).collect()).collect::<Vec<_>>());
    for o in &orchestrators {
        text.push_str(&format!("\n{} ({}): orchestrator — its orchestrator reschedules its containers; vcft never starts a second copy", c(&o["platform"]), c(&o["uri"])));
    }
    text.push_str(&format!("\n{} failover container(s), pod(s) and stack(s); {waits} wait now — whether the estate absorbs the loss of each host: `aoex vvft status failover`", st.containers.len()));
    summary("estate", &format!("{} failover container(s), {waits} waiting; {} orchestrator platform(s)", st.containers.len(), orchestrators.len()));
    ctx.report(&json!({ "hosts": rows, "containers": st.containers.len(), "pending": waits, "orchestrators": orchestrators, "after_seconds": after().as_secs() }), &text);
    Ok(())
}

/// THE GATE: may this failover workload start on this node now? `None` =
/// it does not fail over (it starts as any other).
pub fn gate_here(id: &str, labelled: bool) -> Option<decide::Gate> {
    if !labelled && !marked_here().contains(id) {
        return None;
    }
    Some(match read() {
        Ok(st) if st.containers.contains_key(id) => decide::gate(&st, id, &this_node()),
        Ok(_) if labelled => decide::Gate::Refused("the estate does not know this failover container: a copy left behind, or restored — delete it, or make it anew without the label ao.failover".into()),
        Ok(_) => return None,
        Err(e) => decide::Gate::Refused(format!("the estate's state is not read ({e}): a failover container starts only where the estate names its host")),
    })
}

/// `start container`, `restart`, `unpause`, `start pod`: the gate first.
pub fn may_start(ctx: &Ctx, on: &crate::ops::On, kind: &str, labels: &BTreeMap<String, String>) -> Done {
    let Some((_, part)) = part_of(&on.entry.uri) else { return Ok(()) };
    match gate_here(&id_of(kind, &part, &on.name), vvft_failover::marked(labels)) {
        Some(decide::Gate::Refused(why)) => Err(refuse(ctx, &on.uri, &format!("a failover {kind}: {why}"))),
        _ => Ok(()),
    }
}

/// `stop container` and `start container`: whether it is to run.
pub fn intend(on: &crate::ops::On, kind: &str, run: bool) {
    let Some((node, part)) = part_of(&on.entry.uri) else { return };
    let id = id_of(kind, &part, &on.name);
    if !marked_here().contains(&id) {
        return;
    }
    let r = change(if run { "started" } else { "stopped" }, |st| {
        if let Some(w) = st.containers.get_mut(&id).filter(|w| w.host == node) {
            w.run = run;
            w.start = w.start && run;
        }
        Ok(())
    });
    if let Err(e) = r {
        say(msgs::FAILOVER_WARN, &[("about", &on.uri), ("what", &format!("the estate was not told that it is to {}: {e}", if run { "run" } else { "stay down" }))]);
    }
}

pub fn verify_start(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = need(target, "the container, pod or stack", "<engine-uri>/<name>, <engine-uri>/pod/<name>, <engine-uri>/stack/<name>")?.to_string();
    let kind = kind_of(&t);
    let reg = registry()?;
    let on = crate::ops::resolve(&reg, Some(&t), kind)?;
    let Some((_, part)) = part_of(&on.entry.uri) else {
        return Err(refuse(ctx, &on.uri, "container failover is for the containers of the estate's nodes' own Podman"));
    };
    let id = id_of(kind, &part, &on.name);
    let a = match read() {
        Ok(st) if st.containers.contains_key(&id) => decide::gate(&st, &id, &this_node()),
        Ok(_) => decide::Gate::Allowed,
        Err(e) => decide::Gate::Refused(e),
    };
    let (ok, why) = match &a {
        decide::Gate::Allowed => (true, String::new()),
        decide::Gate::Refused(r) => (false, r.clone()),
    };
    let text = if ok { format!("it may start on {}", this_node()) } else { format!("it does not start on {}: {why}", this_node()) };
    summary(&on.uri, &text);
    ctx.report(&json!({ "target": on.uri, "id": id, "node": this_node(), "allowed": ok, "reason": why }), &format!("{}: {text}", on.uri));
    if ok {
        Ok(())
    } else {
        Err(1)
    }
}

// ── the node's container watch ─────────────────────────────────────────

fn tell(what: &str) {
    say(msgs::FAILOVER_WATCH, &[("node", &this_node()), ("what", what)]);
}

/// An alert through ntfr, as VM failover's (`vcft.failover.<kind>`).
fn alert(kind: &str, severity: &str, about: &str, text: &str, resolved: bool) {
    let mut n = fndn_prim::call::ntfr::Notice::new(format!("vcft.failover.{kind}"), severity, format!("container failover: {about}")).text(text).label("node", this_node()).dedup(format!("vcft.failover:{}:{about}", kind.split('-').next().unwrap_or(kind)));
    if resolved {
        n = n.action("resolve");
    }
    let _ = fndn_prim::call::ntfr::send_within(&n, Duration::from_secs(10));
}

/// WHAT HAPPENED TO A CONTAINER, under a name a program acts on (a proxy):
/// `container-started` (with `moved`: from, to, why), `container-recovered`,
/// `container-not-recovered` — in vcft's events and as ntfr's
/// `vcft.failover.<name>`.
fn tell_container(event: &str, id: &str, w: &Workload, severity: &str, text: &str, resolved: bool) {
    let me = this_node();
    let ok = if severity == "critical" { "failed" } else { "ok" };
    let moved = (!w.from.is_empty() && w.from != me).then(|| json!({ "from": w.from, "to": me, "why": w.moved_why }));
    events::record_with("watch failovers", &uri_of(&me, w), ok, text, json!({ "event": event, "id": id, "kind": w.kind, "host": me, "address": w.address, "moved": moved }));
    alert(event, severity, &w.name, text, resolved);
}

/// The engine of a part on this node.
fn engine_here(part: &str) -> Result<(Entry, Engine), String> {
    let uri = engine_uri(&this_node(), part);
    let reg = registry().map_err(|_| "the platform registry is not read".to_string())?;
    let n = crate::estate::node_engine(&uri).ok_or_else(|| format!("{uri}: not a node's engine"))?;
    let e = crate::ops::node_podman(&n).map_err(|_| format!("{uri} is not reached"))?;
    Ok((reg.entry(&uri), e))
}

/// The failover containers of an engine here: (name, running, labelled).
fn locals(e: &Engine) -> Result<Vec<(String, bool, bool)>, String> {
    Ok(e.containers().map_err(|x| x.message)?.into_iter().filter(|c| !c.infra).map(|c| (c.name.clone(), c.state == "running" || c.state == "paused", vvft_failover::marked(&c.labels))).collect())
}

/// Is the container `live` one of the stack's own, not another one that has
/// the name of `def`'s? By the mark of what brought it up (its compose
/// project, its systemd unit), where the definition carries one.
fn same_stack(def: &Value, live: &BTreeMap<String, String>) -> bool {
    ["com.docker.compose.project", "PODMAN_SYSTEMD_UNIT"].iter().all(|l| def.pointer("/Config/Labels").and_then(|m| m.get(*l)).and_then(Value::as_str).is_none_or(|v| live.get(*l).is_some_and(|x| x == v)))
}

/// Put a workload down here: stopped and removed (`remove`), or stopped.
/// `Ok` only when it is down: what the engine refused is the error, for
/// the estate counts on it that nothing of it runs here any more.
fn put_down(e: &Engine, w: &Workload, remove: bool) -> Result<usize, String> {
    let off = |stop: Vec<String>, rm: Vec<String>, there: &dyn Fn() -> bool| -> Result<(), String> {
        let stopped = e.call(&stop).map(|_| ()).map_err(|x| x.message);
        if remove {
            // a removal by force stops it too
            return e.call(&rm).map(|_| ()).or_else(|x| if there() { Err(x.message) } else { Ok(()) });
        }
        stopped.or_else(|x| if there() { Err(x) } else { Ok(()) })
    };
    if w.kind == "stack" {
        let def = definition(w)?;
        let mut errs = Vec::new();
        // systemd first: it would start its containers again
        if let Err(x) = crate::stack::stop_units(e, &def.stack, &w.name, false) {
            errs.push(x);
        }
        let mut n = 0;
        for d in &def.containers {
            let c = s(d, "/Name").trim_start_matches('/').to_string();
            if !e.container_exists(&c) || !e.container(&c).is_ok_and(|l| same_stack(d, &l.labels)) {
                continue;
            }
            match off(plan::stop(&c, 10), plan::rm(&c, true), &|| e.container_exists(&c)) {
                Ok(()) => n += 1,
                Err(x) => errs.push(format!("{c}: {x}")),
            }
        }
        if remove {
            if let Err(x) = crate::stack::stop_units(e, &def.stack, &w.name, true) {
                errs.push(x);
            }
        }
        return if errs.is_empty() { Ok(n) } else { Err(errs.join("; ")) };
    }
    if w.kind == "pod" {
        off(plan::pod_act("stop", &w.name), plan::pod_rm(&w.name, true), &|| e.pod(&w.name).map_or_else(|x| x.kind != vcft_podman::ErrorKind::NotFound, |_| true))?;
        return Ok(1);
    }
    off(plan::stop(&w.name, 10), plan::rm(&w.name, true), &|| e.container_exists(&w.name))?;
    Ok(1)
}

/// Is the workload running here?
fn runs_here(e: &Engine, w: &Workload, locals: &[(String, bool, bool)]) -> bool {
    match w.kind.as_str() {
        "container" => locals.iter().any(|(n, r, _)| *n == w.name && *r),
        "pod" => crate::update::raw(e, "pod", &w.name).is_ok_and(|p| s(&p, "/State") == "Running"),
        _ => definition(w).ok().is_some_and(|d| d.containers.iter().any(|c| locals.iter().any(|(n, r, _)| n == s(c, "/Name").trim_start_matches('/') && *r))),
    }
}

/// MAKE IT HERE from its definition — the volumes and networks it needs, its
/// images by digest, its containers as podman made them — and start it.
fn bring_up(ctx: &Ctx, entry: &Entry, e: &Engine, w: &Workload) -> Result<(), String> {
    let d = definition(w)?;
    // a copy of its own that is still here (the host returned): started as it is
    if w.kind == "container" && e.container_exists(&w.name) {
        return e.call(&plan::start(&w.name)).map(|_| ()).map_err(|x| x.message);
    }
    if w.kind == "pod" && crate::update::raw(e, "pod", &w.name).is_ok() {
        return e.call(&plan::pod_act("start", &w.name)).map(|_| ()).map_err(|x| x.message);
    }
    let mut made_here = Vec::new();
    let undo = |made: &[Vec<String>]| {
        for c in made.iter().rev() {
            let _ = e.call(c);
        }
    };
    // what a failover makes of networks and volumes stays (its next try finds it)
    networks_and_volumes(e, &d, "failover", &mut Vec::new())?;
    if w.kind == "stack" {
        return crate::stack::bring_up(ctx, entry, e, &w.name, &d.stack);
    }
    let labels = ["ao.failover=on".to_string(), format!("ao.failover.from={}", d.node)];
    make(ctx, entry, e, &w.kind, &w.name, &d, &labels, &mut made_here).inspect_err(|_| undo(&made_here))?;
    let started = match w.kind.as_str() {
        "pod" => e.call(&plan::pod_act("start", &w.name)).map(|_| ()),
        _ => e.call(&plan::start(&w.name)).map(|_| ()),
    };
    started.map_err(|x| {
        undo(&made_here);
        x.message
    })
}

/// ITS NETWORKS AND VOLUMES, where they are not: a shared volume with its
/// options, the others new (they start empty, or a move copies them).
/// `undo`: the calls that take back what was made.
pub fn networks_and_volumes(e: &Engine, d: &Definition, why: &str, undo: &mut Vec<Vec<String>>) -> Result<(), String> {
    for (n, v) in &d.networks {
        if e.call(&["network".into(), "exists".into(), n.clone()]).is_err() {
            let subnet = v.pointer("/subnets/0/subnet").and_then(Value::as_str).unwrap_or("");
            e.call(&plan::network_create(n, subnet, v.get("internal").and_then(Value::as_bool).unwrap_or(false), &[(format!("ao.{why}"), "made".into())])).map_err(|x| format!("the network {n}: {}", x.message))?;
            undo.push(plan::network_rm(n, false));
        }
    }
    for (n, v) in &d.volumes {
        if e.volume(n).is_ok() {
            continue;
        }
        let mut a = vec!["volume".to_string(), "create".into()];
        if !d.starts_empty.contains(n) && !d.copied.contains(n) {
            for (k, x) in v.get("Options").and_then(Value::as_object).into_iter().flatten() {
                a.push(format!("--opt={k}={}", x.as_str().unwrap_or("")));
            }
        }
        a.push(format!("--label=ao.{why}.volume={}", if d.copied.contains(n) { "copied" } else if d.starts_empty.contains(n) { "started-empty" } else { "shared" }));
        if d.copied.contains(n) {
            for (k, x) in v.get("Labels").and_then(Value::as_object).into_iter().flatten().filter(|(k, _)| !k.starts_with("ao.move.") && !k.starts_with("ao.failover.")) {
                a.push(format!("--label={k}={}", x.as_str().unwrap_or("")));
            }
        }
        a.push(n.clone());
        e.call(&a).map_err(|x| format!("the volume {n}: {}", x.message))?;
        undo.push(plan::volume_rm(n, false));
    }
    Ok(())
}

/// ITS CONTAINERS MADE from the definition, not started: the pod as it was
/// made, each image by digest (one copied with a move by its name), each
/// container as podman made it, with `labels` added.
#[allow(clippy::too_many_arguments)]
pub fn make(ctx: &Ctx, entry: &Entry, e: &Engine, kind: &str, name: &str, d: &Definition, labels: &[String], undo: &mut Vec<Vec<String>>) -> Result<(), String> {
    let pod_name = (kind == "pod").then(|| name.to_string());
    if let Some(p) = &pod_name {
        let mut wds = words(&d.pod);
        wds.retain(|x| x != "pod");
        wds.push("image".into());
        let m = recreate::read(&wds).map_err(|x| format!("the pod: {x}"))?;
        let mut a = vec!["pod".to_string(), "create".into(), "--name".into(), p.clone()];
        a.extend(labels.iter().filter(|l| l.starts_with("ao.failover=")).map(|l| format!("--label={l}")));
        a.extend(m.opts.into_iter().filter(|(n, _)| !matches!(n.as_str(), "name" | "replace" | "infra-name" | "pod-id-file") && (n != "label" || labels.is_empty())).map(|(n, v)| v.map(|v| format!("--{n}={v}")).unwrap_or(format!("--{n}"))));
        e.call(&a).map_err(|x| format!("the pod: {}", x.message))?;
        undo.push(plan::pod_rm(p, true));
    }
    for (i, made) in d.containers.iter().enumerate() {
        let pull = d.pulls.get(i).cloned().unwrap_or_default();
        let image = d.images.get(i).cloned().unwrap_or(Value::Null);
        if !e.image_exists(&pull) {
            let digest = pull.rsplit_once('@').map(|(_, x)| x).unwrap_or("");
            crate::image::pull_verified(ctx, entry, e, pull.split('@').next().unwrap_or(&pull), digest).map_err(|_| format!("the image {pull} is not to be had here"))?;
        }
        let m = recreate::read(&words(made))?;
        let mut now = made.clone();
        if let Some(p) = &pod_name {
            now["Pod"] = json!(p);
        }
        let name = s(made, "/Name").trim_start_matches('/').to_string();
        let change = Change { image: pull.clone(), labels: labels.to_vec(), ..Change::default() };
        let next = recreate::next(&m, &now, &image, &change, &name);
        crate::update::create(e, &next).map_err(|x| format!("{name}: {x}"))?;
        undo.push(plan::rm(&name, true));
    }
    Ok(())
}

/// Asked once: is it recovered? (`tcp:`, `http(s)://`, `exec:<command>` in its container)
fn ask(e: &Engine, w: &Workload) -> Result<(), String> {
    if let Some(r) = vvft_failover::ready::ask_net(&w.ready) {
        return r;
    }
    let cmd = w.ready.trim().strip_prefix("exec:").unwrap_or("").to_string();
    let ctr = if w.kind == "container" { w.name.clone() } else { definition(w).ok().and_then(|d| d.containers.first().map(|c| s(c, "/Name").trim_start_matches('/').to_string())).unwrap_or_default() };
    e.call(&["exec".into(), ctr, "/bin/sh".into(), "-c".into(), cmd.clone()]).map(|_| ()).map_err(|x| format!("`{cmd}`: {}", x.message))
}

/// What the watch remembers between its rounds.
#[derive(Default)]
struct Mem {
    tries: BTreeMap<String, u32>,
    said: BTreeMap<String, String>,
    checks: Arc<Mutex<BTreeSet<String>>>,
    failed_seen: BTreeSet<String>,
}

impl Mem {
    fn once(&mut self, about: &str, what: &str) -> bool {
        self.said.insert(about.into(), what.into()).as_deref() != Some(what)
    }
}

/// The parts of this node the state has workloads of.
fn parts(st: &State, me: &str) -> BTreeSet<String> {
    st.containers.values().filter(|w| w.host == me || w.from == me || marked_here().iter().any(|m| m.split('/').nth(1) == Some(w.part.as_str()))).map(|w| w.part.clone()).collect()
}

/// A workload that had to go down and did not: said and alerted, once per reason.
fn not_down(about: &str, what: &str) {
    static SAID: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    if SAID.lock().unwrap_or_else(|p| p.into_inner()).insert(about.into(), what.into()).as_deref() != Some(what) {
        tell(what);
        alert("double", "critical", about, what, false);
    }
}

/// EVERY FAILOVER WORKLOAD HERE GOES DOWN (the host watch put this node's
/// down, or this host is fenced) — remembered, to start again once the
/// estate lets this node in.
fn stop_own(st: Option<&State>, why: &str) {
    let me = this_node();
    let Some(st) = st else { return };
    let mut l = std::fs::read_to_string(stopped_file()).unwrap_or_default();
    let mut n = 0;
    for part in parts(st, &me) {
        let (e, loc) = match engine_here(&part).and_then(|(_, e)| locals(&e).map(|l| (e, l))) {
            Ok(x) => x,
            Err(x) => {
                not_down(&format!("engine {part}"), &format!("what runs on its engine {part} is NOT put down ({why}): {x}"));
                continue;
            }
        };
        for (id, w) in st.containers.iter().filter(|(_, w)| w.part == part && runs_here(&e, w, &loc)) {
            match put_down(&e, w, false) {
                Ok(_) => {
                    l.push_str(&format!("{id}\n"));
                    n += 1;
                }
                Err(x) => not_down(id, &format!("the {} {} is NOT put down ({why}), it may run on another host too: {x}", w.kind, w.name)),
            }
        }
    }
    if n > 0 {
        let f = stopped_file();
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = fndn_prim::durable::atomic_write(&f, l.as_bytes(), 0o640);
        tell(&format!("{n} failover workload(s) put down: {why}"));
    }
}

/// ONE ROUND of the node's container watch.
fn round(ctx: &Ctx, seq: u64, mem: &mut Mem) -> Result<(), String> {
    let me = this_node();
    let down = down_file().exists();
    // the state; a store that only hangs stops nothing
    let st = read();
    let running: Vec<String> = match &st {
        Ok(st) => st.containers.iter().filter(|(_, w)| w.host == me && engine_here(&w.part).ok().is_some_and(|(_, e)| locals(&e).is_ok_and(|l| runs_here(&e, w, &l)))).map(|(id, _)| id.clone()).collect(),
        Err(_) => vec![],
    };
    if let Ok(f) = beat_file(&me) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let b = Beat { node: me.clone(), seq, at: events::now(), running, down };
        let tmp = f.with_file_name(format!(".{me}.{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(&b).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    let st = st?;
    // THE HOST WATCH PUT THIS NODE'S WORKLOADS DOWN (it does not hear the
    // majority, or this host was fenced): the containers go down too
    if down {
        stop_own(Some(&st), "the host watch put this node's failover workloads down");
        return Ok(());
    }
    match st.host_state(&me) {
        HostState::Fenced => {
            stop_own(Some(&st), "this host is fenced");
            return Ok(());
        }
        HostState::Fencing => return Ok(()),
        HostState::In => {}
    }
    // the majority is back and this node is in: what was put down here starts again
    if let Ok(l) = std::fs::read_to_string(stopped_file()) {
        change("the host watch let this node in again", |s| {
            for (_, w) in s.containers.iter_mut().filter(|(id, w)| l.lines().any(|x| x.trim() == *id) && w.host == me && !w.free && w.run) {
                w.start = true;
            }
            Ok(())
        })?;
        let _ = std::fs::remove_file(stopped_file());
    }
    // what failed with its host is said once
    for (id, w) in st.containers.iter().filter(|(_, w)| !w.failed_at.is_empty()) {
        if mem.failed_seen.insert(format!("{id} {}", w.failed_at)) && mem.once(&format!("failed {id}"), &w.failed_at) {
            tell(&format!("the {} {} failed with its host {} at {}: it is started where the host watch places it", w.kind, w.name, w.host, w.failed_at));
        }
    }
    for part in parts(&st, &me) {
        let (entry, e) = match engine_here(&part) {
            Ok(x) => x,
            Err(why) => {
                if mem.once(&format!("engine {part}"), &why) {
                    tell(&why);
                }
                continue;
            }
        };
        let loc = match locals(&e) {
            Ok(l) => l,
            // one engine that does not answer keeps no other from its round
            Err(why) => {
                if mem.once(&format!("engine {part}"), &why) {
                    tell(&format!("the engine {part} does not answer: {why}"));
                }
                continue;
            }
        };
        mem.said.remove(&format!("engine {part}"));
        // A COPY THAT IS ANOTHER HOST'S: put down and removed at once (a
        // planned move brings one here: `to`)
        for (id, w) in st.containers.iter().filter(|(_, w)| w.part == part && (w.free || (w.host != me && w.to != me))) {
            let here = match w.kind.as_str() {
                "container" => loc.iter().any(|(n, _, _)| *n == w.name),
                _ => runs_here(&e, w, &loc),
            };
            if !here {
                continue;
            }
            let ran = runs_here(&e, w, &loc);
            match put_down(&e, w, true) {
                Ok(_) if ran => {
                    tell(&format!("the {} {} ran here although the estate has it on {}: it is stopped and removed", w.kind, w.name, if w.free { "no host" } else { &w.host }));
                    alert("double", "critical", &w.name, &format!("the {} {} ran on {me} too, while the estate has it on {}: it is stopped and removed here; its data must be checked", w.kind, w.name, w.host), false);
                    events::record_with("watch failovers", &uri_of(&me, w), "ok", "a copy that is another host's: stopped and removed", json!({ "event": "container-put-down", "id": id }));
                }
                Ok(_) => {}
                Err(why) => tell(&format!("the {} {} is another host's and is not removed here: {why}", w.kind, w.name)),
            }
        }
        // WHAT THE ESTATE WANTS HERE STARTS
        for (id, w) in st.containers_of(&me).filter(|(_, w)| w.part == part && w.start && w.run) {
            let r = if runs_here(&e, w, &loc) { Ok(()) } else { bring_up(ctx, &entry, &e, w) };
            match r {
                Ok(()) => {
                    mem.tries.remove(id);
                    let was = change("started", |s| {
                        Ok(s.containers.get_mut(id).filter(|x| x.host == me).map(|x| {
                            x.start = false;
                            x.waits.clear();
                            x.not_on.clear();
                            if !x.ready.is_empty() {
                                x.recovering = events::now();
                            }
                            std::mem::take(&mut x.failed_at)
                        }))
                    })?;
                    set_marked(id, true);
                    let after = was.filter(|w| !w.is_empty()).map(|t| format!(" (its host was fenced at {t})")).unwrap_or_default();
                    let moved = if !w.from.is_empty() && w.from != me { format!(", moved from {} ({})", w.from, w.moved_why) } else { String::new() };
                    tell(&format!("the {} {} is started here{after}{moved}", w.kind, w.name));
                    let checked = if w.ready.is_empty() { "it has no check that says whether it is recovered" } else { "its check says when it is recovered" };
                    tell_container("container-started", id, w, "info", &format!("the {} {} is started on {me}{after}{moved}; {checked}", w.kind, w.name), w.ready.is_empty());
                }
                Err(why) => {
                    let n = mem.tries.entry(id.clone()).or_default();
                    *n += 1;
                    tell(&format!("the {} {} does not start here (try {n}): {why}", w.kind, w.name));
                    if *n >= 3 {
                        mem.tries.remove(id);
                        // another host takes it only when nothing of it is left here: a start
                        // that was not answered in time may still end
                        if let Err(x) = put_down(&e, w, true) {
                            not_down(id, &format!("the {} {} does not start on {me} and is NOT put down there: it is given to no other host: {x}", w.kind, w.name));
                            continue;
                        }
                        change("not started", |s| {
                            decide::give_back(s, id, &me, &why);
                            Ok(())
                        })?;
                        alert("container", "critical", &w.name, &format!("the {} {} does not start on {me}: {why}", w.kind, w.name), false);
                    }
                }
            }
        }
        // STARTED IS NOT RECOVERED
        for (id, w) in st.containers_of(&me).filter(|(_, w)| w.part == part && !w.recovering.is_empty() && !w.start) {
            let key = format!("{id} {}", w.recovering);
            if mem.checks.lock().unwrap_or_else(|p| p.into_inner()).insert(key.clone()) {
                let (e, id, w, me, checks) = (e.clone(), id.clone(), w.clone(), me.clone(), mem.checks.clone());
                std::thread::spawn(move || {
                    let done = vvft_failover::ready::wait(&|| ask(&e, &w), Duration::from_secs(w.ready_secs.max(1)));
                    let what = match &done {
                        Ok(t) => format!("the {} {} is recovered on {me}: its check answered {:.1} s after the start", w.kind, w.name, t.as_secs_f64()),
                        Err(x) => format!("the {} {} is started on {me}, but NOT recovered within {} s: {x}", w.kind, w.name, w.ready_secs),
                    };
                    tell(&what);
                    tell_container(if done.is_ok() { "container-recovered" } else { "container-not-recovered" }, &id, &w, if done.is_ok() { "info" } else { "critical" }, &what, done.is_ok());
                    let r = change("its check ended", |s| {
                        if let Some(x) = s.containers.get_mut(&id).filter(|x| x.recovering == w.recovering) {
                            x.recovering.clear();
                            x.waits = if done.is_ok() { String::new() } else { what.clone() };
                        }
                        Ok(())
                    });
                    if let Err(x) = r {
                        tell(&x);
                        checks.lock().unwrap_or_else(|p| p.into_inner()).remove(&key);
                    }
                });
            }
        }
    }
    Ok(())
}

/// The workload an id of this node's own list names.
fn of_id(id: &str) -> Option<Workload> {
    let mut p = id.splitn(3, '/');
    let (kind, part, name) = (p.next()?, p.next()?, p.next()?);
    (!name.is_empty()).then(|| Workload { kind: kind.into(), part: part.into(), name: name.into(), ..Workload::default() })
}

/// How a workload is held still, and goes on: a container and a pod by one
/// call, a stack by its containers.
fn held_still(w: &Workload, d: Option<&Definition>) -> Vec<[Vec<String>; 2]> {
    match w.kind.as_str() {
        "container" => vec![[plan::pause(&w.name), plan::unpause(&w.name)]],
        "pod" => vec![[plan::pod_act("pause", &w.name), plan::pod_act("unpause", &w.name)]],
        _ => d.map(|d| d.containers.iter().map(|c| s(c, "/Name").trim_start_matches('/').to_string()).map(|n| [plan::pause(&n), plan::unpause(&n)]).collect()).unwrap_or_default(),
    }
}

/// A HOST THAT STOOD STILL may have been fenced meanwhile and its containers
/// started elsewhere: they are paused at once, until the store says where
/// this host stands (the host watch does the same for its VMs).
fn guard(after: Duration) {
    let me = this_node();
    loop {
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(250));
        let still = t.elapsed();
        if still <= after / 2 {
            continue;
        }
        let Ok(d) = dir() else { continue };
        let st = vvft_failover::read_at(&d);
        // the store does not answer either: what this node itself wrote down as failing over
        let mine: Vec<Workload> = match &st {
            Ok(st) => st.containers.values().filter(|w| w.host == me).cloned().collect(),
            Err(_) => marked_here().iter().filter_map(|id| of_id(id)).collect(),
        };
        let mut ours: Vec<(Engine, [Vec<String>; 2])> = Vec::new();
        for w in &mine {
            let Ok((_, e)) = engine_here(&w.part) else { continue };
            for c in held_still(w, definition(w).ok().as_ref()) {
                // one that was paused before stays so: it is not among those that go on
                if e.call(&c[0]).is_ok() {
                    ours.push((e.clone(), c));
                }
            }
        }
        tell(&format!("this host stood still for {} s: {} failover container(s), pod(s) and stack(s) are paused until the store says where they run", still.as_secs(), mine.len()));
        loop {
            match vvft_failover::standing(&me, &d) {
                Standing::In => {
                    for (e, c) in &ours {
                        if let Err(x) = e.call(&c[1]) {
                            tell(&format!("{} is still paused: {}", c[1].last().map(String::as_str).unwrap_or(""), x.message));
                        }
                    }
                    break;
                }
                Standing::Fenced => {
                    let now = st.as_ref().ok().cloned().or_else(|| vvft_failover::read_at(&d).ok());
                    stop_own(now.as_ref(), "this host was fenced");
                    break;
                }
                Standing::Unknown => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    }
}

/// `watch failovers`: the standing command, one on every node.
pub fn watch_failovers(ctx: &Ctx) -> Done {
    allowed().map_err(|e| refuse(ctx, &this_node(), &e))?;
    one_for_all().map_err(|e| refuse(ctx, &this_node(), &e))?;
    let me = this_node();
    if crate::estate::node(&me).is_none() {
        return Err(refuse(ctx, &me, "this node is not written in the estate store (`aoex vvft add node`)"));
    }
    let after = after();
    let tick = (after / 15).clamp(Duration::from_millis(500), Duration::from_secs(5));
    // a test's own number of rounds; none = for good
    let rounds: Option<u64> = std::env::var("AO_VCFT_FAILOVER_ROUNDS").ok().and_then(|n| n.parse().ok());
    if rounds.is_none() {
        std::thread::spawn(move || guard(after));
    }
    tell("watching: the failover containers the estate gives this node start here; a copy that is another host's goes down; the host watch (aoex vvft watch hosts) declares, fences and places");
    let mut mem = Mem::default();
    let mut seq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(1);
    let mut n = 0u64;
    loop {
        seq += 1;
        n += 1;
        match round(ctx, seq, &mut mem) {
            Ok(()) => {
                mem.said.remove("round");
            }
            Err(e) => {
                if mem.once("round", &e) {
                    tell(&e);
                }
            }
        }
        if rounds.is_some_and(|r| n >= r) {
            // the checks under way end before a test's watch does
            let end = Instant::now() + Duration::from_secs(30);
            while Instant::now() < end && !mem.checks.lock().unwrap_or_else(|p| p.into_inner()).is_empty() && std::env::var("AO_VCFT_FAILOVER_WAIT_CHECKS").is_ok() {
                std::thread::sleep(Duration::from_millis(200));
            }
            return Ok(());
        }
        std::thread::sleep(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "22 1 8:1 / / rw - xfs /dev/sda1 rw\n40 22 0:50 / /mnt/cephfs rw - ceph 10.0.0.1:/ rw\n";

    fn made(extra: Value) -> Value {
        let mut v = json!({
            "Name": "web", "ImageName": "docker.io/library/nginx:1.27", "Image": "abc",
            "Config": { "CreateCommand": ["podman", "run", "-d", "--name", "web", "docker.io/library/nginx:1.27"], "Labels": {} },
            "HostConfig": { "RestartPolicy": { "Name": "no" } }, "Mounts": [], "State": { "Status": "running" }
        });
        if let (Some(o), Value::Object(x)) = (v.as_object_mut(), extra) {
            o.extend(x);
        }
        v
    }
    fn image() -> Value {
        json!({ "RepoDigests": ["docker.io/library/nginx@sha256:1111111111111111111111111111111111111111111111111111111111111111"] })
    }

    // tests: watch failovers
    #[test]
    fn a_host_that_stood_still_holds_pods_and_stacks_too() {
        let w = |id: &str| of_id(id).unwrap();
        assert_eq!(held_still(&w("container/system/web"), None), vec![[plan::pause("web"), plan::unpause("web")]]);
        assert_eq!(held_still(&w("pod/system/shop"), None), vec![[vec!["pod".to_string(), "pause".into(), "shop".into()], vec!["pod".to_string(), "unpause".into(), "shop".into()]]]);
        let d = Definition { containers: vec![json!({ "Name": "/shop-db-1" }), json!({ "Name": "shop-web-1" })], ..Definition::default() };
        assert_eq!(held_still(&w("stack/user/shop"), Some(&d)).iter().map(|c| c[0].last().unwrap().as_str()).collect::<Vec<_>>(), ["shop-db-1", "shop-web-1"]);
        assert!(of_id("container/system").is_none() && of_id("").is_none());
        // a container of the name that another project made is not the stack's
        let def = json!({ "Config": { "Labels": { "com.docker.compose.project": "shop" } } });
        assert!(same_stack(&def, &BTreeMap::from([("com.docker.compose.project".to_string(), "shop".to_string())])));
        assert!(!same_stack(&def, &BTreeMap::new()) && !same_stack(&def, &BTreeMap::from([("com.docker.compose.project".to_string(), "other".to_string())])));
        assert!(same_stack(&json!({}), &BTreeMap::new()), "a pod's containers carry no mark");
    }

    // tests: watch failovers
    #[test]
    fn a_workload_that_does_not_go_down_is_never_reported_as_down() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        // an engine on which nothing can be stopped or removed, and everything is there
        let p = d.path().join("podman");
        std::fs::write(&p, "#!/bin/sh\ncase \"$*\" in *exists*) exit 0 ;; *'pod inspect'*) echo '[{\"Id\":\"p1\",\"Name\":\"shop\",\"State\":\"Running\",\"Containers\":[]}]' ;; *) echo 'Error: device or resource busy' >&2; exit 125 ;; esac\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tools = vcft_podman::Tools { podman: p, ..crate::ops::tools() };
        let e = Engine::new("podman:///user", tools).unwrap();
        for id in ["container/user/web", "pod/user/shop"] {
            for remove in [true, false] {
                assert!(put_down(&e, &of_id(id).unwrap(), remove).unwrap_err().contains("busy"), "{id} {remove}");
            }
        }
        // a stack whose definition cannot be read is not down either
        assert!(put_down(&e, &of_id("stack/user/shop").unwrap(), true).is_err());
    }

    // tests: add failover
    #[test]
    fn a_container_from_a_registry_with_its_data_on_shared_storage_may_fail_over() {
        let mut f = Fit::default();
        let m = made(json!({ "Mounts": [{ "Type": "bind", "Source": "/mnt/cephfs/web", "Destination": "/data" }, { "Type": "volume", "Name": "nfsdata", "Destination": "/srv" }] }));
        let vols = BTreeMap::from([("nfsdata".to_string(), json!({ "Driver": "local", "Options": { "type": "nfs", "device": ":/export" } }))]);
        fit_container(&m, &image(), &vols, MOUNTS, For::Failover { empty_ok: false }, false, &mut f);
        assert!(f.refused.is_empty(), "{:?}", f.refused);
        assert_eq!(f.needs, ["fs./mnt/cephfs"]);
        assert_eq!(pull_of(&m, &image()), "docker.io/library/nginx@sha256:1111111111111111111111111111111111111111111111111111111111111111", "pulled by its digest");
    }

    #[test]
    fn what_cannot_fail_over_is_refused_each_reason_by_name() {
        let mut f = Fit::default();
        let m = made(json!({
            "ImageName": "localhost/mine:1",
            "HostConfig": { "RestartPolicy": { "Name": "always" }, "Devices": [{ "PathOnHost": "/dev/kvm" }] },
            "Mounts": [{ "Type": "bind", "Source": "/srv/local", "Destination": "/d" }, { "Type": "volume", "Name": "data", "Destination": "/v" }],
        }));
        let mut m = m;
        m["Config"]["Labels"] = json!({ "PODMAN_SYSTEMD_UNIT": "web.service" });
        fit_container(&m, &json!({ "RepoDigests": [] }), &BTreeMap::new(), MOUNTS, For::Failover { empty_ok: false }, false, &mut f);
        let all = f.refused.join("\n");
        for w in ["restart policy is always", "systemd starts it", "a device of this host", "/srv/local is on this host's disk", "the volume data is on this host's disk", "on this host only"] {
            assert!(all.contains(w), "{w}: {all}");
        }
    }

    #[test]
    fn a_local_volume_starts_empty_only_when_that_is_said() {
        let mut f = Fit::default();
        let m = made(json!({ "Mounts": [{ "Type": "volume", "Name": "cache", "Destination": "/c" }] }));
        fit_container(&m, &image(), &BTreeMap::from([("cache".to_string(), json!({ "Driver": "local", "Options": {} }))]), MOUNTS, For::Failover { empty_ok: true }, false, &mut f);
        assert!(f.refused.is_empty() && f.starts_empty == ["cache"], "{f:?}");
    }

    #[test]
    fn a_stack_that_systemd_or_podman_would_start_at_a_boot_is_refused() {
        let mut f = Fit::default();
        fit_stack(&json!({ "kind": "quadlet", "files": { "web.container": "[Container]\nImage=docker.io/library/nginx:1\nVolume=/mnt/cephfs/w:/w\n[Install]\nWantedBy=default.target\n" } }), MOUNTS, false, &mut f);
        assert!(f.refused.len() == 1 && f.refused[0].contains("[Install]"), "{f:?}");
        assert_eq!(f.needs, ["fs./mnt/cephfs"]);
        let mut f = Fit::default();
        fit_stack(&json!({ "kind": "compose", "compose": { "services": [{ "name": "db", "image": "docker.io/library/postgres:16", "restart": "unless-stopped", "options": ["--volume=/srv/pg:/var/lib/postgresql/data"] }], "volumes": [] } }), MOUNTS, false, &mut f);
        assert_eq!(f.refused.len(), 2, "{f:?}");
        let mut f = Fit::default();
        fit_stack(&json!({ "kind": "kube", "files": { "kube.yaml": "apiVersion: v1\nkind: Pod\nspec:\n  containers:\n  - image: docker.io/library/nginx:1\n" } }), MOUNTS, false, &mut f);
        assert!(f.refused[0].contains("restartPolicy is Always"), "{f:?}");
        let mut f = Fit::default();
        fit_stack(&json!({ "kind": "kube", "files": { "kube.yaml": "apiVersion: v1\nkind: Pod\nspec:\n  restartPolicy: OnFailure\n  containers:\n  - image: docker.io/library/nginx:1\n" } }), MOUNTS, false, &mut f);
        assert!(f.refused.is_empty(), "{f:?}");
    }

    // tests: add failover, remove failover
    #[test]
    fn a_workload_has_one_name_in_the_estate_whatever_its_node() {
        assert_eq!(kind_of("podman+node://ao01/system/pod/app"), "pod");
        assert_eq!(kind_of("podman+node://ao01/user?account=aoadm/stack/shop"), "stack");
        assert_eq!(kind_of("podman+node://ao01/system/web"), "container");
        assert_eq!(kind_of("podman:///user/stack/shop"), "stack");
        assert_eq!(id_of("container", "system", "web"), "container/system/web");
        let w = Workload { name: "app".into(), kind: "pod".into(), part: "system".into(), ..Workload::default() };
        assert_eq!(uri_of("ao02", &w), "podman+node://ao02/system/pod/app");
        assert_eq!(part_of("podman+node://ao02/user?account=aoadm"), Some(("ao02".into(), "user?account=aoadm".into())));
    }

    #[test]
    fn an_orchestrators_container_is_never_doubled_and_a_floating_address_is_not_built() {
        assert!(orchestrated("kubernetes://api.k8s:6443/shop/web").is_some());
        assert!(orchestrated("openshift://api:6443").is_some());
        assert!(orchestrated("podman+node://ao01/system/web").is_none());
        assert_eq!(address("").unwrap(), "host");
        assert_eq!(address("route").unwrap(), "route");
        assert!(address("floating:10.0.0.9").is_err());
    }

    fn state_with(id: &str, w: Workload) -> State {
        let mut st = State::default();
        st.containers.insert(id.into(), w);
        st
    }

    // tests: list failovers, status failover
    #[test]
    fn the_word_of_a_container_says_what_the_estate_has_it_do() {
        let id = "container/system/web";
        let on = |f: &dyn Fn(&mut Workload)| {
            let mut w = Workload { name: "web".into(), kind: "container".into(), part: "system".into(), host: "ao01".into(), run: true, ..Workload::default() };
            f(&mut w);
            w
        };
        let none = BTreeSet::new();
        let runs: BTreeSet<String> = [id.to_string()].into();
        let w = on(&|_| {});
        let st = state_with(id, w.clone());
        assert_eq!(word(&st, &w, &runs, id), "running");
        assert_eq!(word(&st, &w, &none, id), "off", "no watch says it runs");
        let w = on(&|w| w.start = true);
        assert_eq!(word(&state_with(id, w.clone()), &w, &none, id), "starting");
        let w = on(&|w| w.free = true);
        assert_eq!(word(&state_with(id, w.clone()), &w, &runs, id), "pending", "it waits for a host");
        let w = on(&|w| {
            w.free = true;
            w.run = false;
        });
        assert_eq!(word(&state_with(id, w.clone()), &w, &none, id), "off", "stopped by hand, it waits for nothing");
    }

    // tests: verify start
    #[test]
    fn the_gate_lets_a_failover_container_start_only_on_the_host_the_state_names() {
        let id = "container/system/web";
        let st = state_with(id, Workload { name: "web".into(), kind: "container".into(), part: "system".into(), host: "ao01".into(), run: true, ..Workload::default() });
        assert_eq!(decide::gate(&st, id, "ao01"), decide::Gate::Allowed);
        match decide::gate(&st, id, "ao02") {
            decide::Gate::Refused(why) => assert!(why.contains("it runs on ao01"), "{why}"),
            g => panic!("a second copy would start: {g:?}"),
        }
        match decide::gate(&st, "container/system/other", "ao01") {
            decide::Gate::Refused(why) => assert!(why.contains("does not know"), "{why}"),
            g => panic!("an unknown workload passed: {g:?}"),
        }
    }

    // tests: watch failovers
    #[test]
    fn the_watch_says_a_thing_once_and_again_when_it_changes_and_its_beat_reads_back() {
        let mut m = Mem::default();
        assert!(m.once("container/system/web", "waits: no room"));
        assert!(!m.once("container/system/web", "waits: no room"));
        assert!(m.once("container/system/web", "started on ao02"));
        assert!(m.once("container/system/db", "waits: no room"), "each workload has its own word");
        let b = Beat { node: "ao01".into(), seq: 7, at: "2026-12-06T12:00:00Z".into(), running: vec!["container/system/web".into()], down: true };
        let back: Beat = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, b);
        let old: Beat = serde_json::from_str(r#"{"node":"ao01","seq":1}"#).unwrap();
        assert!(!old.down && old.running.is_empty(), "a beat without the new fields reads as not down");
    }
}
