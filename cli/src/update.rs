//! UPDATE AND ROLLBACK — a container, or a pod's containers, made again from
//! another image with every other setting kept (`vcft_podman::recreate`).
//!
//! The new one is made beside the old one and compared with it before
//! anything stops: a setting the new one lost refuses the update. Then the
//! old one stops, the new one takes its name and starts; it must run — and
//! be healthy, where it has a health check — within `--timeout`, else the old
//! one is put back. The old one is kept, stopped, as `<name>-vcft-previous`;
//! `rollback container` changes the two over, so a second rollback goes
//! forward again. A POD'S containers keep their former image instead (a
//! stopped container would leave the pod degraded): `rollback pod` makes them
//! again from it.
//!
//! A CONTAINER A SYSTEMD UNIT RUNS (a quadlet: label PODMAN_SYSTEMD_UNIT) is
//! made by its unit at every start: its image is pulled and the unit
//! restarted; the former image keeps the name `localhost/vcft-previous/<name>`
//! for the way back. The label `io.containers.autoupdate` says what an update
//! without `--image` does: registry = the image is pulled again, local = the
//! engine's own image of that name.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use vcft_podman::recreate::{self, Change, Made};
use vcft_podman::{self as pm, json::Detail, plan, uri, Engine};

use crate::container::{applicable, check_limits, read, text};
use crate::ops::{self, bad, done, engine_failed, not_owned, preview, refuse, registry, resolve, say, Ctx, Done, On};
use crate::{events, image, msgs, out};

/// The label of podman's own auto-update.
const AUTO: &str = "io.containers.autoupdate";
const UNIT: &str = "PODMAN_SYSTEMD_UNIT";

pub fn previous(name: &str) -> String {
    format!("{name}-vcft-previous")
}

fn kept_image(name: &str) -> String {
    format!("localhost/vcft-previous/{}:latest", name.to_ascii_lowercase())
}

// ── the settings a container is given (create, run, update) ────────────

/// podman's own options as vcft's flags give them: (podman's option, value).
pub fn options(get: &dyn Fn(&str) -> Option<String>) -> Result<Vec<(String, String)>, u8> {
    let mut o = Vec::new();
    for (flag, what) in [("restart", "no, always, unless-stopped, on-failure or on-failure:<times>"), ("health-cmd", ""), ("health-interval", ""), ("health-retries", "a whole number from 1")] {
        let Some(v) = get(flag).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else { continue };
        let v = match flag {
            "restart" if matches!(v.as_str(), "no" | "always" | "unless-stopped" | "on-failure") || v.strip_prefix("on-failure:").is_some_and(|n| n.parse::<u32>().is_ok()) => v,
            "health-cmd" => v,
            "health-interval" => format!("{}s", fndn_prim::value::Duration::parse(&v).map_err(|_| bad(flag, &v, "a duration (30s, 1m; a bare number = seconds)"))?.as_secs().max(1)),
            "health-retries" if v.parse::<u32>().is_ok_and(|n| n > 0) => v,
            _ => return Err(bad(flag, &v, what)),
        };
        o.push((flag.to_string(), v));
    }
    Ok(o)
}

/// `<name>` (a file under /run/secrets) or `<name>=<VARIABLE>`, as podman takes it.
pub fn secrets(given: &[String]) -> Result<Vec<String>, u8> {
    given
        .iter()
        .map(|s| match s.trim().split_once('=') {
            None if uri::is_name(s.trim()) => Ok(s.trim().to_string()),
            Some((n, v)) if uri::is_name(n) && !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => Ok(format!("{n},type=env,target={v}")),
            _ => Err(bad("secret", s, "<name> (a file /run/secrets/<name>) or <name>=<VARIABLE>")),
        })
        .collect()
}

/// `K=V` and `K-`, one by one.
fn pairs(flag: &str, given: &[String]) -> Result<Vec<String>, u8> {
    match given.iter().find(|e| !(e.contains('=') && !e.starts_with('=') || e.len() > 1 && e.ends_with('-'))) {
        Some(e) => Err(bad(flag, e, "K=V, or K- to take it out")),
        None => Ok(given.to_vec()),
    }
}

/// A list given instead of what the container has; `none` = no such thing.
fn instead(flag: &str, given: &[String]) -> Result<Option<Vec<String>>, u8> {
    match given {
        [] => Ok(None),
        [n] if n.trim() == "none" => Ok(Some(Vec::new())),
        l => match l.iter().find(|v| v.trim().is_empty() || v.starts_with('-') || v.trim() == "none") {
            Some(v) => Err(bad(flag, v, "a value, not empty and not a flag; none stands alone")),
            None => Ok(Some(l.to_vec())),
        },
    }
}

// ── one container ──────────────────────────────────────────────────────

pub fn raw(e: &Engine, what: &str, name: &str) -> pm::Result<Value> {
    let t = e.call(&[what.to_string(), "inspect".into(), name.into()])?;
    Ok(serde_json::from_str::<Value>(&t).ok().and_then(|v| v.get(0).cloned()).unwrap_or(Value::Null))
}

/// A container's settings as `update container` takes them — what a form shows.
pub fn settings(e: &Engine, name: &str) -> Value {
    let Ok(v) = raw(e, "container", name) else { return Value::Null };
    let typed = v.pointer("/Config/CreateCommand").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).and_then(|w| recreate::read(&w).ok());
    let list = |k: &str| typed.as_ref().map(|m| m.all(k).iter().map(|x| x.to_string()).collect::<Vec<_>>()).unwrap_or_default();
    let h = |k: &str| v.pointer(&format!("/Config/Healthcheck/{k}")).cloned().unwrap_or(Value::Null);
    let test: Vec<&str> = v.pointer("/Config/Healthcheck/Test").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).skip(1).collect();
    json!({
        "publish": list("publish"), "volume": list("volume"), "network": list("network"),
        "secret": list("secret").iter().map(|s| match s.split_once(",type=env,target=") { Some((n, t)) => format!("{n}={t}"), None => s.clone() }).collect::<Vec<_>>(),
        "restart": recreate::restart_policy(&v), "health_cmd": test.join(" "),
        "health_interval": h("Interval").as_u64().map(|n| format!("{}s", n / 1_000_000_000)).unwrap_or_default(), "health_retries": h("Retries").as_u64().unwrap_or(0),
        "previous": e.container_exists(&previous(name)), "unit": v.pointer(&format!("/Config/Labels/{UNIT}")), "autoupdate": v.pointer("/Config/Labels/io.containers.autoupdate"),
        "updatable": typed.is_some(),
    })
}

/// Wait until the container runs (and is healthy, where it has a health
/// check); `restarts`: how often it had been started again before.
pub fn wait(e: &Engine, name: &str, limit: Duration, restarts: i64) -> Result<String, String> {
    let (began, settle) = (Instant::now(), Duration::from_secs(2));
    loop {
        let d = e.container(name).map_err(|e| e.message)?;
        match (d.state.as_str(), d.health.as_str()) {
            (_, _) if d.restart_count > restarts => return Err(format!("it ended (exit {}) and was started again", d.exit_code)),
            ("running", "healthy") => return Ok("running, healthy".into()),
            ("running", "unhealthy") => return Err("its health check fails".into()),
            ("running", "") if began.elapsed() >= settle => return Ok("running".into()),
            ("running" | "created" | "initialized", _) => {}
            (s, _) => return Err(format!("it is {s} (exit {}){}", d.exit_code, if d.error.is_empty() { String::new() } else { format!(": {}", d.error) })),
        }
        if began.elapsed() >= limit {
            return Err(format!("it is not healthy after {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn policy(p: &str, name: &str) -> Vec<String> {
    vec!["update".into(), format!("--restart={p}"), name.into()]
}

/// `other` (made, not running) takes the place of `name`, which is kept as
/// its previous one; a running one is followed by a running one. A restart
/// policy stays with the name: the kept one never starts by itself.
pub fn swap_calls(name: &str, other: &str, running: bool, restart: &str) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let aside = format!("{name}-vcft-old");
    let keeps = !matches!(restart, "" | "no");
    let mut go = Vec::new();
    let mut back = Vec::new();
    if keeps {
        go.push(policy("no", name));
    }
    if running {
        go.push(plan::stop(name, 10));
    }
    go.extend([plan::rename(name, &aside), plan::rename(other, name)]);
    if keeps {
        go.push(policy(restart, name));
    }
    if running {
        go.push(plan::start(name));
        back.push(plan::stop(name, 2));
    }
    if keeps {
        back.push(policy("no", name));
    }
    back.extend([plan::rename(name, other), plan::rename(&aside, name)]);
    if keeps {
        back.push(policy(restart, name));
    }
    if running {
        back.push(plan::start(name));
    }
    (go, back)
}

/// Run the swap; where it fails, everything is put back.
fn swap(e: &Engine, name: &str, other: &str, running: bool, restart: &str, limit: Duration) -> Result<String, String> {
    let (go, back) = swap_calls(name, other, running, restart);
    let restarts = e.container(other).map(|d| d.restart_count).unwrap_or(0);
    let ran = go.iter().try_for_each(|c| e.call(c).map(|_| ()).map_err(|x| x.message)).and_then(|_| if running { wait(e, name, limit, restarts) } else { Ok("created".into()) });
    let why = match ran {
        Ok(s) => return Ok(s),
        Err(w) => w,
    };
    let log = if running { e.logs(name, 5).unwrap_or_default().trim().replace('\n', " · ") } else { String::new() };
    // what was not reached is not there to undo: each step on its own
    let aside = format!("{name}-vcft-old");
    let steps = if e.container_exists(&aside) { &back[..] } else if running { &back[back.len() - 1..] } else { &[] };
    for c in steps {
        let _ = e.call(c);
    }
    if !steps.is_empty() && !matches!(restart, "" | "no") {
        let _ = e.call(&policy(restart, name));
    }
    let now = e.container(name).map(|d| d.state).unwrap_or_else(|x| x.message);
    Err(format!("{why}{}; the former container is back ({now})", if log.is_empty() { String::new() } else { format!(" — its log: {log}") }))
}

/// What an update is about to do to one container.
struct Plan {
    d: Detail,
    /// the image it will run
    image: String,
    calls: Vec<Vec<String>>,
    env_file: Vec<String>,
    old: Value,
    restart: String,
}

/// The image an update takes: given, pulled again, or the engine's own of
/// that name — pulled (verified by its digest) unless it is a dry run. (the
/// reference, whether a new container is needed, what is said of it)
fn choose(ctx: &Ctx, on: &On, d: &Detail, made: Option<&Made>, given: &str, pull: bool) -> Result<(String, String), u8> {
    let auto = d.labels.get(AUTO).map(String::as_str).unwrap_or("");
    let pull = pull || given.is_empty() && matches!(auto, "registry" | "local" | "image");
    if given.is_empty() && !pull {
        return Ok((String::new(), String::new()));
    }
    let named = if !given.is_empty() { given.trim_start_matches("oci://").trim_start_matches("docker://").to_string() } else { made.map(|m| m.image.clone()).filter(|m| uri::is_reference(m)).unwrap_or_else(|| d.image.clone()) };
    if !uri::is_reference(&named) {
        return Err(bad("image", &named, "an image reference (docker.io/library/ubuntu:24.04) or an image id"));
    }
    let full = uri::full_reference(&named);
    let own = full.starts_with("localhost/") || (given.is_empty() && auto == "local") || on.engine.image(&named).is_ok_and(|i| i.id.starts_with(&named) && named.len() >= 12);
    let fetch = !own && (pull || !on.engine.image_exists(&named));
    if fetch && ctx.dry {
        // looked up, not pulled
        let (want, _) = image::expected(&on.engine, &full, "").map_err(|r| refuse(ctx, &on.uri, &r))?;
        let newer = on.engine.image(&d.image_id).is_ok_and(|i| want.is_empty() || !image::carries(&i, &want));
        return Ok(if newer { (named, format!("the image {full} would be pulled ({})", if want.is_empty() { "a newer one is checked by the pull" } else { &want })) } else { (String::new(), format!("{full} is the newest already")) });
    }
    if fetch {
        image::pull_verified(ctx, &on.entry, &on.engine, &named, "")?;
    }
    let i = on.engine.image(&named).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &named, &e))?;
    if i.id.trim_start_matches("sha256:") == d.image_id.trim_start_matches("sha256:") && (given.is_empty() || full == uri::full_reference(&d.image)) {
        return Ok((String::new(), format!("{full} is the newest already")));
    }
    crate::checks::podman(ctx, &on.uri, &on.engine, &named)?;
    Ok((named, format!("{} → {full} ({})", d.image, i.digest)))
}

fn made_of(v: &Value) -> Result<Made, String> {
    let w: Vec<String> = v.pointer("/Config/CreateCommand").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
    recreate::read(&w).map_err(|e| format!("{e} — what made it (a compose file, a kube YAML, another program) updates it: apply stack, or a new container"))
}

fn plan_one(ctx: &Ctx, on: &On, change: &Change, d: Detail, old: Value) -> Result<Plan, u8> {
    let made = made_of(&old).map_err(|r| refuse(ctx, &on.uri, &r))?;
    if made.on("rm") {
        return Err(refuse(ctx, &on.uri, "it was started with --rm: it goes with its stop, so nothing could be put back — run it anew"));
    }
    let old_image = raw(&on.engine, "image", &d.image_id).unwrap_or(Value::Null);
    let n = recreate::next(&made, &old, &old_image, change, &format!("{}-vcft-next", on.name));
    let running = matches!(d.state.as_str(), "running" | "paused");
    let restart = change.options.iter().find(|(k, _)| k == "restart").map(|(_, v)| v.clone()).unwrap_or_else(|| recreate::restart_policy(&old));
    let mut calls = vec![n.args];
    calls.extend(swap_calls(&on.name, &format!("{}-vcft-next", on.name), running, &restart).0);
    Ok(Plan { image: if change.image.is_empty() { d.image.clone() } else { change.image.clone() }, d, calls, env_file: n.env_file, old, restart })
}

/// The container made; its untyped variables go by a file, gone at once.
pub fn create(e: &Engine, n: &recreate::Next) -> Result<(), String> {
    let mut create = n.args.clone();
    let file = ops::data_dir("", "vcft").join(format!("env-{}", std::process::id()));
    if !n.env_file.is_empty() {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
        let _ = std::fs::remove_file(&file);
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&file).and_then(|mut f| f.write_all((n.env_file.join("\n") + "\n").as_bytes())).map_err(|x| format!("{}: {x}", file.display()))?;
        create.insert(1, format!("--env-file={}", file.display()));
    }
    let made = e.call(&create);
    let _ = std::fs::remove_file(&file);
    made.map(|_| ()).map_err(|x| x.message)
}

/// Make the new one, compare, change over, keep the old one.
fn replace(on: &On, change: &Change, p: &Plan, limit: Duration) -> Result<String, String> {
    let (e, next) = (&on.engine, format!("{}-vcft-next", on.name));
    if e.container_exists(&next) {
        return Err(format!("a container {next} is there — another update runs, or one was broken off: delete it first"));
    }
    create(e, &recreate::Next { args: p.calls[0].clone(), env_file: p.env_file.clone() })?;
    let gone = raw(e, "container", &next).map(|n| recreate::lost(&p.old, &n, change)).map_err(|x| x.message).unwrap_or_else(|x| vec![x]);
    if !gone.is_empty() {
        let _ = e.call(&plan::rm(&next, true));
        return Err(format!("the new container would not be the same: {}; nothing was stopped", gone.join("; ")));
    }
    let running = matches!(p.d.state.as_str(), "running" | "paused");
    let state = swap(e, &on.name, &next, running, &p.restart, limit).inspect_err(|_| {
        let _ = e.call(&plan::rm(&next, true));
    })?;
    if p.d.pod.is_empty() {
        keep(e, &on.name);
    } else {
        let _ = e.call(&plan::tag(&p.d.image_id, &kept_image(&on.name)));
        let _ = e.call(&plan::rm(&format!("{}-vcft-old", on.name), true));
    }
    Ok(state)
}

/// The one set aside becomes the previous one; the one before it goes.
fn keep(e: &Engine, name: &str) {
    if e.container_exists(&previous(name)) {
        let _ = e.call(&plan::rm(&previous(name), true));
    }
    let _ = e.call(&plan::rename(&format!("{name}-vcft-old"), &previous(name)));
}

/// What `update container` is given.
pub struct Given<'a> {
    pub image: Option<&'a String>,
    pub pull: bool,
    pub cpus: Option<&'a String>,
    pub memory: Option<&'a String>,
    pub volumes: Vec<String>,
    pub networks: Vec<String>,
    pub publish: Vec<String>,
    pub env: Vec<String>,
    pub labels: Vec<String>,
    pub secrets: Vec<String>,
    pub options: Vec<(String, String)>,
    pub timeout: Option<&'a String>,
}

pub fn limit(timeout: Option<&String>) -> Result<Duration, u8> {
    match text(timeout) {
        s if s.is_empty() => Ok(Duration::from_secs(120)),
        s => fndn_prim::value::Duration::parse(&s).map(|d| Duration::from_secs(d.as_secs())).map_err(|_| bad("timeout", &s, "a duration (30s, 2m; a bare number = seconds)")),
    }
}

pub fn container(ctx: &Ctx, target: Option<&String>, g: &Given) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let (cpus, memory, limit) = (text(g.cpus), text(g.memory), limit(g.timeout)?);
    check_limits(&cpus, &memory)?;
    let mut change = Change {
        publish: instead("publish", &g.publish)?,
        volumes: instead("volume", &g.volumes)?,
        networks: instead("network", &g.networks)?,
        secrets: instead("secret", &g.secrets)?.map(|s| secrets(&s)).transpose()?,
        env: pairs("env", &g.env)?,
        labels: pairs("label", &g.labels)?,
        options: g.options.clone(),
        ..Change::default()
    };
    let d = read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    let asked = !(cpus.is_empty() && memory.is_empty());
    let (c, m, notes) = applicable(&on.engine, &cpus, &memory);
    if asked && c.is_empty() && m.is_empty() && !change.anew() && g.image.is_none() && !g.pull {
        return Err(refuse(ctx, &on.uri, &notes.join("; ")));
    }
    (change.cpus, change.memory) = (c, out::engine_memory(&m));
    let old = raw(&on.engine, "container", &on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?;
    if let Some(unit) = d.labels.get(UNIT).filter(|u| !u.is_empty()).cloned() {
        if !text(g.image).is_empty() || change.anew() || !change.options.is_empty() {
            return Err(refuse(ctx, &on.uri, &format!("the systemd unit {unit} makes it at every start: change the unit's file; a newer image of the name it has: --pull")));
        }
        if g.pull || !asked && d.labels.contains_key(AUTO) {
            return by_unit(ctx, &on, &d, &unit, limit);
        }
    }
    let typed = made_of(&old).ok();
    let (image, said) = choose(ctx, &on, &d, typed.as_ref(), &text(g.image), g.pull)?;
    change.image = image;
    let mut what: Vec<String> = Some(said).filter(|s| !s.is_empty()).into_iter().collect();
    what.extend(changes(&d, &change, &m));
    what.extend(notes);
    if !change.anew() {
        // in place: the limits and the restart policy
        let mut call = plan::update(&on.name, &change.cpus, &change.memory);
        for (k, v) in &change.options {
            call.insert(1, format!("--{k}={v}"));
        }
        if call.len() == 2 {
            let why = if what.is_empty() { "nothing to change".to_string() } else { what.join("; ") };
            return if ctx.dry { preview(ctx, &on.engine, &on.uri, &[], &d.state, &why) } else { done(ctx, &on.uri, &d.state, &d.state, &why, Value::Null) };
        }
        if ctx.dry {
            return preview(ctx, &on.engine, &on.uri, &[call], &d.state, &format!("at once, without a restart: {}", what.join("; ")));
        }
        ops::run_calls(ctx, &on.engine, &on.uri, &[call])?;
        return said_updated(ctx, &on.uri, &what, json!({ "state": d.state }));
    }
    let p = plan_one(ctx, &on, &change, d, old)?;
    if ctx.dry {
        let calls: Vec<Vec<String>> = p.calls.iter().map(|c| recreate::shown(c, &change.env)).collect();
        return preview(ctx, &on.engine, &on.uri, &calls, &p.d.state, &format!("{}; the former container is kept as {} (rollback container)", what.join("; "), previous(&on.name)));
    }
    match replace(&on, &change, &p, limit) {
        Ok(state) => said_updated(ctx, &on.uri, &what, json!({ "state": state, "image_before": p.d.image, "image": p.image, "previous": uri::object_uri(&on.entry.uri, "container", &previous(&on.name)) })),
        Err(why) => Err(failed(ctx, &on.uri, &why)),
    }
}

pub fn failed(ctx: &Ctx, target: &str, why: &str) -> u8 {
    say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", why)]);
    events::record(&ctx.command, target, "failed", why);
    1
}

fn said_updated(ctx: &Ctx, target: &str, what: &[String], more: Value) -> Done {
    let t = what.join(", ");
    say(msgs::UPDATED, &[("target", target), ("changes", &t)]);
    events::record_with(&ctx.command, target, "ok", &t, more.clone());
    let mut v = json!({ "ok": true, "command": ctx.command, "target": target, "changes": what });
    if let (Some(o), Value::Object(m)) = (v.as_object_mut(), more) {
        o.extend(m);
    }
    ctx.report(&v, &format!("{target}: {t}"));
    Ok(())
}

/// What changes, in words: was → will be.
fn changes(d: &Detail, c: &Change, memory: &str) -> Vec<String> {
    let mut o = Vec::new();
    if !c.cpus.is_empty() {
        o.push(format!("{} → {} CPU", if d.cpus() > 0.0 { d.cpus().to_string() } else { "no limit".into() }, c.cpus));
    }
    if !memory.is_empty() {
        o.push(format!("{} → {memory} memory", if d.memory_bytes > 0 { out::bytes(d.memory_bytes) } else { "no limit".into() }));
    }
    let mounts: Vec<String> = d.mounts.iter().map(|m| m["destination"].as_str().unwrap_or("").to_string()).collect();
    for (what, now, next) in [("ports", &d.ports, &c.publish), ("mounts", &mounts, &c.volumes), ("networks", &d.networks, &c.networks)] {
        if let Some(n) = next {
            let l = |v: &[String]| if v.is_empty() { "none".to_string() } else { v.join(" ") };
            o.push(format!("{what} {} → {}", l(now), l(n)));
        }
    }
    if let Some(s) = &c.secrets {
        o.push(format!("{} secret(s)", s.len()));
    }
    for (what, l) in [("variable", &c.env), ("label", &c.labels)] {
        o.extend(l.iter().map(|e| match e.split_once('=') {
            Some((k, _)) => format!("{what} {k} set"),
            None => format!("{what} {} taken out", e.trim_end_matches('-')),
        }));
    }
    o.extend(c.options.iter().map(|(k, v)| format!("{k} {v}")));
    o
}

pub fn rollback(ctx: &Ctx, target: Option<&String>, timeout: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let limit = limit(timeout)?;
    let d = read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    if let Some(unit) = d.labels.get(UNIT).filter(|u| !u.is_empty()) {
        return unit_back(ctx, &on, &d, unit, limit);
    }
    let prev = previous(&on.name);
    let Ok(p) = on.engine.container(&prev) else {
        return Err(refuse(ctx, &on.uri, &format!("there is no former container {prev} — only an updated container has one")));
    };
    let restart = raw(&on.engine, "container", &on.name).map(|v| recreate::restart_policy(&v)).unwrap_or_default();
    let running = matches!(d.state.as_str(), "running" | "paused");
    let detail = format!("{} → {}", d.image, p.image);
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &swap_calls(&on.name, &prev, running, &restart).0, &d.state, &format!("{detail}; the container of now is kept as {prev}"));
    }
    let state = swap(&on.engine, &on.name, &prev, running, &restart, limit).map_err(|w| failed(ctx, &on.uri, &w))?;
    keep(&on.engine, &on.name);
    done(ctx, &on.uri, &d.state, &state, &detail, json!({ "image_before": d.image, "image": p.image }))
}

// ── a container of a systemd unit ──────────────────────────────────────

/// `systemctl` for the engine's account; `None` = another host's engine.
pub fn systemctl(e: &Engine, words: &[&str]) -> Option<Result<String, String>> {
    let mut a: Vec<String> = Vec::new();
    let bin = if e.tools.podman.as_os_str() == "sudo" {
        a.extend(["-n".to_string(), "systemctl".into()]);
        "sudo"
    } else {
        "systemctl"
    };
    match e.mode {
        pm::uri::Mode::Remote => return None,
        pm::uri::Mode::User if bin == "systemctl" && !uri::is_root() => a.push("--user".into()),
        _ => {}
    }
    a.extend(words.iter().map(|w| w.to_string()));
    Some(match pm::exec(std::path::Path::new(bin), &a, e.tools.long_timeout) {
        Ok((Some(0), o, _)) => Ok(o),
        Ok((_, _, err)) => Err(format!("systemctl {}: {}", words.join(" "), crate::estate::last_line(&err))),
        Err(x) => Err(x.message),
    })
}

/// Restart the unit and wait for its container.
fn restart_unit(on: &On, unit: &str, limit: Duration) -> Result<String, String> {
    systemctl(&on.engine, &["restart", unit]).unwrap_or_else(|| Err("the unit is another host's: run this on that host".into()))?;
    wait(&on.engine, &on.name, limit, 0)
}

fn by_unit(ctx: &Ctx, on: &On, d: &Detail, unit: &str, limit: Duration) -> Done {
    if on.engine.mode == pm::uri::Mode::Remote {
        return Err(refuse(ctx, &on.uri, &format!("its systemd unit {unit} is another host's: run this on that host")));
    }
    let (image, said) = choose(ctx, on, d, None, "", true)?;
    let calls = vec![plan::tag(&d.image_id, &kept_image(&on.name))];
    if image.is_empty() || ctx.dry {
        return if ctx.dry { preview(ctx, &on.engine, &on.uri, if image.is_empty() { &[] } else { &calls }, &d.state, &if image.is_empty() { said } else { format!("{said}; then its unit {unit} is restarted") }) } else { done(ctx, &on.uri, &d.state, &d.state, &said, Value::Null) };
    }
    ops::run_calls(ctx, &on.engine, &on.uri, &calls)?;
    match restart_unit(on, unit, limit) {
        Ok(state) => said_updated(ctx, &on.uri, &[said], json!({ "state": state, "unit": unit, "image": image })),
        Err(why) => {
            let _ = on.engine.call(&plan::tag(&d.image_id, &uri::full_reference(&d.image)));
            let back = restart_unit(on, unit, limit).unwrap_or_else(|e| e);
            Err(failed(ctx, &on.uri, &format!("{why}; the former image is back ({back})")))
        }
    }
}

fn unit_back(ctx: &Ctx, on: &On, d: &Detail, unit: &str, limit: Duration) -> Done {
    let (kept, name) = (kept_image(&on.name), uri::full_reference(&d.image));
    let Ok(old) = on.engine.image(&kept) else {
        return Err(refuse(ctx, &on.uri, &format!("there is no former image {kept} — only an updated container has one")));
    };
    // the two images change their names over
    let calls = vec![plan::tag(&old.id, &name), plan::tag(&d.image_id, &kept)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("{name} would be the former image again ({}); then its unit {unit} is restarted", old.digest));
    }
    ops::run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let state = restart_unit(on, unit, limit).map_err(|w| failed(ctx, &on.uri, &w))?;
    done(ctx, &on.uri, &d.state, &state, &format!("{name} is the former image again"), json!({ "unit": unit, "image_digest": old.digest }))
}

// ── a pod's containers ─────────────────────────────────────────────────

/// Each container of the pod: from the image given for it
/// (`<container>=<reference>`), or pulled again — one after the other, and
/// where one fails the ones before it are put back.
pub fn pod(ctx: &Ctx, target: Option<&String>, images: &[String], pull: bool, timeout: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "pod")?;
    let limit = limit(timeout)?;
    let p = on.engine.pod(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "pod", &on.name, &e))?;
    not_owned(ctx, &on.uri, &p.labels)?;
    let names: Vec<&String> = p.containers.iter().map(|(n, _)| n).collect();
    let mut want: Vec<(&str, &str)> = Vec::new();
    for i in images {
        match i.split_once('=') {
            Some((c, r)) if names.iter().any(|n| *n == c) && uri::is_reference(r) => want.push((c, r)),
            _ => return Err(bad("image", i, &format!("<container>=<image> of this pod ({})", names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")))),
        }
    }
    if want.is_empty() && !pull {
        return Err(bad("image", "", "which image: --image <container>=<image>, or --pull for the newest of the images they have"));
    }
    let mut plans = Vec::new();
    let mut what = Vec::new();
    for n in names {
        let given = want.iter().find(|(c, _)| c == n).map(|(_, r)| *r).unwrap_or("");
        if given.is_empty() && !pull {
            continue;
        }
        let (c, d, old) = member(ctx, &on, n)?;
        let (image, said) = choose(ctx, &c, &d, made_of(&old).ok().as_ref(), given, given.is_empty())?;
        what.push(format!("{n}: {said}"));
        if !image.is_empty() {
            let change = Change { image, ..Change::default() };
            let pl = plan_one(ctx, &c, &change, d, old)?;
            plans.push((c, change, pl));
        }
    }
    if what.is_empty() {
        return Err(refuse(ctx, &on.uri, "the pod has no container of its own to update"));
    }
    let state = p.status.to_ascii_lowercase();
    if ctx.dry {
        let calls: Vec<Vec<String>> = plans.iter().flat_map(|(_, _, p)| p.calls.iter().map(|c| recreate::shown(c, &[]))).collect();
        return preview(ctx, &on.engine, &on.uri, &calls, &state, &what.join("; "));
    }
    if plans.is_empty() {
        return done(ctx, &on.uri, &state, &state, &what.join("; "), Value::Null);
    }
    for (i, (c, change, p)) in plans.iter().enumerate() {
        if let Err(why) = replace(c, change, p, limit) {
            let back: Vec<String> = plans[..i].iter().map(|(c, _, _)| format!("{} {}", c.name, again(ctx, &on, &c.name, limit).unwrap_or_else(|_| "is not back".into()))).collect();
            return Err(failed(ctx, &on.uri, &format!("{}: {why}{}", c.name, if back.is_empty() { String::new() } else { format!("; from their former images: {}", back.join(", ")) })));
        }
    }
    let after = on.engine.pod(&on.name).map(|p| p.status.to_ascii_lowercase()).unwrap_or_default();
    done(ctx, &on.uri, &state, &after, &what.join("; "), json!({ "containers": plans.iter().map(|(c, _, _)| &c.name).collect::<Vec<_>>() }))
}

/// One container of a pod, as it is now.
fn member(ctx: &Ctx, pod: &On, n: &str) -> Result<(On, Detail, Value), u8> {
    let c = On { uri: uri::object_uri(&pod.entry.uri, "container", n), entry: pod.entry.clone(), engine: pod.engine.clone(), name: n.to_string() };
    let d = read(ctx, &c)?;
    not_owned(ctx, &c.uri, &d.labels)?;
    let old = raw(&c.engine, "container", n).unwrap_or(Value::Null);
    Ok((c, d, old))
}

/// The former image of a container under the name it is made from again, and
/// the tags that need changing first (the name may be the newer image's now).
fn former(c: &On, d: &Detail) -> Option<(String, Vec<Vec<String>>)> {
    let kept = kept_image(&c.name);
    let old = c.engine.image(&kept).ok()?;
    let name = uri::full_reference(&d.image);
    Some(match old.repo_tags.into_iter().find(|t| *t != kept) {
        Some(t) => (t, vec![]),
        None => (name.clone(), vec![plan::tag(&old.id, &name)]),
    })
}

/// Make one container of a pod again from its former image.
fn again(ctx: &Ctx, pod: &On, n: &str, limit: Duration) -> Result<String, u8> {
    let (c, d, old) = member(ctx, pod, n)?;
    let Some((image, tags)) = former(&c, &d) else { return Err(1) };
    ops::run_calls(ctx, &c.engine, &c.uri, &tags)?;
    let id = d.image_id.clone();
    let change = Change { image: image.clone(), ..Change::default() };
    let p = plan_one(ctx, &c, &change, d, old)?;
    replace(&c, &change, &p, limit).map(|s| format!("{s} ({image})")).map_err(|w| {
        if !tags.is_empty() {
            let _ = c.engine.call(&plan::tag(&id, &image));
        }
        failed(ctx, &c.uri, &w)
    })
}

pub fn rollback_pod(ctx: &Ctx, target: Option<&String>, timeout: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "pod")?;
    let limit = limit(timeout)?;
    let p = on.engine.pod(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "pod", &on.name, &e))?;
    not_owned(ctx, &on.uri, &p.labels)?;
    let mut mine = Vec::new();
    for (n, _) in &p.containers {
        let (c, d, _) = member(ctx, &on, n)?;
        if let Some((image, tags)) = former(&c, &d) {
            mine.push((n, format!("{n}: {} → {image}", d.image), tags));
        }
    }
    if mine.is_empty() {
        return Err(refuse(ctx, &on.uri, "none of its containers has a former image — only an updated container has one"));
    }
    let state = p.status.to_ascii_lowercase();
    let what = mine.iter().map(|(_, w, _)| w.as_str()).collect::<Vec<_>>().join("; ");
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &mine.iter().flat_map(|(_, _, t)| t.clone()).collect::<Vec<_>>(), &state, &format!("made again from their former images — {what}"));
    }
    for (n, ..) in &mine {
        again(ctx, &on, n, limit)?;
    }
    let after = on.engine.pod(&on.name).map(|p| p.status.to_ascii_lowercase()).unwrap_or_default();
    done(ctx, &on.uri, &state, &after, &what, Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    // tests: update container, rollback container, update pod, rollback pod
    #[test]
    fn the_changeover_and_its_way_back() {
        let (go, back) = swap_calls("web", "web-vcft-next", true, "always");
        let line = |c: &[Vec<String>]| c.iter().map(|w| w.join(" ")).collect::<Vec<_>>().join("; ");
        assert_eq!(line(&go), "update --restart=no web; stop --time 10 web; rename web web-vcft-old; rename web-vcft-next web; update --restart=always web; start web");
        assert_eq!(line(&back), "stop --time 2 web; update --restart=no web; rename web web-vcft-next; rename web-vcft-old web; update --restart=always web; start web");
        assert_eq!(line(&swap_calls("web", "n", false, "no").0), "rename web web-vcft-old; rename n web", "a stopped one is followed by a stopped one");
    }

    // tests: update container, run container, create container
    #[test]
    fn what_a_container_is_given() {
        let get = |k: &str| match k {
            "restart" => Some("on-failure:3".to_string()),
            "health-interval" => Some("1m".to_string()),
            _ => None,
        };
        assert_eq!(options(&get).unwrap(), vec![("restart".to_string(), "on-failure:3".to_string()), ("health-interval".to_string(), "60s".to_string())]);
        assert!(options(&|k| (k == "restart").then(|| "sometimes".to_string())).is_err());
        assert_eq!(secrets(&v(&["db", "db=PW"])).unwrap(), v(&["db", "db,type=env,target=PW"]));
        assert!(secrets(&v(&["a b"])).is_err() && secrets(&v(&["db=P,W"])).is_err());
        assert!(pairs("env", &v(&["A=1", "B-"])).is_ok() && pairs("env", &v(&["A"])).is_err());
        assert_eq!(instead("publish", &v(&["none"])).unwrap(), Some(vec![]));
        assert!(instead("publish", &[]).unwrap().is_none() && instead("publish", &v(&["80:80", "none"])).is_err());
    }
}
