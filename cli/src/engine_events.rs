//! AN ENGINE'S OWN EVENTS — `watch events` (a standing command).
//!
//! vcft's event record holds what vcft did. What happens at an engine
//! without it — a container whose process ended, one killed for memory, one
//! stopped or removed from elsewhere — is the engine's to say. This command
//! follows a Podman engine's event stream (`podman events --format json
//! --filter type=container`) and writes what it hears into the same record
//! (`list events`), each marked `source: engine`:
//!
//! | outcome | when |
//! |---|---|
//! | `event` | a container was created, started, paused, unpaused, renamed, removed, checkpointed or restored; it ended as asked through vcft, or by itself with exit 0 |
//! | `unexpected` | a container ended that nobody stopped through vcft, with an exit code other than 0; one killed for memory; a health check that turned unhealthy |
//! | `lost` | the stream ended before its time: the engine is not reached |
//!
//! Whether an end was asked through vcft is read from vcft's own record: an
//! operation of vcft that ends a container's process (stop, kill, restart,
//! delete, update, rollback, revert …) on that container that ended well
//! and wrote its event within [`GRACE`] seconds after the end — vcft
//! writes its event when the engine has answered, which is after the engine
//! said the container ended. An end is therefore recorded [`GRACE`] seconds
//! after it was heard. An operation of vcft that had ended before the
//! container did explains nothing: a container stopped through vcft,
//! started again and killed from elsewhere a moment later ended
//! unexpectedly.
//!
//! WHAT IS `unexpected` OR `lost` IS TOLD (through ntfr): the notice
//! `vcft.engine.container-unexpected` of the container, `vcft.engine.lost`
//! of the engine, critical, with a dedup key of the container or engine and
//! the kind. Who gets it is ntfr's routing; an estate without a notifier is
//! told nothing, and a notifier that fails is a line of the watch.
//!
//! A Docker engine is followed the same way, by the stream of its API
//! (`GET /events`). Every other engine is followed by its lists ([`crate::engine_lists`]):
//! what changed between two of them is the event, recorded and told the
//! same way; an engine that does not answer [`MISSES`] times in a row is
//! `lost`.

use std::io::BufRead;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use vcft_podman as pm;

use crate::ops::{engine_of, registry, say, Ctx, Done};
use crate::{events, msgs};

/// How long before an end vcft's own event may have been written and still
/// explain it (s): the engine's clock and the record's are whole seconds.
pub const OWN_WINDOW: i64 = 2;
/// How long after an end vcft's own event may still arrive (s): an update
/// or a rollback makes the new container before it says it is done.
pub const GRACE: u64 = 10;

/// How long a stream ended by its time may be silent before what it had
/// delivered counts as read (s) — only where a child of the engine's command
/// still holds the pipe open; else the pipe's end says it.
const DRAINED: u64 = 10;

/// One line of the engine's stream that is a container's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// the engine's word (`start`, `died`, `remove` …)
    pub status: String,
    pub name: String,
    pub image: String,
    /// a container's exit code, where the engine names one
    pub exit: Option<i64>,
    /// a health check's verdict, where the event is one
    pub health: String,
    /// seconds since the epoch, as the engine says
    pub at: i64,
}

/// One JSON line of `podman events`; None for a line that is none, or not a
/// container's, or names no container.
pub fn heard(line: &str) -> Option<Heard> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if v["Type"].as_str().is_some_and(|t| t != "container") {
        return None;
    }
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let (status, name) = (s("Status"), s("Name"));
    if status.is_empty() || name.is_empty() {
        return None;
    }
    Some(Heard { status, name, image: s("Image"), exit: v["ContainerExitCode"].as_i64(), health: s("HealthStatus"), at: v["time"].as_i64().unwrap_or(0) })
}

/// One line of a Docker engine's stream (`GET /events`), and its time in
/// nanoseconds: the same event is not read twice when the stream is asked
/// for again. None as for [`heard`].
pub fn heard_docker(line: &str) -> Option<(Heard, i64)> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if v["Type"].as_str() != Some("container") {
        return None;
    }
    let of = |k: &str| v.pointer("/Actor/Attributes").and_then(|a| a[k].as_str()).unwrap_or("").to_string();
    // `health_status: unhealthy`, `exec_create: sh -c …`
    let (word, more) = v["Action"].as_str()?.split_once(": ").map(|(a, b)| (a, b.trim())).unwrap_or((v["Action"].as_str()?, ""));
    let status = match word {
        "die" => "died",
        "destroy" => "remove",
        w => w,
    };
    let at = v["time"].as_i64().unwrap_or(0);
    let h = Heard { status: status.into(), name: of("name"), image: of("image"), exit: of("exitCode").parse().ok(), health: if word == "health_status" { more.into() } else { String::new() }, at };
    (!h.name.is_empty() && !h.status.is_empty()).then_some((h, v["timeNano"].as_i64().unwrap_or(at.saturating_mul(1_000_000_000))))
}

/// What an event is to the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// not recorded (a command executed in it, a mount, the cleanup after its end …)
    Skip,
    /// recorded as it is
    Event,
    /// recorded as unexpected, whoever asked
    Unexpected,
    /// its process ended: unexpected unless vcft asked for it or it ended with exit 0
    End,
}

pub fn class(h: &Heard) -> Class {
    match h.status.as_str() {
        "died" | "restarted" => Class::End,
        "oom" => Class::Unexpected,
        "health_status" if h.health == "unhealthy" => Class::Unexpected,
        "create" | "start" | "pause" | "unpause" | "restart" | "rename" | "remove" | "checkpoint" | "restore" => Class::Event,
        _ => Class::Skip,
    }
}

/// Seconds since the epoch of `2026-12-12T18:40:00Z` (vcft's own `at`).
pub fn at_secs(at: &str) -> Option<i64> {
    let b = at.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| at.get(r)?.parse::<i64>().ok();
    let days = fndn_prim::time::days_from_civil(n(0..4)?, n(5..7)? as u32, n(8..10)? as u32);
    Some(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

/// The commands of vcft that end a container's process.
const ENDS: [&str; 11] = ["stop", "kill", "restart", "delete", "update", "rollback", "revert", "restore", "down", "apply", "remove"];

/// Did vcft itself end the container around `ended` — an operation of its
/// own (no `source`) that ends a container's process and ended well, its
/// event written when the engine had answered: at most [`GRACE`] s after
/// the end ([`OWN_WINDOW`] s before, for the clocks). An operation that
/// ended before the container did was not what ended it.
pub fn asked(own: &[Value], ended: i64) -> bool {
    asked_since(own, ended, OWN_WINDOW)
}

/// The same with the seconds before the end an operation may lie: an engine
/// followed by its lists says an end up to a list's distance late.
fn asked_since(own: &[Value], ended: i64, before: i64) -> bool {
    let ends = |e: &Value| e["command"].as_str().and_then(|c| c.split(' ').next()).is_some_and(|verb| ENDS.contains(&verb));
    own.iter().any(|e| e.get("source").is_none() && e["outcome"] == "ok" && ends(e) && e["at"].as_str().and_then(at_secs).is_some_and(|at| at >= ended - before && at <= ended + GRACE as i64 + 1))
}

/// What an end is: (unexpected, the reason said).
pub fn end_of(h: &Heard, by_vcft: bool) -> (bool, String) {
    let code = h.exit.map(|c| format!("exit {c}")).unwrap_or_else(|| "no exit code".into());
    match (by_vcft, h.exit) {
        (true, _) => (false, format!("{code} — asked through vcft")),
        (false, Some(0)) => (false, format!("{code} — ended by itself")),
        (false, _) => (true, format!("{code} — not asked through vcft")),
    }
}

/// `30s`, `10m`, `8h`, `2d` in seconds.
pub fn duration_secs(d: &str) -> Option<u64> {
    let (n, u) = d.split_at(d.len().checked_sub(1)?);
    let unit = match u {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return None,
    };
    n.parse::<u64>().ok().filter(|n| *n > 0)?.checked_mul(unit)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

struct Counts {
    events: u64,
    unexpected: u64,
    /// the notices the notifier took
    notified: u64,
    /// the watch's correlator: one key per correlated event for what is told
    /// (None where the estate's rules file is not read — said at the start)
    troubles: Option<crate::correlated::Troubles>,
}

/// The notice of a trouble that is part of a correlated event: the same
/// notice with the correlated event's id as its dedup key — one notice per
/// correlated event, however many events it has — and its count, root and
/// symptoms as facts.
pub fn correlated_notice(n: fndn_prim::call::ntfr::Notice, c: &crlt_lib::Correlated) -> fndn_prim::call::ntfr::Notice {
    n.field("correlated", &c.id)
        .field("count", c.count.to_string())
        .field("first_seen", c.first_seen.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .field("root", c.root.as_deref().unwrap_or(""))
        .field("symptoms", c.symptoms.join(", "))
        .dedup(format!("vcft.correlated:{}", c.id))
}

/// The notice of a trouble heard now, keyed by its correlated event where
/// the watch's rules take it.
fn keyed(c: &mut Counts, engine: &str, container: Option<&str>, outcome: &str, event: &str, detail: &str) -> fndn_prim::call::ntfr::Notice {
    let n = notice(engine, container, event, detail);
    match c.troubles.as_mut().and_then(|t| t.fold(engine, container, outcome, event, chrono::Utc::now())) {
        Some(co) => correlated_notice(n, &co),
        None => n,
    }
}

/// THE NOTICE of what nobody asked for (through ntfr):
/// `vcft.engine.container-unexpected` for a container, `vcft.engine.lost`
/// for its engine — one per container or engine and kind while it lasts
/// (the dedup key).
pub fn notice(engine: &str, container: Option<&str>, event: &str, detail: &str) -> fndn_prim::call::ntfr::Notice {
    use fndn_prim::call::ntfr::Notice;
    match container {
        Some(name) => Notice::new("vcft.engine.container-unexpected", "critical", format!("container {name} ended or failed unexpectedly"))
            .text(format!("{engine}/{name}: {detail}"))
            .label("engine", engine)
            .label("container", name)
            .field("event", event)
            .dedup(format!("vcft.engine:{engine}/{name}:{event}")),
        None => Notice::new("vcft.engine.lost", "critical", format!("engine {engine} lost")).text(detail).label("engine", engine).field("event", event).dedup(format!("vcft.engine:{engine}:lost")),
    }
}

/// Tell it; a notifier that is there and fails is a line, never the watch's end.
fn tell(n: &fndn_prim::call::ntfr::Notice, target: &str, c: &mut Counts) {
    let sent = fndn_prim::call::ntfr::send_within(n, Duration::from_secs(10));
    if sent.ok() {
        c.notified += 1;
    } else if let Some(why) = sent.failure(Some("the notifier failed")) {
        say(msgs::SUMMARY, &[("target", target), ("summary", &format!("not notified: {why}"))]);
    }
}

fn write(engine: &str, h: &Heard, unexpected: bool, why: &str, c: &mut Counts) {
    let container = format!("{engine}/{}", h.name);
    let detail = if why.is_empty() { h.status.clone() } else { format!("{}: {why}", h.status) };
    c.events += 1;
    c.unexpected += u64::from(unexpected);
    say(msgs::SUMMARY, &[("target", &container), ("summary", &format!("{}{detail}", if unexpected { "UNEXPECTED — " } else { "" }))]);
    events::record_with("watch events", &container, if unexpected { "unexpected" } else { "event" }, &detail, json!({ "source": "engine", "event": h.status, "image": h.image, "exit": h.exit }));
    if unexpected {
        let n = keyed(c, engine, Some(&h.name), "unexpected", &h.status, &detail);
        tell(&n, &container, c);
    }
}

/// The counts of a watch that begins. What is told is keyed by its
/// correlated event; rules that are not read are said, and the watch goes on
/// without.
fn counts(engine: &str) -> Counts {
    let troubles = match crate::correlated::rules(crate::correlated::rules_file().as_deref()) {
        Ok(r) => {
            let mut t = crate::correlated::Troubles::new(r);
            let mut lines = events::read(Some(engine), 500);
            lines.reverse();
            t.resume(engine, &lines);
            Some(t)
        }
        Err(why) => {
            say(msgs::SUMMARY, &[("target", engine), ("summary", &format!("the correlation rules are not read — {why}; each notice keeps its own key"))]);
            None
        }
    };
    Counts { events: 0, unexpected: 0, notified: 0, troubles }
}

/// How many lists in a row an engine does not answer before it is lost.
pub const MISSES: u32 = 3;

/// The setting `vcft.events.poll`: the seconds between two lists.
fn poll_secs() -> u64 {
    vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, "vcft.events.poll").and_then(|v| v.trim().parse().ok()).filter(|n| (1..=3600).contains(n)).unwrap_or(10)
}

/// How long a cluster's watch is asked for (s): it ends it then, and is asked again.
const WATCHED: u32 = 300;

/// A CLUSTER THAT SAYS WHEN SOMETHING CHANGES: its stream (Kubernetes: the
/// watch of its pods, Nomad: the events of its allocations) wakes the next
/// list, which says what it was — a container that ended is recorded at
/// once, not at the end of the pause between two lists. One that gives no
/// stream, or whose stream breaks, is still listed every `poll` seconds.
/// `None`: this engine has none vcft follows.
fn waker(engine: &str, poll: u64) -> Option<mpsc::Receiver<()>> {
    // one waiting sign is enough, however many changes it stands for
    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let gone = |e: mpsc::TrySendError<()>| matches!(e, mpsc::TrySendError::Disconnected(()));
    let mut once: Box<dyn FnMut() -> bool + Send> = if vcft_kube::is(engine) {
        let (platform, path) = vcft_kube::split(engine).ok()?;
        let ns = match vcft_kube::object(&path).ok()? {
            vcft_kube::Obj::Platform => None,
            vcft_kube::Obj::Namespace(ns) => Some(ns),
            _ => return None,
        };
        let c = crate::kube::client(&platform).ok()?;
        Box::new(move || {
            let mut open = true;
            let _ = c.watch_pods(ns.as_deref(), WATCHED, &mut |b| {
                open = !(signs(b) && tx.try_send(()).is_err_and(gone));
                open
            });
            open
        })
    } else if let Some((cluster, vcft_nomad::Obj::Cluster)) = vcft_nomad::split(engine) {
        let c = crate::nomad::client(&cluster).ok()?;
        Box::new(move || {
            let mut open = true;
            let _ = c.watch_allocations(&mut |b| {
                open &= !(signs(b) && tx.try_send(()).is_err_and(gone));
            });
            open
        })
    } else {
        return None;
    };
    std::thread::spawn(move || {
        while once() {
            std::thread::sleep(Duration::from_secs(poll.min(10)));
        }
    });
    Some(rx)
}

/// Does what came on the stream name a change (an empty object is only the sign of life)?
fn signs(b: &[u8]) -> bool {
    b.iter().any(|c| !c.is_ascii_whitespace() && !matches!(c, b'{' | b'}'))
}

/// Until the next list: its time, or — at the earliest a second after the
/// last one — what the cluster says.
fn pause(woken: Option<&mpsc::Receiver<()>>, wait: Duration) {
    let Some(rx) = woken else { return std::thread::sleep(wait) };
    let least = Duration::from_secs(1).min(wait);
    std::thread::sleep(least);
    if let Err(mpsc::RecvTimeoutError::Disconnected) = rx.recv_timeout(wait - least) {
        std::thread::sleep(wait - least);
    }
}

/// `watch events` of an engine beside Podman: its lists compared.
fn watch_lists(ctx: &Ctx, reg: &crate::registry::Registry, engine: &str, limit: Option<u64>) -> Done {
    use crate::engine_lists as el;
    if reg.find(engine).is_none() {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", engine), ("reason", "no registered platform or engine has this URI (`aoex vcft list platforms`)")]);
        return Err(1);
    }
    let uri = engine.to_string();
    let list = || match crate::container::collect(Some(&uri), &[], &Default::default()) {
        Ok((rows, unreached, _)) => match unreached.first() {
            Some(u) => Err(u["reason"].as_str().unwrap_or("not reached").to_string()),
            None => Ok(el::seen(&uri, &rows)),
        },
        Err(_) => Err("its containers are not listed".to_string()),
    };
    let mut before = list().map_err(|why| {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", engine), ("reason", &why)]);
        1u8
    })?;
    let poll = poll_secs();
    let woken = waker(engine, poll);
    let started = Instant::now();
    say(msgs::SUMMARY, &[("target", engine), ("summary", &format!("following {} container(s), listed every {poll} s{}{}", before.len(), if woken.is_some() { " and when the cluster says that one changed" } else { "" }, limit.map(|s| format!(" for {s} s")).unwrap_or_else(|| " until this command is stopped".into())))]);
    let mut c = counts(engine);
    let mut waiting: Vec<(Heard, Instant, i64)> = Vec::new();
    let settle = |waiting: &mut Vec<(Heard, Instant, i64)>, c: &mut Counts, all: bool| {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(waiting).into_iter().partition(|(_, since, _)| all || since.elapsed() >= Duration::from_secs(GRACE));
        *waiting = later;
        for (h, _, at) in due {
            let own = events::read(Some(&format!("{engine}/{}", h.name)), 50);
            let by_vcft = asked_since(&own, at, OWN_WINDOW + poll as i64);
            let (unexpected, why) = match h.status.as_str() {
                "restarted" => (!by_vcft, format!("the engine started it again — {}asked through vcft", if by_vcft { "" } else { "not " })),
                _ => end_of(&h, by_vcft),
            };
            write(engine, &h, unexpected, &why, c);
        }
    };
    let (mut misses, mut lost) = (0, None);
    while lost.is_none() && limit.is_none_or(|s| started.elapsed() < Duration::from_secs(s)) {
        let left = limit.map(|s| Duration::from_secs(s).saturating_sub(started.elapsed())).unwrap_or(Duration::MAX);
        // what ended is written after its grace, not only at the next list
        let next = if waiting.is_empty() { poll } else { poll.min(GRACE) };
        pause(woken.as_ref(), Duration::from_secs(next).min(left));
        match list() {
            Err(why) => {
                misses += 1;
                if misses >= MISSES {
                    lost = Some(why);
                }
            }
            Ok(now) => {
                misses = 0;
                for h in el::changes(&before, &now) {
                    match class(&h) {
                        Class::Skip => {}
                        Class::Event => write(engine, &h, false, "", &mut c),
                        Class::Unexpected => write(engine, &h, true, "unhealthy", &mut c),
                        Class::End => waiting.push((h, Instant::now(), now_secs())),
                    }
                }
                before = now;
            }
        }
        settle(&mut waiting, &mut c, false);
    }
    if !waiting.is_empty() {
        std::thread::sleep(Duration::from_secs(GRACE));
        settle(&mut waiting, &mut c, true);
    }
    let seconds = started.elapsed().as_secs();
    if let Some(why) = &lost {
        let detail = format!("the engine did not answer {MISSES} times in a row, after {seconds} s: {why}");
        say(msgs::FAILED, &[("command", &ctx.command), ("target", engine), ("reason", &detail)]);
        events::record_with("watch events", engine, "lost", &detail, json!({ "source": "engine", "event": "connection" }));
        let n = keyed(&mut c, engine, None, "lost", "connection", &detail);
        tell(&n, engine, &mut c);
    }
    report(ctx, engine, seconds, &c, lost.is_some())
}

pub fn watch(ctx: &Ctx, target: Option<&String>, duration: Option<&String>) -> Done {
    let limit = match duration.map(|d| d.trim()).filter(|d| !d.is_empty()) {
        Some(d) => Some(duration_secs(d).ok_or_else(|| {
            say(msgs::BAD_VALUE, &[("flag", "duration"), ("value", d), ("reason", "a number and its unit: s, m, h or d (30s, 8h)")]);
            1u8
        })?),
        None => None,
    };
    let reg = registry()?;
    if let Some(e) = target.map(|t| t.trim().trim_end_matches('/')).filter(|t| t.contains("://") && !t.starts_with("podman")) {
        // a Docker engine says what happens as it happens
        if let Some(done) = Some(e).filter(|e| e.starts_with("docker") && reg.find(e).is_some()).and_then(|e| watch_docker(ctx, e, limit)) {
            return done;
        }
        return watch_lists(ctx, &reg, e, limit);
    }
    let (_, engine) = engine_of(&reg, target)?;
    let call: Vec<String> = ["events", "--format", "json", "--filter", "type=container"].iter().map(|s| s.to_string()).collect();
    let mut cmd = Command::new(&engine.tools.podman);
    pm::session::apply(&mut cmd);
    let mut child = cmd.args(engine.argv(&call)).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|err| {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &engine.uri), ("reason", &format!("{}: {err}", engine.tools.podman.display()))]);
        1u8
    })?;
    // what the containers use, beside the events: read on a thread of its
    // own, so a slow answer holds no event up (ends with this command)
    let every = crate::history::every();
    if every > 0 {
        let e = engine.clone();
        std::thread::spawn(move || {
            let mut told = false;
            loop {
                if let (Err(why), false) = (crate::history::record(&e), told) {
                    told = true;
                    say(msgs::SUMMARY, &[("target", &e.uri), ("summary", &format!("the figures of its containers are not kept: {why}"))]);
                }
                std::thread::sleep(Duration::from_secs(every));
            }
        });
    }
    let (tx, rx) = mpsc::channel::<Heard>();
    let out = child.stdout.take().expect("piped");
    std::thread::spawn(move || {
        for h in std::io::BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| heard(&l)) {
            if tx.send(h).is_err() {
                break;
            }
        }
    });
    let err = child.stderr.take().expect("piped");
    let said = std::thread::spawn(move || std::io::read_to_string(err).unwrap_or_default());
    let child = std::cell::RefCell::new(child);
    let end = || {
        let _ = child.borrow_mut().kill();
    };
    let why = || {
        let status = child.borrow_mut().wait().ok();
        let stderr = said.join().unwrap_or_default();
        let why = stderr.lines().map(|l| l.trim().trim_start_matches("Error: ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; ");
        if why.is_empty() { status.map(|s| format!(" ({s})")).unwrap_or_default() } else { format!(" — {why}") }
    };
    follow(ctx, &engine.uri, limit, rx, end, why)
}

/// `watch events` of a Docker engine: its event stream. One that ends, or
/// is silent for longer than the engine's time limit, is asked for again
/// from the last event on — none is missed, none is read twice; an engine
/// that does not answer [`MISSES`] times in a row is lost. `None`: this
/// engine gives no stream, it is followed by its lists.
fn watch_docker(ctx: &Ctx, engine: &str, limit: Option<u64>) -> Option<Done> {
    let Ok(crate::platform::Api::Docker(d)) = crate::platform::client(engine) else { return None };
    let mut open = d.events(None).ok()?;
    // the engine's own clock: what happens until the first event is asked for from here
    let mut last = (open.head.get("date").and_then(http_secs).unwrap_or_else(now_secs).saturating_mul(1_000_000_000), String::new());
    let (tx, rx) = mpsc::channel::<Heard>();
    let shared = std::sync::Arc::new(std::sync::Mutex::new((false, None, String::new())));
    let mine = shared.clone();
    let wait = Duration::from_secs(poll_secs());
    std::thread::spawn(move || loop {
        {
            let mut s = mine.lock().unwrap_or_else(|e| e.into_inner());
            if s.0 {
                return;
            }
            s.1 = Some(open.closer);
        }
        let began = Instant::now();
        for line in std::io::BufReader::new(open.body).lines().map_while(Result::ok) {
            let Some((h, nano)) = heard_docker(&line) else { continue };
            if nano < last.0 || (nano == last.0 && line == last.1) {
                continue;
            }
            last = (nano, line);
            if tx.send(h).is_err() {
                return;
            }
        }
        // one that is closed as soon as it is opened is not asked for without a pause
        if began.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_secs(1));
        }
        let mut misses = 0;
        open = loop {
            if mine.lock().map(|s| s.0).unwrap_or(true) {
                return;
            }
            match d.events(Some(last.0 / 1_000_000_000)) {
                Ok(o) => break o,
                Err(e) => {
                    misses += 1;
                    if misses >= MISSES {
                        if let Ok(mut s) = mine.lock() {
                            s.2 = format!(" — {}", e.message);
                        }
                        return;
                    }
                    std::thread::sleep(wait);
                }
            }
        };
    });
    let end = || {
        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
        s.0 = true;
        s.1 = None;
    };
    let why = || shared.lock().map(|s| s.2.clone()).unwrap_or_default();
    Some(follow(ctx, engine, limit, rx, end, why))
}

/// Seconds since the epoch of an HTTP `Date` (`Wed, 30 Dec 2026 18:00:00 GMT`).
fn http_secs(d: &str) -> Option<i64> {
    let w: Vec<&str> = d.split([' ', ':']).filter(|x| !x.is_empty()).collect();
    let [_, day, month, year, h, m, s, "GMT"] = w.as_slice() else { return None };
    let month = 1 + ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|x| x == month)? as u32;
    let n = |x: &str| x.parse::<i64>().ok();
    Some(fndn_prim::time::days_from_civil(n(year)?, month, n(day)? as u32) * 86_400 + n(h)? * 3600 + n(m)? * 60 + n(s)?)
}

/// What an engine's stream says, recorded and told until its time is over
/// (`end` ends the stream) or the stream ends by itself (`why`: its reason).
fn follow(ctx: &Ctx, uri: &str, limit: Option<u64>, rx: mpsc::Receiver<Heard>, end: impl Fn(), why: impl FnOnce() -> String) -> Done {
    let started = Instant::now();
    say(msgs::SUMMARY, &[("target", uri), ("summary", &format!("following the engine's events{}", limit.map(|s| format!(" for {s} s")).unwrap_or_else(|| " until this command is stopped".into())))]);
    let mut c = counts(uri);
    // the ends still waiting for vcft's own event: (heard, since, when on this host's clock)
    let mut waiting: Vec<(Heard, Instant, i64)> = Vec::new();
    let settle = |waiting: &mut Vec<(Heard, Instant, i64)>, c: &mut Counts, all: bool| {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(waiting).into_iter().partition(|(_, since, _)| all || since.elapsed() >= Duration::from_secs(GRACE));
        *waiting = later;
        for (h, _, at) in due {
            let own = events::read(Some(&format!("{}/{}", uri, h.name)), 50);
            let (unexpected, why) = end_of(&h, asked(&own, at));
            write(uri, &h, unexpected, &why, c);
        }
    };
    let mut over = false;
    let mut ended = false;
    // when a line last came: what the stream had delivered when its time was
    // over is still read and recorded — an event is never dropped because
    // recording the ones before it took long
    let mut last = Instant::now();
    while !ended {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(h) => {
                last = Instant::now();
                match class(&h) {
                    Class::Skip => {}
                    Class::Event => write(uri, &h, false, "", &mut c),
                    Class::Unexpected => write(uri, &h, true, if h.status == "oom" { "killed for memory" } else { "unhealthy" }, &mut c),
                    Class::End => waiting.push((h, Instant::now(), now_secs())),
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => ended = over && last.elapsed() >= Duration::from_secs(DRAINED),
            Err(mpsc::RecvTimeoutError::Disconnected) => ended = true,
        }
        settle(&mut waiting, &mut c, false);
        // its time over: the stream is this command's own, and is ended here
        if !ended && !over && limit.is_some_and(|s| started.elapsed() >= Duration::from_secs(s)) {
            end();
            over = true;
            last = Instant::now();
        }
    }
    if !waiting.is_empty() {
        std::thread::sleep(Duration::from_secs(GRACE));
        settle(&mut waiting, &mut c, true);
    }
    let why = why();
    let seconds = started.elapsed().as_secs();
    // ended by its time: the watch's end; by itself: the engine is gone
    let lost = !over;
    if lost {
        let detail = format!("the engine's event stream ended after {seconds} s: the engine is not reached{why}");
        say(msgs::FAILED, &[("command", &ctx.command), ("target", uri), ("reason", &detail)]);
        events::record_with("watch events", uri, "lost", &detail, json!({ "source": "engine", "event": "connection" }));
        let n = keyed(&mut c, uri, None, "lost", "connection", &detail);
        tell(&n, uri, &mut c);
    }
    report(ctx, uri, seconds, &c, lost)
}

/// The watch's end: its counts, and exit 1 where the engine was lost.
fn report(ctx: &Ctx, engine: &str, seconds: u64, c: &Counts, lost: bool) -> Done {
    ctx.report(
        &json!({ "ok": !lost, "command": ctx.command, "target": engine, "seconds": seconds, "events": c.events, "unexpected": c.unexpected, "notified": c.notified, "lost": lost }),
        &format!("{}: {} event(s) of the engine recorded in {seconds} s, {} unexpected, {} notified{}", engine, c.events, c.unexpected, c.notified, if lost { " — the engine was lost" } else { "" }),
    );
    if lost {
        return Err(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: watch events
    #[test]
    fn a_cluster_that_says_something_changed_shortens_the_pause_and_one_that_is_silent_does_not() {
        assert!(signs(br#"{"type":"MODIFIED","object":{}}"#));
        assert!(!signs(b"{}\n") && !signs(b"\n"));
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        tx.send(()).unwrap();
        let t = Instant::now();
        pause(Some(&rx), Duration::from_secs(60));
        assert!(t.elapsed() < Duration::from_secs(10) && t.elapsed() >= Duration::from_secs(1), "{:?}", t.elapsed());
        // the stream's thread is gone, or there never was one: the lists keep their pause
        drop(tx);
        for w in [Some(&rx), None] {
            let t = Instant::now();
            pause(w, Duration::from_millis(1500));
            assert!(t.elapsed() >= Duration::from_millis(1500));
        }
    }

    fn line(status: &str, extra: &str) -> String {
        format!(r#"{{"ID":"5c2a","Image":"docker.io/library/alpine:latest","Name":"web","Status":"{status}","time":1797098520,"timeNano":1797098520660914807,"Type":"container","Attributes":{{"lab":"bs29"}}{extra}}}"#)
    }

    // tests: watch events
    #[test]
    fn a_line_of_the_engines_stream_is_read_and_anything_else_passed_over() {
        let h = heard(&line("died", r#","ContainerExitCode":137"#)).unwrap();
        assert_eq!(h, Heard { status: "died".into(), name: "web".into(), image: "docker.io/library/alpine:latest".into(), exit: Some(137), health: String::new(), at: 1797098520 });
        assert_eq!(heard(&line("start", "")).unwrap().exit, None);
        assert_eq!(heard(r#"{"Name":"vol1","Status":"create","Type":"volume","time":1}"#), None, "not a container's");
        assert_eq!(heard(r#"{"Status":"prune","Type":"container","time":1}"#), None, "names no container");
        assert_eq!(heard("Error: cannot connect"), None);
        assert_eq!(heard(""), None);
    }

    // tests: watch events
    #[test]
    fn a_line_of_a_docker_engines_stream_is_the_same_event() {
        let l = |a: &str, x: &str| format!(r#"{{"Type":"container","Action":"{a}","Actor":{{"ID":"ab","Attributes":{{"name":"web","image":"nginx:1.27"{x}}}}},"time":1800000000,"timeNano":1800000000000000007}}"#);
        let (h, at) = heard_docker(&l("die", r#","exitCode":"137""#)).unwrap();
        assert_eq!((h.status.as_str(), h.name.as_str(), h.exit, h.at, at), ("died", "web", Some(137), 1_800_000_000, 1_800_000_000_000_000_007));
        assert_eq!(heard_docker(&l("health_status: unhealthy", "")).unwrap().0.health, "unhealthy");
        assert_eq!(class(&heard_docker(&l("destroy", "")).unwrap().0), Class::Event);
        assert_eq!(class(&heard_docker(&l("exec_create: sh -c true", "")).unwrap().0), Class::Skip);
        assert!(heard_docker(r#"{"Type":"network","Action":"connect"}"#).is_none());
        assert_eq!(http_secs("Fri, 15 Jan 2027 08:00:00 GMT"), Some(1_800_000_000));
    }

    #[test]
    fn an_end_waits_for_who_asked_and_what_the_engine_does_for_itself_is_passed_over() {
        let of = |s: &str, extra: &str| class(&heard(&line(s, extra)).unwrap());
        assert_eq!(of("died", r#","ContainerExitCode":1"#), Class::End);
        assert_eq!(of("oom", ""), Class::Unexpected);
        assert_eq!(of("health_status", r#","HealthStatus":"unhealthy""#), Class::Unexpected);
        assert_eq!(of("health_status", r#","HealthStatus":"healthy""#), Class::Skip);
        for s in ["create", "start", "pause", "unpause", "restart", "rename", "remove", "checkpoint", "restore"] {
            assert_eq!(of(s, ""), Class::Event, "{s}");
        }
        for s in ["exec", "exec_died", "attach", "mount", "unmount", "cleanup", "init", "sync", "kill", "commit", "export"] {
            assert_eq!(of(s, ""), Class::Skip, "{s}");
        }
    }

    #[test]
    fn an_end_is_unexpected_unless_vcft_asked_or_it_ended_well_by_itself() {
        let died = |code: Option<i64>| Heard { status: "died".into(), name: "web".into(), image: String::new(), exit: code, health: String::new(), at: 0 };
        assert_eq!(end_of(&died(Some(137)), false), (true, "exit 137 — not asked through vcft".into()));
        assert_eq!(end_of(&died(Some(137)), true), (false, "exit 137 — asked through vcft".into()));
        assert_eq!(end_of(&died(Some(0)), false), (false, "exit 0 — ended by itself".into()));
        assert_eq!(end_of(&died(None), false), (true, "no exit code — not asked through vcft".into()));
    }

    #[test]
    fn vcfts_own_operation_shortly_before_or_just_after_explains_an_end() {
        let ended = at_secs("2026-12-12T18:40:00Z").unwrap();
        assert_eq!(at_secs("1970-01-01T00:00:10Z"), Some(10));
        assert_eq!(at_secs("yesterday"), None);
        let own = |at: &str, outcome: &str| json!({ "at": at, "command": "stop container", "outcome": outcome });
        assert!(asked(&[own("2026-12-12T18:40:00Z", "ok")], ended), "written in the same second");
        assert!(asked(&[own("2026-12-12T18:40:09Z", "ok")], ended), "written when the engine had answered");
        assert!(!asked(&[own("2026-12-12T18:39:50Z", "ok")], ended), "a stop that had ended ten seconds before is not what ended it now");
        assert!(!asked(&[own("2026-12-12T18:40:30Z", "ok")], ended), "nor one long after");
        assert!(!asked(&[own("2026-12-12T18:39:59Z", "failed")], ended), "a stop that failed stopped nothing");
        assert!(!asked(&[json!({ "at": "2026-12-12T18:39:59Z", "command": "watch events", "outcome": "ok", "source": "engine" })], ended), "the engine's own event is no operation of vcft");
        assert!(!asked(&[json!({ "at": "2026-12-12T18:39:59Z", "command": "start container", "outcome": "ok" })], ended), "a start ends nothing: a container that falls over after it was not asked to");
        assert!(asked(&[json!({ "at": "2026-12-12T18:39:59Z", "command": "delete container", "outcome": "ok" })], ended));
        assert!(!asked(&[], ended));
    }

    // tests: watch events
    #[test]
    fn what_nobody_asked_for_is_a_notice_of_its_container_or_its_engine() {
        let a = notice("podman:///user", Some("web"), "died", "died: exit 137, not asked through vcft").args().join(" ");
        assert!(a.starts_with("send --output json --event vcft.engine.container-unexpected --severity critical --title container web ended or failed unexpectedly"), "{a}");
        assert!(a.contains("--label engine=podman:///user") && a.contains("--label container=web") && a.contains("--field event=died"), "{a}");
        assert!(a.ends_with("--dedup-key vcft.engine:podman:///user/web:died"), "{a}");
        let l = notice("podman:///user", None, "connection", "the stream ended").args().join(" ");
        assert!(l.contains("--event vcft.engine.lost") && l.ends_with("--dedup-key vcft.engine:podman:///user:lost"), "{l}");
    }

    #[test]
    fn a_duration_is_a_number_and_its_unit() {
        assert_eq!(duration_secs("30s"), Some(30));
        assert_eq!(duration_secs("8h"), Some(28_800));
        assert_eq!(duration_secs("2d"), Some(172_800));
        for bad in ["", "s", "0s", "30", "5w", "-1s"] {
            assert_eq!(duration_secs(bad), None, "{bad}");
        }
    }
}
