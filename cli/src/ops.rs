//! THE SHARED STEPS of vcft's operations — the call's context, an object
//! resolved to its engine, the engines read in parallel, a change previewed
//! or run and recorded — and the engines, events, volumes, networks and
//! pods. Everything is read live from the engines; an engine that does not
//! answer is named with its reason, a provider without a client is named as
//! not built — nothing is ever made up.

use std::collections::BTreeMap;

use vcft_lib_core::{self as core, providers::Provider, surface::FAMILY};
use vcft_podman::{self as pm, uri, Engine, ErrorKind, Tools};
use serde_json::{json, Value};

use crate::registry::{self, Entry, Registry};
use crate::{events, msgs, out};

/// How a command ended: done, or the exit code after its message was said.
pub type Done = Result<(), u8>;

/// What every command knows of its call.
pub struct Ctx {
    /// text | json
    pub output: String,
    /// `--dry-run`
    pub dry: bool,
    /// the verb-first command (`start container`)
    pub command: String,
}

impl Ctx {
    pub fn json(&self) -> bool {
        self.output == "json"
    }
    pub fn report(&self, v: &Value, text: &str) {
        core::report(&self.output, v, text);
    }
}

pub fn say(n: u16, params: &[(&str, &str)]) {
    core::msg(&FAMILY, n, params);
}

/// The tools of the Podman provider (the settings vcft.podman.*).
pub fn tools() -> Tools {
    let get = |k: &str, d: &str| core::setting(&FAMILY, k).filter(|v| !v.trim().is_empty()).unwrap_or_else(|| d.to_string());
    let secs = |k: &str, d: u64, max: u64| std::time::Duration::from_secs(get(k, &d.to_string()).trim().parse::<u64>().unwrap_or(d).clamp(1, max));
    Tools { podman: get("vcft.podman.binary", "podman").into(), timeout: secs("vcft.podman.timeout", 60, 3600), long_timeout: secs("vcft.podman.pull-timeout", 1800, 86_400) }
}

/// A directory setting under $AO_DATA (when relative).
pub fn data_dir(key: &str, default: &str) -> std::path::PathBuf {
    let v = core::setting(&FAMILY, key).filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.into());
    let p = std::path::PathBuf::from(v.trim());
    if p.is_absolute() {
        p
    } else {
        command_spec::access_token::ao_data_here().join(p)
    }
}

/// The registry, or exit 1 with the reason.
pub fn registry() -> Result<Registry, u8> {
    registry::load().map_err(|e| {
        say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", &e)]);
        1
    })
}

/// A value given, or exit 1 naming its flag and what it must be.
pub fn need<'a>(target: Option<&'a String>, what: &str, hint: &str) -> Result<&'a str, u8> {
    match target.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        Some(t) => Ok(t),
        None if what.starts_with("--") => {
            say(msgs::NEEDED, &[("what", what), ("hint", hint)]);
            Err(1)
        }
        None => {
            say(msgs::NEEDED, &[("what", &format!("{} ({what})", flag_of_what(what))), ("hint", hint)]);
            Err(1)
        }
    }
}

/// The flag that names a value, by what it is (`need`'s words).
fn flag_of_what(what: &str) -> String {
    let w = what.to_ascii_lowercase();
    let flag = if w.contains("container, pod or stack") {
        "--container, --pod or --stack"
    } else if w.contains("copied to") {
        "--target"
    } else if w.contains("source") && !w.contains("images' source") && !w.contains("rule's source") || w.contains("archive") || w.contains("image copied") {
        "--source"
    } else if w.contains("name") || w.contains("snapshot") {
        "--name"
    } else {
        return ["container", "pod", "stack", "workload", "engine", "platform", "registry", "repository", "volume", "network", "node", "image"].iter().find(|k| w.contains(*k)).map(|k| format!("--{k}")).unwrap_or_else(|| "--container".into());
    };
    flag.to_string()
}

/// The flag of a command's object as a call writes it (`--container`, `--engine` …).
pub fn object_flag(command: &str) -> String {
    format!("--{}", vcft_lib_core::objects(&vcft_lib_core::surface::FAMILY, command).first().copied().unwrap_or("container"))
}

/// The refusal for a provider without a client: exit 2, as a command not built yet.
pub fn not_built(e: &Entry, p: &Provider) -> u8 {
    say(msgs::NOT_BUILT_PROVIDER, &[("engine", &e.uri), ("provider", p.title), ("phase", core::phase_name(p.phase).0)]);
    2
}

/// An engine as vcft reaches it.
pub enum Eng {
    Podman(Entry, Engine),
    /// reached over its API (Docker Engine, Proxmox LXC): `crate::platform`
    Api(Entry, &'static Provider),
    /// one of the engines beside Podman (crate::engines has its client)
    Other(Entry, &'static Provider),
    /// a Kubernetes platform (cli/src/kube.rs reaches it over its API)
    /// an orchestrator's platform (Kubernetes, a swarm, Nomad): its own client reads it
    Kube(Entry),
    /// a sandboxed, Wasm, HPC or non-Linux engine: `crate::types` has its client
    Typed(Entry),
    NotBuilt(Entry, &'static Provider),
}

impl Eng {
    pub fn entry(&self) -> &Entry {
        match self {
            Eng::Podman(e, _) | Eng::Api(e, _) | Eng::Other(e, _) | Eng::Typed(e) | Eng::NotBuilt(e, _) | Eng::Kube(e) => e,
        }
    }
}

/// The engine of a URI, or exit 1 for a scheme no provider has or a URI
/// that is no engine's.
pub fn engine(reg: &Registry, uri_: &str) -> Result<Eng, u8> {
    let p = registry::provider(uri_).map_err(|scheme| {
        say(msgs::NO_SCHEME, &[("target", uri_), ("scheme", &scheme), ("schemes", &vcft_lib_core::providers::schemes().join(", "))]);
        1
    })?;
    let e = reg.entry(uri_);
    if p.phase > 0 {
        return Ok(Eng::NotBuilt(e, p));
    }
    if vcft_kube::is(uri_) {
        return match vcft_kube::split(uri_) {
            Ok(_) => Ok(Eng::Kube(e)),
            Err(_) => {
                say(msgs::NOT_A_URI, &[("target", uri_), ("what", "Kubernetes platform"), ("form", vcft_kube::PLATFORM_FORM)]);
                Err(1)
            }
        };
    }
    if vcft_docker::swarm::is(uri_) {
        if vcft_docker::swarm::split(uri_).is_none() {
            say(msgs::NOT_A_URI, &[("target", uri_), ("what", "swarm"), ("form", vcft_docker::swarm::FORM)]);
            return Err(1);
        }
        return Ok(Eng::Kube(e));
    }
    if vcft_nomad::is(uri_) {
        if vcft_nomad::split(uri_).is_none() {
            say(msgs::NOT_A_URI, &[("target", uri_), ("what", "Nomad cluster"), ("form", vcft_nomad::FORM)]);
            return Err(1);
        }
        return Ok(Eng::Kube(e));
    }
    if crate::platform::is_api(uri_) {
        return Ok(Eng::Api(e, p));
    }
    if crate::engines::ours(uri_) {
        if vcft_engines::uri::engine(uri_).is_none() {
            say(msgs::NOT_A_URI, &[("target", uri_), ("what", &format!("{} engine", p.title)), ("form", crate::engines::FORM)]);
            return Err(1);
        }
        return Ok(Eng::Other(e, p));
    }
    if crate::types::ours(uri_) {
        if vcft_types::uri::engine(&e.uri).is_none() {
            say(msgs::NOT_A_URI, &[("target", uri_), ("what", &format!("{} engine", p.title)), ("form", crate::types::form(p.id))]);
            return Err(1);
        }
        return Ok(Eng::Typed(e));
    }
    // a node's own Podman: reached on that node, as the account the command runs as
    if let Some(n) = crate::estate::node_engine(uri_) {
        return node_podman(&n).map(|x| Eng::Podman(e, x));
    }
    match Engine::new(uri_, tools()) {
        Some(x) => Ok(Eng::Podman(e, x)),
        None => {
            say(msgs::NOT_A_URI, &[("target", uri_), ("what", "Podman engine"), ("form", ENGINE_FORM)]);
            Err(1)
        }
    }
}

/// A NODE'S OWN PODMAN on this node: the rootful one (its socket, or
/// `sudo -n podman` where the setting estm.collect.system-podman (old name vcft.estate.system-podman, one release) says
/// `sudo`), the account's own rootless one — never another node's (a
/// command about it is handed to that node before it comes here) and never
/// another account's.
pub fn node_podman(n: &crate::estate::NodeEngine) -> Result<Engine, u8> {
    let me = crate::estate::this_node();
    if n.node != me {
        say(msgs::ELSEWHERE, &[("target", &n.uri), ("node", &n.node), ("reason", "this command is not handed to another node (it reads or writes files of the node it runs on, or opens a terminal here)")]);
        return Err(2);
    }
    let local = if n.part == "system" { "podman:///system" } else { "podman:///user" };
    let mut x = Engine::new(local, tools()).ok_or(1u8)?;
    if n.part == "user" {
        let who = vcft_podman::session::account();
        if n.account != who {
            say(msgs::OTHER_ACCOUNT, &[("target", &n.uri), ("account", &n.account), ("me", &who)]);
            return Err(2);
        }
    } else if !uri::is_root() && crate::estate::estm_settings().get("estm.collect.system-podman") == "sudo" {
        x.conn = vec!["-n".into(), x.tools.podman.display().to_string()];
        x.tools.podman = "sudo".into();
    }
    x.uri = n.uri.clone();
    Ok(x)
}

pub const ENGINE_FORM: &str = "podman:///user, podman:///system, podman://<host>, podman://<host>?url=<connection-url>";

/// What vcft does on an engine beside Podman — the answer of every other command.
pub fn other_only(p: &Provider) -> String {
    format!("on {} vcft lists the containers (and the CRI's pods), shows one and its state, starts, stops and restarts it, reads its logs and opens a session (exec container); this command is built for Podman engines", p.title)
}

/// The Podman engine of a URI, or the exit code after the refusal.
pub fn podman(reg: &Registry, uri_: &str) -> Result<(Entry, Engine), u8> {
    match engine(reg, uri_)? {
        Eng::Podman(e, x) => Ok((e, x)),
        Eng::Kube(e) => {
            say(msgs::REFUSED, &[("target", &e.uri), ("reason", "this is an engine's command — an orchestrator's platform has no images, volumes or snapshots of its own through vcft")]);
            Err(1)
        }
        Eng::Api(e, _) => Err(crate::platform::not_offered(&e.uri, "this command")),
        Eng::Other(e, p) => {
            say(msgs::REFUSED, &[("target", &e.uri), ("reason", &other_only(p))]);
            Err(1)
        }
        Eng::Typed(e) => Err(crate::types::not_offered(&e.uri, "this command")),
        Eng::NotBuilt(e, p) => Err(not_built(&e, p)),
    }
}

/// The engine a command acts on: its object flag, else the default engine.
pub fn engine_of(reg: &Registry, target: Option<&String>) -> Result<(Entry, Engine), u8> {
    let t = target.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| !t.is_empty()).unwrap_or_else(registry::default_engine);
    if !t.contains("://") {
        say(msgs::NOT_A_URI, &[("target", &t), ("what", "engine"), ("form", ENGINE_FORM)]);
        return Err(1);
    }
    podman(reg, &t)
}

/// The engines a list reads: its object flag, else every registered one (the
/// default engine when none is registered).
pub fn engines_of(reg: &Registry, target: Option<&String>) -> Result<Vec<Entry>, u8> {
    match target.map(|t| t.trim().trim_end_matches('/')).filter(|t| !t.is_empty()) {
        Some(t) if t.contains("://") => {
            registry::provider(t).map_err(|scheme| {
                say(msgs::NO_SCHEME, &[("target", t), ("scheme", &scheme), ("schemes", &vcft_lib_core::providers::schemes().join(", "))]);
                1u8
            })?;
            Ok(vec![reg.entry(t)])
        }
        Some(t) => {
            say(msgs::NOT_A_URI, &[("target", t), ("what", "engine"), ("form", ENGINE_FORM)]);
            Err(1)
        }
        None => Ok(reg.listed()),
    }
}

/// An object named by its object flag, on its engine.
pub struct On {
    /// the object's URI (`podman:///user/web`)
    pub uri: String,
    pub entry: Entry,
    pub engine: Engine,
    /// its name (a container's, a volume's …; an image's reference)
    pub name: String,
}

/// The object of `kind` its object flag names: its URI on an engine, or a bare
/// name on the default engine.
pub fn resolve(reg: &Registry, target: Option<&String>, kind: &str) -> Result<On, u8> {
    let hint = match kind {
        "container" => "the container's endpoint URI — <engine-uri>/<name>, e.g. podman:///user/web — or its name on the default engine",
        "image" => "the image — <engine-uri>/image/<reference>, or a reference (docker.io/library/ubuntu:24.04) on the default engine",
        _ => "its endpoint URI — <engine-uri>/<kind>/<name> — or its name on the default engine",
    };
    let t = need(target, &format!("the {kind}"), hint)?.trim().trim_end_matches('/').to_string();
    if crate::platform::is_api(&t) {
        return Err(crate::platform::not_offered(&t, &format!("this {kind} command")));
    }
    let (entry, path) = if t.contains("://") {
        let Some((e, p)) = reg.split(&t) else {
            say(msgs::NOT_A_URI, &[("target", &t), ("what", kind), ("form", hint)]);
            return Err(1);
        };
        (e, p)
    } else {
        let d = registry::default_engine();
        let path = if kind == "container" { t.clone() } else { format!("{kind}/{t}") };
        (reg.entry(&d), path)
    };
    let obj = uri::object(&path);
    let right_kind = obj.kind() == kind;
    let name = obj.name().to_string();
    let ok_name = if kind == "image" { uri::is_reference(&name) } else { uri::is_name(&name) };
    if !right_kind || !ok_name {
        // a known scheme first says whether its client exists
        if let Ok(Eng::NotBuilt(e, p)) = engine(reg, &entry.uri) {
            return Err(not_built(&e, p));
        }
        say(msgs::NOT_A_URI, &[("target", &t), ("what", kind), ("form", hint)]);
        return Err(1);
    }
    let (entry, engine) = podman(reg, &entry.uri)?;
    Ok(On { uri: uri::object_uri(&entry.uri, kind, &name), entry, engine, name })
}

/// Say why an engine's call failed: the object is not there, the engine is
/// not reached, or what the engine said.
pub fn engine_failed(command: &str, on_uri: &str, engine_uri: &str, kind: &str, name: &str, e: &pm::Error) -> u8 {
    match e.kind {
        ErrorKind::NotFound if kind == "container" => say(msgs::NO_CONTAINER, &[("name", name), ("engine", engine_uri)]),
        ErrorKind::NotFound => say(msgs::NO_OBJECT, &[("kind", kind), ("name", name), ("engine", engine_uri)]),
        ErrorKind::Unreachable | ErrorKind::Timeout | ErrorKind::NotInstalled => say(msgs::NOT_REACHED, &[("engine", engine_uri), ("reason", &e.message)]),
        ErrorKind::Refused | ErrorKind::Failed => say(msgs::FAILED, &[("command", command), ("target", on_uri), ("reason", &e.message)]),
    }
    1
}

/// Run `f` for each item on its own thread (a slow engine does not hold up
/// the others), the answers in the items' order.
pub fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|s| {
        let hs: Vec<_> = items.iter().map(|i| s.spawn(|| f(i))).collect();
        hs.into_iter().map(|h| h.join().expect("a worker thread")).collect()
    })
}

/// The objects of every engine a list reads: (engine entry, its rows), and
/// the engines not reached (said as a warning, listed in `unreached`).
/// What a list gathered: each engine with its rows, and the engines not reached.
pub type Gathered<R> = (Vec<(Entry, Vec<R>)>, Vec<Value>);

pub fn gather<R: Send>(entries: &[Entry], read: impl Fn(&Engine) -> pm::Result<Vec<R>> + Sync) -> Result<Gathered<R>, u8> {
    let reg = registry()?;
    // a Kubernetes platform's rows are read by its own client (cli/src/kube.rs)
    let entries: Vec<Entry> = entries.iter().filter(|e| !vcft_kube::is(&e.uri) && !vcft_docker::swarm::is(&e.uri) && !vcft_nomad::is(&e.uri)).cloned().collect();
    let answers = each(&entries, |e| match engine(&reg, &e.uri) {
        Ok(Eng::Kube(en)) => Ok((en, Ok(Vec::new()))),
        Ok(Eng::Podman(en, x)) => Ok((en, read(&x).map_err(|er| er.message))),
        // an API platform's containers and images join the list from
        // crate::platform; its other objects are none of vcft's
        Ok(Eng::Api(en, _)) => Ok((en, Ok(Vec::new()))),
        // so do the containers of the sandboxed, Wasm, HPC and non-Linux engines, from crate::types
        Ok(Eng::Typed(en)) => Ok((en, Ok(Vec::new()))),
        Ok(Eng::NotBuilt(en, p)) => Ok((en, Err(format!("the {} client comes in phase {}", p.title, core::phase_name(p.phase).0)))),
        Ok(Eng::Other(en, p)) => Ok((en, Err(other_only(p)))),
        Err(c) => Err(c),
    });
    let mut got = Vec::new();
    let mut unreached = Vec::new();
    for a in answers {
        let (en, r) = a?;
        match r {
            Ok(rows) => got.push((en, rows)),
            Err(reason) => {
                say(msgs::UNREACHED_WARN, &[("engine", &en.uri), ("reason", &reason)]);
                unreached.push(json!({ "engine": en.uri, "reason": reason }));
            }
        }
    }
    Ok((got, unreached))
}

/// ` (<n> not reached)` for a list's message.
pub fn unreached_note(u: &[Value]) -> String {
    if u.is_empty() {
        String::new()
    } else {
        format!("; {} engine(s) not reached", u.len())
    }
}

// ── a change: refused, previewed, run, recorded ────────────────────────

/// Refused — said, recorded, exit 1.
pub fn refuse(ctx: &Ctx, target: &str, reason: &str) -> u8 {
    say(msgs::REFUSED, &[("target", target), ("reason", reason)]);
    if !ctx.dry {
        events::record(&ctx.command, target, "refused", reason);
    }
    1
}

/// The owner of an AO workload (label ao.owner), `None` for the customer's.
pub fn owner(labels: &BTreeMap<String, String>) -> Option<String> {
    labels.get("ao.owner").filter(|o| !o.is_empty()).cloned()
}

/// An AO workload is changed by its owner only.
pub fn not_owned(ctx: &Ctx, target: &str, labels: &BTreeMap<String, String>) -> Result<(), u8> {
    if let Some(o) = owner(labels) {
        say(msgs::OWNED, &[("target", target), ("owner", &o)]);
        if !ctx.dry {
            events::record(&ctx.command, target, "refused", &format!("it belongs to {o}"));
        }
        return Err(1);
    }
    Ok(())
}

/// The dry run's report: the engine's calls it would make, nothing done.
pub fn preview(ctx: &Ctx, engine: &Engine, target: &str, calls: &[Vec<String>], state: &str, summary: &str) -> Done {
    let lines: Vec<String> = calls.iter().map(|c| command_spec::dry_run::quoted(&engine.line(c))).collect();
    for l in &lines {
        say(8121, &[("what", l)]);
    }
    say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", summary)]);
    let mut text = format!("DRY RUN — aoex vcft {} {} {target}\n", ctx.command, crate::ops::object_flag(&ctx.command));
    if !state.is_empty() {
        text.push_str(&format!("  state now: {state}\n"));
    }
    for l in &lines {
        text.push_str(&format!("  would run: {l}\n"));
    }
    text.push_str(&format!("  {summary}; nothing was changed"));
    ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": target, "state": state, "would_run": lines, "summary": summary, "changed": false }), &text);
    Ok(())
}

/// Run the calls in order; the first failure ends it (said, recorded, exit 1).
/// The last call's stdout.
pub fn run_calls(ctx: &Ctx, engine: &Engine, target: &str, calls: &[Vec<String>]) -> Result<String, u8> {
    let mut last = String::new();
    for c in calls {
        match engine.call(c) {
            Ok(o) => last = o,
            Err(e) => {
                say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", &e.message)]);
                events::record(&ctx.command, target, "failed", &e.message);
                return Err(1);
            }
        }
    }
    Ok(last)
}

/// A change done: said, recorded, answered (`extra` joins the answer).
pub fn done(ctx: &Ctx, target: &str, before: &str, after: &str, detail: &str, extra: Value) -> Done {
    let d = if detail.is_empty() { String::new() } else { format!(" — {detail}") };
    say(msgs::DONE, &[("target", target), ("before", before), ("after", after), ("detail", &d)]);
    events::record_with(&ctx.command, target, "ok", &format!("{before} → {after}{}", if detail.is_empty() { String::new() } else { format!("; {detail}") }), extra.clone());
    let mut v = json!({ "ok": true, "command": ctx.command, "target": target, "state_before": before, "state": after, "detail": detail });
    if let (Some(o), Value::Object(x)) = (v.as_object_mut(), extra) {
        o.extend(x);
    }
    ctx.report(&v, &format!("{target}: {before} → {after}{d}"));
    Ok(())
}

/// `k=v` labels, or exit 1 naming the one that is not.
pub fn labels(given: &[String]) -> Result<Vec<(String, String)>, u8> {
    out::labels(given).map_err(|r| {
        say(msgs::BAD_VALUE, &[("flag", "label"), ("value", &given.join(" ")), ("reason", &r)]);
        1
    })
}

/// A bad value of a flag: said, exit 1.
pub fn bad(flag: &str, value: &str, reason: &str) -> u8 {
    say(msgs::BAD_VALUE, &[("flag", flag), ("value", value), ("reason", reason)]);
    1
}

/// Now as a name part (`20261118T120102Z`).
pub fn stamp() -> String {
    events::now().replace(['-', ':'], "")
}

// ── engines ────────────────────────────────────────────────────────────

/// What a probe says of an engine: (state, reason, info).
pub fn probe(eng: &Eng) -> (String, String, Option<pm::json::Info>) {
    match eng {
        Eng::NotBuilt(e, p) => match crate::engines::probe(&e.uri) {
            // a declared engine says why it has no client
            (state, reason) if state == "declared" => (state, reason, None),
            _ => ("not built".into(), format!("the {} client comes in phase {}", p.title, core::phase_name(p.phase).0), None),
        },
        Eng::Api(e, p) => {
            let row = crate::platform::row(e);
            (row["state"].as_str().unwrap_or("unknown").to_string(), format!("{} over {} — `verify platform` reaches it", p.title, row["transport"].as_str().filter(|t| !t.is_empty()).unwrap_or("its API")), None)
        }
        Eng::Other(e, _) => {
            let (state, reason) = crate::engines::probe(&e.uri);
            (state, reason, None)
        }
        Eng::Kube(e) => {
            let (state, reason) = if vcft_docker::swarm::is(&e.uri) { crate::swarm::probe(&e.uri) } else if vcft_nomad::is(&e.uri) { crate::nomad::probe(&e.uri) } else { let (s, r, _) = crate::kube::probe(&e.uri); (s, r) };
            (state, reason, None)
        }
        Eng::Typed(e) => {
            let (s, r) = crate::types::probe(&e.uri);
            (s, r, None)
        }
        Eng::Podman(_, x) => match x.info() {
            Ok(i) => ("running".into(), format!("Podman {}, {}", i.version, if i.rootless { "rootless" } else { "rootful" }), Some(i)),
            Err(e) => {
                let state = match e.kind {
                    ErrorKind::NotInstalled => "not installed",
                    ErrorKind::Unreachable if e.message.to_ascii_lowercase().contains("no such file") || e.message.to_ascii_lowercase().contains("connection refused") => "stopped",
                    _ => "unknown",
                };
                (state.into(), e.message, None)
            }
        },
    }
}

/// An engine's row: the registry's fields, its provider, its state.
pub fn engine_row(reg: &Registry, e: &Entry) -> Value {
    let (prov, title, phase) = match registry::provider(&e.uri) {
        Ok(p) => (p.id, p.title, p.phase),
        Err(_) => ("", "", 0),
    };
    let (state, reason, info, connection) = match engine(reg, &e.uri) {
        Ok(eng) => {
            let conn = match &eng {
                Eng::Podman(_, x) => x.conn.join(" "),
                Eng::Kube(e) if vcft_nomad::is(&e.uri) => "Nomad's HTTP API".to_string(),
                Eng::Kube(e) if vcft_docker::swarm::is(&e.uri) => "the manager's Docker Engine API".to_string(),
                Eng::Kube(_) => "the cluster's API".to_string(),
                Eng::Api(..) | Eng::Other(..) | Eng::Typed(..) | Eng::NotBuilt(..) => String::new(),
            };
            let (s, r, i) = probe(&eng);
            (s, r, i, conn)
        }
        Err(_) => ("unknown".to_string(), "no provider has its scheme".to_string(), None, String::new()),
    };
    json!({
        "uri": e.uri, "name": e.name, "provider": prov, "provider_title": title, "labels": e.labels,
        "registered": reg.find(&e.uri).is_some(), "connection": connection,
        "built": phase == 0 && !prov.is_empty(), "phase": core::phase_name(phase).0,
        "state": state, "reason": reason, "added": e.added, "by": e.by,
        "info": info,
    })
}

pub fn list_engines(ctx: &Ctx) -> Done {
    let reg = registry()?;
    let listed = reg.listed();
    let rows: Vec<Value> = each(&listed, |e| engine_row(&reg, e));
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let text = out::table(&["NAME", "PROVIDER", "STATE", "URI", ""], &rows.iter().map(|r| vec![s(r, "name"), s(r, "provider"), s(r, "state"), s(r, "uri"), s(r, "reason")]).collect::<Vec<_>>());
    let file = registry::path().display().to_string();
    let local = if reg.engines.is_empty() { format!(" (none registered: the default engine {})", registry::default_engine()) } else { String::new() };
    say(msgs::ENGINES, &[("count", &rows.len().to_string()), ("file", &file), ("local", &local)]);
    ctx.report(&json!({ "file": file, "engines": rows, "default": registry::default_engine() }), &text);
    Ok(())
}

fn info_text(i: &pm::json::Info) -> String {
    format!(
        "Podman {} ({}), {} {} on {}\nstore: {} ({}), run root {}\ncgroups {}: {}\ncontainers: {} ({} running, {} paused, {} stopped); images: {}\nCPUs {}, memory {} ({} free); CRIU: {}\n",
        i.version,
        if i.rootless { "rootless" } else { "rootful" },
        i.os,
        i.arch,
        i.hostname,
        i.graph_root,
        i.graph_driver,
        i.run_root,
        i.cgroup_version,
        i.cgroup_controllers.join(", "),
        i.containers,
        i.running,
        i.paused,
        i.stopped,
        i.images,
        i.cpus,
        out::bytes(i.memory_total),
        out::bytes(i.memory_free),
        if i.criu { "available" } else { "not available" }
    )
}

pub fn show_engine(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let t = target.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| !t.is_empty()).unwrap_or_else(registry::default_engine);
    let eng = engine(&reg, &t)?;
    let row = engine_row(&reg, eng.entry());
    let mut text = format!("{} — {} ({})\nstate: {} {}\n", eng.entry().name, t, row["provider_title"].as_str().unwrap_or(""), row["state"].as_str().unwrap_or(""), row["reason"].as_str().unwrap_or(""));
    if let Some(i) = row.get("info").filter(|i| !i.is_null()).and_then(|i| serde_json::from_value::<Value>(i.clone()).ok()) {
        if let Ok(info) = serde_json::from_value::<InfoView>(i) {
            text.push_str(&info_text(&info.0));
        }
    }
    ctx.report(&row, text.trim_end());
    Ok(())
}

/// The engine's info, read back from a row's JSON.
struct InfoView(pm::json::Info);

impl<'de> serde::Deserialize<'de> for InfoView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Ok(InfoView(pm::json::Info {
            version: s("version"),
            api_version: s("api_version"),
            rootless: v.get("rootless").and_then(Value::as_bool).unwrap_or(false),
            os: s("os"),
            arch: s("arch"),
            hostname: s("hostname"),
            kernel: s("kernel"),
            cgroup_version: s("cgroup_version"),
            cgroup_controllers: v.get("cgroup_controllers").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            runtime: s("runtime"),
            graph_root: s("graph_root"),
            run_root: s("run_root"),
            graph_driver: s("graph_driver"),
            containers: n("containers"),
            running: n("running"),
            paused: n("paused"),
            stopped: n("stopped"),
            images: n("images"),
            cpus: n("cpus"),
            memory_total: n("memory_total"),
            memory_free: n("memory_free"),
            criu: v.get("criu").and_then(Value::as_bool).unwrap_or(false),
        }))
    }
}

pub fn add_engine(ctx: &Ctx, target: Option<&String>, name: Option<&String>, labels_: &[String], reach: &str) -> Done {
    let t = need(target, "the engine", ENGINE_FORM)?.trim_end_matches('/').to_string();
    let _held = registry::hold().map_err(|r| {
        say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", &r)]);
        1u8
    })?;
    let mut reg = registry()?;
    let p = registry::provider(&t).map_err(|scheme| {
        say(msgs::NO_SCHEME, &[("target", &t), ("scheme", &scheme), ("schemes", &vcft_lib_core::providers::schemes().join(", "))]);
        1u8
    })?;
    if vcft_kube::is(&t) {
        if !matches!(vcft_kube::split(&t), Ok((_, path)) if path.is_empty()) {
            say(msgs::NOT_A_URI, &[("target", &t), ("what", "Kubernetes platform"), ("form", vcft_kube::PLATFORM_FORM)]);
            return Err(1);
        }
    }
    if p.phase == 0 && crate::engines::ours(&t) && vcft_engines::uri::engine(&t).is_none() {
        say(msgs::NOT_A_URI, &[("target", &t), ("what", &format!("{} engine", p.title)), ("form", crate::engines::FORM)]);
        return Err(1);
    }
    if p.phase == 0 && crate::types::ours(&t) {
        if vcft_types::uri::engine(&t).is_none() {
            say(msgs::NOT_A_URI, &[("target", &t), ("what", &format!("{} engine", p.title)), ("form", crate::types::form(p.id))]);
            return Err(1);
        }
        // an engine that is not reached in this form says so before it is registered
        if let Some(Err(e)) = crate::types::client(&t) {
            return Err(refuse(ctx, &t, &e.message));
        }
    } else if p.phase == 0 && !crate::engines::ours(&t) && !vcft_kube::is(&t) && vcft_podman::uri::engine(&t).is_none() {
        say(msgs::NOT_A_URI, &[("target", &t), ("what", "Podman engine"), ("form", ENGINE_FORM)]);
        return Err(1);
    }
    // a node's own Podman is a platform by itself: added, it is written with its labels
    if let Some(e) = reg.find(&t).filter(|e| !e.auto) {
        say(msgs::REGISTERED, &[("engine", &t), ("name", &e.name)]);
        return Err(1);
    }
    let lbl: BTreeMap<String, String> = labels(labels_)?.into_iter().filter(|(_, v)| !v.is_empty()).collect();
    let n = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| registry::default_name(&t));
    if ctx.dry {
        let file = registry::path().display().to_string();
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &format!("{t} would be registered as {n} in {file}"))]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": t, "name": n, "file": file, "changed": false }), &format!("DRY RUN — {t} would be registered as {n} in {file}; nothing was changed"));
        return Ok(());
    }
    reg.engines.push(Entry { uri: t.clone(), name: n.clone(), labels: lbl, added: events::now(), by: events::caller(), reach: reach.to_string(), ..Entry::default() });
    registry::save(&reg).map_err(|e| {
        say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", &e)]);
        1u8
    })?;
    if p.phase > 0 {
        say(msgs::ADDED_NOT_BUILT, &[("engine", &t), ("name", &n), ("provider", p.title), ("phase", core::phase_name(p.phase).0)]);
    } else {
        say(msgs::ADDED, &[("engine", &t), ("name", &n), ("provider", p.title)]);
    }
    events::record(&ctx.command, &t, "ok", &format!("registered as {n}"));
    ctx.report(&json!({ "ok": true, "engine": t, "name": n, "provider": p.id, "built": p.phase == 0 }), &format!("{t} registered as {n} ({})", p.title));
    Ok(())
}

pub fn remove_engine(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = need(target, "the engine", ENGINE_FORM)?.trim_end_matches('/').to_string();
    let _held = registry::hold().map_err(|r| {
        say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", &r)]);
        1u8
    })?;
    let mut reg = registry()?;
    let Some(i) = reg.engines.iter().position(|e| e.uri == t) else {
        say(msgs::NOT_REGISTERED, &[("engine", &t)]);
        return Err(1);
    };
    if ctx.dry {
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &format!("{t} would be taken off the registry"))]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": t, "changed": false }), &format!("DRY RUN — {t} would be taken off the registry; nothing was changed"));
        return Ok(());
    }
    reg.engines.remove(i);
    registry::save(&reg).map_err(|e| {
        say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", &e)]);
        1u8
    })?;
    say(msgs::REMOVED, &[("engine", &t)]);
    events::record(&ctx.command, &t, "ok", "taken off the registry");
    ctx.report(&json!({ "ok": true, "engine": t }), &format!("{t} taken off the registry — its containers keep running"));
    Ok(())
}

pub fn verify_engine(ctx: &Ctx, target: Option<&String>) -> Done {
    if let Some(r) = crate::engines::verify(ctx, target) {
        return r;
    }
    let reg = registry()?;
    let (e, x) = engine_of(&reg, target)?;
    match x.info() {
        Ok(i) => {
            let mode = if i.rootless { "rootless" } else { "rootful" };
            say(msgs::REACHED, &[("engine", &e.uri), ("version", &i.version), ("mode", mode), ("store", &i.graph_root)]);
            ctx.report(&json!({ "ok": true, "engine": e.uri, "info": i }), format!("{} reached\n{}", e.uri, info_text(&i)).trim_end());
            Ok(())
        }
        Err(er) => {
            say(msgs::NOT_REACHED, &[("engine", &e.uri), ("reason", &er.message)]);
            ctx.report(&json!({ "ok": false, "engine": e.uri, "reason": er.message }), "");
            Err(1)
        }
    }
}

pub fn probe_engines(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let listed = engines_of(&reg, target)?;
    let rows: Vec<Value> = each(&listed, |e| engine_row(&reg, e));
    for r in &rows {
        let reason = r["reason"].as_str().filter(|x| !x.is_empty()).map(|x| format!(" — {x}")).unwrap_or_default();
        say(msgs::PROBED, &[("engine", r["uri"].as_str().unwrap_or("")), ("provider", r["provider"].as_str().unwrap_or("")), ("state", r["state"].as_str().unwrap_or("")), ("reason", &reason)]);
    }
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    ctx.report(&json!({ "engines": rows }), &out::table(&["URI", "STATE", ""], &rows.iter().map(|r| vec![s(r, "uri"), s(r, "state"), s(r, "reason")]).collect::<Vec<_>>()));
    Ok(())
}

// ── events ─────────────────────────────────────────────────────────────

pub fn list_events(ctx: &Ctx, target: Option<&String>, limit: Option<&String>, dedup: bool) -> Done {
    let n = match limit.map(|l| l.trim()).filter(|l| !l.is_empty()) {
        None => 100,
        Some(l) => l.parse::<usize>().map_err(|_| bad("limit", l, "a number of events"))?,
    };
    let t = target.map(|t| t.trim().trim_end_matches('/')).filter(|t| !t.is_empty());
    // repeated events as one: the whole record is read, the limit is of the rows
    let evs = if dedup {
        let mut rows = events::dedup(events::read(t, usize::MAX));
        rows.truncate(n);
        rows
    } else {
        events::read(t, n)
    };
    let file = events::path().display().to_string();
    say(msgs::EVENTS, &[("count", &evs.len().to_string()), ("file", &file)]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    // whose event it is: vcft's own operation, or the engine's (`watch events`)
    let source = |e: &Value| e.get("source").and_then(Value::as_str).unwrap_or("vcft").to_string();
    let text = if dedup {
        let count = |e: &Value| e.get("count").and_then(Value::as_u64).unwrap_or(1).to_string();
        out::table(&["LAST", "FIRST", "COUNT", "USER", "SOURCE", "COMMAND", "TARGET", "OUTCOME", "DETAIL"], &evs.iter().map(|e| vec![s(e, "last_seen"), s(e, "first_seen"), count(e), s(e, "user"), source(e), s(e, "command"), s(e, "target"), s(e, "outcome"), s(e, "detail")]).collect::<Vec<_>>())
    } else {
        out::table(&["AT", "USER", "SOURCE", "COMMAND", "TARGET", "OUTCOME", "DETAIL"], &evs.iter().map(|e| vec![s(e, "at"), s(e, "user"), source(e), s(e, "command"), s(e, "target"), s(e, "outcome"), s(e, "detail")]).collect::<Vec<_>>())
    };
    ctx.report(&json!({ "file": file, "events": evs }), &text);
    Ok(())
}

/// `list events --correlated true`: the record's troubles, each one
/// correlated event — its count, first and last seen, its root and
/// symptoms, its members (json) — the newest first.
pub fn list_correlated(ctx: &Ctx, target: Option<&String>, limit: Option<&String>) -> Done {
    use crate::correlated as co;
    let limit = match limit.map(|l| l.trim()).filter(|l| !l.is_empty()) {
        Some(l) => l.parse::<usize>().map_err(|_| bad("limit", l, "a number of events"))?,
        None => 100,
    };
    let file = co::rules_file();
    let rules = co::rules(file.as_deref()).map_err(|why| {
        say(msgs::BAD_VALUE, &[("flag", "correlated"), ("value", "true"), ("reason", &format!("the correlation rules are not read — {why}"))]);
        1u8
    })?;
    let t = target.map(|t| t.trim().trim_end_matches('/')).filter(|t| !t.is_empty());
    let lines = events::numbered();
    // a container depends on its engine: the registry says whose it is
    let reg = registry().ok();
    let engine_of_ = |target: &str| reg.as_ref().and_then(|r| r.split(target)).filter(|(_, rest)| !rest.is_empty()).map(|(e, _)| e.uri);
    let ids: std::collections::BTreeMap<String, &Value> = lines.iter().filter_map(|(n, v)| Some((format!("{}#{n}", v.get("at")?.as_str()?), v))).collect();
    let mut found = co::correlated(&lines, &rules, &engine_of_, Some(chrono::Utc::now()));
    // one merged into its root is shown as the root's
    found.retain(|c| c.merged_into.is_none() && t.is_none_or(|t| co::about(c, t, &ids)));
    found.sort_by(|a, b| b.last_seen.cmp(&a.last_seen).then_with(|| a.id.cmp(&b.id)));
    found.truncate(limit);
    let rows: Vec<Value> = found.iter().map(|c| co::row(c, &ids)).collect();
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let text = out::table(
        &["LAST SEEN", "COUNT", "FIRST SEEN", "STATE", "RULE", "ROOT", "SYMPTOMS", "LAST", "ID"],
        &rows
            .iter()
            .map(|r| {
                let last = &r["last"];
                vec![
                    s(r, "last_seen"),
                    r["count"].to_string(),
                    s(r, "first_seen"),
                    s(r, "state"),
                    s(r, "rule"),
                    s(r, "root"),
                    r["symptoms"].as_array().map(|a| a.len().to_string()).unwrap_or_else(|| "0".into()),
                    format!("{} {}: {}", s(last, "command"), s(last, "target"), s(last, "outcome")),
                    s(r, "id"),
                ]
            })
            .collect::<Vec<_>>(),
    );
    let events_file = events::path().display().to_string();
    say(msgs::EVENTS, &[("count", &rows.len().to_string()), ("file", &events_file)]);
    ctx.report(&json!({ "file": events_file, "rules": file.map(|f| f.display().to_string()).unwrap_or_else(|| "shipped".into()), "correlated": rows }), &text);
    Ok(())
}

// ── volumes ────────────────────────────────────────────────────────────

pub fn list_volumes(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let entries = engines_of(&reg, target)?;
    let (got, unreached) = gather(&entries, |x| x.volumes())?;
    let mut rows = Vec::new();
    for (e, vs) in &got {
        for v in vs {
            rows.push(json!({ "uri": uri::object_uri(&e.uri, "volume", &v.name), "engine": e.uri, "name": v.name, "driver": v.driver, "mountpoint": v.mountpoint, "created": v.created, "labels": v.labels }));
        }
    }
    say(msgs::VOLUMES, &[("count", &rows.len().to_string()), ("reached", &got.len().to_string()), ("unreached", &unreached_note(&unreached))]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let text = out::table(&["NAME", "ENGINE", "DRIVER", "CREATED"], &rows.iter().map(|r| vec![s(r, "name"), s(r, "engine"), s(r, "driver"), s(r, "created")]).collect::<Vec<_>>());
    ctx.report(&json!({ "volumes": rows, "unreached": unreached }), &text);
    Ok(())
}

pub fn show_volume(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "volume")?;
    let v = on.engine.volume(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e))?;
    // the containers that mount it, from their inspect (ps names the destinations only);
    // one that is not read is not "none"
    let (mut mounted, mut unread) = (Vec::<String>::new(), String::new());
    match on.engine.containers() {
        Ok(cs) => {
            for n in cs.into_iter().filter(|c| !c.mounts.is_empty()).map(|c| c.name) {
                match on.engine.container(&n) {
                    Ok(d) if d.mounts.iter().any(|m| m["name"] == on.name.as_str()) => mounted.push(n),
                    Ok(_) => {}
                    Err(e) if e.kind == vcft_podman::ErrorKind::NotFound => {}
                    Err(e) => unread = format!("{n}: {e}"),
                }
            }
        }
        Err(e) => unread = e.to_string(),
    }
    let text = format!("{} — {}\ndriver: {}\nmount point: {}\ncreated: {}\nlabels: {}\nmounted by: {}", on.name, on.uri, v.driver, v.mountpoint, v.created, fmt_labels(&v.labels), match (mounted.is_empty(), unread.is_empty()) {
        (true, true) => "no container".to_string(),
        (true, false) => format!("not read: {unread}"),
        (false, true) => mounted.join(", "),
        (false, false) => format!("{} (more may; not read: {unread})", mounted.join(", ")),
    });
    ctx.report(&json!({ "uri": on.uri, "engine": on.entry.uri, "volume": v, "containers": mounted, "containers_unread": unread }), &text);
    Ok(())
}

pub fn fmt_labels(l: &BTreeMap<String, String>) -> String {
    if l.is_empty() {
        "none".into()
    } else {
        l.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ")
    }
}

pub fn create_volume(ctx: &Ctx, target: Option<&String>, labels_: &[String]) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "volume")?;
    let lbl = labels(labels_)?;
    let exists = on.engine.volume(&on.name).is_ok();
    if exists {
        return Err(refuse(ctx, &on.uri, "a volume of this name exists already"));
    }
    let calls = vec![pm::plan::volume_create(&on.name, &lbl)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "absent", "the volume would be created");
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::CREATED, &[("kind", "volume"), ("target", &on.uri), ("detail", "")]);
    events::record(&ctx.command, &on.uri, "ok", "created");
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "volume" }), &format!("volume {} created", on.uri));
    Ok(())
}

/// WHAT A DELETE WITH --force TAKES ALONG: the containers `users` names. An
/// AO family's own among them refuses it (only that family deletes them);
/// they are named in the dry run and in the result.
pub fn taken_along(ctx: &Ctx, target: &str, users: &[&pm::json::Container]) -> Result<String, u8> {
    for c in users {
        not_owned(ctx, target, &c.labels)?;
    }
    Ok(users.iter().map(|c| format!("{} ({})", c.name, c.state)).collect::<Vec<_>>().join(", "))
}

/// The containers that use a volume, stopped ones too. What cannot be read is an error, never "none".
fn users_of_volume<'a>(on: &On, all: &'a [pm::json::Container]) -> Result<Vec<&'a pm::json::Container>, String> {
    volume_users(&on.engine, &on.name, all)
}

pub fn volume_users<'a>(engine: &pm::Engine, name: &str, all: &'a [pm::json::Container]) -> Result<Vec<&'a pm::json::Container>, String> {
    let ids: Vec<&str> = all.iter().filter(|c| !c.infra).map(|c| c.id.as_str()).collect();
    let details = engine.inspect_all(&ids).map_err(|e| format!("which containers use {name} is not known: {}", e.message))?;
    let names: Vec<&str> = details.iter().filter(|d| d.mounts.iter().any(|m| m["name"] == name)).map(|d| d.name.as_str()).collect();
    Ok(all.iter().filter(|c| names.contains(&c.name.as_str())).collect())
}

pub fn delete_volume(ctx: &Ctx, target: Option<&String>, force: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "volume")?;
    let v = on.engine.volume(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e))?;
    not_owned(ctx, &on.uri, &v.labels)?;
    let all = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e))?;
    let users = users_of_volume(&on, &all).map_err(|w| refuse(ctx, &on.uri, &w))?;
    if !users.is_empty() && !force {
        return Err(refuse(ctx, &on.uri, &format!("containers use it ({}) — --force true deletes them with it", users.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "))));
    }
    let along = taken_along(ctx, &on.uri, &users)?;
    let with = if along.is_empty() { String::new() } else { format!(", and with it the containers {along}") };
    let calls = vec![pm::plan::volume_rm(&on.name, force)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "present", &format!("the volume and its data would be deleted{with}"));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::DELETED, &[("kind", "volume"), ("target", &on.uri), ("detail", &with)]);
    events::record(&ctx.command, &on.uri, "ok", "deleted");
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "volume" }), &format!("volume {} deleted", on.uri));
    Ok(())
}

/// An archive's default place: `<exports dir>/<name>-<time>.tar`.
pub fn default_archive(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_' { c } else { '_' }).collect();
    data_dir("vcft.exports.dir", "vcft/exports").join(format!("{safe}-{}.tar", stamp())).display().to_string()
}

pub fn export_volume(ctx: &Ctx, target: Option<&String>, archive: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "volume")?;
    on.engine.volume(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e))?;
    let a = archive.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).unwrap_or_else(|| default_archive(&on.name));
    let calls = vec![pm::plan::volume_export(&on.name, &a)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "present", &format!("the volume's content would be written to {a}"));
    }
    if let Some(d) = std::path::Path::new(&a).parent() {
        let _ = std::fs::create_dir_all(d);
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let size = std::fs::metadata(&a).map(|m| m.len()).unwrap_or(0);
    say(msgs::SAVED, &[("kind", "volume"), ("target", &on.uri), ("archive", &a), ("size", &out::bytes(size))]);
    events::record(&ctx.command, &on.uri, "ok", &format!("exported to {a}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "archive": a, "bytes": size }), &format!("volume {} exported to {a} ({})", on.uri, out::bytes(size)));
    Ok(())
}

pub fn import_volume(ctx: &Ctx, target: Option<&String>, source: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "volume")?;
    let src = need(source, "the archive", "a .tar of this host")?.to_string();
    if !std::path::Path::new(&src).is_file() {
        return Err(bad("source", &src, "no such file here"));
    }
    let mut calls = Vec::new();
    let there = match on.engine.volume(&on.name) {
        Ok(v) => {
            not_owned(ctx, &on.uri, &v.labels)?;
            // files written under a program that reads them: neither the one content nor the other
            let all = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e))?;
            let users = users_of_volume(&on, &all).map_err(|w| refuse(ctx, &on.uri, &w))?;
            let run: Vec<&str> = users.iter().filter(|c| matches!(c.state.as_str(), "running" | "paused")).map(|c| c.name.as_str()).collect();
            if !run.is_empty() {
                return Err(refuse(ctx, &on.uri, &format!("running containers use it ({}) — stop them first, or import into another volume", run.join(", "))));
            }
            true
        }
        Err(e) if e.kind == pm::ErrorKind::NotFound => {
            calls.push(pm::plan::volume_create(&on.name, &[]));
            false
        }
        Err(e) => return Err(engine_failed(&ctx.command, &on.uri, &on.entry.uri, "volume", &on.name, &e)),
    };
    calls.push(pm::plan::volume_import(&on.name, &src));
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, if there { "present" } else { "absent" }, &format!("{src} would be imported into the volume{}", if there { ": its files of the same names are written over, the others stay" } else { "" }));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::IMPORTED, &[("target", &on.uri), ("source", &src)]);
    events::record(&ctx.command, &on.uri, "ok", &format!("imported from {src}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "source": src }), &format!("volume {} imported from {src}", on.uri));
    Ok(())
}

// ── networks ───────────────────────────────────────────────────────────

pub fn list_networks(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let entries = engines_of(&reg, target)?;
    let (got, mut unreached) = gather(&entries, |x| x.networks())?;
    let mut rows = Vec::new();
    for (e, ns) in &got {
        for n in ns {
            rows.push(json!({ "uri": uri::object_uri(&e.uri, "network", &n.name), "engine": e.uri, "name": n.name, "driver": n.driver, "subnets": n.subnets, "internal": n.internal, "dns": n.dns, "labels": n.labels, "interface": n.interface }));
        }
    }
    let (more, swarms, not) = crate::swarm::network_rows(&entries);
    rows.extend(more);
    unreached.extend(not);
    say(msgs::NETWORKS, &[("count", &rows.len().to_string()), ("reached", &(got.len() + swarms).to_string()), ("unreached", &unreached_note(&unreached))]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let subnets = |v: &Value| v.get("subnets").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let text = out::table(&["NAME", "ENGINE", "DRIVER", "SUBNET"], &rows.iter().map(|r| vec![s(r, "name"), s(r, "engine"), s(r, "driver"), subnets(r)]).collect::<Vec<_>>());
    ctx.report(&json!({ "networks": rows, "unreached": unreached }), &text);
    Ok(())
}

pub fn show_network(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "network")?;
    let n = on.engine.network(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "network", &on.name, &e))?;
    let on_it: Vec<String> = n.containers.iter().map(|(c, ip)| format!("{c} {ip}")).collect();
    let text = format!(
        "{} — {}\ndriver: {} ({})\nsubnet: {}\ninternal: {}, DNS: {}\nlabels: {}\ncontainers: {}",
        n.name,
        on.uri,
        n.driver,
        n.interface,
        n.subnets.join(", "),
        n.internal,
        n.dns,
        fmt_labels(&n.labels),
        if on_it.is_empty() { "none".into() } else { on_it.join(", ") }
    );
    ctx.report(&json!({ "uri": on.uri, "engine": on.entry.uri, "network": n }), &text);
    Ok(())
}

pub fn create_network(ctx: &Ctx, target: Option<&String>, subnet: Option<&String>, internal: bool, labels_: &[String]) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "network")?;
    let lbl = labels(labels_)?;
    let sn = subnet.map(|s| s.trim().to_string()).unwrap_or_default();
    if !sn.is_empty() && !(sn.contains('/') && sn.chars().all(|c| c.is_ascii_hexdigit() || ".:/".contains(c))) {
        return Err(bad("subnet", &sn, "a subnet in CIDR (10.89.7.0/24)"));
    }
    if on.engine.network(&on.name).is_ok() {
        return Err(refuse(ctx, &on.uri, "a network of this name exists already"));
    }
    let calls = vec![pm::plan::network_create(&on.name, &sn, internal, &lbl)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "absent", "the network would be created");
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let subnet_now = on.engine.network(&on.name).map(|n| n.subnets.join(", ")).unwrap_or_default();
    say(msgs::CREATED, &[("kind", "network"), ("target", &on.uri), ("detail", &format!(": {subnet_now}"))]);
    events::record(&ctx.command, &on.uri, "ok", &format!("created {subnet_now}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "network", "subnets": subnet_now }), &format!("network {} created: {subnet_now}", on.uri));
    Ok(())
}

pub fn delete_network(ctx: &Ctx, target: Option<&String>, force: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "network")?;
    let n = on.engine.network(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "network", &on.name, &e))?;
    not_owned(ctx, &on.uri, &n.labels)?;
    if on.name == "podman" {
        return Err(refuse(ctx, &on.uri, "the engine's default network stays"));
    }
    if !n.containers.is_empty() && !force {
        return Err(refuse(ctx, &on.uri, &format!("containers are on it ({}) — --force takes them off and deletes it", n.containers.keys().cloned().collect::<Vec<_>>().join(", "))));
    }
    // taken off one by one: the engine's own --force DELETES the containers of a network
    let all = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "network", &on.name, &e))?;
    let users: Vec<&pm::json::Container> = all.iter().filter(|c| n.containers.contains_key(&c.name)).collect();
    let along = taken_along(ctx, &on.uri, &users)?;
    let mut calls: Vec<Vec<String>> = n.containers.keys().map(|c| pm::plan::network_disconnect(&on.name, c)).collect();
    calls.push(pm::plan::network_rm(&on.name, false));
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "present", &if along.is_empty() { "the network would be deleted".to_string() } else { format!("the containers {along} would be taken off the network and it would be deleted") });
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::DELETED, &[("kind", "network"), ("target", &on.uri), ("detail", "")]);
    events::record(&ctx.command, &on.uri, "ok", "deleted");
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "network" }), &format!("network {} deleted", on.uri));
    Ok(())
}

// ── pods ───────────────────────────────────────────────────────────────

pub fn list_pods(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    // the CRI's pod sandboxes come from the engines beside Podman
    let (entries, others) = crate::engines::partition(engines_of(&reg, target)?);
    let (got, mut unreached) = gather(&entries, |x| x.pods())?;
    let mut rows = Vec::new();
    for (e, ps) in &got {
        for p in ps {
            rows.push(json!({
                "uri": uri::object_uri(&e.uri, "pod", &p.name), "engine": e.uri, "name": p.name, "status": p.status, "created": p.created,
                "labels": p.labels, "owner": owner(&p.labels), "networks": p.networks,
                "containers": p.containers.iter().map(|(n, s)| json!({ "name": n, "state": s })).collect::<Vec<_>>(),
            }));
        }
    }
    let (more, reached, unreached_others) = crate::engines::rows(&others, &[], true);
    rows.extend(more);
    unreached.extend(unreached_others);
    let (kube_rows, kube_reached, kube_unreached) = crate::kube::pod_rows(&entries);
    rows.extend(kube_rows);
    unreached.extend(kube_unreached);
    say(msgs::PODS, &[("count", &rows.len().to_string()), ("reached", &(got.len() + reached + kube_reached).to_string()), ("unreached", &unreached_note(&unreached))]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |v: &Value| v.get("containers").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0).to_string();
    let text = out::table(&["NAME", "ENGINE", "STATUS", "CONTAINERS"], &rows.iter().map(|r| vec![s(r, "name"), s(r, "engine"), s(r, "status"), n(r)]).collect::<Vec<_>>());
    ctx.report(&json!({ "pods": rows, "unreached": unreached }), &text);
    Ok(())
}

pub fn show_pod(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "pod")?;
    let p = on.engine.pod(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "pod", &on.name, &e))?;
    let cs: Vec<String> = p.containers.iter().map(|(n, s)| format!("{n} ({s})")).collect();
    let text = format!("{} — {}\nstate: {}\ncreated: {}\nlabels: {}\ncontainers: {}", p.name, on.uri, p.status, p.created, fmt_labels(&p.labels), if cs.is_empty() { "none".into() } else { cs.join(", ") });
    ctx.report(&json!({ "uri": on.uri, "engine": on.entry.uri, "pod": p, "owner": owner(&p.labels) }), &text);
    Ok(())
}

pub fn create_pod(ctx: &Ctx, target: Option<&String>, publish: &[String], labels_: &[String]) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "pod")?;
    let lbl = labels(labels_)?;
    if on.engine.pod(&on.name).is_ok() {
        return Err(refuse(ctx, &on.uri, "a pod of this name exists already"));
    }
    let calls = vec![pm::plan::pod_create(&on.name, publish, &lbl)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "absent", "the pod would be created");
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::CREATED, &[("kind", "pod"), ("target", &on.uri), ("detail", "")]);
    events::record(&ctx.command, &on.uri, "ok", "created");
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "pod" }), &format!("pod {} created", on.uri));
    Ok(())
}

/// start · stop · restart a pod, or delete it.
pub fn pod_act(ctx: &Ctx, target: Option<&String>, verb: &str, force: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "pod")?;
    let p = on.engine.pod(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "pod", &on.name, &e))?;
    not_owned(ctx, &on.uri, &p.labels)?;
    let state = p.status.to_ascii_lowercase();
    let call = match verb {
        "start" if state == "running" => None,
        "stop" if state != "running" && state != "degraded" && state != "paused" => None,
        "rm" => Some(pm::plan::pod_rm(&on.name, force)),
        v => Some(pm::plan::pod_act(v, &on.name)),
    };
    if verb == "rm" && (state == "running" || state == "degraded") && !force {
        return Err(refuse(ctx, &on.uri, "the pod is running — stop it first, or --force true"));
    }
    let Some(call) = call else {
        if ctx.dry {
            return preview(ctx, &on.engine, &on.uri, &[], &state, "nothing to do — the pod is already so");
        }
        return done(ctx, &on.uri, &state, &state, "nothing to do", Value::Null);
    };
    if matches!(verb, "start" | "restart") {
        // a failover pod starts only where the estate names its host
        crate::failover::may_start(ctx, &on, "pod", &p.labels)?;
        for (c, _) in &p.containers {
            let d = on.engine.container(c).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", c, &e))?;
            crate::checks::podman(ctx, &on.uri, &on.engine, &d.image)?;
        }
    }
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &[call], &state, &format!("the pod is {state}"));
    }
    run_calls(ctx, &on.engine, &on.uri, &[call])?;
    if verb == "rm" {
        say(msgs::DELETED, &[("kind", "pod"), ("target", &on.uri), ("detail", &format!(", with {} container(s)", p.containers.len()))]);
        events::record(&ctx.command, &on.uri, "ok", "deleted");
        ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "pod" }), &format!("pod {} deleted", on.uri));
        return Ok(());
    }
    let after = on.engine.pod(&on.name).map(|p| p.status.to_ascii_lowercase()).unwrap_or_else(|_| "unknown".into());
    done(ctx, &on.uri, &state, &after, "", Value::Null)
}

// ── statistics of an engine ────────────────────────────────────────────

/// The statistics of an engine's running containers (`--follow`: again every 5 s).
pub fn stats_engine(ctx: &Ctx, target: Option<&String>, follow: bool) -> Done {
    let reg = registry()?;
    let entries = engines_of(&reg, target)?;
    loop {
        let (got, unreached) = gather(&entries, |x| x.stats(&[]))?;
        let mut rows = Vec::new();
        for (e, st) in &got {
            for s in st {
                rows.push(json!({ "engine": e.uri, "uri": uri::object_uri(&e.uri, "container", &s.name), "stats": s }));
            }
        }
        let text = out::table(
            &["CONTAINER", "ENGINE", "CPU", "MEMORY", "MEM %", "NET I/O", "BLOCK I/O", "PIDS"],
            &got.iter().flat_map(|(e, st)| st.iter().map(move |s| vec![s.name.clone(), e.uri.clone(), s.cpu_percent.clone(), s.mem_usage.clone(), s.mem_percent.clone(), s.net_io.clone(), s.block_io.clone(), s.pids.clone()])).collect::<Vec<_>>(),
        );
        say(msgs::SUMMARY, &[("target", &entries.iter().map(|e| e.uri.clone()).collect::<Vec<_>>().join(", ")), ("summary", &format!("{} running container(s)", rows.len()))]);
        ctx.report(&json!({ "at": events::now(), "stats": rows, "unreached": unreached }), &text);
        if !follow {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

/// A container's its object flag resolved without a word said (the access check's
/// four eyes read its labels): `None` where it is no Podman container.
pub fn resolve_quiet(reg: &Registry, target: &str) -> Option<On> {
    let t = target.trim().trim_end_matches('/');
    let (entry, path) = if t.contains("://") { reg.split(t)? } else { (reg.entry(&registry::default_engine()), t.to_string()) };
    let obj = uri::object(&path);
    if obj.kind() != "container" || !uri::is_name(obj.name()) {
        return None;
    }
    let engine = Engine::new(&entry.uri, tools())?;
    Some(On { uri: uri::object_uri(&entry.uri, "container", obj.name()), name: obj.name().to_string(), entry, engine })
}
