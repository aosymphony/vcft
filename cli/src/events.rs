//! vcft's OWN EVENTS — the append-only record of what it changed, refused or
//! failed (a dry run records nothing): when, who asked, the command, the target, how it ended
//! (the setting vcft.events.file, under $AO_DATA). A container's recent tasks; every console session opened and closed.
//! Nothing here is ever changed or deleted; a line that does not parse is
//! skipped when read.

use std::io::Write;
use std::path::PathBuf;

use serde_json::{json, Value};
use vcft_lib_core::{self as core, surface::FAMILY};

/// The events file (a relative setting is under $AO_DATA).
pub fn path() -> PathBuf {
    let v = core::setting(&FAMILY, "vcft.events.file").filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "vcft/events.jsonl".into());
    let p = PathBuf::from(v.trim());
    if p.is_absolute() {
        p
    } else {
        command_spec::access_token::ao_data_here().join(p)
    }
}

/// Who asked, in this order: the account the access check named; the
/// account the call's session names (`AO_SESSION` — the GUI daemon, the API
/// and the workflow engine hand it down); the run's user (`AO_USER`); the OS
/// user.
pub fn caller() -> String {
    let env = |k: &str| std::env::var(k).ok();
    // a command another node handed over: the account that asked there, at that node
    if let (Some(node), Some(by)) = (crate::estate::forwarded(), env(crate::estate::BY_ENV).map(|b| b.trim().to_string()).filter(|b| !b.is_empty())) {
        return format!("{by}@{node}");
    }
    who(command_spec::access::checked_caller().map(|c| c.0), &session_account, &env)
}

/// [`caller`]'s order over its sources (pure): `session` is asked only when
/// the access check named nobody.
pub fn who(checked: Option<String>, session: &dyn Fn() -> Option<String>, env: &dyn Fn(&str) -> Option<String>) -> String {
    let named = |v: Option<String>| v.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
    named(checked)
        .or_else(|| named(session()))
        .or_else(|| ["AO_USER", "USER", "LOGNAME"].iter().find_map(|k| named(env(k))))
        .unwrap_or_else(|| "unknown".into())
}

/// The account `AO_SESSION` names, as ao-user answers it (`aoex-usrm whoami
/// --output json` under that session alone: no session file, no service
/// key) — asked once per process. `None` without a session, without
/// ao-user, or for a session ao-user does not take.
fn session_account() -> Option<String> {
    static ACCOUNT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ACCOUNT
        .get_or_init(|| {
            let env = |k: &str| std::env::var(k).ok();
            let token = env("AO_SESSION").map(|t| t.trim().to_string()).filter(|t| !t.is_empty())?;
            let bin = command_spec::access::authorize_bin(&env)?;
            let mut c = std::process::Command::new(bin);
            c.args(["whoami", "--output", "json"]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            c.env("AO_SESSION", token).env("AO_SESSION_FILE", "/nonexistent/ao-vcft/no-session");
            for k in ["AO_SERVICE_ACCOUNT", "AO_SERVICE_KEY", "AO_SERVICE_KEY_FILE"] {
                c.env_remove(k);
            }
            let out = c.output().ok().filter(|o| o.status.success())?;
            let v: Value = serde_json::from_slice(&out.stdout).ok()?;
            v.get("user").and_then(Value::as_str).map(str::to_string)
        })
        .clone()
}

/// Now, RFC 3339 in UTC (seconds).
pub fn now() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    rfc3339(s)
}

/// Seconds since the epoch as RFC 3339 in UTC.
pub fn rfc3339(secs: i64) -> String {
    fndn_prim::time::rfc3339(secs)
}

/// Record one event (a failure to write is said, never fatal).
pub fn record(command: &str, target: &str, outcome: &str, detail: &str) {
    record_with(command, target, outcome, detail, Value::Null);
}

/// Record one event with fields of its own (a console session's id and
/// length, an image's digest).
pub fn record_with(command: &str, target: &str, outcome: &str, detail: &str, extra: Value) {
    let p = path();
    let mut ev = json!({ "at": now(), "user": caller(), "command": command, "target": target, "outcome": outcome, "detail": detail });
    if let (Some(o), Value::Object(x)) = (ev.as_object_mut(), extra) {
        for (k, v) in x {
            o.entry(k).or_insert(v);
        }
    }
    let line = ev.to_string();
    let r = (|| -> std::io::Result<()> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).mode(0o640).open(&p)?;
        f.write_all(format!("{line}\n").as_bytes())
    })();
    if let Err(e) = r {
        core::msg(&FAMILY, crate::msgs::EVENT_NOT_WRITTEN, &[("file", &p.display().to_string()), ("reason", &e.to_string())]);
    }
}

/// The events about `target` (a container, or an engine and its objects; `None` =
/// all), the newest first, at most `limit`.
pub fn read(target: Option<&str>, limit: usize) -> Vec<Value> {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    let about = |v: &Value| match target {
        None => true,
        Some(t) => v.get("target").and_then(Value::as_str).is_some_and(|x| x == t || x.starts_with(&format!("{t}/"))),
    };
    let mut out: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(about).collect();
    out.reverse();
    out.truncate(limit);
    out
}

/// The whole record, oldest first, each line with its place in it (the
/// record is append-only: the place is stable).
pub fn numbered() -> Vec<(usize, Value)> {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    text.lines().enumerate().filter_map(|(n, l)| Some((n, serde_json::from_str::<Value>(l).ok()?))).collect()
}

/// REPEATED EVENTS AS ONE (`list events --dedup true`): events of the same
/// source, command, target and outcome are one row — the newest of them,
/// with `count`, `first_seen` and `last_seen`. `evs` is newest first, as
/// [`read`] gives it; the order of the rows is that of their newest event.
/// Nothing is changed in the record itself.
pub fn dedup(evs: Vec<Value>) -> Vec<Value> {
    let key = |e: &Value| -> [String; 4] {
        let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        [e.get("source").and_then(Value::as_str).unwrap_or("vcft").to_string(), s("command"), s("target"), s("outcome")]
    };
    let mut at: std::collections::HashMap<[String; 4], usize> = std::collections::HashMap::new();
    let mut out: Vec<Value> = Vec::new();
    for e in evs {
        let when = e.get("at").cloned().unwrap_or(Value::Null);
        match at.get(&key(&e)) {
            Some(&i) => {
                let row = &mut out[i];
                row["count"] = json!(row["count"].as_u64().unwrap_or(1) + 1);
                // newest first: every later one of the same key is older
                row["first_seen"] = when;
            }
            None => {
                at.insert(key(&e), out.len());
                let mut row = e;
                if let Some(o) = row.as_object_mut() {
                    o.insert("count".into(), json!(1));
                    o.insert("first_seen".into(), when.clone());
                    o.insert("last_seen".into(), when);
                }
                out.push(row);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: list events
    #[test]
    fn repeated_events_are_one_row_with_count_first_and_last() {
        let ev = |at: &str, source: Option<&str>, command: &str, target: &str, outcome: &str, detail: &str| {
            let mut v = json!({ "at": at, "user": "u", "command": command, "target": target, "outcome": outcome, "detail": detail });
            if let Some(s) = source {
                v["source"] = json!(s);
            }
            v
        };
        // newest first, as read() gives them
        let evs = vec![
            ev("2026-01-01T00:00:05Z", Some("engine"), "died", "podman:///user/web", "unexpected", "exit 137 (5)"),
            ev("2026-01-01T00:00:04Z", None, "start container", "podman:///user/web", "ok", ""),
            ev("2026-01-01T00:00:03Z", Some("engine"), "died", "podman:///user/web", "unexpected", "exit 137 (3)"),
            ev("2026-01-01T00:00:02Z", Some("engine"), "died", "podman:///user/db", "unexpected", "exit 1"),
            ev("2026-01-01T00:00:01Z", Some("engine"), "died", "podman:///user/web", "unexpected", "exit 137 (1)"),
            // the same command and target, another outcome: its own row
            ev("2026-01-01T00:00:00Z", None, "start container", "podman:///user/web", "failed", "no image"),
        ];
        let rows = dedup(evs);
        assert_eq!(rows.len(), 4);
        assert_eq!((rows[0]["count"].as_u64(), rows[0]["first_seen"].as_str(), rows[0]["last_seen"].as_str()), (Some(3), Some("2026-01-01T00:00:01Z"), Some("2026-01-01T00:00:05Z")));
        assert_eq!(rows[0]["detail"], "exit 137 (5)", "the newest one's own fields");
        assert_eq!(rows[0]["at"], "2026-01-01T00:00:05Z");
        assert_eq!((rows[1]["command"].as_str(), rows[1]["count"].as_u64()), (Some("start container"), Some(1)));
        assert_eq!(rows[1]["first_seen"], rows[1]["last_seen"]);
        assert_eq!(rows[2]["target"], "podman:///user/db");
        assert_eq!(rows[3]["outcome"], "failed");
        // an event without a source is vcft's own: not the engine's of the same words
        let two = dedup(vec![ev("b", Some("engine"), "x", "t", "ok", ""), ev("a", None, "x", "t", "ok", "")]);
        assert_eq!(two.len(), 2);
        let one = dedup(vec![ev("b", Some("vcft"), "x", "t", "ok", ""), ev("a", None, "x", "t", "ok", "")]);
        assert_eq!((one.len(), one[0]["count"].as_u64()), (1, Some(2)));
        assert!(dedup(Vec::new()).is_empty());
    }

    // tests: list events
    #[test]
    fn events_are_read_newest_first_for_a_target_up_to_the_limit() {
        let d = tempfile::tempdir().unwrap();
        // the setting's environment name: this test's own file (no other test of this crate reads events)
        std::env::set_var("AO_VCFT_EVENTS_FILE", d.path().join("events.jsonl"));
        record("start container", "podman:///user/web", "ok", "exited → running");
        record("stop container", "podman:///user/web", "ok", "running → exited");
        record_with("exec container", "podman:///user/db", "opened", "", json!({ "session": "s-1", "command": "never overwritten" }));
        let all = read(None, 10);
        assert_eq!(all.iter().map(|e| e["command"].as_str().unwrap()).collect::<Vec<_>>(), ["exec container", "stop container", "start container"]);
        assert_eq!(all[0]["session"], "s-1");
        assert_eq!(read(Some("podman:///user/web"), 10).len(), 2);
        assert_eq!(read(None, 1)[0]["command"], "exec container");
        std::env::remove_var("AO_VCFT_EVENTS_FILE");
    }

    // tests: list events
    #[test]
    fn who_asked_is_the_checked_account_then_the_sessions_then_the_os_user() {
        let env = |vars: &'static [(&'static str, &'static str)]| move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        let adm = || Some("adm".to_string());
        let none = || None;
        // the access check's account wins; the session is not asked then
        assert_eq!(who(Some("pat".into()), &|| panic!("not asked"), &env(&[("USER", "svc")])), "pat");
        // no check (mode off, no ao-user answer): the session's account, before the service's OS user
        assert_eq!(who(None, &adm, &env(&[("AO_USER", "run"), ("USER", "svc")])), "adm");
        // no session ao-user takes: the run's user, then the OS user
        assert_eq!(who(None, &none, &env(&[("AO_USER", "run"), ("USER", "svc")])), "run");
        assert_eq!(who(None, &none, &env(&[("USER", "svc"), ("LOGNAME", "log")])), "svc");
        assert_eq!(who(None, &none, &env(&[("USER", " "), ("LOGNAME", "log")])), "log");
        // empty answers name nobody
        assert_eq!(who(Some(String::new()), &|| Some("  ".into()), &env(&[])), "unknown");
    }

    #[test]
    fn rfc3339_is_utc_calendar_time() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_794_946_262), "2026-11-17T20:11:02Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }
}

/// `rfc3339` before `fndn_prim::time` (the old copy) against the primitive over
/// the shared corpus: the answers differ only by the expected divergences.
#[cfg(test)]
mod civil_differential_rfc3339 {
    #[allow(unused_imports)]
    use super::*;

    fn legacy_rfc3339(secs: i64) -> String {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        // civil from days (Howard Hinnant's algorithm)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
    }

    #[test]
    fn same_as_before() {
        fndn_prim::fixtures::assert_divergences("civil", "op/vcft cli events.rs rfc3339", &fndn_prim::fixtures::unix_seconds(true), |s| legacy_rfc3339(s.parse().unwrap()), |s| super::rfc3339(s.parse().unwrap()), &[]);
    }
}
