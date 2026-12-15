//! `watch events` UNDER LOAD — two watches of one engine at once, each fed a
//! burst of a thousand of the engine's lines in one go (a stand-in podman
//! whose event stream is a file written before the watch starts), mixed
//! with what is no container's event and with lines that are no JSON.
//! Hermetic: AO_HOME, AO_DATA, HOME under a temporary directory, this
//! package's binary only, a stand-in notifier.
//!
//! What it shows: no event is lost or written twice and no line of the
//! record is torn while two watches append to it at once; every unexpected
//! end is told once; what is not a container's is passed over; both watches
//! end by their time, not as lost. COMPLETENESS, NOT SPEED: an event the
//! engine delivered is recorded however long that takes — on a loaded node,
//! or with a slow notifier, the watch ends late, never short of an event.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
/// the lines of one burst: per container a start and a removal (events), every 25th one killed for memory
const CONTAINERS: usize = 250;

/// The stand-in engine and notifier; each notice takes `told_secs`.
fn stand_in(dir: &Path, told_secs: &str) -> std::path::PathBuf {
    let p = dir.join("podman");
    std::fs::write(
        &p,
        "#!/bin/bash\nwhile [ $# -gt 0 ]; do case \"$1\" in --remote) shift ;; --url) shift 2 ;; *) break ;; esac; done\n\
         case \"$1\" in events) cat \"$STUB_DIR/burst\"; exec sleep 60 ;; *) exit 0 ;; esac\n",
    )
    .unwrap();
    let n = dir.join("notifier");
    std::fs::write(&n, format!("#!/bin/bash\nsleep {told_secs}\nprintf '%s\\n' \"$*\" >> \"$STUB_DIR/notices\"\necho '{{\"delivered\":[{{\"channel\":\"ops\",\"kind\":\"webhook\",\"ok\":true,\"detail\":\"\"}}],\"ok\":true}}'\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    for f in [&p, &n] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    p
}

/// One burst of the engine's stream: the container events, the noise between them.
fn burst() -> (String, usize, usize) {
    let (mut s, mut events, mut oom) = (String::new(), 0, 0);
    for i in 0..CONTAINERS {
        for status in ["start", "exec", "remove"] {
            s.push_str(&format!(r#"{{"ID":"id-{i}","Image":"docker.io/library/alpine:latest","Name":"c{i}","Status":"{status}","time":1797098520,"Type":"container","Attributes":{{}}}}"#));
            s.push('\n');
        }
        events += 2;
        if i % 25 == 0 {
            s.push_str(&format!(r#"{{"ID":"id-{i}","Image":"docker.io/library/alpine:latest","Name":"c{i}","Status":"oom","time":1797098520,"Type":"container","Attributes":{{}}}}"#));
            s.push('\n');
            events += 1;
            oom += 1;
        }
        if i % 7 == 0 {
            s.push_str(&format!("{{\"Name\":\"vol{i}\",\"Status\":\"create\",\"Type\":\"volume\",\"time\":1}}\nnot json at all {i}\n"));
        }
    }
    (s, events, oom)
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

// tests: watch events, list events
#[test]
fn two_watches_under_a_burst_lose_no_event_and_tear_no_line() {
    two_watches("20s", "0");
}

// tests: watch events
/// Telling of the ten killed containers alone takes twice the watch's time:
/// what the engine had delivered by its end is recorded all the same.
#[test]
fn a_watch_that_records_slower_than_its_time_still_records_every_event() {
    two_watches("10s", "2");
}

fn two_watches(duration: &str, told_secs: &str) {
    let d = tempfile::tempdir().unwrap();
    for s in ["home", "data", "user", "stub"] {
        std::fs::create_dir_all(d.path().join(s)).unwrap();
    }
    let stub = d.path().join("stub");
    let podman = stand_in(&stub, told_secs);
    let (lines, events, oom) = burst();
    std::fs::write(stub.join("burst"), lines).unwrap();
    let cmd = |args: &[&str]| {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("AO_HOME", d.path().join("home"))
            .env("AO_DATA", d.path().join("data"))
            .env("HOME", d.path().join("user"))
            .env("AO_USERS_FILE", d.path().join("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env("AO_VCFT_PODMAN_BINARY", &podman)
            .env("AO_NOTIFY_BIN", stub.join("notifier"))
            .env("STUB_DIR", &stub)
            .env_remove("AO_SESSION")
            .env_remove("AO_PLUGIN_DIR")
            .env_remove("AO_WF_STEP")
            .env_remove("WLEN_JOB_ID")
            .env_remove("WLEN_FAST")
            .env_remove("AO_ACCESS_TOKEN")
            .env_remove("AO_ACCESS_CALLER")
            .env_remove("AO_RUN_ID")
            .env_remove("AO_STEP_ID")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT");
        c
    };
    let watches: Vec<_> = (0..2)
        .map(|_| cmd(&["watch", "events", "--duration", duration, "--output", "json"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap())
        .collect();
    for w in watches {
        let o = w.wait_with_output().unwrap();
        assert!(o.status.success(), "the watch ended by its time: {}", text(&o));
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)));
        assert_eq!((v["ok"].as_bool(), v["lost"].as_bool()), (Some(true), Some(false)), "{v}");
        assert_eq!(v["events"].as_u64(), Some(events as u64), "every event of the burst, none twice: {v}");
        assert_eq!((v["unexpected"].as_u64(), v["notified"].as_u64()), (Some(oom as u64), Some(oom as u64)), "{v}");
    }
    // the record: whole lines only, both watches' events in it, each container's start and removal twice
    let record = std::fs::read_to_string(d.path().join("data/vcft/events.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = record.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("a torn line ({e}): {l}"))).collect();
    let engine: Vec<_> = rows.iter().filter(|r| r["command"] == "watch events" && r["source"] == "engine").collect();
    assert_eq!(engine.len(), 2 * events);
    assert_eq!(engine.iter().filter(|r| r["outcome"] == "unexpected").count(), 2 * oom);
    assert!(!engine.iter().any(|r| r["event"] == "exec" || r["target"].as_str().is_some_and(|t| t.contains("vol"))), "what is no container's event is passed over");
    for i in [0, CONTAINERS / 2, CONTAINERS - 1] {
        assert_eq!(engine.iter().filter(|r| r["target"].as_str().is_some_and(|t| t.ends_with(&format!("/c{i}"))) && r["event"] == "start").count(), 2, "c{i}");
    }
    // every unexpected end told, once per watch
    let notices = std::fs::read_to_string(stub.join("notices")).unwrap_or_default();
    assert_eq!(notices.lines().filter(|l| l.contains("--event vcft.engine.container-unexpected")).count(), 2 * oom);
    // and `list events` reads the record it left
    let o = cmd(&["list", "events", "--output", "json"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
}
