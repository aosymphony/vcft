//! THE ENGINES BESIDE PODMAN — containerd (and its CRI), CRI-O, Incus, LXD,
//! LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus, wasmtime (crate vcft-engines, one client
//! each). On them vcft lists the containers (and the CRI's pods), shows one
//! and its state, starts, stops and restarts it where the engine has the
//! act, reads its output and opens the audited session — the same commands,
//! messages and events as on Podman. What an engine cannot do is refused
//! with the engine's reason; OpenVZ / Virtuozzo
//! are declared and answer why they have no client.

use std::collections::BTreeMap;
use std::process::Stdio;

use serde_json::{json, Value};
use vcft_engines::{self as en, Act, Client, ErrorKind, Instance};
use vcft_lib_core::{self as core, surface::FAMILY};

use crate::container::Power;
use crate::ops::{self, bad, done, owner, refuse, say, Ctx, Done};
use crate::registry::{self, Entry, Registry};
use crate::{events, msgs};

/// Is this the scheme of one of these engines?
pub fn ours(uri: &str) -> bool {
    uri.split_once("://").is_some_and(|(s, _)| en::uri::SCHEMES.contains(&s))
}

/// Where the clients find their programs and keep what is theirs: the
/// settings vcft.engines.path and vcft.podman.timeout, $AO_DATA/vcft,
/// $AO_HOME/config/vcft/credentials.
pub fn settings() -> en::Settings {
    let path = core::setting(&FAMILY, "vcft.engines.path").unwrap_or_default();
    en::Settings {
        path: path.split(':').map(str::trim).filter(|p| !p.is_empty()).map(std::path::PathBuf::from).collect(),
        timeout: ops::tools().timeout,
        data: command_spec::access_token::ao_data_here().join("vcft"),
        credentials: crate::platform::cred_dir(),
    }
}

/// The client of an engine URI (`None`: not one of these engines' URIs).
pub fn client(engine_uri: &str) -> Option<en::Result<Box<dyn Client>>> {
    en::real(engine_uri, settings())
}

/// The form of these engines' URIs, for a refusal.
pub const FORM: &str = "<scheme>:///user, <scheme>:///system, <scheme>://<host> — containerd, containerd+cri, crio, incus, lxd, lxc, nspawn, apptainer, enroot, podman-hpc, charliecloud, sarus, wasm";

/// What a probe says of such an engine: (state, reason).
pub fn probe(engine_uri: &str) -> (String, String) {
    match client(engine_uri) {
        None => ("unknown".into(), format!("not an engine's URI ({FORM})")),
        Some(Err(e)) => ("declared".into(), e.message),
        Some(Ok(c)) => match c.version() {
            Ok(v) => ("running".into(), v),
            Err(e) => (
                match e.kind {
                    ErrorKind::NotInstalled => "not installed",
                    ErrorKind::Unreachable => "stopped",
                    ErrorKind::Refused => "refused",
                    _ => "unknown",
                }
                .into(),
                e.message,
            ),
        },
    }
}

/// A container's row (`list containers`), in the shape of Podman's.
fn row(engine_uri: &str, i: &Instance) -> Value {
    json!({
        "uri": format!("{engine_uri}/{}", i.name), "engine": engine_uri, "name": i.name, "id": i.id,
        "kind": i.kind, "image": i.image, "state": i.state, "status": i.status, "created": i.created, "started": "",
        "exit_code": Value::Null, "ports": Vec::<String>::new(), "labels": i.labels, "owner": owner(&i.labels),
        "pod": i.pod, "networks": Vec::<String>::new(), "command": Vec::<String>::new(), "addresses": i.addresses, "pid": i.pid,
    })
}

/// The entries of a list split: Podman's and the not-built ones, and these engines'.
pub fn partition(entries: Vec<Entry>) -> (Vec<Entry>, Vec<Entry>) {
    entries.into_iter().partition(|e| !(ours(&e.uri) && vcft_lib_core::providers::of(&e.uri).is_some_and(|p| p.phase == 0)))
}

/// What these engines list: (rows, engines reached, the ones not reached —
/// each said as a warning). `pods`: the CRI's pod sandboxes instead.
pub fn rows(entries: &[Entry], want: &[(String, String)], pods: bool) -> (Vec<Value>, usize, Vec<Value>) {
    // pods are the CRI's: an engine without them is not asked
    let entries: Vec<Entry> = entries.iter().filter(|e| !pods || e.uri.starts_with("containerd+cri:") || e.uri.starts_with("crio:")).cloned().collect();
    let entries = &entries[..];
    let answers = ops::each(entries, |e| match client(&e.uri) {
        None => Err(format!("not an engine's URI ({FORM})")),
        Some(Err(er)) => Err(er.message),
        Some(Ok(c)) => if pods { c.pods() } else { c.list() }.map_err(|er| er.message),
    });
    let (mut out, mut reached, mut unreached) = (Vec::new(), 0, Vec::new());
    for (e, a) in entries.iter().zip(answers) {
        match a {
            Ok(list) => {
                reached += 1;
                for i in list.iter().filter(|i| want.iter().all(|(k, v)| i.labels.get(k).is_some_and(|x| v.is_empty() || x == v))) {
                    out.push(if pods {
                        json!({ "uri": format!("{}/pod/{}", e.uri, i.name), "engine": e.uri, "name": i.name, "id": i.id, "status": i.state, "created": i.created, "labels": i.labels, "owner": owner(&i.labels), "networks": Vec::<String>::new(), "containers": Vec::<Value>::new() })
                    } else {
                        row(&e.uri, i)
                    });
                }
            }
            Err(reason) => {
                say(msgs::UNREACHED_WARN, &[("engine", &e.uri), ("reason", &reason)]);
                unreached.push(json!({ "engine": e.uri, "reason": reason }));
            }
        }
    }
    (out, reached, unreached)
}

/// A container named by its object flag on one of these engines.
pub struct At {
    /// the container's URI (`nspawn:///system/web`)
    pub uri: String,
    pub entry: Entry,
    pub name: String,
    /// what followed the name after a `?` (`image=…`, `module=…`)
    pub options: BTreeMap<String, String>,
    pub client: Box<dyn Client>,
}

/// The container its object flag names, when it lies on one of these engines:
/// `None` = not theirs (Podman's flow goes on); `Err` = said, the exit code.
pub fn at(ctx: &Ctx, reg: &Registry, target: Option<&String>) -> Option<Result<At, u8>> {
    let t = target.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| !t.is_empty())?;
    let (entry, path) = if t.contains("://") {
        if !ours(&t) {
            return None;
        }
        // the whole target first (an engine registered with options is its prefix), then without a trailing `?…`
        let cut = t.rfind('?').map(|i| t[..i].to_string());
        let found = [Some(t.clone()), cut].into_iter().flatten().find_map(|c| {
            let (e, p) = reg.split(&c)?;
            en::uri::engine(&e.uri)?;
            Some((e, format!("{p}{}", &t[c.len()..])))
        });
        match found {
            Some(x) => x,
            None => {
                say(msgs::NOT_A_URI, &[("target", &t), ("what", "container"), ("form", &format!("<engine-uri>/<name> — {FORM}"))]);
                return Some(Err(1));
            }
        }
    } else {
        let d = registry::default_engine();
        if !ours(&d) {
            return None;
        }
        (reg.entry(&d), t.clone())
    };
    let (name, query) = path.split_once('?').unwrap_or((&path, ""));
    let options: BTreeMap<String, String> = query.split('&').filter(|kv| !kv.is_empty()).map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    // a project's container (<project>/<name>) is Incus's and LXD's alone
    let project = entry.uri.starts_with("incus:") || entry.uri.starts_with("lxd:");
    // Charliecloud's and Sarus's names are image references
    let reference = entry.uri.starts_with("charliecloud:") || entry.uri.starts_with("sarus:");
    if !en::uri::is_name(name) || (!reference && name.matches('/').count() > usize::from(project)) {
        say(msgs::NOT_A_URI, &[("target", &t), ("what", "container"), ("form", &format!("<engine-uri>/<name> — {FORM}"))]);
        return Some(Err(1));
    }
    let uri = format!("{}/{name}", entry.uri);
    Some(match client(&entry.uri) {
        None => {
            say(msgs::NOT_A_URI, &[("target", &t), ("what", "container"), ("form", &format!("<engine-uri>/<name> — {FORM}"))]);
            Err(1)
        }
        // a declared engine: its answer
        Some(Err(e)) => Err(refuse(ctx, &uri, &e.message)),
        Some(Ok(client)) => Ok(At { uri, entry, name: name.to_string(), options, client }),
    })
}

/// Say why an engine's call failed (the words of Podman's failures).
pub fn failed(ctx: &Ctx, at: &At, e: &en::Error) -> u8 {
    match e.kind {
        ErrorKind::NotFound => say(msgs::NO_CONTAINER, &[("name", &at.name), ("engine", &at.entry.uri)]),
        ErrorKind::Unreachable | ErrorKind::Timeout | ErrorKind::NotInstalled => say(msgs::NOT_REACHED, &[("engine", &at.entry.uri), ("reason", &e.message)]),
        ErrorKind::Refused => return refuse(ctx, &at.uri, &e.message),
        ErrorKind::Failed => say(msgs::FAILED, &[("command", &ctx.command), ("target", &at.uri), ("reason", &e.message)]),
    }
    1
}

pub fn find(ctx: &Ctx, at: &At) -> Result<Instance, u8> {
    at.client.find(&at.name).map_err(|e| failed(ctx, at, &e))
}

fn detail(at: &At, i: &Instance) -> Value {
    json!({
        "uri": at.uri, "engine": at.entry.uri, "name": i.name, "id": i.id, "image": i.image, "state": i.state, "status": i.status,
        "running": i.running(), "paused": i.state == "paused", "created": i.created, "labels": i.labels, "owner": owner(&i.labels),
        "pod": i.pod, "ip_addresses": i.addresses, "pid": i.pid,
    })
}

pub fn show(ctx: &Ctx, target: Option<&String>) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    Some(find(ctx, &at).map(|i| {
        let title = vcft_lib_core::providers::of(&at.entry.uri).map(|p| p.title).unwrap_or("");
        let text = format!(
            "{} — {}\nstate: {}{}\nengine: {title}\nimage: {}\npod: {}\naddresses: {}\nlabels: {}\nowner: {}\ncreated {}",
            i.name,
            at.uri,
            i.state,
            if i.status.is_empty() || i.status.eq_ignore_ascii_case(&i.state) { String::new() } else { format!(" ({})", i.status) },
            if i.image.is_empty() { "not said by the engine" } else { &i.image },
            if i.pod.is_empty() { "none" } else { &i.pod },
            if i.addresses.is_empty() { "none".into() } else { i.addresses.join(", ") },
            ops::fmt_labels(&i.labels),
            owner(&i.labels).unwrap_or_else(|| "the customer".into()),
            if i.created.is_empty() { "not said by the engine" } else { &i.created },
        );
        ctx.report(&detail(&at, &i), &text);
    }))
}

pub fn status(ctx: &Ctx, target: Option<&String>) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    Some(find(ctx, &at).map(|i| {
        let detail = if i.status.is_empty() || i.status.eq_ignore_ascii_case(&i.state) { String::new() } else { format!(", {}", i.status) };
        say(msgs::STATUS, &[("target", &at.uri), ("state", &i.state), ("detail", &detail)]);
        ctx.report(&json!({ "uri": at.uri, "state": i.state, "running": i.running(), "paused": i.state == "paused", "status": i.status, "pid": i.pid }), &format!("{}: {}{detail}", at.uri, i.state));
    }))
}

/// The dry run's report: the engine's calls it would make, nothing done.
pub fn preview(ctx: &Ctx, target: &str, calls: &[en::Call], state: &str, summary: &str) -> Done {
    let lines: Vec<String> = calls.iter().map(|c| command_spec::dry_run::quoted(c)).collect();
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

pub fn power(ctx: &Ctx, target: Option<&String>, op: Power, timeout: Option<&String>) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    Some((|| {
        let act = match op {
            Power::Start => Act::Start,
            Power::Stop => Act::Stop,
            Power::Restart => Act::Restart,
            Power::Kill | Power::Pause | Power::Unpause => return Err(refuse(ctx, &at.uri, "on this engine vcft starts, stops and restarts a container; kill, pause and unpause are built for Podman engines")),
        };
        let t = match timeout.map(|t| t.trim().to_string()).unwrap_or_default() {
            s if s.is_empty() => 10,
            s => fndn_prim::value::Duration::parse(&s).map_err(|_| bad("timeout", &s, "a duration (10s, 1m; a bare number = seconds)"))?.as_secs(),
        };
        let (before, calls) = match at.client.find(&at.name) {
            Ok(i) => {
                ops::not_owned(ctx, &at.uri, &i.labels)?;
                let calls = at.client.plan(&i, act, t).map_err(|e| failed(ctx, &at, &e))?;
                (i.state, calls)
            }
            // an engine whose containers exist only while they run: started from what the target names
            Err(e) if e.kind == ErrorKind::NotFound && act == Act::Start => match at.client.plan_absent(&at.name, &at.options) {
                Ok(calls) => ("absent".to_string(), calls),
                Err(e) => return Err(failed(ctx, &at, &e)),
            },
            Err(e) => return Err(failed(ctx, &at, &e)),
        };
        if calls.is_empty() {
            if ctx.dry {
                return preview(ctx, &at.uri, &[], &before, "nothing to do — the container is already so");
            }
            return done(ctx, &at.uri, &before, &before, "nothing to do", Value::Null);
        }
        if ctx.dry {
            return preview(ctx, &at.uri, &calls, &before, &format!("the container is {before}"));
        }
        if let Err(e) = at.client.run(&calls) {
            if e.kind != ErrorKind::Refused {
                events::record(&ctx.command, &at.uri, "failed", &e.message);
            }
            return Err(failed(ctx, &at, &e));
        }
        // an engine acts on its own time: the state is read again until it moved (a few seconds)
        let mut after = String::from("unknown");
        for _ in 0..20 {
            after = match at.client.find(&at.name) {
                Ok(i) => i.state,
                Err(e) if e.kind == ErrorKind::NotFound => "absent".into(),
                Err(_) => "unknown".into(),
            };
            let moved = match act {
                Act::Start | Act::Restart => after == "running" || after == "exited",
                Act::Stop => after != "running",
            };
            if moved {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        done(ctx, &at.uri, &before, &after, "", Value::Null)
    })())
}

/// `create container`, `run container` of a system container, on the engines
/// that make one from their own images (Incus, LXD): `None` = not theirs.
pub fn create(ctx: &Ctx, target: Option<&String>, spec: &crate::container::Spec, start: bool) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    // asked for its answer alone: an engine that makes none says None
    let _ = at.client.plan_create("a", &en::New { image: "a".into(), ..Default::default() })?;
    Some((|| {
        use crate::container::{check_limits, text};
        let image = ops::need(spec.image, "the image", "debian/12 or images:debian/12 (the public image server), local:<alias> (the engine's own)")?.trim().to_string();
        if image.is_empty() || image.starts_with('-') || image.contains(char::is_whitespace) || image.contains("://") {
            return Err(bad("image", &image, "an alias of the image server (debian/12, images:ubuntu/24.04) or of the engine's own images (local:<alias>)"));
        }
        // what a container of an application has and a system container is not given here
        let asked = [("command", !text(spec.command).is_empty()), ("args", !text(spec.args).is_empty()), ("runtime", !text(spec.runtime).is_empty()), ("volume", !spec.volumes.is_empty()), ("network", !spec.networks.is_empty()), ("publish", !spec.publish.is_empty()), ("secret", !spec.secrets.is_empty()), ("pod", !text(spec.pod).is_empty())];
        if let Some(f) = asked.iter().find(|a| a.1).map(|a| a.0.to_string()).or_else(|| spec.options.first().map(|o| o.0.clone())) {
            return Err(refuse(ctx, &at.uri, &format!("--{} is an application container's; a system container is made with --image, --cpus, --memory, --label and --env, its disks and networks are its engine's default profile", f.trim_start_matches('-'))));
        }
        let (cpus, memory) = (text(spec.cpus), text(spec.memory));
        check_limits(&cpus, &memory)?;
        let labels: BTreeMap<String, String> = ops::labels(&spec.labels)?.into_iter().collect();
        let mut env = BTreeMap::new();
        for e in &spec.env {
            let (k, v) = e.split_once('=').filter(|(k, _)| !k.trim().is_empty()).ok_or_else(|| bad("env", e, "K=V"))?;
            env.insert(k.trim().to_string(), v.to_string());
        }
        match at.client.find(&at.name) {
            Ok(_) => return Err(refuse(ctx, &at.uri, "a container of this name exists already")),
            Err(e) if e.kind == ErrorKind::NotFound => {}
            Err(e) => return Err(failed(ctx, &at, &e)),
        }
        let node = estm_lib::model::host_of(&at.entry.uri);
        crate::placement::new_one(ctx, &at.uri, &at.name, &labels, if node.is_empty() { crate::estate::this_node() } else { node }.as_str())?;
        let new = en::New { image: image.clone(), cpus: cpus.clone(), memory: crate::out::size_kib(&memory).map(|k| k * 1024).unwrap_or(0), labels, env };
        let mut calls = at.client.plan_create(&at.name, &new).unwrap_or(Ok(vec![])).map_err(|e| failed(ctx, &at, &e))?;
        if start {
            let made = Instance { name: at.name.clone(), state: "stopped".into(), ..Default::default() };
            calls.extend(at.client.plan(&made, Act::Start, 30).map_err(|e| failed(ctx, &at, &e))?);
        }
        if ctx.dry {
            return preview(ctx, &at.uri, &calls, "absent", &format!("a system container would be made from {image}{}", if start { " and started" } else { ", stopped" }));
        }
        // the engine fetches an image it does not hold first
        at.client.run_long(&calls, std::time::Duration::from_secs(1800)).map_err(|e| {
            events::record(&ctx.command, &at.uri, "failed", &e.message);
            failed(ctx, &at, &e)
        })?;
        let state = at.client.find(&at.name).map(|i| i.state).unwrap_or_else(|_| "unknown".into());
        let started = if start { format!("; {state}") } else { "; not started".into() };
        say(msgs::CREATED_CONTAINER, &[("target", &at.uri), ("image", &image), ("cpus", if cpus.is_empty() { "no limit of" } else { &cpus }), ("memory", if memory.is_empty() { "no limit of" } else { &memory }), ("started", &started)]);
        events::record_with(&ctx.command, &at.uri, "ok", &format!("from {image}{started}"), json!({ "image": image }));
        ctx.report(&json!({ "ok": true, "command": ctx.command, "target": at.uri, "image": image, "state": state, "cpus": cpus, "memory": memory }), &format!("{}: created from {image}{started}", at.uri));
        Ok(())
    })())
}

/// `delete container` on the engines whose containers vcft deletes (Enroot's
/// root filesystems, podman-hpc's): `None` = not one of them.
pub fn delete(ctx: &Ctx, target: Option<&String>, force: bool) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    if at.client.plan_delete(&Instance::default(), force).is_none() {
        return None;
    }
    Some((|| {
        let i = find(ctx, &at)?;
        ops::not_owned(ctx, &at.uri, &i.labels)?;
        let calls = at.client.plan_delete(&i, force).unwrap_or(Ok(vec![])).map_err(|e| failed(ctx, &at, &e))?;
        if (i.running() || i.state == "paused") && !force {
            return Err(refuse(ctx, &at.uri, &format!("the container is {} — stop it first, or --force true", i.state)));
        }
        if ctx.dry {
            return preview(ctx, &at.uri, &calls, &i.state, "the container would be deleted");
        }
        if let Err(e) = at.client.run(&calls) {
            events::record(&ctx.command, &at.uri, "failed", &e.message);
            return Err(failed(ctx, &at, &e));
        }
        say(msgs::DELETED, &[("kind", "container"), ("target", &at.uri), ("detail", "")]);
        events::record(&ctx.command, &at.uri, "ok", &format!("deleted ({})", i.state));
        ctx.report(&json!({ "ok": true, "command": ctx.command, "target": at.uri, "state_before": i.state }), &format!("{}: deleted", at.uri));
        Ok(())
    })())
}

pub fn logs(ctx: &Ctx, target: Option<&String>, follow: bool, tail: Option<&String>) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    Some((|| {
        let n = match tail.map(|t| t.trim().to_string()).unwrap_or_default() {
            s if s.is_empty() => 200,
            s => s.parse::<u64>().map_err(|_| bad("tail", &s, "a number of lines (0 = the whole log)"))?,
        };
        let i = find(ctx, &at)?;
        if follow {
            // following: the engine's own stream, as it comes, until stopped
            let argv = at.client.follow(&i, n).map_err(|e| failed(ctx, &at, &e))?;
            return match std::process::Command::new(&argv[0]).args(&argv[1..]).env("LC_ALL", "C").stdin(Stdio::null()).status() {
                Ok(s) if s.success() => Ok(()),
                Ok(s) => Err(s.code().map(|c| c.clamp(1, 255) as u8).unwrap_or(1)),
                Err(e) => {
                    say(msgs::NOT_REACHED, &[("engine", &at.entry.uri), ("reason", &format!("{}: {e}", argv[0]))]);
                    Err(1)
                }
            };
        }
        let text = at.client.logs(&i, n).map_err(|e| failed(ctx, &at, &e))?;
        if ctx.json() {
            ctx.report(&json!({ "target": at.uri, "lines": text.lines().collect::<Vec<_>>() }), "");
        } else {
            print!("{text}");
        }
        Ok(())
    })())
}

/// THE SESSION in a container of one of these engines — audited as Podman's:
/// opened and closed are events (who, when, how it ended); what is typed is
/// not recorded.
pub fn exec(ctx: &Ctx, target: Option<&String>, command: Option<&String>, tty: Option<&String>) -> Option<Done> {
    let reg = ops::registry().ok()?;
    let at = match at(ctx, &reg, target)? {
        Ok(a) => a,
        Err(c) => return Some(Err(c)),
    };
    Some((|| {
        let cmd = command.map(|c| c.trim().to_string()).unwrap_or_default();
        let interactive = match tty.map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default().as_str() {
            "" => cmd.is_empty() && crate::container::stdin_is_tty(),
            "true" | "yes" | "1" => true,
            "false" | "no" | "0" => false,
            v => return Err(bad("tty", v, "true, false or empty")),
        };
        let i = find(ctx, &at)?;
        // a session on an image is a container of it, made for the session
        if !i.running() && i.kind != "image" {
            // an engine whose containers are not started here says it itself
            at.client.console(&i, "", false).map_err(|e| failed(ctx, &at, &e))?;
            return Err(refuse(ctx, &at.uri, &format!("the container is {} — a session needs it running (start container)", i.state)));
        }
        let session = crate::container::session_id();
        // THE SESSION'S SHELL NOTES ITS PID in the container: a hung-up
        // terminal (the browser gone, ssh dropped) does not end a shell an
        // engine's client started inside, so vcft ends it by that pid
        let pidfile = format!("/tmp/.vcft-session-{session}");
        let line = if cmd.is_empty() { format!("echo $$ > {pidfile} 2>/dev/null; {}", en::SHELL) } else { cmd.clone() };
        let argv = at.client.console(&i, &line, interactive).map_err(|e| failed(ctx, &at, &e))?;
        let user = events::caller();
        crate::container::say_session(msgs::SESSION_OPENED, &[("session", &session), ("target", &at.uri), ("user", &user)]);
        events::record_with(&ctx.command, &at.uri, "opened", if interactive { "an interactive session" } else { "a command" }, json!({ "session": session, "interactive": interactive }));
        let started = std::time::Instant::now();
        crate::container::hangup::watch();
        let mut c = std::process::Command::new(&argv[0]);
        c.args(&argv[1..]).env("TERM", std::env::var("TERM").unwrap_or_else(|_| "xterm-256color".into()));
        if !interactive {
            c.stdin(Stdio::null());
        }
        let hung = crate::container::hangup::seen;
        let (how, code) = match c.spawn() {
            Err(e) => (format!("not started: {}: {e}", argv[0]), 1u8),
            Ok(mut child) => loop {
                match child.try_wait() {
                    Ok(Some(_)) if hung() => break ("the terminal hung up".to_string(), 0u8),
                    Ok(Some(s)) => {
                        break match s.code() {
                            Some(0) => ("exit 0".to_string(), 0u8),
                            Some(n) => (format!("exit {n}"), n.clamp(1, 255) as u8),
                            None => ("ended by a signal".to_string(), 1),
                        };
                    }
                    Ok(None) if hung() => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break ("the terminal hung up".to_string(), 0u8);
                    }
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    Err(e) => break (format!("lost: {e}"), 1u8),
                }
            },
        };
        if cmd.is_empty() {
            // hung up: the shell ends inside the container (HUP, then KILL); either way its pid file goes
            let end = if hung() { format!("kill -HUP $(cat {pidfile} 2>/dev/null) 2>/dev/null; sleep 1; kill -KILL $(cat {pidfile} 2>/dev/null) 2>/dev/null; rm -f {pidfile}") } else { format!("rm -f {pidfile}") };
            if let Ok(a) = at.client.console(&i, &end, false) {
                let _ = std::process::Command::new(&a[0]).args(&a[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
        crate::container::closed(&ctx.command, &at.uri, &session, started, &how);
        if code == 0 {
            Ok(())
        } else {
            Err(code)
        }
    })())
}

/// `verify engine` of one of these engines: reached, and what it says it is.
pub fn verify(ctx: &Ctx, target: Option<&String>) -> Option<Done> {
    let t = target.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| !t.is_empty()).unwrap_or_else(registry::default_engine);
    if !ours(&t) {
        return None;
    }
    let (state, reason) = probe(&t);
    let provider = vcft_lib_core::providers::of(&t);
    let title = provider.map(|p| p.title).unwrap_or("");
    // a declared engine has no client to reach: its provider is not built
    // (VCFT1015E, exit 2 — as every other command on it), with its reason
    if let (true, Some(p)) = (state == "declared", provider) {
        say(msgs::NOT_BUILT_PROVIDER, &[("engine", &t), ("provider", p.title), ("phase", core::phase_name(p.phase).0)]);
        ctx.report(&json!({ "ok": false, "engine": t, "state": state, "reason": reason }), &reason);
        return Some(Err(2));
    }
    Some(if state == "running" {
        say(msgs::PROBED, &[("engine", &t), ("provider", title), ("state", &state), ("reason", &format!(" — {reason}"))]);
        ctx.report(&json!({ "ok": true, "engine": t, "version": reason }), &format!("{t} reached\n{reason}"));
        Ok(())
    } else {
        say(msgs::NOT_REACHED, &[("engine", &t), ("reason", &reason)]);
        ctx.report(&json!({ "ok": false, "engine": t, "state": state, "reason": reason }), "");
        Err(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx { output: "json".into(), dry: true, command: "start container".into() }
    }

    // tests: start container, stop container, restart container, logs container, exec container, show container, status container
    #[test]
    fn a_target_lies_on_its_engine_with_what_follows_the_name() {
        let reg = Registry { engines: vec![Entry { uri: "containerd:///user?namespace=lab".into(), name: "lab".into(), ..Entry::default() }], ..Registry::default() };
        let t = |s: &str| at(&ctx(), &reg, Some(&s.to_string()));
        let a = t("apptainer:///user/web2?image=/img/a.sif").unwrap().unwrap();
        assert_eq!((a.uri.as_str(), a.name.as_str(), a.options.get("image").map(String::as_str)), ("apptainer:///user/web2", "web2", Some("/img/a.sif")));
        let a = t("containerd:///user?namespace=lab/web").unwrap().unwrap();
        assert_eq!((a.entry.name.as_str(), a.name.as_str()), ("lab", "web"), "an engine registered with options is found by its prefix");
        let a = t("incus://h2/lab/db1").unwrap().unwrap();
        assert_eq!((a.entry.uri.as_str(), a.name.as_str()), ("incus://h2", "lab/db1"));
        assert!(t("podman:///user/web").is_none(), "Podman's flow goes on");
        assert!(t("web").is_none(), "a bare name is the default engine's");
        assert_eq!(t("nspawn:///system/-rf").unwrap().err(), Some(1), "an option is no name");
        for image in ["charliecloud:///user/tools/alpine:3.20", "sarus:///user/nvcr.io/nvidia/k8s/cuda-sample:nbody"] {
            assert_eq!(t(image).unwrap().unwrap().name, image.split_once("/user/").unwrap().1, "an image's name is its reference");
        }
        assert_eq!(t("wasm:///user/a/b").unwrap().err(), Some(1), "only Incus and LXD have <project>/<name>");
        assert_eq!(t("openvz:///system/job1").unwrap().err(), Some(1), "a declared engine answers why");
        assert_eq!(t("nspawn:///elsewhere/web").unwrap().err(), Some(1));
    }

    // tests: list engines, probe engine, verify engine
    #[test]
    fn a_declared_engine_is_probed_as_declared_and_lists_keep_to_built_engines() {
        let (state, reason) = probe("openvz:///system");
        assert!(state == "declared" && reason.contains("vzctl"), "{state}: {reason}");
        let e = |u: &str| Entry { uri: u.into(), ..Entry::default() };
        let (podman, these) = partition(vec![e("podman:///user"), e("nspawn:///system"), e("openvz://n1"), e("docker://h1")]);
        assert_eq!(these.iter().map(|x| x.uri.as_str()).collect::<Vec<_>>(), ["nspawn:///system"]);
        assert_eq!(podman.len(), 3, "a declared engine stays with the not-built ones");
    }
}
