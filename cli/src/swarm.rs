//! DOCKER SWARM — a swarm as a container platform (the provider
//! `docker-swarm`, the crate `vcft-docker`, module `swarm`), with the
//! commands a Kubernetes platform has: `list containers` (the containers
//! of the services' tasks), `show`, `status` and `logs container`, `list
//! workloads` (the services), `restart`, `scale`, `update`, `rollback` and
//! `delete workload`, `verify platform` — and the swarm's own: `list
//! nodes`, `update node` (its availability), `list stacks`, `list
//! networks`, `list secrets` and `list configs` (names, never a content).
//!
//! A swarm's objects: `<swarm>/service/<name>` (a workload),
//! `<swarm>/<service>.<slot>[.<task id>]` (a container),
//! `<swarm>/node/<host name or id>`. The swarm's URI names one of its
//! managers: a worker refuses and names them. Everything is read live; a
//! change is recorded in vcft's events, refused on what belongs to AO
//! (label ao.owner), and previewed by `--dry-run`. The swarm's scheduler
//! places the tasks and starts them again: vcft never does.

use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};

use clap::ArgMatches;
use serde_json::{json, Value};
use vcft_docker::swarm::{self as sw, Obj, Rolled, Service, State, Task};
use vcft_docker::{Docker, Error, ErrorKind};

use crate::kube::preview;
use crate::ops::{self, bad, done, not_owned, owner, refuse, say, Ctx, Done};
use crate::registry::Entry;
use crate::{events, msgs, out};

/// The client of a swarm: the Docker Engine API of the manager its URI
/// names, with the credentials stored for it.
pub fn client(swarm: &str) -> Result<Docker, String> {
    let values = crate::platform::read_cred(swarm)?.map(|c| c.values).unwrap_or_default();
    let ep = vcft_docker::uri::endpoint(&sw::engine_uri(swarm), &values, std::env::var("XDG_RUNTIME_DIR").ok().as_deref())?;
    Ok(Docker::new(ep, Duration::from_secs(crate::platform::secs("vcft.api.timeout", 30))))
}

fn fail(ctx: &Ctx, target: &str, swarm: &str, kind: &str, name: &str, e: &Error) -> u8 {
    match e.kind {
        ErrorKind::NotFound if kind == "container" => say(msgs::NO_CONTAINER, &[("name", name), ("engine", swarm)]),
        ErrorKind::NotFound => say(msgs::NO_OBJECT, &[("kind", kind), ("name", name), ("engine", swarm)]),
        ErrorKind::Unreachable => say(msgs::NOT_REACHED, &[("engine", swarm), ("reason", &e.message)]),
        ErrorKind::Failed => {
            let more = if sw::moved(e) { " — it was changed by someone else in between: nothing of this change was made, run the command again" } else { "" };
            say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", &format!("{}{more}", e.message))]);
        }
    }
    1
}

/// A target in a swarm whose manager answers.
struct At {
    d: Docker,
    swarm: String,
    obj: Obj,
    uri: String,
}

fn at(ctx: &Ctx, target: &str, what: &str, form: &str) -> Result<At, u8> {
    let uri = target.trim().trim_end_matches('/').to_string();
    let Some((swarm, obj)) = sw::split(&uri).and_then(|(s, p)| Some((s, sw::object(&p)?))) else {
        say(msgs::NOT_A_URI, &[("target", &uri), ("what", what), ("form", form)]);
        return Err(1);
    };
    let d = client(&swarm).map_err(|r| {
        say(msgs::NOT_REACHED, &[("engine", &swarm), ("reason", &r)]);
        1u8
    })?;
    d.swarm().map_err(|e| if e.kind == ErrorKind::Failed { refuse(ctx, &uri, &e.message) } else { fail(ctx, &uri, &swarm, what, "", &e) })?;
    Ok(At { d, swarm, obj, uri })
}

/// A task's state in the words of a container's.
fn state_of(t: &Task) -> &'static str {
    match t.state.as_str() {
        "running" => "running",
        "complete" | "failed" | "shutdown" | "rejected" | "orphaned" | "remove" => "exited",
        _ => "created",
    }
}

fn status_of(t: &Task) -> String {
    let mut x = format!("{} {}", t.state, t.since.split('.').next().unwrap_or("")).trim().to_string();
    if !t.error.is_empty() {
        x.push_str(&format!(" — {}", t.error));
    }
    x
}

fn task_row(swarm: &str, t: &Task) -> Value {
    json!({
        "uri": format!("{swarm}/{}", t.name), "engine": swarm, "name": t.name, "id": t.container,
        "image": t.image, "state": state_of(t), "status": status_of(t), "created": t.created, "started": if t.state == "running" { t.since.as_str() } else { "" },
        "exit_code": t.exit.unwrap_or(0), "ports": Vec::<String>::new(), "labels": t.labels, "owner": owner(&t.labels),
        "pod": "", "networks": Vec::<String>::new(), "command": t.command.join(" "),
        "namespace": t.labels.get(sw::STACK).cloned().unwrap_or_default(), "node": t.node, "workload": format!("service/{}", t.service), "slot": t.slot, "task": t.id, "task_state": t.state,
    })
}

fn service_row(swarm: &str, x: &Service) -> Value {
    json!({
        "uri": format!("{swarm}/service/{}", x.name), "engine": swarm, "namespace": x.stack, "kind": "service", "mode": x.mode, "name": x.name,
        "replicas": x.wanted, "ready": x.running, "updated": x.running, "available": x.running, "completed": x.completed, "images": [x.image], "created": x.created,
        "labels": x.labels, "owner": owner(&x.labels), "restarted": "", "ports": x.ports, "update": x.update, "update_message": x.update_message,
    })
}

/// Read every swarm among `entries`, each on its own thread: the rows of
/// those reached, how many, and the ones not reached, said as a warning.
fn gather<R: Send>(entries: &[Entry], read: impl Fn(&Docker, &str) -> vcft_docker::Result<Vec<R>> + Sync) -> (Vec<R>, usize, Vec<Value>) {
    let l: Vec<String> = entries.iter().filter_map(|e| sw::split(&e.uri)).map(|(s, _)| s).collect();
    reach(&l, |u| client(u).and_then(|d| d.swarm().and_then(|_| read(&d, u)).map_err(|e| e.message)))
}

/// Read the orchestrators `l`, each on its own thread.
pub fn reach<R: Send>(l: &[String], read: impl Fn(&str) -> Result<Vec<R>, String> + Sync) -> (Vec<R>, usize, Vec<Value>) {
    let answers = ops::each(l, |u| read(u));
    let (mut rows, mut reached, mut unreached) = (Vec::new(), 0, Vec::new());
    for (uri, a) in l.iter().zip(answers) {
        match a {
            Ok(r) => {
                rows.extend(r);
                reached += 1;
            }
            Err(reason) => {
                say(msgs::UNREACHED_WARN, &[("engine", uri), ("reason", &reason)]);
                unreached.push(json!({ "engine": uri, "reason": reason }));
            }
        }
    }
    (rows, reached, unreached)
}

/// The containers of the swarms' tasks (of each slot the newest), for `list containers`.
pub fn container_rows(entries: &[Entry], want: &[(String, String)]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |d, u| Ok(sw::current(d.tasks()?).iter().filter(|t| want.iter().all(|(k, v)| t.labels.get(k).is_some_and(|x| v.is_empty() || x == v))).map(|t| task_row(u, t)).collect()))
}

/// The services, for `list workloads`.
pub fn workload_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |d, u| Ok(d.services()?.iter().map(|x| service_row(u, x)).collect()))
}

/// The swarm's networks, for `list networks`.
pub fn network_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |d, u| {
        Ok(d.swarm_networks()?
            .into_iter()
            .map(|(n, driver, subnets, internal)| json!({ "uri": format!("{u}/network/{}", n.name), "engine": u, "name": n.name, "driver": driver, "subnets": subnets, "internal": internal, "dns": true, "labels": n.labels, "interface": "", "stack": n.stack }))
            .collect())
    })
}

/// The stacks: the services, networks, secrets and configs of one label.
pub fn stack_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |d, u| {
        let mut m: BTreeMap<String, Vec<Service>> = BTreeMap::new();
        for x in d.services()?.into_iter().filter(|x| !x.stack.is_empty()) {
            m.entry(x.stack.clone()).or_default().push(x);
        }
        Ok(m.into_iter()
            .map(|(name, l)| {
                let up = l.iter().filter(|x| x.running >= x.wanted || x.mode.ends_with("job")).count();
                let state = if up == l.len() { "running".to_string() } else { format!("{up} of {} services up", l.len()) };
                let at = l.iter().map(|x| x.updated.clone()).max().unwrap_or_default();
                json!({ "uri": format!("{u}/stack/{name}"), "engine": u, "name": name, "kind": "swarm", "state": state, "applied": at, "by": "", "containers": [], "services": l.iter().map(|x| json!({ "name": x.name, "image": x.image, "mode": x.mode, "wanted": x.wanted, "running": x.running })).collect::<Vec<_>>() })
            })
            .collect())
    })
}

/// What a probe says of a swarm: (state, reason).
pub fn probe(uri: &str) -> (String, String) {
    let Some((swarm, _)) = sw::split(uri) else { return ("unknown".into(), format!("no swarm URI ({})", sw::FORM)) };
    let read = || -> Result<String, (bool, String)> {
        let d = client(&swarm).map_err(|e| (false, e))?;
        let v = d.version().map_err(|e| (e.message.contains("refused") || e.message.contains("No such file"), e.message))?;
        let s = d.swarm().map_err(|e| (false, e.message))?;
        Ok(format!("Docker Swarm on {} {}, {} node(s), {} manager(s)", v.product, v.version, s.nodes, s.managers))
    };
    match read() {
        Ok(t) => ("running".into(), t),
        Err((down, why)) => (if down { "stopped" } else { "unknown" }.into(), why),
    }
}

// ── the commands ───────────────────────────────────────────────────────

/// The acts of vcft in a swarm (the class gate asks for these only).
pub fn acts(path: &str) -> bool {
    matches!(path, "restart workload" | "scale workload" | "update workload" | "rollback workload" | "delete workload")
}

/// The command for a target in a swarm, or `None` where it is every engine's.
pub fn route(ctx: &Ctx, path: &str, target: Option<&String>, sm: &ArgMatches) -> Option<Done> {
    let one = |k: &str| sm.try_get_one::<String>(k).ok().flatten();
    let t = target.map(|t| t.trim()).filter(|t| sw::is(t))?;
    Some(match path {
        "verify engine" | "verify platform" => verify(ctx, t),
        "show container" => show(ctx, t, false),
        "status container" => show(ctx, t, true),
        "logs container" => logs(ctx, t, sm.try_get_one::<bool>("follow").ok().flatten().copied().unwrap_or(false), one("tail")),
        "restart workload" => restart(ctx, t),
        "scale workload" => scale(ctx, t, one("replicas")),
        "update workload" => update(ctx, t, &sm.try_get_many::<String>("image").ok().flatten().map(|v| v.cloned().collect::<Vec<_>>()).unwrap_or_default(), one("timeout")),
        "rollback workload" => rollback(ctx, t, one("revision"), one("timeout")),
        "delete workload" => delete(ctx, t),
        "update node" => update_node(ctx, t, one("availability")),
        "exec container" | "attach container" => elsewhere(ctx, t),
        "add failover" | "verify start" | "remove failover" => return None,
        "list workloads" | "list containers" | "list networks" | "list stacks" | "list nodes" | "list secrets" | "list configs" | "list images" | "list volumes" | "list pods" | "list snapshots" | "list events" | "watch events" => return None,
        _ if matches!(path.split(' ').nth(1).unwrap_or(""), "engine" | "engines" | "platform" | "platforms" | "events" | "base-images") => return None,
        other => Err(refuse(ctx, t, &format!("`{other}` is not done in a swarm — there a container is a service's task: restart, scale, update, rollback and delete workload, update node; logs, show and status container"))),
    })
}

/// A node's own engine holds the session: the manager's API has none.
fn elsewhere(ctx: &Ctx, target: &str) -> Done {
    let a = at(ctx, target, "container", sw::TASK_FORM)?;
    let t = task(ctx, &a)?;
    Err(refuse(ctx, &a.uri, &format!("a swarm's manager opens no session in a task's container: it runs on node {} — exec container on that node's own Docker engine, container {}", if t.node.is_empty() { "(none yet)" } else { &t.node }, t.name)))
}

pub fn verify(ctx: &Ctx, target: &str) -> Done {
    let Some((swarm, rest)) = sw::split(target).filter(|(_, p)| p.is_empty()) else {
        say(msgs::NOT_A_URI, &[("target", target), ("what", "swarm"), ("form", sw::FORM)]);
        return Err(1);
    };
    debug_assert!(rest.is_empty());
    type Read = (vcft_docker::Version, State, Vec<sw::Node>, Vec<Service>, usize);
    let read = || -> Result<(Docker, Read), String> {
        let d = client(&swarm)?;
        let m = |e: Error| e.message;
        let r = (d.version().map_err(m)?, d.swarm().map_err(m)?, d.swarm_nodes().map_err(m)?, d.services().map_err(m)?, sw::current(d.tasks().map_err(m)?).iter().filter(|t| t.state == "running").count());
        Ok((d, r))
    };
    let (d, (v, s, nodes, services, running)) = read().map_err(|reason| {
        say(msgs::NOT_REACHED, &[("engine", &swarm), ("reason", &reason)]);
        ctx.report(&json!({ "ok": false, "engine": swarm, "target": swarm, "provider": "docker-swarm", "reached": false, "reason": reason }), "");
        1u8
    })?;
    let reachable = nodes.iter().filter(|n| n.role == "manager" && n.reachability == "reachable").count() as u64;
    let quorum = s.managers / 2 + 1;
    // how many managers may be lost until the swarm takes no change any more
    let spare = reachable.saturating_sub(quorum);
    let down: Vec<&str> = nodes.iter().filter(|n| n.state != "ready").map(|n| n.hostname.as_str()).collect();
    let what = format!("Docker Swarm on {} {}: {} node(s), {} of {} manager(s) reachable (quorum {quorum}, {spare} may be lost), {} service(s), {running} running container(s){}", v.product, v.version, nodes.len(), reachable, s.managers, services.len(), if down.is_empty() { String::new() } else { format!("; not ready: {}", down.join(", ")) });
    say(msgs::PLATFORM_REACHED, &[("platform", &swarm), ("what", &what), ("address", &d.endpoint.address())]);
    ctx.report(
        &json!({
            "ok": true, "engine": swarm, "target": swarm, "provider": "docker-swarm", "reached": true, "type": "orchestrator",
            "version": v.version, "api_version": v.api_version, "product": v.product, "swarm": s.id, "managers": s.managers, "managers_reachable": reachable, "quorum": quorum, "managers_spare": spare, "autolock": s.autolock,
            "nodes": nodes.len(), "not_ready": down, "services": services.len(), "containers": running, "images": Value::Null, "transport": d.endpoint.transport(), "address": d.endpoint.address(),
        }),
        &format!("{swarm} reached over {} — {what}", d.endpoint.address()),
    );
    Ok(())
}

/// The swarms a list reads, or exit 1 for a target that is none.
fn swarms(target: Option<&String>, nomad: bool) -> Result<Vec<Entry>, u8> {
    if nomad && target.is_some_and(|t| matches!(vcft_nomad::split(t), Some((_, vcft_nomad::Obj::Cluster)))) {
        return ops::engines_of(&ops::registry()?, target);
    }
    if let Some(t) = target.map(|t| t.trim()).filter(|t| !t.is_empty() && !sw::split(t).is_some_and(|(_, p)| p.is_empty())) {
        say(msgs::NOT_A_URI, &[("target", t), ("what", "swarm"), ("form", sw::FORM)]);
        return Err(1);
    }
    ops::engines_of(&ops::registry()?, target)
}

pub fn list_nodes(ctx: &Ctx, target: Option<&String>) -> Done {
    let entries = swarms(target, true)?;
    let (rows, reached, unreached) = gather(&entries, |d, u| {
        let tasks = sw::current(d.tasks()?);
        Ok(d.swarm_nodes()?
            .iter()
            .map(|n| {
                let mut v = serde_json::to_value(n).unwrap_or(Value::Null);
                v["uri"] = json!(format!("{u}/node/{}", n.hostname));
                v["engine"] = json!(u);
                v["containers"] = json!(tasks.iter().filter(|t| t.node_id == n.id && t.state == "running").count());
                v
            })
            .collect())
    });
    // the nodes of the Nomad clusters beside them
    let (more, r2, u2) = crate::nomad::node_rows(&entries);
    let (rows, reached, unreached) = ([rows, more].concat(), reached + r2, [unreached, u2].concat());
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let text = if rows.is_empty() {
        "no node".to_string()
    } else {
        out::table(
            &["NODE", "ROLE", "AVAILABILITY", "STATE", "CONTAINERS", "ENGINE VERSION", "ADDRESS", "PLATFORM"],
            &rows.iter().map(|r| vec![s(r, "hostname"), if r["leader"] == true { "manager (leader)".into() } else { s(r, "role") }, s(r, "availability"), s(r, "state"), r["containers"].to_string(), s(r, "engine_version"), s(r, "address"), s(r, "engine")]).collect::<Vec<_>>(),
        )
    };
    listed("nodes", &rows, reached, &unreached);
    ctx.report(&json!({ "nodes": rows, "unreached": unreached }), &text);
    Ok(())
}

fn listed(what: &str, rows: &[Value], reached: usize, unreached: &[Value]) {
    say(msgs::SUMMARY, &[("target", "orchestrators"), ("summary", &format!("{} {what} on {reached} platform(s){}", rows.len(), ops::unreached_note(unreached)))]);
}

/// `list secrets`, `list configs`: their names, never what is in them.
pub fn list_named(ctx: &Ctx, target: Option<&String>, what: &str) -> Done {
    let (rows, reached, unreached) = gather(&swarms(target, false)?, |d, u| {
        let l = if what == "secrets" { d.secrets()? } else { d.configs()? };
        Ok(l.iter().map(|x| json!({ "engine": u, "id": x.id, "name": x.name, "stack": x.stack, "created": x.created, "labels": x.labels })).collect())
    });
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let text = if rows.is_empty() { format!("no {}", what.trim_end_matches('s')) } else { out::table(&["NAME", "STACK", "CREATED", "SWARM"], &rows.iter().map(|r| vec![s(r, "name"), s(r, "stack"), s(r, "created"), s(r, "engine")]).collect::<Vec<_>>()) };
    listed(what, &rows, reached, &unreached);
    ctx.report(&json!({ what: rows, "unreached": unreached }), &text);
    Ok(())
}

/// The task a container's URI names: by its id, else the newest of its slot.
fn task(ctx: &Ctx, a: &At) -> Result<Task, u8> {
    let Obj::Task(name) = &a.obj else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "container"), ("form", sw::TASK_FORM)]);
        return Err(1);
    };
    let all = a.d.tasks().map_err(|e| fail(ctx, &a.uri, &a.swarm, "container", name, &e))?;
    let hit = all.iter().find(|t| t.name == *name).cloned().or_else(|| sw::current(all).into_iter().find(|t| format!("{}.{}", t.service, t.slot) == *name || format!("{}.{}", t.service, t.node) == *name));
    hit.ok_or_else(|| {
        say(msgs::NO_CONTAINER, &[("name", name), ("engine", &a.swarm)]);
        1
    })
}

fn show(ctx: &Ctx, target: &str, status_only: bool) -> Done {
    let a = at(ctx, target, "container", sw::TASK_FORM)?;
    let t = task(ctx, &a)?;
    let uri = format!("{}/{}", a.swarm, t.name);
    let code = t.exit.map(|c| format!(", exit {c}")).unwrap_or_default();
    if status_only {
        let detail = format!("{code}{}", if t.error.is_empty() { String::new() } else { format!(" — {}", t.error) });
        say(msgs::STATUS, &[("target", &uri), ("state", state_of(&t)), ("detail", &detail)]);
        ctx.report(&json!({ "uri": uri, "state": state_of(&t), "running": t.state == "running", "paused": false, "exit_code": t.exit.unwrap_or(0), "health": "", "oom_killed": false, "error": t.error, "started": t.since, "finished": "", "task_state": t.state, "desired": t.desired, "node": t.node }), &format!("{uri}: {}{detail}", state_of(&t)));
        return Ok(());
    }
    let mut v = task_row(&a.swarm, &t);
    v["running"] = json!(t.state == "running");
    v["desired"] = json!(t.desired);
    let text = format!(
        "{} — {uri}\nstate: {} ({}{code}), wanted: {}\nimage: {}\ncommand: {}\nservice: {}, slot {}\nnode: {}\ncontainer: {}\nlabels: {}\nowner: {}\ncreated {}",
        t.name,
        state_of(&t),
        status_of(&t),
        t.desired,
        t.image,
        if t.command.is_empty() { "the image's".into() } else { t.command.join(" ") },
        t.service,
        t.slot,
        if t.node.is_empty() { "none yet" } else { &t.node },
        if t.container.is_empty() { "none yet" } else { &t.container },
        ops::fmt_labels(&t.labels),
        owner(&t.labels).unwrap_or_else(|| "the customer".into()),
        t.created
    );
    ctx.report(&v, &text);
    Ok(())
}

fn logs(ctx: &Ctx, target: &str, follow: bool, tail: Option<&String>) -> Done {
    let a = at(ctx, target, "container", sw::TASK_FORM)?;
    let n = match tail.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        None => Some(200),
        Some("0") => None,
        Some(s) => Some(s.parse::<u64>().map_err(|_| bad("tail", s, "a number of lines (0 = the whole log)"))?),
    };
    let t = task(ctx, &a)?;
    let mut kept = Vec::new();
    let json_out = ctx.json() && !follow;
    a.d.task_logs(&t.id, n, follow, &mut |stream, b| {
        if json_out {
            kept.extend_from_slice(b);
        } else if stream == 2 {
            let _ = std::io::stderr().write_all(b);
        } else {
            let _ = std::io::stdout().write_all(b).and_then(|_| std::io::stdout().flush());
        }
    })
    .map_err(|e| fail(ctx, &a.uri, &a.swarm, "container", &t.name, &e))?;
    if json_out {
        ctx.report(&json!({ "target": format!("{}/{}", a.swarm, t.name), "lines": String::from_utf8_lossy(&kept).lines().collect::<Vec<_>>() }), "");
    }
    Ok(())
}

/// The service a its object flag names, as the manager has it.
fn service(ctx: &Ctx, target: &str) -> Result<(At, String, Value, Service), u8> {
    let a = at(ctx, target, "workload", sw::SERVICE_FORM)?;
    let name = match &a.obj {
        Obj::Service(n) => n.clone(),
        // a container's: the service it is a task of
        Obj::Task(_) => task(ctx, &a)?.service,
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "workload"), ("form", sw::SERVICE_FORM)]);
            return Err(1);
        }
    };
    let uri = format!("{}/service/{name}", a.swarm);
    let v = a.d.service(&name).map_err(|e| fail(ctx, &uri, &a.swarm, "service", &name, &e))?;
    // the counts stand in the list alone
    let x = a.d.services().ok().and_then(|l| l.into_iter().find(|x| x.name == name)).unwrap_or_else(|| sw::service_of(&v));
    not_owned(ctx, &uri, &x.labels)?;
    Ok((a, uri, v, x))
}

fn up(x: &Service) -> String {
    format!("{}/{} running", x.running, x.wanted)
}

fn post(ctx: &Ctx, a: &At, uri: &str, name: &str, call: &(String, Value)) -> Result<Vec<String>, u8> {
    a.d.send(&ctx.command, call).map_err(|e| {
        events::record(&ctx.command, uri, "failed", &e.message);
        fail(ctx, uri, &a.swarm, "service", name, &e)
    })
}

fn restart(ctx: &Ctx, target: &str) -> Done {
    let (a, uri, v, x) = service(ctx, target)?;
    let mut spec = v["Spec"].clone();
    let n = spec["TaskTemplate"]["ForceUpdate"].as_u64().unwrap_or(0) + 1;
    spec["TaskTemplate"]["ForceUpdate"] = json!(n);
    let call = Docker::service_call(&v, &spec, false);
    if ctx.dry {
        return preview(ctx, &uri, &[format!("POST {} (TaskTemplate.ForceUpdate={n})", call.0)], &up(&x), &format!("the service {} would be restarted: its {} task(s) replaced in the order of its update settings", x.name, x.wanted));
    }
    post(ctx, &a, &uri, &x.name, &call)?;
    let detail = if uri == a.uri { "forced rolling update".to_string() } else { format!("forced rolling update — the service of {}", a.uri) };
    done(ctx, &uri, &up(&x), "restarting", &detail, json!({ "workload": service_row(&a.swarm, &x), "force_update": n, "asked_for": a.uri }))
}

fn scale(ctx: &Ctx, target: &str, replicas: Option<&String>) -> Done {
    let n = match replicas.map(|r| r.trim()).filter(|r| !r.is_empty()) {
        Some(r) => r.parse::<u64>().ok().filter(|n| *n <= 10_000).ok_or_else(|| bad("replicas", r, "a number of replicas, 0 to 10000"))?,
        None => return Err(ops::need(None, "--replicas", "the number of replicas the workload shall have").err().unwrap_or(1)),
    };
    let (a, uri, v, x) = service(ctx, target)?;
    match x.mode.as_str() {
        "replicated" => {}
        "global" => return Err(refuse(ctx, &uri, "a global service runs one task on every node it may run on — it has no replicas to scale")),
        _ => return Err(refuse(ctx, &uri, "a job service runs its tasks to their end — it has no replicas to scale")),
    }
    let mut spec = v["Spec"].clone();
    spec["Mode"] = json!({ "Replicated": { "Replicas": n } });
    let call = Docker::service_call(&v, &spec, false);
    if ctx.dry {
        return preview(ctx, &uri, &[format!("POST {} (Mode.Replicated.Replicas={n})", call.0)], &format!("{} replica(s), {}", x.wanted, up(&x)), &format!("the service {} would be scaled from {} to {n} replica(s)", x.name, x.wanted));
    }
    post(ctx, &a, &uri, &x.name, &call)?;
    done(ctx, &uri, &format!("{} replica(s)", x.wanted), &format!("{n} replica(s)"), "", json!({ "replicas_before": x.wanted, "replicas": n }))
}

/// Send the change and wait until the swarm says its update is done.
fn roll(ctx: &Ctx, got: &(At, String, Value, Service), call: &(String, Value), detail: &str, timeout: Option<&String>) -> Done {
    let (a, uri, v, x) = got;
    let limit = crate::update::limit(timeout)?;
    if ctx.dry {
        return preview(ctx, uri, &[format!("POST {}", call.0)], &up(x), &format!("{detail}; the tasks would be replaced in the order of the service's update settings"));
    }
    let before = v["UpdateStatus"]["StartedAt"].as_str().unwrap_or("").to_string();
    let warnings = post(ctx, a, uri, &x.name, call)?;
    let after = |a: &At| a.d.services().ok().and_then(|l| l.into_iter().find(|s| s.name == x.name)).unwrap_or_else(|| x.clone());
    // nothing runs: there is no task to replace, and no update to wait for
    if x.wanted == 0 || x.mode.ends_with("job") {
        return done(ctx, uri, &up(x), &up(&after(a)), detail, json!({ "images_before": [x.image], "warnings": warnings }));
    }
    let not_done = |why: &str| {
        events::record(&ctx.command, uri, "failed", why);
        say(msgs::FAILED, &[("command", &ctx.command), ("target", uri), ("reason", why)]);
        1u8
    };
    let began = Instant::now();
    loop {
        let now = a.d.service(&x.name).map_err(|e| fail(ctx, uri, &a.swarm, "service", &x.name, &e))?;
        match sw::rolled(&now, &before) {
            Rolled::Done => {
                let s = after(a);
                return done(ctx, uri, &up(x), &up(&s), detail, json!({ "workload": service_row(&a.swarm, &s), "images_before": [x.image], "images": [s.image], "warnings": warnings }));
            }
            Rolled::Stopped(why) => return Err(not_done(&format!("{why}{} — rollback workload returns to the former one", failing(a, &x.name)))),
            Rolled::Going if began.elapsed() >= limit => return Err(not_done(&format!("not every task is the new one's after {} s ({}){} — rollback workload returns to the former one", limit.as_secs(), up(&after(a)), failing(a, &x.name)))),
            Rolled::Going => std::thread::sleep(sw::LOOK),
        }
    }
}

/// Why its newest tasks do not run, in their own words.
fn failing(a: &At, service: &str) -> String {
    let mut l: Vec<Task> = a.d.tasks().unwrap_or_default().into_iter().filter(|t| t.service == service && !t.error.is_empty()).collect();
    l.sort_by(|a, b| b.created.cmp(&a.created));
    l.first().map(|t| format!(" ({}: {})", t.node, t.error)).unwrap_or_default()
}

fn update(ctx: &Ctx, target: &str, images: &[String], timeout: Option<&String>) -> Done {
    let got = service(ctx, target)?;
    let (a, uri, v, x) = &got;
    let want = match images {
        [i] => i.trim().strip_prefix(&format!("{}=", x.name)).unwrap_or(i.trim()).to_string(),
        _ => String::new(),
    };
    if !vcft_podman::uri::is_reference(&want) || want.contains('=') {
        return Err(bad("image", &images.join(" "), "one image reference — a service has one container"));
    }
    let detail = format!("{} → {want}", x.image);
    if want == x.image {
        let why = "nothing to change: it has this image";
        return if ctx.dry { preview(ctx, uri, &[], &up(x), why) } else { done(ctx, uri, &up(x), &up(x), why, Value::Null) };
    }
    let mut spec = v["Spec"].clone();
    // the digest the registry gives now, so that every node runs the same image
    let pinned = if want.contains('@') { None } else { a.d.digest(&want) };
    spec["TaskTemplate"]["ContainerSpec"]["Image"] = json!(pinned.as_ref().map(|d| format!("{want}@{d}")).unwrap_or_else(|| want.clone()));
    let detail = if pinned.is_none() && !want.contains('@') { format!("{detail} (the manager got no digest of it: each node resolves the name itself)") } else { detail };
    roll(ctx, &got, &Docker::service_call(v, &spec, false), &detail, timeout)
}

fn rollback(ctx: &Ctx, target: &str, revision: Option<&String>, timeout: Option<&String>) -> Done {
    let got = service(ctx, target)?;
    let (_, uri, v, x) = &got;
    if let Some(r) = revision.map(|r| r.trim()).filter(|r| !r.is_empty()) {
        return Err(bad("revision", r, "left out: a swarm keeps one former specification of a service"));
    }
    if v["PreviousSpec"].is_null() {
        return Err(refuse(ctx, uri, "it has no former specification: it was not changed since it was made"));
    }
    let detail = format!("{} → {} (the former specification)", x.image, x.former_image);
    roll(ctx, &got, &Docker::service_call(v, &v["Spec"], true), &detail, timeout)
}

fn delete(ctx: &Ctx, target: &str) -> Done {
    let (a, uri, _, x) = service(ctx, target)?;
    if !matches!(a.obj, Obj::Service(_)) {
        return Err(refuse(ctx, &a.uri, &format!("this is a container: the swarm starts another in its place — name the service to delete it ({uri})")));
    }
    if ctx.dry {
        return preview(ctx, &uri, &[format!("DELETE /services/{}", x.name)], &up(&x), &format!("the service {} would be deleted with its {} task(s); its volumes, networks, secrets and configs stay", x.name, x.running));
    }
    a.d.service_delete(&x.name).map_err(|e| {
        events::record(&ctx.command, &uri, "failed", &e.message);
        fail(ctx, &uri, &a.swarm, "service", &x.name, &e)
    })?;
    done(ctx, &uri, &up(&x), "deleted", "its volumes, networks, secrets and configs stay", json!({ "workload": service_row(&a.swarm, &x) }))
}

fn update_node(ctx: &Ctx, target: &str, availability: Option<&String>) -> Done {
    let want = availability.map(|v| v.trim().to_string()).unwrap_or_default();
    if !matches!(want.as_str(), "active" | "pause" | "drain") {
        return Err(bad("availability", &want, "active (takes tasks) · pause (takes no new one, keeps its own) · drain (its tasks move to other nodes)"));
    }
    let a = at(ctx, target, "node", sw::NODE_FORM)?;
    let Obj::Node(name) = a.obj.clone() else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "node"), ("form", sw::NODE_FORM)]);
        return Err(1);
    };
    let v = a.d.swarm_node(&name).map_err(|e| fail(ctx, &a.uri, &a.swarm, "node", &name, &e))?;
    let n = sw::nodes_of(&json!([v])).remove(0);
    not_owned(ctx, &a.uri, &n.labels)?;
    if n.availability == want {
        return if ctx.dry { preview(ctx, &a.uri, &[], &n.availability, "nothing to change") } else { done(ctx, &a.uri, &n.availability, &want, "nothing to change", Value::Null) };
    }
    let tasks: Vec<Task> = a.d.tasks().unwrap_or_default().into_iter().filter(|t| t.node_id == n.id && t.state == "running").collect();
    let others = a.d.swarm_nodes().unwrap_or_default().iter().filter(|x| x.id != n.id && x.availability == "active" && x.state == "ready").count();
    let detail = match want.as_str() {
        "drain" if others == 0 && !tasks.is_empty() => format!("its {} container(s) stop, and no other active node is there to take them", tasks.len()),
        "drain" => format!("its {} container(s) move to {others} other node(s); those of global services and jobs end", tasks.len()),
        "pause" => format!("it takes no new task; its {} container(s) keep running", tasks.len()),
        _ => "it takes tasks again; the running ones stay where they are".to_string(),
    };
    let call = Docker::node_call(&v, &want);
    if ctx.dry {
        return preview(ctx, &a.uri, &[format!("POST {} (Availability={want})", call.0)], &n.availability, &detail);
    }
    a.d.send(&ctx.command, &call).map_err(|e| {
        events::record(&ctx.command, &a.uri, "failed", &e.message);
        fail(ctx, &a.uri, &a.swarm, "node", &name, &e)
    })?;
    done(ctx, &a.uri, &n.availability, &want, &detail, json!({ "node": n.hostname, "role": n.role, "containers": tasks.iter().map(|t| t.name.clone()).collect::<Vec<_>>() }))
}

/// A command of a swarm with a target that is none (a swarm's never comes here).
pub fn no_swarm(target: Option<&String>, what: &str, form: &str) -> Done {
    let t = ops::need(target, what, form)?;
    say(msgs::NOT_A_URI, &[("target", t), ("what", what), ("form", form)]);
    Err(1)
}

/// The labels of a swarm's object, for the access check's four eyes.
pub fn labels_of(target: &str) -> Option<BTreeMap<String, String>> {
    let (s, p) = sw::split(target)?;
    let d = client(&s).ok()?;
    match sw::object(&p)? {
        Obj::Service(n) => d.service(&n).ok().map(|v| sw::service_of(&v).labels),
        Obj::Task(n) => d.tasks().ok()?.into_iter().find(|t| t.name == n || format!("{}.{}", t.service, t.slot) == n).map(|t| t.labels),
        Obj::Node(n) => d.swarm_node(&n).ok().map(|v| sw::nodes_of(&json!([v])).remove(0).labels),
        Obj::Swarm => None,
    }
}
