//! THE CONTAINERS — list, show, status, create, run, the power acts
//! (start, stop, restart, kill, pause, unpause), delete, logs, exec, attach,
//! top, stats, update, commit. Live from the engine every time; every change
//! is recorded in vcft's events, refused when the container belongs to AO
//! (label ao.owner), and previewed by `--dry-run` with the engine's calls
//! it would make. exec and attach are audited sessions: opened and closed
//! are events (who, when, how it ended), what is typed is not recorded.

use std::process::Stdio;

use vcft_podman::{self as pm, json::Detail, plan, uri, Engine};
use serde_json::{json, Value};

use crate::ops::{self, bad, done, engine_failed, engines_of, gather, labels, not_owned, owner, preview, refuse, registry, resolve, run_calls, say, unreached_note, Ctx, Done, On};
use crate::{events, image, msgs, out};

/// The container as its engine has it now.
pub fn read(ctx: &Ctx, on: &On) -> Result<Detail, u8> {
    on.engine.container(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))
}

/// A container's row (`list containers`).
fn row(engine_uri: &str, c: &pm::json::Container) -> Value {
    json!({
        "uri": uri::object_uri(engine_uri, "container", &c.name), "engine": engine_uri, "name": c.name, "id": c.id,
        "image": c.image, "state": c.state, "status": c.status, "created": c.created, "started": c.started, "started_at": c.started_at,
        "exit_code": c.exit_code, "ports": c.ports, "labels": c.labels, "owner": owner(&c.labels),
        "pod": c.pod_name, "networks": c.networks, "command": c.command,
    })
}

// ── list, show, status ─────────────────────────────────────────────────

pub fn list_containers(ctx: &Ctx, target: Option<&String>, labels_: &[String], filters: &crate::inventory::Filters) -> Done {
    let (rows, unreached, reached) = collect(target, labels_, filters)?;
    say(msgs::CONTAINERS, &[("count", &rows.len().to_string()), ("reached", &reached.to_string()), ("unreached", &unreached_note(&unreached))]);
    let text = if rows.is_empty() { "no container".to_string() } else { crate::inventory::table(&rows) };
    ctx.report(&json!({ "containers": rows, "unreached": unreached }), &text);
    Ok(())
}

/// THE ROWS OF THE TABLE: every container of the platforms a list reads
/// (this node's, and the other nodes' asked of them), in the table's shape,
/// filtered — (rows, the platforms not reached, how many were reached here).
pub fn collect(target: Option<&String>, labels_: &[String], filters: &crate::inventory::Filters) -> Result<(Vec<Value>, Vec<Value>, usize), u8> {
    crate::inventory::check(filters).map_err(|(flag, value, reason)| bad(&flag, &value, &reason))?;
    let reg = registry()?;
    let listed = engines_of(&reg, target)?;
    // the platforms another node reaches: asked of that node, at once
    let (peer_rows, peer_unreached) = if crate::estate::forwarded().is_none() { crate::estate::gather(&listed, &reg, &["list", "containers"], "containers") } else { (Vec::new(), Vec::new()) };
    let listed = crate::estate::here_only(&reg, listed);
    // the engines beside Podman answer through their own clients
    let (entries, others) = crate::engines::partition(listed);
    let want = labels(labels_)?;
    let (got, mut unreached) = gather(&entries, |x| x.containers())?;
    let usage = vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, "vcft.containers.usage").is_none_or(|v| v.trim() != "false");
    // the limits and the use of each Podman engine's containers: one inspect and one stats per engine, the engines at once
    let extra = ops::each(&got, |(e, cs)| {
        let ids: Vec<String> = cs.iter().filter(|c| !c.infra).map(|c| c.id.clone()).collect();
        match ops::engine(&reg, &e.uri) {
            Ok(ops::Eng::Podman(_, x)) if !ids.is_empty() => crate::inventory::podman_extra(&x, &ids, usage),
            _ => Default::default(),
        }
    });
    let mut rows = Vec::new();
    for ((e, cs), more) in got.iter().zip(&extra) {
        for c in cs.iter().filter(|c| !c.infra) {
            if want.iter().all(|(k, v)| c.labels.get(k).is_some_and(|x| v.is_empty() || x == v)) {
                let mut r = row(&e.uri, c);
                if let Some(Value::Object(m)) = more.get(&c.id) {
                    for (k, v) in m {
                        r[k] = v.clone();
                    }
                }
                rows.push(r);
            }
        }
    }
    // the platforms reached over their API (Docker Engine, Proxmox LXC)
    let (api_rows, api_unreached, api_reached) = crate::platform::container_rows(&entries, &want);
    let podman_engines = entries.iter().filter(|e| !crate::platform::is_api(&e.uri)).count().min(got.len());
    rows.extend(api_rows);
    unreached.extend(api_unreached);
    let (more, reached, unreached_others) = crate::engines::rows(&others, &want, false);
    rows.extend(more);
    unreached.extend(unreached_others);
    // the containers inside the pods of the Kubernetes platforms
    let (kube_rows, kube_reached, kube_unreached) = crate::kube::container_rows(&entries, &want);
    rows.extend(kube_rows);
    unreached.extend(kube_unreached);
    // the sandboxed, Wasm, HPC and non-Linux engines, through their own clients
    let (typed_entries, typed_rows, typed_reached, typed_unreached) = crate::types::container_rows(&entries, &want);
    let podman_engines = podman_engines.saturating_sub(typed_entries);
    unreached.retain(|u| !u["engine"].as_str().is_some_and(crate::types::ours));
    rows.extend(typed_rows);
    unreached.extend(typed_unreached);
    // every row in the table's shape: node, engine, class, owner …
    for r in rows.iter_mut() {
        crate::inventory::enrich(&reg, r);
    }
    rows.extend(peer_rows.into_iter().filter(|r| want.iter().all(|(k, v)| r["labels"][k].as_str().is_some_and(|x| v.is_empty() || x == v))));
    for u in &peer_unreached {
        say(msgs::UNREACHED_WARN, &[("engine", u["engine"].as_str().unwrap_or("")), ("reason", u["reason"].as_str().unwrap_or(""))]);
    }
    unreached.extend(peer_unreached);
    rows.retain(|r| crate::inventory::hit(filters, r));
    // by node and engine; within an engine in the engine's own order
    rows.sort_by(|a, b| (a["node"].as_str(), a["platform"].as_str()).cmp(&(b["node"].as_str(), b["platform"].as_str())));
    Ok((rows, unreached, podman_engines + api_reached + reached + kube_reached + typed_reached))
}

fn detail_json(on: &On, d: &Detail) -> Value {
    json!({
        "uri": on.uri, "engine": on.entry.uri, "name": on.name, "id": d.id, "image": d.image, "image_id": d.image_id,
        "image_digest": d.image_digest, "state": d.state, "running": d.running, "paused": d.paused, "exit_code": d.exit_code,
        "error": d.error, "oom_killed": d.oom_killed, "health": d.health, "created": d.created, "started": d.started, "finished": d.finished,
        "command": d.command, "entrypoint": d.entrypoint, "tty": d.tty, "env": d.env_names, "labels": d.labels, "owner": owner(&d.labels),
        "cpus": d.cpus(), "memory_bytes": d.memory_bytes, "ports": d.ports, "mounts": d.mounts, "networks": d.networks,
        "ip_addresses": d.ip_addresses, "pod": d.pod, "restart_count": d.restart_count, "runtime": d.runtime, "hostname": d.hostname,
        "checkpointed": d.checkpointed,
    })
}

pub fn show_container(ctx: &Ctx, target: Option<&String>) -> Done {
    if let Some(r) = crate::engines::show(ctx, target) {
        return r;
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let d = read(ctx, &on)?;
    let mounts: Vec<String> = d.mounts.iter().map(|m| format!("{}:{}", m["name"].as_str().filter(|n| !n.is_empty()).or(m["source"].as_str()).unwrap_or(""), m["destination"].as_str().unwrap_or(""))).collect();
    let text = format!(
        "{} — {}\nstate: {}{}\nimage: {} ({})\ncommand: {}\nlimits: {} CPU, {} memory\nports: {}\nmounts: {}\nnetworks: {} {}\nenvironment: {}\nlabels: {}\nowner: {}\ncreated {}, started {}",
        on.name,
        on.uri,
        d.state,
        if d.state == "exited" { format!(" (exit {})", d.exit_code) } else { String::new() },
        d.image,
        d.image_digest,
        if d.command.is_empty() { "the image's".into() } else { d.command.join(" ") },
        if d.cpus() > 0.0 { d.cpus().to_string() } else { "no".into() },
        if d.memory_bytes > 0 { out::bytes(d.memory_bytes) } else { "no".into() },
        if d.ports.is_empty() { "none".into() } else { d.ports.join(", ") },
        if mounts.is_empty() { "none".into() } else { mounts.join(", ") },
        d.networks.join(", "),
        d.ip_addresses.join(", "),
        d.env_names.join(", "),
        ops::fmt_labels(&d.labels),
        owner(&d.labels).unwrap_or_else(|| "the customer".into()),
        d.created,
        if d.started.is_empty() { "never".into() } else { d.started.clone() }
    );
    ctx.report(&detail_json(&on, &d), &text);
    Ok(())
}

pub fn status_container(ctx: &Ctx, target: Option<&String>) -> Done {
    if let Some(r) = crate::engines::status(ctx, target) {
        return r;
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let d = read(ctx, &on)?;
    let mut detail = String::new();
    if d.state == "exited" || d.state == "stopped" {
        detail.push_str(&format!(", exit {}", d.exit_code));
    }
    if d.oom_killed {
        detail.push_str(", killed: out of memory");
    }
    if !d.health.is_empty() {
        detail.push_str(&format!(", health {}", d.health));
    }
    if !d.error.is_empty() {
        detail.push_str(&format!(" — {}", d.error));
    }
    say(msgs::STATUS, &[("target", &on.uri), ("state", &d.state), ("detail", &detail)]);
    ctx.report(
        &json!({ "uri": on.uri, "state": d.state, "running": d.running, "paused": d.paused, "exit_code": d.exit_code, "health": d.health, "oom_killed": d.oom_killed, "error": d.error, "started": d.started, "finished": d.finished }),
        &format!("{}: {}{detail}", on.uri, d.state),
    );
    Ok(())
}

// ── create, run ────────────────────────────────────────────────────────

/// What a create is given.
pub struct Spec<'a> {
    pub image: Option<&'a String>,
    pub command: Option<&'a String>,
    /// the entrypoint's arguments, as words
    pub args: Option<&'a String>,
    pub tty: Option<&'a String>,
    pub runtime: Option<&'a String>,
    pub cpus: Option<&'a String>,
    pub memory: Option<&'a String>,
    pub volumes: Vec<String>,
    pub networks: Vec<String>,
    pub publish: Vec<String>,
    pub env: Vec<String>,
    pub labels: Vec<String>,
    pub pod: Option<&'a String>,
}

fn text(o: Option<&String>) -> String {
    o.map(|s| s.trim().to_string()).unwrap_or_default()
}

/// `true`/`false` of a flag that takes them.
fn truth(flag: &str, o: Option<&String>, default: bool) -> Result<bool, u8> {
    match text(o).to_ascii_lowercase().as_str() {
        "" => Ok(default),
        "true" | "yes" | "1" => Ok(true),
        "false" | "no" | "0" => Ok(false),
        v => Err(bad(flag, v, "true or false")),
    }
}

/// A CPU limit (`1`, `1.5`) or a memory limit with its unit (`512MiB`, `1GiB`).
fn check_limits(cpus: &str, memory: &str) -> Result<(), u8> {
    if !cpus.is_empty() && !cpus.parse::<f64>().is_ok_and(|c| c > 0.0) {
        return Err(bad("cpus", cpus, "a number of CPUs above zero (1, 1.5)"));
    }
    if !memory.is_empty() {
        out::size_kib(memory).map_err(|r| bad("memory", memory, &r))?;
    }
    Ok(())
}

/// The limits the engine can set: a limit whose cgroup controller the
/// engine lacks (a rootless engine without delegation) is left out and
/// said. (cpus, memory, what was left out)
fn applicable(engine: &Engine, cpus: &str, memory: &str) -> (String, String, Vec<String>) {
    let ctl = engine.info().map(|i| i.cgroup_controllers).unwrap_or_default();
    let mut notes = Vec::new();
    let has = |c: &str| ctl.is_empty() || ctl.iter().any(|x| x == c);
    let c = if !cpus.is_empty() && !has("cpu") {
        notes.push(format!("the CPU limit {cpus} is not set: the engine's cgroup has no cpu controller (rootless without delegation)"));
        String::new()
    } else {
        cpus.to_string()
    };
    let m = if !memory.is_empty() && !has("memory") {
        notes.push(format!("the memory limit {memory} is not set: the engine's cgroup has no memory controller"));
        String::new()
    } else {
        memory.to_string()
    };
    (c, m, notes)
}

pub fn create(ctx: &Ctx, target: Option<&String>, spec: &Spec, start: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let img = ops::need(spec.image, "the image", "a reference — docker.io/library/ubuntu:24.04 — or an image id")?;
    let img = img.trim().trim_start_matches("oci://").trim_start_matches("docker://").to_string();
    // `--image` is not `--target`: name the flag on its own
    if !uri::is_reference(&img) {
        return Err(bad("image", &img, "an image reference (docker.io/library/ubuntu:24.04) or an image id"));
    }
    let tty = truth("tty", spec.tty, true)?;
    let cpus = text(spec.cpus);
    let memory = text(spec.memory);
    check_limits(&cpus, &memory)?;
    let lbl = labels(&spec.labels)?;
    for (flag, vals) in [("volume", &spec.volumes), ("publish", &spec.publish), ("env", &spec.env), ("network", &spec.networks)] {
        if let Some(v) = vals.iter().find(|v| v.trim().is_empty() || v.starts_with('-')) {
            return Err(bad(flag, v, "a value, not empty and not a flag"));
        }
    }
    if let Some(v) = spec.env.iter().find(|v| !v.contains('=')) {
        return Err(bad("env", v, "K=V"));
    }
    let args = match plan::words(&text(spec.args)) {
        Ok(w) if !w.is_empty() && !text(spec.command).is_empty() => return Err(bad("args", &text(spec.args), "the entrypoint's arguments, or --command (a shell line) — not both")),
        Ok(w) => w,
        Err(e) => return Err(bad("args", &text(spec.args), &e)),
    };
    if on.engine.container_exists(&on.name) {
        return Err(refuse(ctx, &on.uri, "a container of this name exists already"));
    }
    let (c, m, notes) = applicable(&on.engine, &cpus, &memory);
    let new = plan::NewContainer {
        name: on.name.clone(),
        image: img.clone(),
        command: text(spec.command),
        args,
        tty,
        runtime: text(spec.runtime),
        cpus: c.clone(),
        memory: out::engine_memory(&m),
        volumes: spec.volumes.clone(),
        networks: spec.networks.clone(),
        publish: spec.publish.clone(),
        env: spec.env.clone(),
        labels: lbl,
        pod: text(spec.pod),
    };
    let held = on.engine.image_exists(&img);
    let mut calls = Vec::new();
    if !held {
        calls.push(plan::pull(&uri::full_reference(&img)));
    }
    calls.push(plan::create(&new));
    if start {
        calls.push(plan::start(&on.name));
    }
    if ctx.dry {
        let mut summary = if held { format!("the image {img} is on the engine") } else { format!("the image {img} would be pulled first, verified by its digest") };
        for n in &notes {
            summary.push_str(&format!("; {n}"));
        }
        return preview(ctx, &on.engine, &on.uri, &calls, "absent", &summary);
    }
    let mut pulled = Value::Null;
    if !held {
        let p = image::pull_verified(ctx, &on.entry, &on.engine, &img, "")?;
        pulled = p;
    }
    let calls: Vec<Vec<String>> = calls.into_iter().filter(|c| c.first().map(String::as_str) != Some("pull")).collect();
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let state = on.engine.container(&on.name).map(|d| d.state).unwrap_or_else(|_| "unknown".into());
    let started = if start { format!("; {state}") } else { "; not started".into() };
    say(
        msgs::CREATED_CONTAINER,
        &[("target", &on.uri), ("image", &img), ("cpus", if c.is_empty() { "no limit of" } else { &c }), ("memory", if m.is_empty() { "no limit of".into() } else { m.clone() }.as_str()), ("started", &started)],
    );
    let detail = format!("from {img}{started}{}", if notes.is_empty() { String::new() } else { format!("; {}", notes.join("; ")) });
    events::record_with(&ctx.command, &on.uri, "ok", &detail, json!({ "image": img }));
    ctx.report(
        &json!({ "ok": true, "command": ctx.command, "target": on.uri, "image": img, "state": state, "cpus": c, "memory": m, "tty": tty, "notes": notes, "pulled": pulled }),
        &format!("{}: created from {img}{started}{}", on.uri, notes.iter().map(|n| format!("\n  note: {n}")).collect::<String>()),
    );
    Ok(())
}

// ── the power acts ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Start,
    Stop,
    Restart,
    Kill,
    Pause,
    Unpause,
}

/// What an act does from a state: the engine's call, nothing to do
/// (`Ok(None)`), or a refusal.
pub fn power_plan(op: Power, name: &str, state: &str, timeout: u64, signal: &str) -> Result<Option<Vec<String>>, String> {
    let stopped = matches!(state, "created" | "exited" | "stopped" | "configured" | "initialized");
    match op {
        Power::Start if stopped => Ok(Some(plan::start(name))),
        Power::Start if state == "running" => Ok(None),
        Power::Stop if state == "running" || state == "paused" => Ok(Some(plan::stop(name, timeout))),
        Power::Stop if stopped => Ok(None),
        Power::Restart if state == "running" || stopped => Ok(Some(plan::restart(name, timeout))),
        Power::Kill if state == "running" || state == "paused" => Ok(Some(plan::kill(name, signal))),
        Power::Pause if state == "running" => Ok(Some(plan::pause(name))),
        Power::Pause if state == "paused" => Ok(None),
        Power::Unpause if state == "paused" => Ok(Some(plan::unpause(name))),
        Power::Unpause if state == "running" => Ok(None),
        _ => Err(format!(
            "the container is {state}; {}",
            match op {
                Power::Start => "a paused one is unpaused, not started",
                Power::Stop => "it cannot be stopped from that state",
                Power::Restart => "a paused one is unpaused first",
                Power::Kill => "only a running or paused container is signalled",
                Power::Pause => "only a running container pauses",
                Power::Unpause => "only a paused container resumes",
            }
        )),
    }
}

/// A signal's name or number.
fn signal_ok(s: &str) -> bool {
    let t = s.trim_start_matches("SIG");
    !t.is_empty() && (t.chars().all(|c| c.is_ascii_digit()) || t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '+' || c == '-'))
}

pub fn power(ctx: &Ctx, target: Option<&String>, op: Power, timeout: Option<&String>, signal: Option<&String>) -> Done {
    if let Some(r) = crate::engines::power(ctx, target, op, timeout) {
        return r;
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let t = match text(timeout) {
        s if s.is_empty() => 10,
        s => fndn_prim::value::Duration::parse(&s).map_err(|_| bad("timeout", &s, "a duration (10s, 1m; a bare number = seconds)"))?.as_secs(),
    };
    let sig = match text(signal).to_ascii_uppercase() {
        s if s.is_empty() => "KILL".to_string(),
        s if signal_ok(&s) => s,
        s => return Err(bad("signal", &s, "a signal's name or number (KILL, TERM, HUP, 9)")),
    };
    let d = read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    let call = power_plan(op, &on.name, &d.state, t, &sig).map_err(|r| refuse(ctx, &on.uri, &r))?;
    let Some(call) = call else {
        if ctx.dry {
            return preview(ctx, &on.engine, &on.uri, &[], &d.state, "nothing to do — the container is already so");
        }
        return done(ctx, &on.uri, &d.state, &d.state, "nothing to do", Value::Null);
    };
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &[call], &d.state, &format!("the container is {}", d.state));
    }
    run_calls(ctx, &on.engine, &on.uri, &[call])?;
    let after = on.engine.container(&on.name).map(|x| x.state).unwrap_or_else(|_| "unknown".into());
    let detail = match op {
        Power::Start if after == "exited" => "it ended at once — the image's command ran and finished (a shell image needs --tty true)".to_string(),
        Power::Kill => format!("SIG{}", sig.trim_start_matches("SIG")),
        _ => String::new(),
    };
    done(ctx, &on.uri, &d.state, &after, &detail, Value::Null)
}

pub fn delete(ctx: &Ctx, target: Option<&String>, force: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let d = read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    if (d.state == "running" || d.state == "paused") && !force {
        return Err(refuse(ctx, &on.uri, &format!("the container is {} — stop it first, or --force", d.state)));
    }
    let calls = vec![plan::rm(&on.name, force)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, "the container would be deleted (its volumes and snapshots stay)");
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::DELETED, &[("kind", "container"), ("target", &on.uri), ("detail", " — its volumes and snapshots stay")]);
    events::record(&ctx.command, &on.uri, "ok", &format!("deleted ({})", d.state));
    ctx.report(&json!({ "ok": true, "command": ctx.command, "target": on.uri, "state_before": d.state }), &format!("{}: deleted", on.uri));
    Ok(())
}

pub fn update(ctx: &Ctx, target: Option<&String>, cpus: Option<&String>, memory: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let (c, m) = (text(cpus), text(memory));
    check_limits(&c, &m)?;
    let d = read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    if c.is_empty() && m.is_empty() {
        if ctx.dry {
            return preview(ctx, &on.engine, &on.uri, &[], &d.state, "nothing to change — no --cpus, no --memory");
        }
        return done(ctx, &on.uri, &d.state, &d.state, "nothing to change", Value::Null);
    }
    let (ca, ma, notes) = applicable(&on.engine, &c, &m);
    if ca.is_empty() && ma.is_empty() {
        return Err(refuse(ctx, &on.uri, &notes.join("; ")));
    }
    let calls = vec![plan::update(&on.name, &ca, &out::engine_memory(&ma))];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("the limits would change{}", notes.iter().map(|n| format!("; {n}")).collect::<String>()));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let mut changes = Vec::new();
    if !ca.is_empty() {
        changes.push(format!("{} → {ca} CPU", if d.cpus() > 0.0 { d.cpus().to_string() } else { "no limit".into() }));
    }
    if !ma.is_empty() {
        changes.push(format!("{} → {ma} memory", if d.memory_bytes > 0 { out::bytes(d.memory_bytes) } else { "no limit".into() }));
    }
    changes.extend(notes.iter().cloned());
    say(msgs::UPDATED, &[("target", &on.uri), ("changes", &changes.join(", "))]);
    events::record(&ctx.command, &on.uri, "ok", &changes.join("; "));
    ctx.report(&json!({ "ok": true, "target": on.uri, "changes": changes }), &format!("{}: {}", on.uri, changes.join(", ")));
    Ok(())
}

pub fn commit(ctx: &Ctx, target: Option<&String>, name: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let d = read(ctx, &on)?;
    let image = match text(name) {
        n if n.is_empty() => format!("localhost/vcft/{}:{}", on.name, ops::stamp().to_ascii_lowercase()),
        n if uri::is_reference(&n) => uri::full_reference(&n),
        n => return Err(bad("name", &n, "an image reference (localhost/web:1)")),
    };
    let labels = vec![("ao.vcft.committed-from".to_string(), on.uri.clone())];
    let calls = vec![plan::commit(&on.name, &image, &labels)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("the container's filesystem would become the image {image}"));
    }
    let id = run_calls(ctx, &on.engine, &on.uri, &calls)?.trim().to_string();
    say(msgs::COMMITTED, &[("image", &image), ("target", &on.uri), ("id", &id.chars().take(12).collect::<String>())]);
    events::record_with(&ctx.command, &on.uri, "ok", &format!("committed as {image}"), json!({ "image": image, "image_id": id }));
    ctx.report(&json!({ "ok": true, "target": on.uri, "image": image, "image_id": id }), &format!("{}: committed as {image} ({})", on.uri, id.chars().take(12).collect::<String>()));
    Ok(())
}

// ── logs, top, stats ───────────────────────────────────────────────────

pub fn logs(ctx: &Ctx, target: Option<&String>, follow: bool, tail: Option<&String>) -> Done {
    if let Some(r) = crate::engines::logs(ctx, target, follow, tail) {
        return r;
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let n = match text(tail) {
        s if s.is_empty() => 200,
        s => s.parse::<u64>().map_err(|_| bad("tail", &s, "a number of lines (0 = the whole log)"))?,
    };
    if !follow {
        let text = on.engine.logs(&on.name, n).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?;
        if ctx.json() {
            ctx.report(&json!({ "target": on.uri, "lines": text.lines().collect::<Vec<_>>() }), "");
        } else {
            print!("{text}");
        }
        return Ok(());
    }
    // following: the engine's own stream, as it comes, until stopped
    let mut a = vec!["logs".to_string(), "--follow".into()];
    if n > 0 {
        a.extend(["--tail".to_string(), n.to_string()]);
    }
    a.push(on.name.clone());
    let mut c = std::process::Command::new(&on.engine.tools.podman);
    pm::session::apply(&mut c);
    let st = c.args(on.engine.argv(&a)).env("LC_ALL", "C").stdin(Stdio::null()).status();
    match st {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(s.code().map(|c| c.clamp(1, 255) as u8).unwrap_or(1)),
        Err(e) => {
            say(msgs::NOT_REACHED, &[("engine", &on.entry.uri), ("reason", &e.to_string())]);
            Err(1)
        }
    }
}

pub fn top(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let (heads, rows) = on.engine.top(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?;
    say(msgs::PROCESSES, &[("count", &rows.len().to_string()), ("target", &on.uri)]);
    let objs: Vec<Value> = rows.iter().map(|r| Value::Object(heads.iter().cloned().zip(r.iter().map(|c| Value::String(c.clone()))).collect())).collect();
    ctx.report(&json!({ "target": on.uri, "heads": heads, "processes": objs }), &out::table(&heads.iter().map(String::as_str).collect::<Vec<_>>(), &rows));
    Ok(())
}

pub fn stats(ctx: &Ctx, target: Option<&String>, follow: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    loop {
        let st = on.engine.stats(&[&on.name]).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?;
        let s = st.into_iter().next().unwrap_or_default();
        let text = format!("{}: CPU {}, memory {} ({}), net {}, block {}, {} process(es)", on.uri, s.cpu_percent, s.mem_usage, s.mem_percent, s.net_io, s.block_io, s.pids);
        ctx.report(&json!({ "at": events::now(), "target": on.uri, "stats": s }), &text);
        if !follow {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

// ── exec, attach: the audited sessions ─────────────────────────────────

/// The shell a session opens: bash where the image has it, else sh.
pub(crate) const SHELL: &str = "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi";

/// Is stdin a terminal?
pub(crate) fn stdin_is_tty() -> bool {
    // SAFETY: isatty only reads the descriptor's state
    unsafe { libc::isatty(0) == 1 }
}

/// A session's id: the time and the process.
pub(crate) fn session_id() -> String {
    format!("{}-{}", ops::stamp(), std::process::id())
}

/// A session's message, said where its terminal is not: under the GUI's
/// console (AO_VCFT_CONSOLE=1) stderr IS the terminal the person types in,
/// so the message goes to the family's message file only.
pub(crate) fn say_session(n: u16, params: &[(&str, &str)]) {
    if std::env::var("AO_VCFT_CONSOLE").as_deref() != Ok("1") {
        say(n, params);
        return;
    }
    // SAFETY: stderr duplicated, pointed at /dev/null for the message, put back
    unsafe {
        let saved = libc::dup(2);
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY);
        if saved >= 0 && null >= 0 {
            libc::dup2(null, 2);
            say(n, params);
            libc::dup2(saved, 2);
        }
        if null >= 0 {
            libc::close(null);
        }
        if saved >= 0 {
            libc::close(saved);
        }
    }
}

/// The session ran: its length, said and recorded with how it ended.
pub(crate) fn closed(command: &str, uri: &str, session: &str, started: std::time::Instant, how: &str) {
    let secs = started.elapsed().as_secs();
    let dur = format!("{}m{:02}s", secs / 60, secs % 60);
    say_session(msgs::SESSION_CLOSED, &[("session", session), ("target", uri), ("duration", &dur), ("how", how)]);
    events::record_with(command, uri, "closed", how, json!({ "session": session, "seconds": secs }));
}

pub fn exec(ctx: &Ctx, target: Option<&String>, command: Option<&String>, tty: Option<&String>) -> Done {
    if let Some(r) = crate::engines::exec(ctx, target, command, tty) {
        return r;
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let cmd = text(command);
    let interactive = match text(tty).to_ascii_lowercase().as_str() {
        "" => cmd.is_empty() && stdin_is_tty(),
        "true" | "yes" | "1" => true,
        "false" | "no" | "0" => false,
        v => return Err(bad("tty", v, "true, false or empty")),
    };
    let d = read(ctx, &on)?;
    if d.state != "running" {
        return Err(refuse(ctx, &on.uri, &format!("the container is {} — a session needs it running (start container)", d.state)));
    }
    let session = session_id();
    // THE SESSION'S SHELL NOTES ITS PID in the container (exec keeps it): a
    // hung-up terminal does not end an exec session inside the container
    // (conmon holds it), so vcft ends it by that pid
    let pidfile = format!("/tmp/.vcft-session-{session}");
    let line = if cmd.is_empty() { format!("echo $$ > {pidfile} 2>/dev/null; {SHELL}") } else { cmd.clone() };
    let mut a = vec!["exec".to_string()];
    if interactive {
        a.extend(["--interactive".to_string(), "--tty".into(), "--env".into(), "TERM=xterm-256color".into()]);
    }
    a.extend([on.name.clone(), "sh".into(), "-c".into(), line.clone()]);
    let user = events::caller();
    say_session(msgs::SESSION_OPENED, &[("session", &session), ("target", &on.uri), ("user", &user)]);
    events::record_with(&ctx.command, &on.uri, "opened", if interactive { "an interactive session" } else { "a command" }, json!({ "session": session, "interactive": interactive }));
    let started = std::time::Instant::now();
    // a closed terminal (the browser gone, ssh dropped) hangs up: vcft ends
    // the session inside the container and stays to record it
    hangup::watch();
    let mut c = std::process::Command::new(&on.engine.tools.podman);
    pm::session::apply(&mut c);
    c.args(on.engine.argv(&a));
    if !interactive {
        c.stdin(Stdio::null());
    }
    let (how, code) = match c.spawn() {
        Err(e) => (format!("not started: {e}"), 1u8),
        Ok(mut child) => loop {
            match child.try_wait() {
                // the client went with the hangup: the session is ended below
                Ok(Some(_)) if hangup::seen() => break ("the terminal hung up".to_string(), 0u8),
                Ok(Some(s)) => {
                    break match s.code() {
                        Some(0) => ("exit 0".to_string(), 0u8),
                        Some(n) => (format!("exit {n}"), n.clamp(1, 255) as u8),
                        None => ("ended by a signal".to_string(), 1),
                    };
                }
                Ok(None) if hangup::seen() => {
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
        // hung up: the shell ends inside the container (HUP, then KILL);
        // either way its pid file goes
        let end = if hangup::seen() { format!("kill -HUP $(cat {pidfile} 2>/dev/null) 2>/dev/null; sleep 1; kill -KILL $(cat {pidfile} 2>/dev/null) 2>/dev/null; rm -f {pidfile}") } else { format!("rm -f {pidfile}") };
        let _ = on.engine.call(&["exec".to_string(), on.name.clone(), "sh".into(), "-c".into(), end]);
    }
    closed(&ctx.command, &on.uri, &session, started, &how);
    if code == 0 {
        Ok(())
    } else {
        Err(code)
    }
}

/// A HANGUP (SIGHUP, or SIGTERM from a closing console) noted, not obeyed:
/// the session is ended and recorded first.
pub(crate) mod hangup {
    use std::sync::atomic::{AtomicBool, Ordering};

    static SEEN: AtomicBool = AtomicBool::new(false);

    extern "C" fn note(_: libc::c_int) {
        SEEN.store(true, Ordering::SeqCst);
    }

    pub fn watch() {
        // SAFETY: the handler only stores an atomic
        unsafe {
            libc::signal(libc::SIGHUP, note as *const () as libc::sighandler_t);
            libc::signal(libc::SIGTERM, note as *const () as libc::sighandler_t);
        }
    }

    pub fn seen() -> bool {
        SEEN.load(Ordering::SeqCst)
    }
}

pub fn attach(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let d = read(ctx, &on)?;
    if d.state != "running" {
        return Err(refuse(ctx, &on.uri, &format!("the container is {} — attach needs it running", d.state)));
    }
    let session = session_id();
    say(msgs::SESSION_OPENED, &[("session", &session), ("target", &on.uri), ("user", &events::caller())]);
    events::record_with(&ctx.command, &on.uri, "opened", "attached to the main process", json!({ "session": session }));
    let started = std::time::Instant::now();
    // SAFETY: setting a signal's disposition to ignore
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let mut c = std::process::Command::new(&on.engine.tools.podman);
    pm::session::apply(&mut c);
    let st = c.args(on.engine.argv(&["attach".to_string(), on.name.clone()])).status();
    // THE COMMAND ENDS AS THE ATTACH DID (as `exec container` does): the
    // main process's exit code, podman's own where the attach failed (125)
    let (how, code) = match st {
        Ok(s) => match s.code() {
            Some(0) => ("exit 0".to_string(), 0u8),
            Some(n) => (format!("exit {n}"), n.clamp(1, 255) as u8),
            None => ("ended by a signal".to_string(), 1),
        },
        Err(e) => (format!("not started: {e}"), 1),
    };
    closed(&ctx.command, &on.uri, &session, started, &how);
    if code == 0 {
        Ok(())
    } else {
        Err(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: start container, stop container, kill container, pause container, unpause container, restart container
    #[test]
    fn an_act_from_each_state() {
        assert_eq!(power_plan(Power::Start, "w", "created", 10, "KILL").unwrap(), Some(plan::start("w")));
        assert_eq!(power_plan(Power::Start, "w", "exited", 10, "KILL").unwrap(), Some(plan::start("w")));
        assert_eq!(power_plan(Power::Start, "w", "running", 10, "KILL").unwrap(), None);
        assert!(power_plan(Power::Start, "w", "paused", 10, "KILL").is_err());
        assert_eq!(power_plan(Power::Stop, "w", "running", 3, "KILL").unwrap(), Some(plan::stop("w", 3)));
        assert_eq!(power_plan(Power::Stop, "w", "exited", 3, "KILL").unwrap(), None);
        assert_eq!(power_plan(Power::Kill, "w", "running", 10, "TERM").unwrap(), Some(plan::kill("w", "TERM")));
        assert!(power_plan(Power::Kill, "w", "exited", 10, "KILL").is_err());
        assert_eq!(power_plan(Power::Pause, "w", "paused", 10, "KILL").unwrap(), None);
        assert_eq!(power_plan(Power::Unpause, "w", "paused", 10, "KILL").unwrap(), Some(plan::unpause("w")));
        assert!(power_plan(Power::Unpause, "w", "exited", 10, "KILL").is_err());
        assert!(power_plan(Power::Restart, "w", "paused", 10, "KILL").is_err());
        assert!(signal_ok("KILL") && signal_ok("SIGTERM") && signal_ok("9") && signal_ok("RTMIN+3") && !signal_ok("") && !signal_ok("kill;x"));
    }

    // tests: update container, create container
    #[test]
    fn limits_are_numbers_and_sizes() {
        assert!(check_limits("1", "1GiB").is_ok() && check_limits("1", "1G").is_err());
        assert!(check_limits("1.5", "512MiB").is_ok());
        assert!(check_limits("", "").is_ok());
    }
}
