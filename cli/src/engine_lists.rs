//! AN ENGINE FOLLOWED BY ITS LISTS — `watch events` of every engine beside
//! Podman (Docker, containerd, CRI-O, Kubernetes, Swarm, Nomad, the system
//! containers …). Podman has a stream vcft holds open
//! ([`crate::engine_events`]); of these the containers are listed every
//! `vcft.events.poll` seconds — the same rows as `list containers` — and
//! what changed between two lists is the event. A Kubernetes or Nomad
//! cluster says when something changed, and is listed then:
//!
//! | change | recorded as |
//! |---|---|
//! | it runs now, and did not | `start` |
//! | it ran, and does not | `died` — its exit code where the engine's row says it; unexpected unless vcft asked for it or it ended with exit 0 |
//! | its restarts went up | `restarted` — unexpected unless vcft asked for it: the engine started again what had ended |
//! | its health check turned unhealthy | `health_status`, unexpected |
//! | it is new · it is gone | `create` · `remove` |
//!
//! A container that is gone is no failure by itself: an orchestrator
//! replaces its containers, an engine removes one made with `--rm`. What
//! happens and is undone between two lists is seen only in the restarts.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::engine_events::Heard;

/// One container of a list, what the comparison needs of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub name: String,
    pub image: String,
    pub state: String,
    pub exit: Option<i64>,
    pub restarts: i64,
    pub unhealthy: bool,
}

impl Seen {
    fn runs(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }
    fn heard(&self, status: &str, health: &str) -> Heard {
        Heard { status: status.into(), name: self.name.clone(), image: self.image.clone(), exit: self.exit.filter(|_| status == "died"), health: health.into(), at: 0 }
    }
}

/// `Exited (137) 2 minutes ago` → 137.
fn exit_of(status: &str) -> Option<i64> {
    status.split_once('(')?.1.split_once(')')?.0.trim().parse().ok()
}

/// The rows of `list containers` of one engine, by their URI.
pub fn seen(engine: &str, rows: &[Value]) -> BTreeMap<String, Seen> {
    rows.iter()
        .filter_map(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let uri = s("uri");
            // the container as its URI names it below the engine (a pod's: <namespace>/<pod>/<container>)
            let name = uri.strip_prefix(engine)?.trim_start_matches('/').to_string();
            let n = |k: &str| r[k].as_i64();
            let status = s("status");
            (!name.is_empty()).then(|| (uri.clone(), Seen { name, image: s("image"), state: s("state"), exit: n("exit_code").or_else(|| exit_of(&status)), restarts: n("restarts").or_else(|| n("restart_count")).unwrap_or(0), unhealthy: status.contains("(unhealthy)") }))
        })
        .collect()
}

/// What changed from the list before to the one now, in the words of an
/// engine's stream.
pub fn changes(before: &BTreeMap<String, Seen>, now: &BTreeMap<String, Seen>) -> Vec<Heard> {
    let mut out = Vec::new();
    for (uri, c) in now {
        let Some(old) = before.get(uri) else {
            out.push(c.heard("create", ""));
            continue;
        };
        if c.restarts > old.restarts {
            out.push(c.heard("restarted", ""));
        } else if old.runs() && !c.runs() && !c.state.eq_ignore_ascii_case("paused") {
            out.push(c.heard("died", ""));
        } else if !old.runs() && c.runs() {
            out.push(c.heard(if old.state.eq_ignore_ascii_case("paused") { "unpause" } else { "start" }, ""));
        } else if old.runs() && !c.runs() {
            out.push(c.heard("pause", ""));
        }
        if c.unhealthy && !old.unhealthy {
            out.push(c.heard("health_status", "unhealthy"));
        }
    }
    out.extend(before.iter().filter(|(uri, _)| !now.contains_key(*uri)).map(|(_, c)| c.heard("remove", "")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // tests: watch events
    #[test]
    fn two_lists_name_what_happened_to_each_container() {
        let e = "docker://lab";
        let row = |n: &str, state: &str, status: &str, restarts: i64| json!({ "uri": format!("{e}/{n}"), "name": n, "image": "nginx", "state": state, "status": status, "exit_code": null, "restarts": restarts });
        let a = seen(e, &[row("a", "running", "Up 2 hours", 0), row("b", "exited", "Exited (0) 1 hour ago", 0), row("c", "running", "Up 2 hours (healthy)", 0), row("d", "running", "Up", 1), row("e", "running", "Up", 0), row("f", "running", "Up", 0)]);
        let b = seen(e, &[row("a", "exited", "Exited (137) 2 seconds ago", 0), row("b", "running", "Up 1 second", 0), row("c", "running", "Up 2 hours (unhealthy)", 0), row("d", "running", "Up", 3), row("f", "paused", "Up (Paused)", 0), row("g", "created", "Created", 0)]);
        let got: Vec<_> = changes(&a, &b).into_iter().map(|h| (h.name, h.status, h.exit)).collect();
        let w = |n: &str, s: &str, x: Option<i64>| (n.to_string(), s.to_string(), x);
        assert_eq!(got, [w("a", "died", Some(137)), w("b", "start", None), w("c", "health_status", None), w("d", "restarted", None), w("f", "pause", None), w("g", "create", None), w("e", "remove", None)]);
        assert!(changes(&b, &b).is_empty());
    }

    #[test]
    fn a_pods_container_keeps_its_way_in_its_name_and_its_exit_code() {
        let e = "kubernetes://k1:6443";
        let s = seen(e, &[json!({ "uri": format!("{e}/prod/web-7c/app"), "state": "terminated", "status": "Error", "exit_code": 1, "restarts": 4 })]);
        let c = s.values().next().unwrap();
        assert_eq!((c.name.as_str(), c.exit, c.restarts), ("prod/web-7c/app", Some(1), 4));
        assert_eq!((exit_of("Up 2 hours (healthy)"), exit_of("Exited (143) 1 s ago"), exit_of("")), (None, Some(143), None));
    }
}
