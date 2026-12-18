//! NOMAD — a HashiCorp Nomad cluster as a container platform (the provider
//! `nomad`, the crate `vcft-nomad`), with the commands a Kubernetes
//! platform and a swarm have: `list containers` (the tasks of the
//! allocations), `show`, `status` and `logs container`, `list workloads`
//! (the task groups of the jobs), `restart`, `scale`, `update`, `rollback`
//! and `delete workload`, `list nodes`, `update node`, `verify platform`.
//!
//! The objects of a cluster: `<nomad>/<namespace>/job/<job>/<group>` (a
//! workload; the group is left out where the job has one),
//! `<nomad>/<namespace>/<allocation>/<task>` (a container; the start of the
//! allocation's id is enough), `<nomad>/node/<name or id>`. Everything is
//! read live; a change is recorded in vcft's events, refused on what
//! belongs to AO (`ao.owner` in the meta of the job, its group or task, or
//! the container's labels), and previewed by `--dry-run`. Nomad's scheduler
//! places the tasks and starts them again: vcft never does.

use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};

use clap::ArgMatches;
use serde_json::{json, Value};
use vcft_nomad::{self as nm, Error, ErrorKind, Nomad, Obj, Rolled, Task, Workload};

use crate::kube::preview;
use crate::ops::{self, bad, done, not_owned, owner, refuse, say, Ctx, Done};
use crate::registry::Entry;
use crate::{events, msgs};

type Call = (&'static str, String, Value);

const LOOK: Duration = Duration::from_millis(500);

pub fn client(cluster: &str) -> Result<Nomad, String> {
    let values = crate::platform::read_cred(cluster)?.map(|c| c.values).unwrap_or_default();
    let ep = nm::endpoint(cluster, &values)?;
    Ok(Nomad::new(ep, Duration::from_secs(crate::platform::secs("vcft.api.timeout", 30)), values.get("TOKEN").map_or("", String::as_str)))
}

fn fail(ctx: &Ctx, target: &str, cluster: &str, kind: &str, name: &str, e: &Error) -> u8 {
    match e.kind {
        ErrorKind::NotFound if kind == "container" => say(msgs::NO_CONTAINER, &[("name", name), ("engine", cluster)]),
        ErrorKind::NotFound => say(msgs::NO_OBJECT, &[("kind", kind), ("name", name), ("engine", cluster)]),
        ErrorKind::Unreachable => say(msgs::NOT_REACHED, &[("engine", cluster), ("reason", &e.message)]),
        ErrorKind::Failed => say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", &e.message)]),
    }
    1
}

struct At {
    c: Nomad,
    cluster: String,
    obj: Obj,
    uri: String,
}

fn at(target: &str, what: &str, form: &str) -> Result<At, u8> {
    let uri = target.trim().trim_end_matches('/').to_string();
    let Some((cluster, obj)) = nm::split(&uri) else {
        say(msgs::NOT_A_URI, &[("target", &uri), ("what", what), ("form", form)]);
        return Err(1);
    };
    let c = client(&cluster).map_err(|r| {
        say(msgs::NOT_REACHED, &[("engine", &cluster), ("reason", &r)]);
        1u8
    })?;
    Ok(At { c, cluster, obj, uri })
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn state_of(t: &Task) -> &'static str {
    match t.state.as_str() {
        "running" => "running",
        "dead" => "exited",
        _ => "created",
    }
}

fn task_uri(cluster: &str, t: &Task) -> String {
    format!("{cluster}/{}/{}/{}", nm::enc(&t.namespace), short(&t.allocation), nm::enc(&t.name))
}

fn work_uri(cluster: &str, w: &Workload) -> String {
    format!("{cluster}/{}/job/{}/{}", nm::enc(&w.namespace), nm::enc(&w.job), nm::enc(&w.group))
}

fn task_row(cluster: &str, t: &Task) -> Value {
    json!({
        "uri": task_uri(cluster, t), "engine": cluster, "name": format!("{}/{}", short(&t.allocation), t.name), "id": t.allocation,
        "image": t.image, "state": state_of(t), "status": t.message, "created": t.created, "started": t.started,
        "exit_code": t.exit.unwrap_or(0), "ports": Vec::<String>::new(), "labels": t.labels, "owner": owner(&t.labels),
        "pod": t.alloc_name, "networks": Vec::<String>::new(), "command": t.command.join(" "), "restarts": t.restarts, "failed": t.failed,
        "namespace": t.namespace, "node": t.node, "workload": format!("job/{}/{}", nm::enc(&t.job), nm::enc(&t.group)), "driver": t.driver, "task_state": t.state,
    })
}

fn work_row(cluster: &str, w: &Workload) -> Value {
    json!({
        "uri": work_uri(cluster, w), "engine": cluster, "namespace": w.namespace, "kind": "job", "mode": w.mode, "name": format!("{}/{}", w.job, w.group), "job": w.job, "group": w.group,
        "replicas": w.wanted, "ready": w.running, "updated": w.running, "available": w.running, "completed": w.completed, "failed": w.failed, "images": w.images, "created": w.created,
        "labels": w.labels, "owner": owner(&w.labels), "restarted": "", "status": w.status, "version": w.version,
    })
}

fn gather(entries: &[Entry], read: impl Fn(&Nomad, &str) -> nm::Result<Vec<Value>> + Sync) -> (Vec<Value>, usize, Vec<Value>) {
    let l: Vec<String> = entries.iter().filter(|e| nm::is(&e.uri)).filter_map(|e| nm::split(&e.uri)).map(|(c, _)| c).collect();
    crate::swarm::reach(&l, |u| client(u).and_then(|c| read(&c, u).map_err(|e| e.message)))
}

/// The tasks, for `list containers`.
pub fn container_rows(entries: &[Entry], want: &[(String, String)]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |c, u| Ok(c.tasks()?.iter().filter(|t| want.iter().all(|(k, v)| t.labels.get(k).is_some_and(|x| v.is_empty() || x == v))).map(|t| task_row(u, t)).collect()))
}

/// The jobs' groups, for `list workloads`.
pub fn workload_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |c, u| Ok(c.workloads()?.iter().map(|w| work_row(u, w)).collect()))
}

/// The client nodes, for `list nodes`.
pub fn node_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |c, u| {
        let tasks = c.tasks()?;
        Ok(c.nodes()?
            .iter()
            .map(|n| {
                let mut v = serde_json::to_value(n).unwrap_or(Value::Null);
                v["uri"] = json!(format!("{u}/node/{}", nm::enc(&n.hostname)));
                v["engine"] = json!(u);
                v["containers"] = json!(tasks.iter().filter(|t| t.node_id == n.id && t.state == "running").count());
                v
            })
            .collect())
    })
}

/// What a probe says of a cluster: (state, reason).
pub fn probe(uri: &str) -> (String, String) {
    let Some((cluster, _)) = nm::split(uri) else { return ("unknown".into(), format!("no Nomad URI ({})", nm::FORM)) };
    match client(&cluster).and_then(|c| c.cluster().map_err(|e| e.message)) {
        Ok((v, region, alive, servers)) => ("running".into(), format!("Nomad {v}, region {region}, {alive} of {servers} server(s) alive")),
        Err(why) => (if why.contains("refused") || why.contains("No such file") { "stopped" } else { "unknown" }.into(), why),
    }
}

/// The acts of vcft on a cluster (the class gate asks for these only).
pub fn acts(path: &str) -> bool {
    crate::swarm::acts(path)
}

/// The command for a target on a cluster, or `None` where it is every engine's.
pub fn route(ctx: &Ctx, path: &str, target: Option<&String>, sm: &ArgMatches) -> Option<Done> {
    let one = |k: &str| sm.try_get_one::<String>(k).ok().flatten();
    let t = target.map(|t| t.trim()).filter(|t| nm::is(t))?;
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
        "add failover" | "verify start" | "remove failover" => return None,
        _ if path.starts_with("list ") && !matches!(path, "list files" | "list secrets" | "list configs") => return None,
        _ if matches!(path.split(' ').nth(1).unwrap_or(""), "engine" | "engines" | "platform" | "platforms" | "events" | "base-images") => return None,
        other => Err(refuse(ctx, t, &format!("`{other}` is not done on a Nomad cluster — there a container is a task of a job: restart, scale, update, rollback and delete workload, update node; logs, show and status container; a session is the Docker engine's of the node it runs on"))),
    })
}

pub fn verify(ctx: &Ctx, target: &str) -> Done {
    let a = at(target, "Nomad cluster", nm::FORM)?;
    if a.obj != Obj::Cluster {
        say(msgs::NOT_A_URI, &[("target", target), ("what", "Nomad cluster"), ("form", nm::FORM)]);
        return Err(1);
    }
    let read = || -> nm::Result<_> { Ok((a.c.cluster()?, a.c.nodes()?, a.c.workloads()?, a.c.tasks()?)) };
    let ((version, region, alive, servers), nodes, work, tasks) = read().map_err(|e| {
        say(msgs::NOT_REACHED, &[("engine", &a.cluster), ("reason", &e.message)]);
        ctx.report(&json!({ "ok": false, "engine": a.cluster, "target": a.cluster, "provider": "nomad", "reached": false, "reason": e.message }), "");
        1u8
    })?;
    let running = tasks.iter().filter(|t| t.state == "running").count();
    let quorum = servers / 2 + 1;
    let spare = alive.saturating_sub(quorum);
    let down: Vec<&str> = nodes.iter().filter(|n| n.state != "ready").map(|n| n.hostname.as_str()).collect();
    let what = format!("Nomad {version}, region {region}: {} node(s), {alive} of {servers} server(s) alive (quorum {quorum}, {spare} may be lost), {} workload(s), {running} running container(s){}", nodes.len(), work.len(), if down.is_empty() { String::new() } else { format!("; not ready: {}", down.join(", ")) });
    say(msgs::PLATFORM_REACHED, &[("platform", &a.cluster), ("what", &what), ("address", &a.c.endpoint.address())]);
    ctx.report(
        &json!({
            "ok": true, "engine": a.cluster, "target": a.cluster, "provider": "nomad", "reached": true, "type": "orchestrator", "product": "Nomad", "version": version, "region": region,
            "managers": servers, "managers_reachable": alive, "quorum": quorum, "managers_spare": spare, "nodes": nodes.len(), "not_ready": down, "workloads": work.len(), "containers": running, "images": Value::Null,
            "transport": a.c.endpoint.transport(), "address": a.c.endpoint.address(),
        }),
        &format!("{} reached over {} — {what}", a.cluster, a.c.endpoint.address()),
    );
    Ok(())
}

/// The task a container's URI names.
fn task(ctx: &Ctx, a: &At) -> Result<Task, u8> {
    let Obj::Task(ns, alloc, name) = &a.obj else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "container"), ("form", nm::TASK_FORM)]);
        return Err(1);
    };
    let l: Vec<Task> = a.c.tasks().map_err(|e| fail(ctx, &a.uri, &a.cluster, "container", alloc, &e))?.into_iter().filter(|t| t.namespace == *ns && alloc.len() >= 4 && t.allocation.starts_with(alloc.as_str()) && (name.is_empty() || t.name == *name)).collect();
    match l.len() {
        1 => Ok(l.into_iter().next().expect("one")),
        0 => {
            say(msgs::NO_CONTAINER, &[("name", &format!("{alloc}/{name}")), ("engine", &a.cluster)]);
            Err(1)
        }
        _ => Err(refuse(ctx, &a.uri, &format!("it names several containers ({}) — name one", l.iter().map(|t| format!("{}/{}", t.allocation, t.name)).collect::<Vec<_>>().join(", ")))),
    }
}

fn show(ctx: &Ctx, target: &str, status_only: bool) -> Done {
    let a = at(target, "container", nm::TASK_FORM)?;
    let t = task(ctx, &a)?;
    let uri = task_uri(&a.cluster, &t);
    let code = t.exit.map(|c| format!(", exit {c}")).unwrap_or_default();
    if status_only {
        let detail = format!("{code} — {}", t.message);
        say(msgs::STATUS, &[("target", &uri), ("state", state_of(&t)), ("detail", &detail)]);
        ctx.report(&json!({ "uri": uri, "state": state_of(&t), "running": t.state == "running", "paused": false, "exit_code": t.exit.unwrap_or(0), "health": "", "oom_killed": false, "error": if t.failed { t.message.as_str() } else { "" }, "started": t.started, "finished": "", "task_state": t.state, "node": t.node }), &format!("{uri}: {}{detail}", state_of(&t)));
        return Ok(());
    }
    let mut v = task_row(&a.cluster, &t);
    v["running"] = json!(t.state == "running");
    let text = format!(
        "{}/{} — {uri}\nstate: {} ({}{code}), restarted {} time(s)\ndriver: {}\nimage: {}\ncommand: {}\njob: {}, group {}, allocation {} ({})\nnode: {}\nlabels: {}\nowner: {}\ncreated {}",
        short(&t.allocation),
        t.name,
        state_of(&t),
        t.message,
        t.restarts,
        t.driver,
        if t.image.is_empty() { "none (the driver runs no image)" } else { &t.image },
        if t.command.is_empty() { "the image's".into() } else { t.command.join(" ") },
        t.job,
        t.group,
        t.alloc_name,
        t.allocation,
        if t.node.is_empty() { "none yet" } else { &t.node },
        ops::fmt_labels(&t.labels),
        owner(&t.labels).unwrap_or_else(|| "the customer".into()),
        t.created
    );
    ctx.report(&v, &text);
    Ok(())
}

fn logs(ctx: &Ctx, target: &str, follow: bool, tail: Option<&String>) -> Done {
    let a = at(target, "container", nm::TASK_FORM)?;
    let n = match tail.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        None => Some(200),
        Some("0") => None,
        Some(s) => Some(s.parse::<u64>().map_err(|_| bad("tail", s, "a number of lines (0 = the whole log)"))?),
    };
    let t = task(ctx, &a)?;
    let mut kept = Vec::new();
    let json_out = ctx.json() && !follow;
    a.c.logs(&t, n, follow, &mut |stream, b| {
        if json_out {
            kept.extend_from_slice(b);
        } else if stream == 2 {
            let _ = std::io::stderr().write_all(b);
        } else {
            let _ = std::io::stdout().write_all(b).and_then(|_| std::io::stdout().flush());
        }
    })
    .map_err(|e| fail(ctx, &a.uri, &a.cluster, "container", &t.name, &e))?;
    if json_out {
        ctx.report(&json!({ "target": task_uri(&a.cluster, &t), "lines": String::from_utf8_lossy(&kept).lines().collect::<Vec<_>>() }), "");
    }
    Ok(())
}

/// The workload a its object flag names: the cluster, the job as it is, its group.
struct Work {
    a: At,
    uri: String,
    job: Value,
    w: Workload,
    groups: usize,
}

fn read_group(c: &Nomad, ns: &str, job: &str, group: &str) -> nm::Result<Option<Workload>> {
    Ok(c.workloads()?.into_iter().find(|w| w.namespace == ns && w.job == job && w.group == group))
}

fn work(ctx: &Ctx, target: &str) -> Result<Work, u8> {
    let a = at(target, "workload", nm::JOB_FORM)?;
    let (ns, id, group) = match &a.obj {
        Obj::Job(n, j, g) => (n.clone(), j.clone(), g.clone()),
        // a container's: the group it is a task of
        Obj::Task(..) => {
            let t = task(ctx, &a)?;
            (t.namespace, t.job, t.group)
        }
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "workload"), ("form", nm::JOB_FORM)]);
            return Err(1);
        }
    };
    let job = a.c.job(&ns, &id).map_err(|e| fail(ctx, &a.uri, &a.cluster, "job", &id, &e))?;
    let names: Vec<String> = job["TaskGroups"].as_array().into_iter().flatten().filter_map(|g| g["Name"].as_str().map(str::to_string)).collect();
    let group = match (group.as_str(), names.as_slice()) {
        ("", [one]) => one.clone(),
        ("", _) => return Err(refuse(ctx, &a.uri, &format!("the job has several groups: name one ({})", names.join(", ")))),
        (g, l) if l.iter().any(|x| x == g) => group,
        _ => return Err(fail(ctx, &a.uri, &a.cluster, "group", &group, &Error { kind: ErrorKind::NotFound, message: String::new() })),
    };
    let w = read_group(&a.c, &ns, &id, &group).map_err(|e| fail(ctx, &a.uri, &a.cluster, "job", &id, &e))?.ok_or(1u8)?;
    let uri = work_uri(&a.cluster, &w);
    not_owned(ctx, &uri, &w.labels)?;
    Ok(Work { a, uri, job, w, groups: names.len() })
}

fn up(w: &Workload) -> String {
    format!("{}/{} running", w.running, w.wanted)
}

fn said(c: &Call) -> String {
    format!("{} {}", c.0, c.1)
}

impl Work {
    fn now(&self) -> Workload {
        read_group(&self.a.c, &self.w.namespace, &self.w.job, &self.w.group).ok().flatten().unwrap_or_else(|| self.w.clone())
    }

    fn send(&self, ctx: &Ctx, c: &Call) -> Result<Value, u8> {
        self.a.c.send(c).map_err(|e| {
            events::record(&ctx.command, &self.uri, "failed", &e.message);
            fail(ctx, &self.uri, &self.a.cluster, "job", &self.w.job, &e)
        })
    }

    fn not_done(&self, ctx: &Ctx, why: &str) -> u8 {
        events::record(&ctx.command, &self.uri, "failed", why);
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &self.uri), ("reason", why)]);
        1
    }

    fn tasks(&self) -> nm::Result<Vec<Task>> {
        Ok(self.a.c.tasks()?.into_iter().filter(|t| t.namespace == self.w.namespace && t.job == self.w.job && t.group == self.w.group).collect())
    }

    /// Why its newest tasks do not run, in the client's words.
    fn failing(&self) -> String {
        let mut l: Vec<Task> = self.tasks().unwrap_or_default().into_iter().filter(|t| t.state != "running").collect();
        l.sort_by(|a, b| b.created.cmp(&a.created));
        l.first().map(|t| format!(" ({}: {})", t.node, t.message)).unwrap_or_default()
    }
}

/// One allocation after the other, the next when the tasks of the last run again.
fn restart(ctx: &Ctx, target: &str) -> Done {
    let k = work(ctx, target)?;
    let tasks = k.tasks().map_err(|e| fail(ctx, &k.uri, &k.a.cluster, "job", &k.w.job, &e))?;
    let mut allocs: Vec<String> = tasks.iter().filter(|t| t.state == "running" && t.wanted).map(|t| t.allocation.clone()).collect();
    allocs.dedup();
    let calls: Vec<Call> = allocs.iter().map(|a| nm::restart(&k.w.namespace, a)).collect();
    if allocs.is_empty() {
        return Err(refuse(ctx, &k.uri, "none of its tasks runs: there is nothing to restart"));
    }
    if ctx.dry {
        return preview(ctx, &k.uri, &calls.iter().map(said).collect::<Vec<_>>(), &up(&k.w), &format!("{} allocation(s) would be restarted in their place, one after the other", allocs.len()));
    }
    let limit = crate::update::limit(None)?;
    for (a, c) in allocs.iter().zip(&calls) {
        let started = |l: &[Task]| l.iter().filter(|t| t.allocation == *a).map(|t| (t.name.clone(), t.started.clone())).collect::<Vec<_>>();
        // another took its place since: it runs a fresh container already
        if !k.tasks().is_ok_and(|l| l.iter().any(|t| t.allocation == *a && t.wanted)) {
            continue;
        }
        let before = started(&tasks);
        k.send(ctx, c)?;
        let began = Instant::now();
        loop {
            let l = k.tasks().unwrap_or_default();
            let now = started(&l);
            if now.len() == before.len() && now.iter().zip(&before).all(|(n, b)| n.1 != b.1) && l.iter().filter(|t| t.allocation == *a).all(|t| t.state == "running") {
                break;
            }
            if began.elapsed() >= limit {
                return Err(k.not_done(ctx, &format!("the allocation {a} does not run again after {} s{} — the others are not restarted", limit.as_secs(), k.failing())));
            }
            std::thread::sleep(LOOK);
        }
    }
    let now = k.now();
    done(ctx, &k.uri, &up(&k.w), &up(&now), &format!("{} allocation(s) restarted in their place, one after the other", allocs.len()), json!({ "workload": work_row(&k.a.cluster, &now), "restarted": allocs, "asked_for": k.a.uri }))
}

fn scale(ctx: &Ctx, target: &str, replicas: Option<&String>) -> Done {
    let n = match replicas.map(|r| r.trim()).filter(|r| !r.is_empty()) {
        Some(r) => r.parse::<u64>().ok().filter(|n| *n <= 10_000).ok_or_else(|| bad("replicas", r, "a number of replicas, 0 to 10000"))?,
        None => return Err(ops::need(None, "--replicas", "the number of replicas the workload shall have").err().unwrap_or(1)),
    };
    let k = work(ctx, target)?;
    if k.w.mode.starts_with("sys") {
        return Err(refuse(ctx, &k.uri, &format!("a {} job runs on every node it may run on — it has no replicas to scale", k.w.mode)));
    }
    let c = nm::scale(&k.w.namespace, &k.w.job, &k.w.group, n);
    if ctx.dry {
        return preview(ctx, &k.uri, &[format!("{} (Count={n})", said(&c))], &format!("{} replica(s), {}", k.w.wanted, up(&k.w)), &format!("the group {} would be scaled from {} to {n} replica(s)", k.w.group, k.w.wanted));
    }
    k.send(ctx, &c)?;
    done(ctx, &k.uri, &format!("{} replica(s)", k.w.wanted), &format!("{n} replica(s)"), "", json!({ "replicas_before": k.w.wanted, "replicas": n }))
}

/// Send the change and wait until Nomad says its deployment is done.
fn roll(ctx: &Ctx, k: &Work, c: &Call, detail: &str, timeout: Option<&String>) -> Done {
    let limit = crate::update::limit(timeout)?;
    if ctx.dry {
        return preview(ctx, &k.uri, &[said(c)], &up(&k.w), &format!("{detail}; the tasks would be replaced as the job's update block says"));
    }
    let answer = k.send(ctx, c)?;
    let warnings = answer["Warnings"].as_str().filter(|w| !w.is_empty()).map(str::to_string);
    let report = |now: &Workload| json!({ "workload": work_row(&k.a.cluster, now), "images_before": k.w.images, "images": now.images, "warnings": warnings });
    let job = k.a.c.job(&k.w.namespace, &k.w.job).map_err(|e| fail(ctx, &k.uri, &k.a.cluster, "job", &k.w.job, &e))?;
    let deploys = job["TaskGroups"].as_array().into_iter().flatten().any(|g| g["Update"]["MaxParallel"].as_u64().unwrap_or(0) > 0 && g["Count"].as_u64().unwrap_or(0) > 0);
    // only a service job has a deployment to wait for
    if k.w.mode != "service" || !deploys {
        let now = k.now();
        return done(ctx, &k.uri, &up(&k.w), &up(&now), &format!("{detail} — a {} job without a deployment: not waited for", k.w.mode), report(&now));
    }
    let version = job["Version"].as_u64().unwrap_or(0);
    let began = Instant::now();
    loop {
        let d = k.a.c.deployment(&k.w.namespace, &k.w.job).map_err(|e| fail(ctx, &k.uri, &k.a.cluster, "job", &k.w.job, &e))?;
        match nm::rolled(&d, version) {
            Rolled::Done => {
                let now = k.now();
                return done(ctx, &k.uri, &up(&k.w), &up(&now), detail, report(&now));
            }
            Rolled::Stopped(why) => return Err(k.not_done(ctx, &format!("{why}{} — rollback workload returns to the former version", k.failing()))),
            Rolled::Going if began.elapsed() >= limit => return Err(k.not_done(ctx, &format!("not every task is the new one's after {} s ({}){} — rollback workload returns to the former version", limit.as_secs(), up(&k.now()), k.failing()))),
            Rolled::Going => std::thread::sleep(LOOK),
        }
    }
}

fn update(ctx: &Ctx, target: &str, images: &[String], timeout: Option<&String>) -> Done {
    let k = work(ctx, target)?;
    let (mut job, mut said) = (k.job.clone(), Vec::new());
    if images.is_empty() {
        return Err(bad("image", "", "the image, or <task>=<image> where the group has several tasks"));
    }
    for i in images {
        let (task, image) = i.trim().split_once('=').unwrap_or(("", i.trim()));
        if !vcft_podman::uri::is_reference(image) {
            return Err(bad("image", i, "an image reference, or <task>=<image> where the group has several tasks"));
        }
        let (j, was) = nm::with_image(&job, &k.w.group, task, image).map_err(|e| refuse(ctx, &k.uri, &e))?;
        job = j;
        if was != image {
            said.push(format!("{was} → {image}"));
        }
    }
    if said.is_empty() {
        let why = "nothing to change: it has this image";
        return if ctx.dry { preview(ctx, &k.uri, &[], &up(&k.w), why) } else { done(ctx, &k.uri, &up(&k.w), &up(&k.w), why, Value::Null) };
    }
    roll(ctx, &k, &nm::register(&job), &said.join(", "), timeout)
}

fn rollback(ctx: &Ctx, target: &str, revision: Option<&String>, timeout: Option<&String>) -> Done {
    let k = work(ctx, target)?;
    let current = k.w.version;
    let l = k.a.c.versions(&k.w.namespace, &k.w.job).map_err(|e| fail(ctx, &k.uri, &k.a.cluster, "job", &k.w.job, &e))?;
    let num = |v: &Value| v["Version"].as_u64().unwrap_or(0);
    let mut older: Vec<&Value> = l.iter().filter(|v| num(v) < current).collect();
    older.sort_by_key(|v| std::cmp::Reverse(num(v)));
    let kept = || older.iter().map(|v| num(v).to_string()).collect::<Vec<_>>().join(", ");
    let to = match revision.map(|r| r.trim()).filter(|r| !r.is_empty()) {
        Some(r) => *older.iter().find(|v| num(v).to_string() == r).ok_or_else(|| bad("revision", r, &format!("one of the former versions the cluster keeps: {}", kept())))?,
        // the newest one that was healthy, else the one before
        None => *older.iter().find(|v| v["Stable"] == true).or(older.first()).ok_or_else(|| refuse(ctx, &k.uri, "the cluster keeps no former version of the job"))?,
    };
    let images = |j: &Value| j["TaskGroups"].as_array().into_iter().flatten().filter(|g| g["Name"] == k.w.group.as_str()).flat_map(|g| g["Tasks"].as_array().cloned().unwrap_or_default()).filter_map(|t| t["Config"]["image"].as_str().map(str::to_string)).collect::<Vec<_>>().join(", ");
    let detail = format!("version {current} → the job as of version {}: {} → {}", num(to), k.w.images.join(", "), images(to));
    roll(ctx, &k, &nm::revert(&k.job, num(to)), &detail, timeout)
}

fn delete(ctx: &Ctx, target: &str) -> Done {
    let k = work(ctx, target)?;
    if matches!(k.a.obj, Obj::Task(..)) {
        return Err(refuse(ctx, &k.a.uri, &format!("this is a container: Nomad starts another in its place — name the workload to delete it ({})", k.uri)));
    }
    if k.groups > 1 {
        return Err(refuse(ctx, &k.uri, &format!("Nomad stops whole jobs, and the job {} has {} groups — scale workload --replicas 0 ends this one", k.w.job, k.groups)));
    }
    let c = nm::stop(&k.w.namespace, &k.w.job);
    let why = "the job is stopped and its tasks end; its volumes stay, and the cluster keeps its versions until it cleans up";
    if ctx.dry {
        return preview(ctx, &k.uri, &[said(&c)], &up(&k.w), why);
    }
    k.send(ctx, &c)?;
    done(ctx, &k.uri, &up(&k.w), "deleted", why, json!({ "workload": work_row(&k.a.cluster, &k.w) }))
}

fn update_node(ctx: &Ctx, target: &str, availability: Option<&String>) -> Done {
    let want = availability.map(|v| v.trim().to_string()).unwrap_or_default();
    if !matches!(want.as_str(), "active" | "pause" | "drain") {
        return Err(bad("availability", &want, "active (takes tasks) · pause (takes no new one, keeps its own) · drain (its tasks move to other nodes)"));
    }
    let a = at(target, "node", nm::NODE_FORM)?;
    let Obj::Node(name) = a.obj.clone() else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "node"), ("form", nm::NODE_FORM)]);
        return Err(1);
    };
    let n = a.c.node(&name).map_err(|e| fail(ctx, &a.uri, &a.cluster, "node", &name, &e))?;
    if n.availability == want {
        return if ctx.dry { preview(ctx, &a.uri, &[], &n.availability, "nothing to change") } else { done(ctx, &a.uri, &n.availability, &want, "nothing to change", Value::Null) };
    }
    let mine = a.c.tasks().unwrap_or_default().into_iter().filter(|t| t.node_id == n.id && t.state == "running").count();
    let others = a.c.nodes().unwrap_or_default().iter().filter(|x| x.id != n.id && x.availability == "active" && x.state == "ready").count();
    let detail = match want.as_str() {
        "drain" if others == 0 && mine > 0 => format!("its {mine} container(s) stop, and no other active node is there to take them"),
        "drain" => format!("its {mine} container(s) move to {others} other node(s), as fast as each group's migrate block says"),
        "pause" => format!("it takes no new task; its {mine} container(s) keep running"),
        _ => "it takes tasks again; the running ones stay where they are".to_string(),
    };
    let calls = nm::availability(&n, &want);
    if ctx.dry {
        return preview(ctx, &a.uri, &calls.iter().map(|c| format!("{} {}", said(c), c.2)).collect::<Vec<_>>(), &n.availability, &detail);
    }
    for c in &calls {
        a.c.send(c).map_err(|e| {
            events::record(&ctx.command, &a.uri, "failed", &e.message);
            fail(ctx, &a.uri, &a.cluster, "node", &name, &e)
        })?;
    }
    done(ctx, &a.uri, &n.availability, &want, &detail, json!({ "node": n.hostname, "containers": mine }))
}

/// The labels of an object, for the access check's four eyes.
pub fn labels_of(target: &str) -> Option<BTreeMap<String, String>> {
    let (cluster, obj) = nm::split(target)?;
    let c = client(&cluster).ok()?;
    match obj {
        Obj::Job(ns, j, g) => {
            let l: Vec<Workload> = c.workloads().ok()?.into_iter().filter(|w| w.namespace == ns && w.job == j && (g.is_empty() || w.group == g)).collect();
            (!l.is_empty()).then(|| l.into_iter().flat_map(|w| w.labels).collect())
        }
        Obj::Task(ns, a, t) => c.tasks().ok()?.into_iter().find(|x| x.namespace == ns && x.allocation.starts_with(&a) && (t.is_empty() || x.name == t)).map(|x| x.labels),
        _ => None,
    }
}
