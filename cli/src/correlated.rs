//! vcft's EVENTS, CORRELATED — many events that are one trouble become one
//! correlated event (the fleet's correlator, crlt).
//!
//! `list events --correlated true` folds the event record: by the rules
//! (the file the setting `vcft.events.correlation` names, else
//! `$AO_HOME/config/vcft/correlation.yaml`, else [`DEFAULT_RULES`]) and by
//! what depends on what — a container (a pod, a volume, a network, an
//! image) depends on its engine, so an engine that was lost and its
//! containers that ended unexpectedly are ONE correlated event with the
//! engine as its root and the containers as its symptoms.
//!
//! `watch events` keeps a correlator while it follows an engine: what it
//! tells through ntfr carries the correlated event's id as its dedup key,
//! so one trouble is one notice however many events it has.
//!
//! An event is what a line of the record says: its attributes are
//! `command`, `action` (the command's first word), `outcome`, `target`,
//! `asset` (the target), `engine` (of what is on one), `user`, `source` (`vcft` or
//! `engine`) and, of an engine's own event, `event`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use crlt_lib::{correlate_with, Correlated, Event, RuleSet, Topology, UNMATCHED};
use serde_json::{json, Value};

/// The rules where the estate has none of its own: what failed, was lost
/// or happened unasked on an asset — and on what depends on it — within
/// ten minutes is one; the same refusal of the same call is one.
pub const DEFAULT_RULES: &str = "rules:
  - name: trouble
    match: { outcome: [unexpected, lost, failed] }
    key: [asset]
    asset: asset
    window: 10m
  - name: refused
    match: { outcome: refused }
    key: [command, asset, user]
    window: 10m
";

fn setting(key: &str) -> String {
    vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, key).map(|v| v.trim().to_string()).unwrap_or_default()
}

/// The rules file in force, if one is: the setting's, else the estate's.
pub fn rules_file() -> Option<PathBuf> {
    let named = setting("vcft.events.correlation");
    if !named.is_empty() {
        return Some(PathBuf::from(named));
    }
    let own = vcft_lib_core::ao_home_dir().join("config").join("vcft").join("correlation.yaml");
    own.is_file().then_some(own)
}

/// The rules: the file's (a file that is named and not read, or not valid,
/// is the error — never silently the default), else the shipped ones.
pub fn rules(file: Option<&std::path::Path>) -> Result<RuleSet, String> {
    match file {
        Some(p) => RuleSet::load(p).map_err(|e| format!("{}: {e}", p.display())),
        None => RuleSet::from_yaml(DEFAULT_RULES).map_err(|e| e.to_string()),
    }
}

/// A line of the record as the correlator's event; `n` is its place in the
/// record (the record is append-only, so the id is stable). None where the
/// line has no time.
pub fn event_of(n: usize, v: &Value, engine_of: &dyn Fn(&str) -> Option<String>) -> Option<Event> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let at: DateTime<Utc> = DateTime::parse_from_rfc3339(s("at")).ok()?.with_timezone(&Utc);
    let mut e = Event::new(format!("{}#{n}", s("at")), at)
        .attr("command", s("command"))
        .attr("action", s("command").split(' ').next().unwrap_or(""))
        .attr("outcome", s("outcome"))
        .attr("source", if s("source").is_empty() { "vcft" } else { s("source") });
    for k in ["user", "event"] {
        if !s(k).is_empty() {
            e = e.attr(k, s(k));
        }
    }
    let target = s("target").trim_end_matches('/');
    if !target.is_empty() {
        e = e.attr("target", target).attr("asset", target);
        if let Some(p) = engine_of(target) {
            e = e.attr("engine", p);
        }
    }
    Some(e)
}

/// What depends on what: each container that has events on its engine.
pub fn topology(events: &[Event]) -> Topology {
    let edges: BTreeMap<String, String> = events.iter().filter_map(|e| Some((e.attrs.get("asset")?.clone(), e.attrs.get("engine")?.clone()))).filter(|(a, p)| a != p).collect();
    Topology::new(edges.into_iter().map(|(a, p)| (a, vec![p])))
}

/// The record's lines (`(place, line)`, as [`crate::events::numbered`]
/// gives them) correlated; a window that has passed by `now` is closed.
/// The events no rule takes are left out: they are no trouble.
pub fn correlated(lines: &[(usize, Value)], rules: &RuleSet, engine_of: &dyn Fn(&str) -> Option<String>, now: Option<DateTime<Utc>>) -> Vec<Correlated> {
    let events: Vec<Event> = lines.iter().filter_map(|(n, v)| event_of(*n, v, engine_of)).collect();
    let mut out = correlate_with(&events, rules, &topology(&events), now);
    out.retain(|c| c.rule != UNMATCHED);
    out
}

/// A correlated event as `list events --correlated true` shows it: the
/// correlator's own fields, and `last` — what its newest member said.
pub fn row(c: &Correlated, lines: &BTreeMap<String, &Value>) -> Value {
    let mut v = serde_json::to_value(c).unwrap_or_else(|_| json!({}));
    let last = c.members.iter().rev().find_map(|m| lines.get(m));
    let s = |k: &str| last.and_then(|l| l.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
    v["last"] = json!({ "command": s("command"), "target": s("target"), "outcome": s("outcome"), "detail": s("detail") });
    v
}

/// Is the correlated event about `target` (a container, or an engine and what
/// is on it) — one of its members is, or its root or a symptom?
pub fn about(c: &Correlated, target: &str, lines: &BTreeMap<String, &Value>) -> bool {
    let is = |x: &str| x == target || x.starts_with(&format!("{target}/"));
    c.root.as_deref().is_some_and(is) || c.symptoms.iter().any(|s| is(s)) || c.members.iter().any(|m| lines.get(m).and_then(|l| l.get("target")).and_then(Value::as_str).is_some_and(|t| is(t.trim_end_matches('/'))))
}

/// THE TROUBLES OF A WATCH — the correlator `watch events` keeps while it
/// follows an engine: every unexpected event and the loss of the engine
/// are folded in as they are heard, and each says which correlated event
/// it belongs to, so what is told about it carries one key.
#[derive(Debug, Default)]
pub struct Troubles {
    corr: crlt_lib::Correlator,
    /// container → its engine, as heard so far
    edges: BTreeMap<String, String>,
    n: usize,
}

impl Troubles {
    pub fn new(rules: RuleSet) -> Self {
        Self { corr: crlt_lib::Correlator::new(rules), ..Default::default() }
    }

    /// WHAT AN EARLIER WATCH HAD HEARD, from the record (`lines`, oldest
    /// first): the troubles of `engine` are folded in again at the times they
    /// were recorded, so a watch that is started again goes on with the
    /// correlated events that are still open, under their keys.
    pub fn resume(&mut self, engine: &str, lines: &[Value]) {
        for l in lines {
            let s = |k: &str| l.get(k).and_then(Value::as_str).unwrap_or("");
            let Ok(at) = DateTime::parse_from_rfc3339(s("at")) else { continue };
            if s("source") != "engine" || !matches!(s("outcome"), "unexpected" | "lost") {
                continue;
            }
            let Some(rest) = s("target").strip_prefix(engine) else { continue };
            let name = rest.trim_matches('/');
            let _ = self.fold(engine, (!name.is_empty()).then_some(name), s("outcome"), s("event"), at.with_timezone(&Utc));
        }
    }

    /// Fold one trouble in — of the container `container` of `engine`, or of
    /// the engine itself — and answer the correlated event it is part of;
    /// None where no rule takes it.
    pub fn fold(&mut self, engine: &str, container: Option<&str>, outcome: &str, event: &str, at: DateTime<Utc>) -> Option<Correlated> {
        let asset = container.map(|v| format!("{engine}/{v}")).unwrap_or_else(|| engine.to_string());
        if container.is_some() && self.edges.insert(asset.clone(), engine.to_string()).is_none() {
            let t = Topology::new(self.edges.iter().map(|(a, p)| (a.clone(), vec![p.clone()])));
            self.corr = std::mem::take(&mut self.corr).with_topology(t);
        }
        self.n += 1;
        let id = format!("watch#{}", self.n);
        let mut e = Event::new(id.clone(), at).attr("command", "watch events").attr("action", "watch").attr("outcome", outcome).attr("source", "engine").attr("event", event).attr("target", asset.clone()).attr("asset", asset);
        if container.is_some() {
            e = e.attr("engine", engine);
        }
        self.corr.push(e);
        // where it is now: the open one that holds it (a root's, when it was folded under one)
        self.corr.open().iter().find(|c| c.members.contains(&id) && c.rule != UNMATCHED).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINE: &str = "podman://h1";

    fn engine_of(t: &str) -> Option<String> {
        t.strip_prefix(ENGINE).filter(|rest| rest.starts_with('/')).map(|_| ENGINE.to_string())
    }

    fn line(at: &str, command: &str, target: &str, outcome: &str) -> Value {
        json!({ "at": at, "user": "bs29", "command": command, "target": target, "outcome": outcome, "detail": format!("{command} {outcome}") })
    }

    fn numbered(lines: Vec<Value>) -> Vec<(usize, Value)> {
        lines.into_iter().enumerate().collect()
    }

    fn by_id(lines: &[(usize, Value)]) -> BTreeMap<String, &Value> {
        lines.iter().map(|(n, v)| (format!("{}#{n}", v["at"].as_str().unwrap()), v)).collect()
    }

    // tests: list events
    #[test]
    fn the_shipped_rules_are_valid_and_a_named_file_that_is_not_there_is_an_error() {
        let r = rules(None).unwrap();
        assert_eq!(r.rules.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["trouble", "refused"]);
        let e = rules(Some(std::path::Path::new("/nonexistent/correlation.yaml"))).unwrap_err();
        assert!(e.starts_with("/nonexistent/correlation.yaml: "), "{e}");
    }

    // tests: list events
    #[test]
    fn a_lost_engine_and_its_containers_that_ended_are_one_correlated_event() {
        let lines = numbered(vec![
            line("2026-12-25T10:00:00Z", "start container", &format!("{ENGINE}/web01"), "ok"),
            line("2026-12-25T10:01:00Z", "watch events", &format!("{ENGINE}/web01"), "unexpected"),
            line("2026-12-25T10:01:05Z", "watch events", &format!("{ENGINE}/db01"), "unexpected"),
            line("2026-12-25T10:01:30Z", "watch events", ENGINE, "lost"),
            line("2026-12-25T10:02:00Z", "start container", &format!("{ENGINE}/web01"), "failed"),
            // another engine's trouble is its own
            line("2026-12-25T10:02:10Z", "stop container", "podman://h2/app01", "failed"),
        ]);
        let now = DateTime::parse_from_rfc3339("2026-12-25T10:05:00Z").unwrap().with_timezone(&Utc);
        let c = correlated(&lines, &rules(None).unwrap(), &engine_of, Some(now));
        let open: Vec<&Correlated> = c.iter().filter(|c| c.merged_into.is_none()).collect();
        assert_eq!(open.len(), 2, "{c:#?}");
        let root = open.iter().find(|c| c.root.as_deref() == Some(ENGINE)).expect("the engine is the root");
        assert_eq!(root.rule, "trouble");
        assert_eq!(root.count, 4, "{root:#?}");
        let mut symptoms = root.symptoms.clone();
        symptoms.sort();
        assert_eq!(symptoms, [format!("{ENGINE}/db01"), format!("{ENGINE}/web01")]);
        // the start that went well is no trouble: no rule takes it, it is left out
        assert!(c.iter().all(|c| !c.members.contains(&"2026-12-25T10:00:00Z#0".to_string())));
        // about: the engine and each of its containers see it, the other engine does not
        let ids = by_id(&lines);
        assert!(about(root, ENGINE, &ids) && about(root, &format!("{ENGINE}/db01"), &ids));
        assert!(!about(root, "podman://h2", &ids));
        // the row names what its newest member said
        let r = row(root, &ids);
        assert_eq!((r["last"]["command"].as_str(), r["last"]["outcome"].as_str(), r["count"].as_u64(), r["state"].as_str()), (Some("start container"), Some("failed"), Some(4), Some("open")));
    }

    // tests: list events
    #[test]
    fn the_same_refusal_is_one_and_a_passed_window_closes_it() {
        let web = format!("{ENGINE}/web01");
        let lines = numbered(vec![
            line("2026-12-25T10:00:00Z", "delete container", &web, "refused"),
            line("2026-12-25T10:03:00Z", "delete container", &web, "refused"),
            line("2026-12-25T10:06:00Z", "delete container", &web, "refused"),
            // more than the window later: a new one
            line("2026-12-25T10:30:00Z", "delete container", &web, "refused"),
            // another caller's refusal is another
            json!({ "at": "2026-12-25T10:30:10Z", "user": "hb18", "command": "delete container", "target": web, "outcome": "refused", "detail": "" }),
        ]);
        let now = DateTime::parse_from_rfc3339("2026-12-25T10:31:00Z").unwrap().with_timezone(&Utc);
        let c = correlated(&lines, &rules(None).unwrap(), &engine_of, Some(now));
        assert_eq!(c.iter().map(|c| (c.count, format!("{:?}", c.state).to_lowercase())).collect::<Vec<_>>(), [(3, "closed".to_string()), (1, "open".into()), (1, "open".into())], "{c:#?}");
        assert!(c.iter().all(|c| c.rule == "refused"));
    }

    // tests: watch events
    #[test]
    fn a_watch_started_again_goes_on_with_what_is_still_open() {
        let line = |at: &str, target: String, outcome: &str| json!({ "at": at, "source": "engine", "command": "watch events", "target": target, "outcome": outcome, "event": "x" });
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let mut first = Troubles::new(rules(None).unwrap());
        let a = first.fold(ENGINE, Some("web01"), "unexpected", "x", at("2026-12-25T10:00:00Z")).unwrap();
        let mut again = Troubles::new(rules(None).unwrap());
        again.resume(ENGINE, &[
            line("2026-12-25T10:00:00Z", format!("{}/web01", ENGINE), "unexpected"),
            line("2026-12-25T10:00:10Z", format!("{}/web01", ENGINE), "event"),
            line("2026-12-25T10:00:20Z", "other://x/web01".into(), "unexpected"),
        ]);
        let b = again.fold(ENGINE, Some("web01"), "unexpected", "x", at("2026-12-25T10:05:00Z")).unwrap();
        assert_eq!((b.id.as_str(), b.count), (a.id.as_str(), 2));
    }

    // tests: watch events
    #[test]
    fn a_watchs_troubles_carry_one_key_per_correlated_event() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let mut t = Troubles::new(rules(None).unwrap());
        // a container's memory kills, again and again: one correlated event
        let a = t.fold(ENGINE, Some("web01"), "unexpected", "oom", at("2026-12-25T10:00:00Z")).unwrap();
        let b = t.fold(ENGINE, Some("web01"), "unexpected", "oom", at("2026-12-25T10:00:30Z")).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!((a.count, b.count), (1, 2));
        // another container: its own
        let c = t.fold(ENGINE, Some("db01"), "unexpected", "died", at("2026-12-25T10:01:00Z")).unwrap();
        assert_ne!(c.id, a.id);
        // the engine lost: the containers' troubles are its symptoms, one key from here on
        let lost = t.fold(ENGINE, None, "lost", "connection", at("2026-12-25T10:01:30Z")).unwrap();
        assert_eq!(lost.root.as_deref(), Some(ENGINE));
        assert_eq!(lost.count, 4, "{lost:#?}");
        // more than the window later the container's trouble is a new one
        let late = t.fold(ENGINE, Some("web01"), "unexpected", "oom", at("2026-12-25T11:00:00Z")).unwrap();
        assert!(late.id != a.id && late.id != lost.id && late.count == 1, "{late:#?}");
        // an event no rule takes has no correlated event
        assert!(t.fold(ENGINE, Some("web01"), "event", "died", at("2026-12-25T11:00:10Z")).is_none());
    }

    // tests: list events
    #[test]
    fn a_line_without_a_time_is_no_event_and_the_estates_own_rules_decide() {
        assert!(event_of(0, &json!({ "command": "start container" }), &engine_of).is_none());
        let e = event_of(7, &line("2026-12-25T10:00:00Z", "start container", &format!("{ENGINE}/web01/"), "failed"), &engine_of).unwrap();
        assert_eq!(e.id, "2026-12-25T10:00:00Z#7");
        assert_eq!((e.attrs["action"].as_str(), e.attrs["asset"].as_str(), e.attrs["engine"].as_str(), e.attrs["source"].as_str()), ("start", "podman://h1/web01", ENGINE, "vcft"));
        // rules of the estate's own: every failed start, whatever the container, is one
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("correlation.yaml");
        std::fs::write(&f, "rules:\n  - name: starts\n    match: { action: start, outcome: failed }\n    key: [action]\n    window: 1h\n").unwrap();
        let lines = numbered(vec![
            line("2026-12-25T10:00:00Z", "start container", &format!("{ENGINE}/web01"), "failed"),
            line("2026-12-25T10:20:00Z", "start container", &format!("{ENGINE}/db01"), "failed"),
            line("2026-12-25T10:21:00Z", "stop container", &format!("{ENGINE}/db01"), "failed"),
        ]);
        let c = correlated(&lines, &rules(Some(&f)).unwrap(), &engine_of, None);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].rule.as_str(), c[0].count), ("starts", 2));
        // a file that is no rules file is said
        std::fs::write(&f, "rules:\n  - name: broken\n").unwrap();
        assert!(rules(Some(&f)).is_err());
    }
}
