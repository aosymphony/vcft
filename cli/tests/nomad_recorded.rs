//! A NOMAD CLUSTER through `aoex vcft` — on the answers of a real one
//! (`lib/nomad/fixtures/nomad.json`: Nomad 2.1.1 with the docker driver),
//! served from a unix socket that keeps what is asked of it. With
//! AO_VCFT_LIVE_NOMAD=<a socket of an agent's HTTP API> the last test drives
//! a real cluster: it needs alpine:3.20 and lane/alpine:2 on its node, and
//! touches only a job of its own.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const WEB: &str = "nomad://n1/default/job/web";

struct Estate {
    dir: tempfile::TempDir,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Estate {
    fn new() -> Estate {
        let dir = tempfile::tempdir().unwrap();
        let rec: Value = serde_json::from_str(include_str!("../../lib/nomad/fixtures/nomad.json")).unwrap();
        let sock = dir.path().join("api.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        std::thread::spawn(move || {
            let mut web = rec["job/web"].clone();
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut line, mut len, mut token) = (String::new(), 0usize, String::new());
                r.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    let (k, v) = h.split_once(':').unwrap();
                    match k.to_ascii_lowercase().as_str() {
                        "content-length" => len = v.trim().parse().unwrap(),
                        "x-nomad-token" => token = v.trim().into(),
                        _ => {}
                    }
                }
                let mut body = vec![0u8; len];
                r.read_exact(&mut body).unwrap();
                let (m, path) = (line.split(' ').next().unwrap().to_string(), line.split(' ').nth(1).unwrap().to_string());
                if m != "GET" {
                    kept.lock().unwrap().push(format!("{m} {path} {}", String::from_utf8_lossy(&body)));
                }
                let mut code = "200 OK";
                let a = match (m.as_str(), path.split('?').next().unwrap()) {
                    _ if token != "t0p" => {
                        code = "403 Forbidden";
                        json!("Permission denied")
                    }
                    ("GET", "/v1/agent/self") => rec["self"].clone(),
                    ("GET", "/v1/agent/members") => rec["members"].clone(),
                    ("GET", "/v1/nodes") => rec["nodes"].clone(),
                    ("GET", "/v1/jobs") => rec["jobs"].clone(),
                    ("GET", "/v1/allocations") => rec["allocations"].clone(),
                    ("GET", "/v1/job/web") => web.clone(),
                    ("GET", "/v1/job/once") => rec["job/once"].clone(),
                    ("GET", "/v1/job/web/versions") => rec["versions/web"].clone(),
                    ("GET", "/v1/job/once/versions") => json!({ "Versions": [rec["job/once"]] }),
                    ("GET", "/v1/job/web/deployment") => {
                        let mut d = rec["deployment"].clone();
                        d["JobVersion"] = web["Version"].clone();
                        d
                    }
                    ("POST", "/v1/job/web") => {
                        web = serde_json::from_slice::<Value>(&body).unwrap()["Job"].clone();
                        web["Version"] = json!(web["Version"].as_u64().unwrap() + 1);
                        json!({ "Warnings": "" })
                    }
                    ("POST" | "DELETE", _) => json!({}),
                    _ => {
                        code = "404 Not Found";
                        json!("job not found")
                    }
                };
                let text = a.to_string();
                let _ = c.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}", text.len()).as_bytes());
            }
        });
        let e = Estate { dir, asked };
        e.add("nomad://n1", &sock.display().to_string(), "TOKEN=t0p\n");
        e.add("nomad://n2", &sock.display().to_string(), "");
        e
    }

    fn at(sock: &str) -> Estate {
        let e = Estate { dir: tempfile::tempdir().unwrap(), asked: Arc::default() };
        e.add("nomad://n1", sock, "");
        e
    }

    fn add(&self, uri: &str, sock: &str, more: &str) {
        use std::os::unix::fs::PermissionsExt;
        let f = self.dir.path().join("cred");
        std::fs::write(&f, format!("URL=unix://{sock}\n{more}")).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        self.ok(&["add", "platform", "--platform", uri, "--credentials", &f.display().to_string()]);
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.dir.path().join("home"))
            .env("AO_DATA", self.dir.path().join("data"))
            .env("AO_USERS_FILE", self.dir.path().join("no-accounts.toml"))
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> Value {
        let o = self.run(&[args, &["--output", "json"]].concat());
        assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap_or(Value::Null)
    }
    fn no(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(!o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stdout));
        String::from_utf8_lossy(&o.stderr).into_owned()
    }
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

// tests: verify platform, list nodes, list workloads, list containers, show container, status container
#[test]
fn a_cluster_is_read_with_its_token() {
    let e = Estate::new();
    let t = ["--platform", "nomad://n1"];
    let v = e.ok(&[&["verify", "platform"][..], &t].concat());
    assert_eq!((v["type"].as_str(), v["version"].as_str(), v["managers"].as_u64(), v["containers"].as_u64()), (Some("orchestrator"), Some("2.1.1"), Some(1), Some(2)), "{v}");
    let n = e.ok(&[&["list", "nodes"][..], &t].concat());
    assert_eq!((n["nodes"][0]["availability"].as_str(), n["nodes"][0]["containers"].as_u64()), (Some("active"), Some(2)));
    let w = e.ok(&[&["list", "workloads"][..], &t].concat());
    assert_eq!(w["workloads"].as_array().unwrap().iter().map(|w| (w["uri"].as_str().unwrap(), w["mode"].as_str().unwrap(), w["ready"].as_u64().unwrap(), w["replicas"].as_u64().unwrap())).collect::<Vec<_>>(), [("nomad://n1/default/job/once/g", "batch", 0, 1), ("nomad://n1/default/job/web/front", "service", 2, 2)]);
    let c = e.ok(&[&["list", "containers"][..], &t].concat());
    let c = c["containers"].as_array().unwrap().iter().find(|c| c["state"] == "running").unwrap().clone();
    assert_eq!((c["image"].as_str(), c["workload"].as_str(), c["labels"]["team"].as_str()), (Some("alpine:3.20"), Some("job/web/front"), Some("shop")));
    assert_eq!(e.ok(&["show", "container", "--container", c["uri"].as_str().unwrap()])["id"], c["id"]);
    let s = e.ok(&["status", "container", "--container", "nomad://n1/default/ebfb1041"]);
    assert_eq!((s["state"].as_str(), s["exit_code"].as_i64()), (Some("exited"), Some(7)));
    // one without the token says what it lacks, and a list names it
    assert!(e.no(&["verify", "platform", "--platform", "nomad://n2"]).contains("TOKEN lacks the right"));
    assert_eq!(e.ok(&["list", "nodes"])["unreached"][0]["engine"], "nomad://n2");
    assert!(e.asked().is_empty(), "a read changes nothing");
    let store: String = e.run(&["list", "events"]).stdout.iter().map(|b| *b as char).collect();
    assert!(!store.contains("t0p"), "the token is in no event");
}

// tests: restart workload, scale workload, update workload, rollback workload, delete workload, update node
#[test]
fn a_change_names_what_it_read_and_a_dry_run_calls_nothing() {
    let e = Estate::new();
    let node = e.ok(&["list", "nodes", "--platform", "nomad://n1"])["nodes"][0]["uri"].as_str().unwrap().to_string();
    for a in [&["restart", "workload", "--workload", WEB][..], &["scale", "workload", "--workload", WEB, "--replicas", "3"], &["update", "workload", "--workload", WEB, "--image", "alpine:3.21"], &["delete", "workload", "--workload", WEB], &["update", "node", "--node", &node, "--availability", "drain"]] {
        assert_eq!(e.ok(&[a, &["--dry-run", "true"]].concat())["changed"], false);
    }
    assert!(e.asked().is_empty());
    let one = |e: &Estate| -> (String, Value) {
        let l = e.asked();
        assert_eq!(l.len(), 1, "{l:?}");
        let mut w = l[0].splitn(3, ' ');
        (format!("{} {}", w.next().unwrap(), w.next().unwrap()), serde_json::from_str(w.next().unwrap()).unwrap_or(Value::Null))
    };
    e.ok(&["scale", "workload", "--workload", WEB, "--replicas", "3"]);
    let (c, b) = one(&e);
    assert_eq!((c.as_str(), b["Count"].as_u64(), b["Target"]["Group"].as_str()), ("POST /v1/job/web/scale?namespace=default", Some(3), Some("front")));
    let v = e.ok(&["update", "workload", "--workload", WEB, "--image", "app=alpine:3.21"]);
    assert_eq!((v["images_before"][0].as_str(), v["images"][0].as_str()), (Some("alpine:3.20"), Some("alpine:3.21")));
    let (_, b) = one(&e);
    assert!(b["EnforceIndex"] == true && b["JobModifyIndex"].is_u64() && b["Job"]["Meta"]["team"] == "shop", "a job changed meanwhile is refused by the cluster: {b}");
    // now version 1: back to the healthy version 0
    e.ok(&["rollback", "workload", "--workload", WEB]);
    assert_eq!(one(&e).1, json!({ "JobID": "web", "JobVersion": 0, "EnforcePriorVersion": 1 }));
    assert!(e.no(&["rollback", "workload", "--workload", WEB, "--revision", "7"]).contains("the cluster keeps: 0"));
    e.ok(&["update", "node", "--node", &node, "--availability", "pause"]);
    assert_eq!(one(&e).1["Eligibility"], "ineligible");
    e.ok(&["delete", "workload", "--workload", WEB]);
    assert_eq!(one(&e).0, "DELETE /v1/job/web?namespace=default");
}

// tests: exec container, delete workload, update workload, list secrets, add failover
#[test]
fn what_a_cluster_does_not_do_is_refused_with_the_reason() {
    let e = Estate::new();
    let c = "nomad://n1/default/265dea51/app";
    assert!(e.no(&["exec", "container", "--container", c, "--command", "id"]).contains("the Docker engine's of the node"));
    assert!(e.no(&["delete", "workload", "--workload", c]).contains("starts another in its place"));
    assert!(e.no(&["update", "workload", "--workload", WEB, "--image", "db=a:1"]).contains("it has app"));
    assert!(e.no(&["scale", "workload", "--workload", "nomad://n1/default/job/web/back", "--replicas", "1"]).contains("back"));
    assert!(e.no(&["list", "secrets", "--platform", "nomad://n1"]).contains("not done on a Nomad cluster"));
    assert!(e.no(&["add", "failover", "--container", c]).to_lowercase().contains("nomad"));
    assert!(e.asked().is_empty());
}

// tests: list workloads, scale workload, restart workload, update workload, rollback workload, delete workload, logs container
#[test]
fn a_real_cluster_rolls_a_job_forward_back_and_away() {
    let Ok(sock) = std::env::var("AO_VCFT_LIVE_NOMAD") else {
        eprintln!("AO_VCFT_LIVE_NOMAD is not set: no real cluster is used");
        return;
    };
    let name = format!("vcft-live-{}", std::process::id());
    let job = json!({ "Job": { "ID": name, "Type": "service", "Datacenters": ["*"],
        "Update": { "MaxParallel": 2, "HealthCheck": "task_states", "MinHealthyTime": 1_000_000_000u64, "HealthyDeadline": 60_000_000_000u64, "ProgressDeadline": 120_000_000_000u64 },
        "TaskGroups": [{ "Name": "g", "Count": 2, "Tasks": [{ "Name": "app", "Driver": "docker", "Config": { "image": "alpine:3.20", "network_mode": "host", "args": ["sh", "-c", "echo up; exec sleep 100000"] }, "Resources": { "CPU": 50, "MemoryMB": 32 } }] }] } });
    let o = Command::new("curl").args(["-sS", "--fail-with-body", "--unix-socket", &sock, "-d", &job.to_string(), "http://d/v1/jobs"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let e = Estate::at(&sock);
    let uri = format!("nomad://n1/default/job/{name}");
    let ready = |want: u64| {
        (0..120).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            e.ok(&["list", "workloads", "--platform", "nomad://n1"])["workloads"].as_array().unwrap().iter().any(|w| w["job"] == name.as_str() && w["ready"] == want && w["replicas"] == want)
        })
    };
    assert!(ready(2));
    let v = e.ok(&["update", "workload", "--workload", &uri, "--image", "lane/alpine:2"]);
    assert_eq!(v["images"][0], "lane/alpine:2", "{v}");
    let v = e.ok(&["rollback", "workload", "--workload", &uri]);
    assert_eq!(v["images"][0], "alpine:3.20", "{v}");
    let v = e.ok(&["restart", "workload", "--workload", &uri]);
    assert_eq!(v["restarted"].as_array().unwrap().len(), 2, "{v}");
    e.ok(&["scale", "workload", "--workload", &uri, "--replicas", "3"]);
    assert!(ready(3));
    let l = e.ok(&["list", "containers", "--platform", "nomad://n1"]);
    let c = l["containers"].as_array().unwrap().iter().find(|c| c["workload"] == format!("job/{name}/g").as_str() && c["state"] == "running").unwrap().clone();
    assert_eq!(e.ok(&["logs", "container", "--container", c["uri"].as_str().unwrap()])["lines"][0], "up");
    e.ok(&["delete", "workload", "--workload", &uri]);
    assert!(ready(0));
}
