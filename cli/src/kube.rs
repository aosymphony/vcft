//! KUBERNETES — a cluster as a container platform (the provider
//! `kubernetes`: Kubernetes, OpenShift / OKD, K3s; the crate `vcft-kube`).
//! The same verbs as for an engine: `list containers` (the containers
//! inside the pods), `list pods`, `show`, `status` and `logs container`,
//! `exec container` (the console's terminal, over the API's websocket),
//! `verify engine` (the cluster reached and every right the credentials
//! hold, the missing grants named) — and the cluster's own: `list
//! workloads` (Deployments, StatefulSets, DaemonSets), `restart workload`
//! (the rollout restart), `scale workload`, `update workload` (the rolling
//! update to another image), `rollback workload`, `delete pod`.
//!
//! A cluster's objects: `<platform>/<namespace>/<pod>[/<container>]` (a
//! container), `<platform>/<namespace>/pod/<name>` (a pod),
//! `<platform>/<namespace>/deployment|statefulset|daemonset/<name>` (a
//! workload); `<platform>/<namespace>` narrows a list to one namespace.
//! Everything is read live; a change is recorded in vcft's events, refused
//! on what belongs to AO (label ao.owner), and previewed by `--dry-run`
//! with the API's calls it would make.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use clap::ArgMatches;
use serde_json::{json, Value};
use vcft_kube::api::{Client, Ctr, Pod, Workload};
use vcft_kube::exec::{Event, Session};
use vcft_kube::{self as kube, ErrorKind, Obj, WorkloadKind};

use crate::container::{closed, hangup, say_session, session_id, stdin_is_tty, SHELL};
use crate::ops::{self, bad, done, not_owned, owner, refuse, say, Ctx, Done};
use crate::registry::Entry;
use crate::{events, msgs, out};

/// The client of a platform: its credentials read from the platforms'
/// store (`add platform --credentials`), curl its transport.
pub fn client(platform: &kube::Platform) -> kube::Result<Client> {
    let cred = kube::cred::read_cred(&crate::platform::cred_file(&platform.uri))?;
    let access = kube::cred::access(platform, &cred)?;
    let http = kube::http::Client::new(access.tls.clone(), 30);
    Ok(Client::new(platform.clone(), access, Box::new(http)))
}

/// Check the credentials given for a cluster (`add platform`): a way to
/// log in is named, the URL is one. The reason names keys, never a value.
pub fn check_cred(values: &BTreeMap<String, String>) -> Result<(), String> {
    let has = |k: &str| values.get(k).is_some_and(|v| !v.is_empty());
    if !(has("TOKEN") || has("TOKEN_FILE") || has("KUBECONFIG") || (has("CERT_FILE") && has("KEY_FILE"))) {
        return Err("no way to log in is named — `TOKEN`, `TOKEN_FILE`, a `KUBECONFIG`, or `CERT_FILE` with `KEY_FILE`".into());
    }
    if has("CERT_FILE") != has("KEY_FILE") {
        return Err("`CERT_FILE` and `KEY_FILE` go together".into());
    }
    for k in ["TOKEN_FILE", "KUBECONFIG"] {
        if let Some(f) = values.get(k).filter(|v| !v.is_empty()) {
            if !std::path::Path::new(f).is_absolute() {
                return Err(format!("`{k}` is an absolute path (the file is read where it lies, never copied)"));
            }
            if !std::path::Path::new(f).is_file() {
                return Err(format!("`{k}`: its file is not there"));
            }
        }
    }
    match values.get("URL").filter(|u| !u.is_empty()) {
        Some(u) if !u.starts_with("https://") && !u.starts_with("http://") => Err("`URL` is the API's base URL (https://<api-server>:6443)".into()),
        _ => Ok(()),
    }
}

/// Say why a call failed: the object is not there, the platform is not
/// reached, or what the API said.
fn fail(ctx: &Ctx, target: &str, platform: &str, kind: &str, name: &str, e: &kube::Error) -> u8 {
    match e.kind {
        ErrorKind::NotFound if kind == "container" => say(msgs::NO_CONTAINER, &[("name", name), ("engine", platform)]),
        ErrorKind::NotFound => say(msgs::NO_OBJECT, &[("kind", kind), ("name", name), ("engine", platform)]),
        ErrorKind::Unreachable | ErrorKind::Unauthorized | ErrorKind::Config => say(msgs::NOT_REACHED, &[("engine", platform), ("reason", &e.message)]),
        ErrorKind::Forbidden | ErrorKind::Failed => say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", &e.message)]),
    }
    1
}

/// A target on a platform: the client, the platform's URI, the object.
struct At {
    c: Client,
    platform: String,
    obj: Obj,
    /// the target as given, trimmed
    uri: String,
}

fn at(ctx: &Ctx, target: &str, what: &str, form: &str) -> Result<At, u8> {
    let uri = target.trim().trim_end_matches('/').to_string();
    let not_a_uri = |_: String| {
        say(msgs::NOT_A_URI, &[("target", &uri), ("what", what), ("form", form)]);
        1u8
    };
    let (p, path) = kube::split(&uri).map_err(not_a_uri)?;
    let obj = kube::object(&path).map_err(not_a_uri)?;
    let c = client(&p).map_err(|e| fail(ctx, &uri, &p.uri, what, "", &e))?;
    Ok(At { c, platform: p.uri, obj, uri })
}

fn ctr_uri(platform: &str, p: &Pod, c: &Ctr) -> String {
    format!("{platform}/{}/{}/{}", p.namespace, p.name, c.name)
}

fn status_text(p: &Pod, c: &Ctr) -> String {
    let mut s = if c.reason.is_empty() { p.status.clone() } else { c.reason.clone() };
    if c.restarts > 0 {
        s.push_str(&format!(", {} restart(s)", c.restarts));
    }
    if c.state == "running" && !c.ready {
        s.push_str(", not ready");
    }
    s
}

/// A container's row, in the shape of every engine's (`list containers`).
fn ctr_row(platform: &str, p: &Pod, c: &Ctr) -> Value {
    json!({
        "uri": ctr_uri(platform, p, c), "engine": platform, "name": format!("{}/{}", p.name, c.name), "id": c.id,
        "image": c.image, "state": c.state, "status": status_text(p, c), "created": p.created, "started": c.started,
        "exit_code": c.exit_code.unwrap_or(0), "ports": c.ports, "labels": p.labels, "owner": owner(&p.labels),
        "pod": p.name, "networks": Vec::<String>::new(), "command": c.command,
        "namespace": p.namespace, "container": c.name, "kind": c.kind, "node": p.node, "ready": c.ready, "restarts": c.restarts, "workload": p.workload,
    })
}

fn pod_row(platform: &str, p: &Pod) -> Value {
    json!({
        "uri": format!("{platform}/{}/pod/{}", p.namespace, p.name), "engine": platform, "name": p.name, "status": p.status, "created": p.created,
        "labels": p.labels, "owner": owner(&p.labels), "networks": Vec::<String>::new(),
        "containers": p.containers.iter().map(|c| json!({ "name": c.name, "state": c.state })).collect::<Vec<_>>(),
        "namespace": p.namespace, "phase": p.phase, "node": p.node, "ip": p.ip, "workload": p.workload,
    })
}

fn workload_json(platform: &str, w: &Workload) -> Value {
    json!({
        "uri": format!("{platform}/{}/{}/{}", w.namespace, w.kind, w.name), "engine": platform, "namespace": w.namespace, "kind": w.kind, "name": w.name,
        "replicas": w.replicas, "ready": w.ready, "updated": w.updated, "available": w.available, "images": w.images, "created": w.created,
        "labels": w.labels, "owner": owner(&w.labels), "restarted": w.restarted,
    })
}

/// The Kubernetes entries among those a list reads: (platform URI, the namespace its URI narrows to).
fn scopes(entries: &[Entry]) -> Vec<(kube::Platform, Option<String>)> {
    entries
        .iter()
        .filter(|e| kube::is(&e.uri))
        .filter_map(|e| {
            let (p, path) = kube::split(&e.uri).ok()?;
            match kube::object(&path).ok()? {
                Obj::Platform => Some((p, None)),
                Obj::Namespace(ns) => Some((p, Some(ns))),
                _ => None,
            }
        })
        .collect()
}

/// Read every Kubernetes platform among `entries` (each on its own thread):
/// the rows of those reached, and the ones not reached, said as a warning.
fn gather<R: Send>(entries: &[Entry], read: impl Fn(&Client, &str, Option<&str>) -> kube::Result<Vec<R>> + Sync) -> (Vec<R>, usize, Vec<Value>) {
    let sc = scopes(entries);
    let answers = ops::each(&sc, |(p, ns)| (p.uri.clone(), client(p).and_then(|c| read(&c, &p.uri, ns.as_deref()))));
    let (mut rows, mut reached, mut unreached) = (Vec::new(), 0, Vec::new());
    for (uri, a) in answers {
        match a {
            Ok(r) => {
                rows.extend(r);
                reached += 1;
            }
            Err(e) => {
                say(msgs::UNREACHED_WARN, &[("engine", &uri), ("reason", &e.message)]);
                unreached.push(json!({ "engine": uri, "reason": e.message }));
            }
        }
    }
    (rows, reached, unreached)
}

/// The containers of the Kubernetes platforms among `entries`, for `list containers`.
pub fn container_rows(entries: &[Entry], want: &[(String, String)]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |c, platform, ns| {
        let pods = c.pods(ns)?;
        Ok(pods
            .iter()
            .filter(|p| want.iter().all(|(k, v)| p.labels.get(k).is_some_and(|x| v.is_empty() || x == v)))
            .flat_map(|p| p.containers.iter().map(|x| ctr_row(platform, p, x)).collect::<Vec<_>>())
            .collect())
    })
}

/// The pods of the Kubernetes platforms among `entries`, for `list pods`.
pub fn pod_rows(entries: &[Entry]) -> (Vec<Value>, usize, Vec<Value>) {
    gather(entries, |c, platform, ns| Ok(c.pods(ns)?.iter().map(|p| pod_row(platform, p)).collect()))
}

/// What a probe says of a platform: (state, reason, how it is reached).
pub fn probe(uri: &str) -> (String, String, String) {
    let p = match kube::platform_of(uri) {
        Ok(p) => p,
        Err(e) => return ("unknown".into(), e, String::new()),
    };
    let c = match client(&p) {
        Ok(c) => c,
        Err(e) => return ("unknown".into(), e.message, String::new()),
    };
    let conn = format!("{} ({})", c.access.base, c.access.auth);
    match c.version() {
        Ok(v) => ("running".into(), format!("{} {}", v.distribution, v.git_version), conn),
        // nothing listens where the API should: the cluster's API is down
        Err(e) if e.kind == ErrorKind::Unreachable && ["refused", "failed to connect", "could not connect"].iter().any(|w| e.message.to_ascii_lowercase().contains(w)) => ("stopped".into(), e.message, conn),
        Err(e) => ("unknown".into(), e.message, conn),
    }
}

// ── the commands ───────────────────────────────────────────────────────

/// The command for a Kubernetes target, or `None` where the command is
/// every engine's (the registry, the lists, the events).
pub fn route(ctx: &Ctx, path: &str, target: Option<&String>, sm: &ArgMatches) -> Option<Done> {
    let one = |k: &str| sm.try_get_one::<String>(k).ok().flatten();
    let force = sm.try_get_one::<bool>("force").ok().flatten().copied().unwrap_or(false);
    let t = target.map(|t| t.trim()).filter(|t| kube::is(t))?;
    let object = path.split(' ').nth(1).unwrap_or("");
    Some(match path {
        "verify engine" | "verify platform" => verify(ctx, t),
        "show container" => show_container(ctx, t, false),
        "status container" => show_container(ctx, t, true),
        "show pod" => show_pod(ctx, t),
        "logs container" => logs(ctx, t, sm.try_get_one::<bool>("follow").ok().flatten().copied().unwrap_or(false), one("tail")),
        "exec container" => exec(ctx, t, one("command"), one("tty")),
        "restart container" | "restart pod" | "restart workload" => restart(ctx, t),
        "scale workload" => scale(ctx, t, one("replicas")),
        "update workload" => update(ctx, t, &sm.try_get_many::<String>("image").ok().flatten().map(|v| v.cloned().collect::<Vec<_>>()).unwrap_or_default(), one("timeout")),
        "rollback workload" => rollback(ctx, t, one("revision"), one("timeout")),
        "delete pod" => delete_pod(ctx, t, force),
        "list workloads" => list_workloads(ctx, target),
        // its orchestrator reschedules: container failover never doubles it
        "add failover" | "verify start" | "remove failover" => return None,
        // every engine's: the registry, the probes, the lists, the events
        _ if matches!(object, "engine" | "engines" | "platform" | "platforms" | "events" | "containers" | "pods" | "images" | "volumes" | "networks" | "snapshots" | "base-images") => return None,
        other => Err(refuse(
            ctx,
            t,
            &format!("`{other}` is not done on a Kubernetes platform — there a container is its pod's and a pod its workload's: restart, scale, update and rollback workload, delete pod; logs, exec, show and status container"),
        )),
    })
}

/// `restart workload`, `scale workload` with a target that is no Kubernetes
/// object's (a Kubernetes target never comes here: [`route`] took it).
pub fn no_workload(target: Option<&String>) -> Done {
    let t = ops::need(target, "the workload", kube::WORKLOAD_FORM)?;
    say(msgs::NOT_A_URI, &[("target", t), ("what", "workload"), ("form", kube::WORKLOAD_FORM)]);
    Err(1)
}

pub fn verify(ctx: &Ctx, target: &str) -> Done {
    let a = at(ctx, target, "platform", kube::PLATFORM_FORM)?;
    let v = match a.c.verify() {
        Ok(v) => v,
        Err(e) => {
            say(msgs::NOT_REACHED, &[("engine", &a.platform), ("reason", &e.message)]);
            ctx.report(&json!({ "ok": false, "engine": a.platform, "target": a.platform, "reached": false, "reason": e.message }), "");
            return Err(1);
        }
    };
    let held = |l: &str| v.levels.iter().any(|x| x == l);
    let nodes = a.c.nodes().ok();
    let namespaces = a.c.namespaces().ok().map(|n| n.len());
    let pods = a.c.pods(None).ok();
    let containers = pods.as_ref().map(|ps| ps.iter().map(|p| p.containers.len()).sum::<usize>());
    let scope = a.c.access.namespace.as_ref().map(|n| format!("namespace {n}")).unwrap_or_else(|| "the cluster".into());
    say(msgs::KUBE_REACHED, &[("engine", &a.platform), ("distribution", &v.version.distribution), ("version", &v.version.git_version), ("auth", a.c.access.auth), ("scope", &scope), ("levels", &if v.levels.is_empty() { "none".to_string() } else { v.levels.join(", ") })]);
    for r in v.rights.iter().filter(|r| !r.allowed) {
        say(msgs::KUBE_RIGHT_MISSING, &[("engine", &a.platform), ("verb", &r.verb), ("resource", &r.resource), ("scope", &r.scope), ("what", &r.what), ("grant", &r.grant)]);
    }
    let rows: Vec<Vec<String>> = v.rights.iter().map(|r| vec![r.level.clone(), format!("{} {}", r.verb, r.resource), r.scope.clone(), if r.allowed { "yes".into() } else { "NO".into() }, r.what.clone(), r.grant.clone()]).collect();
    let text = format!(
        "{} reached: {} {} ({}), by {} — {}\n{}{}\n{}",
        a.platform,
        v.version.distribution,
        v.version.git_version,
        v.version.platform,
        a.c.access.auth,
        scope,
        format!("{}{}", nodes.map(|n| format!("{n} node(s), ")).unwrap_or_default(), namespaces.map(|n| format!("{n} namespace(s), ")).unwrap_or_default()),
        containers.map(|n| format!("{n} container(s) in {} pod(s)", pods.as_ref().map(Vec::len).unwrap_or(0))).unwrap_or_else(|| "the pods are not readable".into()),
        out::table(&["LEVEL", "RIGHT", "IN", "HELD", "FOR", "MISSING GRANT"], &rows)
    );
    ctx.report(
        &json!({
            "ok": held("read"), "engine": a.platform, "target": a.platform, "provider": "kubernetes", "reached": true,
            "version": v.version.git_version, "api_version": "v1", "distribution": v.version.distribution, "platform": v.version.platform,
            "type": "orchestrator", "nodes": nodes, "namespaces": namespaces, "containers": containers, "pods": pods.as_ref().map(Vec::len), "images": Value::Null, "transport": "https",
            "url": a.c.access.base, "auth": a.c.access.auth, "namespace": a.c.access.namespace,
            "rights": v.rights, "levels": v.levels, "missing": v.missing,
        }),
        &text,
    );
    // read is what a platform is managed with at all; operate and the console may be withheld on purpose
    if held("read") {
        Ok(())
    } else {
        Err(1)
    }
}

pub fn list_workloads(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = ops::registry()?;
    if let Some(t) = target.map(|t| t.trim()).filter(|t| !t.is_empty() && !kube::is(t) && !vcft_docker::swarm::is(t) && !vcft_nomad::is(t)) {
        say(msgs::NOT_A_URI, &[("target", t), ("what", "Kubernetes platform"), ("form", kube::PLATFORM_FORM)]);
        return Err(1);
    }
    let entries = ops::engines_of(&reg, target)?;
    let (rows, reached, unreached) = gather(&entries, |c, platform, ns| Ok(c.workloads(ns)?.iter().map(|w| workload_json(platform, w)).collect::<Vec<_>>()));
    // the services of the swarms and the jobs of the Nomad clusters beside them
    let (sw_rows, sw_reached, sw_unreached) = crate::swarm::workload_rows(&entries);
    let (nm_rows, nm_reached, nm_unreached) = crate::nomad::workload_rows(&entries);
    let (rows, reached, unreached) = ([rows, sw_rows, nm_rows].concat(), reached + sw_reached + nm_reached, [unreached, sw_unreached, nm_unreached].concat());
    say(msgs::KUBE_WORKLOADS, &[("count", &rows.len().to_string()), ("reached", &reached.to_string()), ("unreached", &ops::unreached_note(&unreached))]);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let text = if rows.is_empty() {
        "no workload".to_string()
    } else {
        out::table(
            &["NAMESPACE", "KIND", "NAME", "READY", "IMAGES", "ENGINE"],
            &rows.iter().map(|r| vec![s(r, "namespace"), s(r, "kind"), s(r, "name"), format!("{}/{}", n(r, "ready"), n(r, "replicas")), r["images"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).unwrap_or_default(), s(r, "engine")]).collect::<Vec<_>>(),
        )
    };
    ctx.report(&json!({ "workloads": rows, "unreached": unreached }), &text);
    Ok(())
}

/// The pod and the container a container's URI names (no container named: the pod's first).
fn container_of(ctx: &Ctx, a: &At) -> Result<(Pod, Ctr), u8> {
    let (ns, pod, name) = match &a.obj {
        Obj::Container { namespace, pod, container } => (namespace, pod, container.as_str()),
        Obj::Pod { namespace, name } => (namespace, name, ""),
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "container"), ("form", kube::CONTAINER_FORM)]);
            return Err(1);
        }
    };
    let p = a.c.pod(ns, pod).map_err(|e| fail(ctx, &a.uri, &a.platform, "pod", &format!("{ns}/{pod}"), &e))?;
    let c = if name.is_empty() { p.containers.iter().find(|c| c.kind == "container") } else { p.containers.iter().find(|c| c.name == name) };
    match c.cloned() {
        Some(c) => Ok((p, c)),
        None => {
            say(msgs::NO_CONTAINER, &[("name", name), ("engine", &format!("{}/{ns}/pod/{pod} (its containers: {})", a.platform, p.containers.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")))]);
            Err(1)
        }
    }
}

pub fn show_container(ctx: &Ctx, target: &str, status_only: bool) -> Done {
    let a = at(ctx, target, "container", kube::CONTAINER_FORM)?;
    let (p, c) = container_of(ctx, &a)?;
    let uri = ctr_uri(&a.platform, &p, &c);
    if status_only {
        let mut detail = String::new();
        if let Some(code) = c.exit_code {
            detail.push_str(&format!(", exit {code}"));
        }
        if !c.reason.is_empty() {
            detail.push_str(&format!(" — {}", c.reason));
        }
        if c.restarts > 0 {
            detail.push_str(&format!(", {} restart(s)", c.restarts));
        }
        say(msgs::STATUS, &[("target", &uri), ("state", &c.state), ("detail", &detail)]);
        ctx.report(
            &json!({ "uri": uri, "state": c.state, "running": c.state == "running", "paused": false, "exit_code": c.exit_code.unwrap_or(0), "health": if c.ready { "ready" } else { "not ready" }, "oom_killed": c.reason == "OOMKilled", "error": c.reason, "started": c.started, "finished": "", "pod_status": p.status, "restarts": c.restarts }),
            &format!("{uri}: {}{detail}", c.state),
        );
        return Ok(());
    }
    let text = format!(
        "{} — {}\nstate: {} ({})\nimage: {}\ncommand: {}\nports: {}\npod: {}/{} on node {} ({}), {}\nworkload: {}\nlabels: {}\nowner: {}\ncreated {}, started {}",
        c.name,
        uri,
        c.state,
        status_text(&p, &c),
        c.image,
        if c.command.is_empty() { "the image's".into() } else { c.command.join(" ") },
        if c.ports.is_empty() { "none".into() } else { c.ports.join(", ") },
        p.namespace,
        p.name,
        p.node,
        p.ip,
        p.status,
        if p.workload.is_empty() { "none (a bare pod)".into() } else { p.workload.clone() },
        ops::fmt_labels(&p.labels),
        owner(&p.labels).unwrap_or_else(|| "the customer".into()),
        p.created,
        if c.started.is_empty() { "never".into() } else { c.started.clone() }
    );
    let mut v = ctr_row(&a.platform, &p, &c);
    if let Some(o) = v.as_object_mut() {
        o.insert("running".into(), json!(c.state == "running"));
        o.insert("ip_addresses".into(), json!([p.ip]));
        o.insert("restart_count".into(), json!(c.restarts));
        o.insert("pod_status".into(), json!(p.status));
    }
    ctx.report(&v, &text);
    Ok(())
}

pub fn show_pod(ctx: &Ctx, target: &str) -> Done {
    let a = at(ctx, target, "pod", kube::POD_FORM)?;
    let (ns, name) = match &a.obj {
        Obj::Pod { namespace, name } => (namespace, name),
        Obj::Container { namespace, pod, container } if container.is_empty() => (namespace, pod),
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "pod"), ("form", kube::POD_FORM)]);
            return Err(1);
        }
    };
    let p = a.c.pod(ns, name).map_err(|e| fail(ctx, &a.uri, &a.platform, "pod", &format!("{ns}/{name}"), &e))?;
    let cs: Vec<String> = p.containers.iter().map(|c| format!("{} ({})", c.name, c.state)).collect();
    let text = format!("{} — {}\nstate: {}\ncreated: {}\nnode: {} ({})\nworkload: {}\nlabels: {}\ncontainers: {}", p.name, a.uri, p.status, p.created, p.node, p.ip, if p.workload.is_empty() { "none (a bare pod)" } else { &p.workload }, ops::fmt_labels(&p.labels), cs.join(", "));
    let mut v = pod_row(&a.platform, &p);
    if let Some(o) = v.as_object_mut() {
        o.insert("pod".into(), serde_json::to_value(&p).unwrap_or(Value::Null));
    }
    ctx.report(&v, &text);
    Ok(())
}

pub fn logs(ctx: &Ctx, target: &str, follow: bool, tail: Option<&String>) -> Done {
    let a = at(ctx, target, "container", kube::CONTAINER_FORM)?;
    let n = match tail.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        None => 200,
        Some(s) => s.parse::<u64>().map_err(|_| bad("tail", s, "a number of lines (0 = the whole log)"))?,
    };
    let (p, c) = container_of(ctx, &a)?;
    let uri = ctr_uri(&a.platform, &p, &c);
    if !follow {
        let text = a.c.logs(&p.namespace, &p.name, &c.name, n).map_err(|e| fail(ctx, &uri, &a.platform, "container", &c.name, &e))?;
        if ctx.json() {
            ctx.report(&json!({ "target": uri, "lines": text.lines().collect::<Vec<_>>() }), "");
        } else {
            print!("{text}");
        }
        return Ok(());
    }
    // following: the API's own stream, as it comes, until the container ends or the reader goes
    let mut so = std::io::stdout();
    a.c.follow(&p.namespace, &p.name, &c.name, n, &mut |b| so.write_all(b).and_then(|_| so.flush()).is_ok()).map_err(|e| fail(ctx, &uri, &a.platform, "container", &c.name, &e))
}

/// The terminal as it was, put back when the session ends.
struct Raw(Option<libc::termios>);

impl Raw {
    fn on() -> Raw {
        if !stdin_is_tty() {
            return Raw(None);
        }
        // SAFETY: termios read into a zeroed struct of the right type, then set from a copy of it
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return Raw(None);
            }
            let saved = t;
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
            Raw(Some(saved))
        }
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        if let Some(t) = &self.0 {
            // SAFETY: the saved settings of the same descriptor
            unsafe {
                libc::tcsetattr(0, libc::TCSANOW, t);
            }
        }
    }
}

/// The terminal's size (columns, rows), where stdin is one.
fn window() -> Option<(u16, u16)> {
    // SAFETY: the ioctl fills a zeroed winsize
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        (libc::ioctl(0, libc::TIOCGWINSZ, &mut w) == 0 && w.ws_col > 0 && w.ws_row > 0).then_some((w.ws_col, w.ws_row))
    }
}

mod winch {
    use std::sync::atomic::{AtomicBool, Ordering};

    static SEEN: AtomicBool = AtomicBool::new(false);

    extern "C" fn note(_: libc::c_int) {
        SEEN.store(true, Ordering::SeqCst);
    }

    pub fn watch() {
        // SAFETY: the handler only stores an atomic
        unsafe {
            libc::signal(libc::SIGWINCH, note as *const () as libc::sighandler_t);
        }
    }

    pub fn taken() -> bool {
        SEEN.swap(false, Ordering::SeqCst)
    }
}

pub fn exec(ctx: &Ctx, target: &str, command: Option<&String>, tty: Option<&String>) -> Done {
    let a = at(ctx, target, "container", kube::CONTAINER_FORM)?;
    let cmd = command.map(|c| c.trim().to_string()).unwrap_or_default();
    let interactive = match tty.map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default().as_str() {
        "" => cmd.is_empty() && stdin_is_tty(),
        "true" | "yes" | "1" => true,
        "false" | "no" | "0" => false,
        v => return Err(bad("tty", v, "true, false or empty")),
    };
    let (p, c) = container_of(ctx, &a)?;
    let uri = ctr_uri(&a.platform, &p, &c);
    if c.state != "running" {
        return Err(refuse(ctx, &uri, &format!("the container is {} — a session needs it running", if c.reason.is_empty() { c.state.clone() } else { format!("{} ({})", c.state, c.reason) })));
    }
    let session = session_id();
    // the session's shell notes its pid in the container, so a hung-up
    // terminal's shell is ended there and never left behind
    let pidfile = format!("/tmp/.vcft-session-{session}");
    let line = if cmd.is_empty() { format!("echo $$ > {pidfile} 2>/dev/null; {SHELL}") } else { cmd.clone() };
    let line = if interactive { format!("TERM=xterm-256color; export TERM; {line}") } else { line };
    let argv = vec!["sh".to_string(), "-c".to_string(), line];
    let user = events::caller();
    let mut s = match Session::open(&a.c, &p.namespace, &p.name, &c.name, &argv, interactive, interactive) {
        Ok(s) => s,
        Err(e) => return Err(fail(ctx, &uri, &a.platform, "container", &c.name, &e)),
    };
    say_session(msgs::SESSION_OPENED, &[("session", &session), ("target", &uri), ("user", &user)]);
    events::record_with(&ctx.command, &uri, "opened", if interactive { "an interactive session" } else { "a command" }, json!({ "session": session, "interactive": interactive, "protocol": s.protocol }));
    let started = std::time::Instant::now();
    hangup::watch();
    let w = s.writer();
    let raw = if interactive { Raw::on() } else { Raw(None) };
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let input_ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if interactive {
        if let Some((cols, rows)) = window() {
            let _ = w.resize(cols, rows);
        }
        winch::watch();
        // what is typed goes in as it comes
        let (wi, ended) = (w.clone(), input_ended.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut si = std::io::stdin();
            loop {
                match si.read(&mut buf) {
                    // the input's end is a terminal's end of input: Ctrl-D,
                    // typed — and a shell that does not take it is not waited for
                    Ok(0) => {
                        let _ = wi.stdin(&[4]);
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        ended.store(true, std::sync::atomic::Ordering::SeqCst);
                        wi.close();
                        break;
                    }
                    Ok(n) => {
                        if wi.stdin(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
    }
    // the window's size follows the terminal's; a hangup ends the session
    {
        let (wt, over) = (w.clone(), over.clone());
        std::thread::spawn(move || {
            while !over.load(std::sync::atomic::Ordering::SeqCst) {
                if hangup::seen() {
                    wt.close();
                    break;
                }
                if winch::taken() {
                    if let Some((cols, rows)) = window() {
                        let _ = wt.resize(cols, rows);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
    }
    let (mut so, mut se) = (std::io::stdout(), std::io::stderr());
    let (how, code) = loop {
        match s.next() {
            Event::Out(d) => {
                let _ = so.write_all(&d).and_then(|_| so.flush());
            }
            Event::Err(d) => {
                let _ = se.write_all(&d).and_then(|_| se.flush());
            }
            Event::Exit(e) => break (format!("exit {}", e.code), e.code.clamp(0, 255) as u8),
            Event::Closed if hangup::seen() => break ("the terminal hung up".to_string(), 0u8),
            Event::Closed if input_ended.load(std::sync::atomic::Ordering::SeqCst) => break ("the input ended".to_string(), 0u8),
            Event::Closed => break ("the platform closed the session".to_string(), 1u8),
        }
    };
    over.store(true, std::sync::atomic::Ordering::SeqCst);
    w.close();
    drop(raw);
    if cmd.is_empty() {
        // hung up: the shell ends inside the container (HUP, then KILL); either way its pid file goes
        let end = if hangup::seen() || input_ended.load(std::sync::atomic::Ordering::SeqCst) { format!("kill -HUP $(cat {pidfile} 2>/dev/null) 2>/dev/null; sleep 1; kill -KILL $(cat {pidfile} 2>/dev/null) 2>/dev/null; rm -f {pidfile}") } else { format!("rm -f {pidfile}") };
        let _ = kube::exec::run(&a.c, &p.namespace, &p.name, &c.name, &["sh".to_string(), "-c".to_string(), end]);
    }
    closed(&ctx.command, &uri, &session, started, &how);
    if code == 0 {
        Ok(())
    } else {
        Err(code)
    }
}

/// The dry run's report: the API's calls it would make, nothing done.
pub fn preview(ctx: &Ctx, target: &str, calls: &[String], state: &str, summary: &str) -> Done {
    for l in calls {
        say(8121, &[("what", l)]);
    }
    say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", summary)]);
    let mut text = format!("DRY RUN — aoex vcft {} {} {target}\n", ctx.command, crate::ops::object_flag(&ctx.command));
    if !state.is_empty() {
        text.push_str(&format!("  state now: {state}\n"));
    }
    for l in calls {
        text.push_str(&format!("  would call: {l}\n"));
    }
    text.push_str(&format!("  {summary}; nothing was changed"));
    ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": target, "state": state, "would_run": calls, "summary": summary, "changed": false }), &text);
    Ok(())
}

/// The workload a restart or a scale is for: the one the URI names, or
/// the one that owns the pod (or the container's pod) it names.
fn workload_of(ctx: &Ctx, a: &At) -> Result<(String, WorkloadKind, String), u8> {
    let (ns, pod) = match &a.obj {
        Obj::Workload { namespace, kind, name } => return Ok((namespace.clone(), *kind, name.clone())),
        Obj::Pod { namespace, name } => (namespace, name),
        Obj::Container { namespace, pod, .. } => (namespace, pod),
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "workload"), ("form", kube::WORKLOAD_FORM)]);
            return Err(1);
        }
    };
    let p = a.c.pod(ns, pod).map_err(|e| fail(ctx, &a.uri, &a.platform, "pod", &format!("{ns}/{pod}"), &e))?;
    match a.c.owner(&p).map_err(|e| fail(ctx, &a.uri, &a.platform, "pod", &format!("{ns}/{pod}"), &e))? {
        Some((kind, name)) => Ok((ns.clone(), kind, name)),
        None => Err(refuse(
            ctx,
            &a.uri,
            &if p.workload.is_empty() {
                "it is a bare pod: no workload would start it again — Kubernetes restarts no single container; delete pod removes it".to_string()
            } else {
                format!("its owner is {} — vcft restarts Deployments, StatefulSets and DaemonSets", p.workload)
            },
        )),
    }
}

fn ready(w: &Workload) -> String {
    format!("{}/{} ready", w.ready, w.replicas)
}

pub fn restart(ctx: &Ctx, target: &str) -> Done {
    let a = at(ctx, target, "workload", kube::WORKLOAD_FORM)?;
    let (ns, kind, name) = workload_of(ctx, &a)?;
    let uri = format!("{}/{ns}/{}/{name}", a.platform, kind.word());
    let w = a.c.workload(&ns, kind, &name).map_err(|e| fail(ctx, &uri, &a.platform, kind.word(), &format!("{ns}/{name}"), &e))?;
    not_owned(ctx, &uri, &w.labels)?;
    let now = events::now();
    let (m, path, body) = Client::restart_call(&ns, kind, &name, &now);
    let summary = format!("the {} {ns}/{name} would be restarted: its {} pod(s) replaced in the controller's own order (the rollout restart)", kind.word(), w.replicas);
    if ctx.dry {
        return preview(ctx, &uri, &[format!("{m} {}{path} {body}", a.c.access.base)], &ready(&w), &summary);
    }
    let after = a.c.restart(&ns, kind, &name, &now).map_err(|e| {
        events::record(&ctx.command, &uri, "failed", &e.message);
        fail(ctx, &uri, &a.platform, kind.word(), &name, &e)
    })?;
    let detail = if uri == a.uri { format!("rollout restart at {now}") } else { format!("rollout restart at {now} — the workload of {}", a.uri) };
    done(ctx, &uri, &ready(&w), "restarting", &detail, json!({ "workload": workload_json(&a.platform, &after), "restarted_at": now, "asked_for": a.uri }))
}

pub fn scale(ctx: &Ctx, target: &str, replicas: Option<&String>) -> Done {
    let n = match replicas.map(|r| r.trim()).filter(|r| !r.is_empty()) {
        Some(r) => r.parse::<u64>().ok().filter(|n| *n <= 10_000).ok_or_else(|| bad("replicas", r, "a number of replicas, 0 to 10000"))?,
        None => return Err(ops::need(None, "--replicas", "the number of replicas the workload shall have").err().unwrap_or(1)),
    };
    let a = at(ctx, target, "workload", kube::WORKLOAD_FORM)?;
    let Obj::Workload { namespace: ns, kind, name } = a.obj.clone() else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "workload"), ("form", kube::WORKLOAD_FORM)]);
        return Err(1);
    };
    if kind == WorkloadKind::DaemonSet {
        return Err(refuse(ctx, &a.uri, "a DaemonSet runs one pod on every node it selects — it has no replicas to scale"));
    }
    let w = a.c.workload(&ns, kind, &name).map_err(|e| fail(ctx, &a.uri, &a.platform, kind.word(), &format!("{ns}/{name}"), &e))?;
    not_owned(ctx, &a.uri, &w.labels)?;
    let (m, path, body) = Client::scale_call(&ns, kind, &name, n);
    if ctx.dry {
        return preview(ctx, &a.uri, &[format!("{m} {}{path} {body}", a.c.access.base)], &format!("{} replica(s), {}", w.replicas, ready(&w)), &format!("the {} {ns}/{name} would be scaled from {} to {n} replica(s)", kind.word(), w.replicas));
    }
    let got = a.c.scale(&ns, kind, &name, n).map_err(|e| {
        events::record(&ctx.command, &a.uri, "failed", &e.message);
        fail(ctx, &a.uri, &a.platform, kind.word(), &name, &e)
    })?;
    done(ctx, &a.uri, &format!("{} replica(s)", w.replicas), &format!("{got} replica(s)"), "", json!({ "replicas_before": w.replicas, "replicas": got }))
}

/// The workload a its object flag names: (its place, the object as the API has it, its row).
type Named = (At, String, WorkloadKind, String, Value, Workload);

fn named(ctx: &Ctx, target: &str) -> Result<Named, u8> {
    let a = at(ctx, target, "workload", kube::WORKLOAD_FORM)?;
    let Obj::Workload { namespace: ns, kind, name } = a.obj.clone() else {
        say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "workload"), ("form", kube::WORKLOAD_FORM)]);
        return Err(1);
    };
    let v = a.c.workload_raw(&ns, kind, &name).map_err(|e| fail(ctx, &a.uri, &a.platform, kind.word(), &format!("{ns}/{name}"), &e))?;
    let w = kube::api::workload_row(kind, &v);
    not_owned(ctx, &a.uri, &w.labels)?;
    Ok((a, ns, kind, name, v, w))
}

/// Make the change, and wait until every pod is the new one's.
fn roll(ctx: &Ctx, n: &Named, change: &kube::api::Change, detail: &str, timeout: Option<&String>) -> Done {
    let (a, ns, kind, name, _, w) = n;
    let limit = crate::update::limit(timeout)?;
    if ctx.dry {
        return preview(ctx, &a.uri, &[format!("PATCH {}{} {}", a.c.access.base, change.path, change.body)], &ready(w), &format!("{detail}; the pods would be replaced in the controller's own order"));
    }
    let not_done = |why: &str| {
        events::record(&ctx.command, &a.uri, "failed", why);
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &a.uri), ("reason", why)]);
        1u8
    };
    a.c.change(change).map_err(|e| {
        events::record(&ctx.command, &a.uri, "failed", &e.message);
        fail(ctx, &a.uri, &a.platform, kind.word(), name, &e)
    })?;
    let began = std::time::Instant::now();
    loop {
        let v = a.c.workload_raw(ns, *kind, name).map_err(|e| fail(ctx, &a.uri, &a.platform, kind.word(), name, &e))?;
        let now = kube::api::workload_row(*kind, &v);
        match kube::api::rolled_out(*kind, &v) {
            Ok(true) => return done(ctx, &a.uri, &ready(w), &ready(&now), detail, json!({ "workload": workload_json(&a.platform, &now), "images_before": w.images, "images": now.images })),
            Err(why) => return Err(not_done(&format!("{why} — rollback workload returns to the former pods"))),
            Ok(false) if began.elapsed() >= limit => {
                // why the new pods do not come up, in their own words
                let why = a.c.pods(Some(ns)).unwrap_or_default().iter().filter(|p| p.workload == format!("{}/{name}", kind.word())).flat_map(|p| p.containers.iter().filter(|c| c.state == "created" && !c.reason.is_empty()).map(|c| format!("{}: {}", p.name, c.reason)).collect::<Vec<_>>()).next();
                return Err(not_done(&format!("not every pod is the new one's after {} s ({}){} — rollback workload returns to the former pods", limit.as_secs(), ready(&now), why.map(|w| format!(", {w}")).unwrap_or_default())));
            }
            Ok(false) => std::thread::sleep(std::time::Duration::from_secs(1)),
        }
    }
}

/// `--image <reference>` (the one container) or `<container>=<reference>`.
fn images_of(given: &[String], has: &[String]) -> Result<Vec<(String, String)>, String> {
    let form = format!("<container>=<image> of this workload ({})", has.join(", "));
    if given.is_empty() {
        return Err(form);
    }
    given
        .iter()
        .map(|g| match g.trim().split_once('=') {
            Some((c, i)) if has.iter().any(|h| h == c) && vcft_podman::uri::is_reference(i) => Ok((c.to_string(), i.to_string())),
            None if has.len() == 1 && vcft_podman::uri::is_reference(g.trim()) => Ok((has[0].clone(), g.trim().to_string())),
            _ => Err(form.clone()),
        })
        .collect()
}

pub fn update(ctx: &Ctx, target: &str, images: &[String], timeout: Option<&String>) -> Done {
    let n = named(ctx, target)?;
    let cs = n.4["spec"]["template"]["spec"]["containers"].as_array().cloned().unwrap_or_default();
    let has: Vec<String> = cs.iter().map(|c| c["name"].as_str().unwrap_or("").to_string()).collect();
    let want = images_of(images, &has).map_err(|r| bad("image", &images.join(" "), &r))?;
    let was = |c: &str| cs.iter().find(|x| x["name"] == c).and_then(|x| x["image"].as_str()).unwrap_or("").to_string();
    let detail = want.iter().map(|(c, i)| format!("{c}: {} → {i}", was(c))).collect::<Vec<_>>().join("; ");
    if want.iter().all(|(c, i)| was(c) == *i) {
        let why = "nothing to change: it has these images";
        return if ctx.dry { preview(ctx, &n.0.uri, &[], &ready(&n.5), why) } else { done(ctx, &n.0.uri, &ready(&n.5), &ready(&n.5), why, Value::Null) };
    }
    let change = Client::image_call(&n.1, n.2, &n.3, &want);
    roll(ctx, &n, &change, &detail, timeout)
}

pub fn rollback(ctx: &Ctx, target: &str, revision: Option<&String>, timeout: Option<&String>) -> Done {
    let n = named(ctx, target)?;
    let revs = n.0.c.revisions(&n.4, n.2).map_err(|e| fail(ctx, &n.0.uri, &n.0.platform, n.2.word(), &n.3, &e))?;
    let asked = revision.map(|r| r.trim()).filter(|r| !r.is_empty());
    let have = revs.iter().map(|r| r.number.to_string()).collect::<Vec<_>>().join(", ");
    let Some(r) = (match asked {
        Some(x) => revs.iter().find(|r| r.number.to_string() == x),
        None => revs.first(),
    }) else {
        return Err(match asked {
            Some(x) => bad("revision", x, &format!("a former revision of it ({})", if have.is_empty() { "none" } else { &have })),
            None => refuse(ctx, &n.0.uri, "it has no former revision"),
        });
    };
    roll(ctx, &n, &r.change, &format!("{} → {} (revision {})", n.5.images.join(", "), r.images.join(", "), r.number), timeout)
}

pub fn delete_pod(ctx: &Ctx, target: &str, force: bool) -> Done {
    let a = at(ctx, target, "pod", kube::POD_FORM)?;
    let (ns, name) = match &a.obj {
        Obj::Pod { namespace, name } => (namespace.clone(), name.clone()),
        Obj::Container { namespace, pod, container } if container.is_empty() => (namespace.clone(), pod.clone()),
        _ => {
            say(msgs::NOT_A_URI, &[("target", &a.uri), ("what", "pod"), ("form", kube::POD_FORM)]);
            return Err(1);
        }
    };
    let uri = format!("{}/{ns}/pod/{name}", a.platform);
    let p = a.c.pod(&ns, &name).map_err(|e| fail(ctx, &uri, &a.platform, "pod", &format!("{ns}/{name}"), &e))?;
    not_owned(ctx, &uri, &p.labels)?;
    let after = if p.workload.is_empty() { "a bare pod: nothing starts it again".to_string() } else { format!("its {} starts another in its place", p.workload) };
    let (m, path) = Client::delete_pod_call(&ns, &name, force);
    if ctx.dry {
        return preview(ctx, &uri, &[format!("{m} {}{path}", a.c.access.base)], &p.status, &format!("the pod {ns}/{name} would be deleted{} — {after}", if force { " at once (no grace period)" } else { "" }));
    }
    a.c.delete_pod(&ns, &name, force).map_err(|e| {
        events::record(&ctx.command, &uri, "failed", &e.message);
        fail(ctx, &uri, &a.platform, "pod", &name, &e)
    })?;
    done(ctx, &uri, &p.status, "deleted", &after, json!({ "workload": p.workload, "force": force }))
}

/// The labels of a Kubernetes object, for the access check's four eyes
/// (`None` where the target is none, or is not read).
pub fn labels_of(target: &str) -> Option<BTreeMap<String, String>> {
    let (p, path) = kube::split(target).ok()?;
    let c = client(&p).ok()?;
    match kube::object(&path).ok()? {
        Obj::Pod { namespace, name } | Obj::Container { namespace, pod: name, .. } => c.pod(&namespace, &name).ok().map(|p| p.labels),
        Obj::Workload { namespace, kind, name } => c.workload(&namespace, kind, &name).ok().map(|w| w.labels),
        _ => None,
    }
}
