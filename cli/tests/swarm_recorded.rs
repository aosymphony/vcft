//! A DOCKER SWARM through `aoex vcft` — on the answers of a real one
//! (`lib/docker/fixtures/swarm.json`: two Docker 29.10 engines, node1 the
//! manager, node2 a worker), served from a unix socket that keeps what is
//! asked of it. With AO_VCFT_LIVE_SWARM=<a manager's socket> the last test
//! drives a real swarm: it needs the services' image alpine:3.20 and
//! lane/alpine:2 on its nodes, and touches only a service of its own.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

struct Estate {
    dir: tempfile::TempDir,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Estate {
    /// `who`: manager or worker — the engine that answers.
    fn new(who: &str) -> Estate {
        let dir = tempfile::tempdir().unwrap();
        let rec: Value = serde_json::from_str(include_str!("../../lib/docker/fixtures/swarm.json")).unwrap();
        let sock = dir.path().join("engine.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (kept, info) = (asked.clone(), rec[who].clone());
        std::thread::spawn(move || {
            // a change is answered by what the service is after it
            let mut services = rec["services"].clone();
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut line, mut len) = (String::new(), 0usize);
                r.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0u8; len];
                r.read_exact(&mut body).unwrap();
                let (m, path) = (line.split(' ').next().unwrap().to_string(), line.split(' ').nth(1).unwrap().to_string());
                if m != "GET" {
                    kept.lock().unwrap().push(format!("{m} {path} {}", String::from_utf8_lossy(&body)));
                }
                let p = path.split('?').next().unwrap();
                let find = |n: &str| services.as_array().unwrap().iter().position(|s| s["Spec"]["Name"] == n || s["ID"] == n);
                let a: Option<Value> = match (m.as_str(), p) {
                    ("GET", "/info") => Some(info.clone()),
                    ("GET", "/services") => Some(services.clone()),
                    ("GET", "/version" | "/nodes" | "/tasks" | "/networks" | "/secrets" | "/configs") => Some(rec[&p[1..]].clone()),
                    ("GET", _) if p.starts_with("/services/") => find(&p[10..]).map(|i| services[i].clone()),
                    ("POST", _) if p.starts_with("/services/") => {
                        let i = find(p[10..].trim_end_matches("/update")).unwrap();
                        let spec: Value = serde_json::from_slice(&body).unwrap();
                        services[i]["PreviousSpec"] = services[i]["Spec"].clone();
                        services[i]["Spec"] = spec;
                        services[i]["UpdateStatus"] = json!({ "State": "completed", "StartedAt": "2026-12-15T11:00:00Z" });
                        Some(json!({ "Warnings": null }))
                    }
                    ("POST" | "DELETE", _) => Some(json!({})),
                    _ => None,
                };
                let (code, text) = a.map(|v| ("200 OK", v.to_string())).unwrap_or(("404 Not Found", "{\"message\":\"not found\"}".into()));
                let _ = c.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}", text.len()).as_bytes());
            }
        });
        let e = Estate { dir, asked };
        e.add(&sock.display().to_string());
        e
    }

    fn at(sock: &str) -> Estate {
        let e = Estate { dir: tempfile::tempdir().unwrap(), asked: Arc::default() };
        e.add(sock);
        e
    }

    fn add(&self, sock: &str) {
        use std::os::unix::fs::PermissionsExt;
        let f = self.dir.path().join("cred");
        std::fs::write(&f, format!("URL=unix://{sock}\n")).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        self.ok(&["add", "platform", "--platform", "swarm://m1", "--credentials", &f.display().to_string()]);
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

const WEB: &str = "swarm://m1/service/shop_web";

// tests: verify platform, list nodes, list workloads, list containers, list stacks, list networks, list secrets, list configs, show container, status container
#[test]
fn a_swarm_is_read_through_its_manager() {
    let e = Estate::new("manager");
    let v = e.ok(&["verify", "platform", "--platform", "swarm://m1"]);
    assert_eq!((v["type"].as_str(), v["nodes"].as_u64(), v["managers"].as_u64(), v["managers_spare"].as_u64(), v["containers"].as_u64()), (Some("orchestrator"), Some(2), Some(1), Some(0), Some(4)), "{v}");
    let n = e.ok(&["list", "nodes"]);
    assert_eq!(n["nodes"].as_array().unwrap().iter().map(|n| (n["hostname"].as_str().unwrap(), n["role"].as_str().unwrap(), n["availability"].as_str().unwrap(), n["containers"].as_u64().unwrap())).collect::<Vec<_>>(), [("node1", "manager", "active", 2), ("node2", "worker", "active", 2)]);
    let w = e.ok(&["list", "workloads", "--platform", "swarm://m1"]);
    assert_eq!(w["workloads"].as_array().unwrap().iter().map(|w| (w["name"].as_str().unwrap(), w["mode"].as_str().unwrap(), w["ready"].as_u64().unwrap(), w["replicas"].as_u64().unwrap())).collect::<Vec<_>>(), [("j1", "replicated-job", 0, 1), ("logger", "global", 2, 2), ("shop_web", "replicated", 2, 2)]);
    let c = e.ok(&["list", "containers", "--platform", "swarm://m1"]);
    assert_eq!(c["containers"].as_array().unwrap().len(), 5);
    let s = e.ok(&["list", "stacks", "--engine", "swarm://m1"]);
    assert_eq!((s["stacks"][0]["name"].as_str(), s["stacks"][0]["kind"].as_str(), s["stacks"][0]["state"].as_str()), (Some("shop"), Some("swarm"), Some("running")));
    assert_eq!(e.ok(&["list", "networks", "--engine", "swarm://m1"])["networks"][0]["name"], "ingress");
    assert_eq!(e.ok(&["list", "secrets"])["secrets"][0]["name"], "shop_key");
    let o = e.run(&["list", "configs", "--output", "json"]);
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(t.contains("shop_conf") && !t.contains("Yz0xCg"), "a config's name, never its content: {t}");
    let c = e.ok(&["show", "container", "--container", "swarm://m1/shop_web.2"]);
    assert_eq!((c["node"].as_str(), c["workload"].as_str(), c["state"].as_str()), (Some("node2"), Some("service/shop_web"), Some("running")));
    assert!(e.asked().is_empty(), "a read changes nothing");
}

// tests: restart workload, scale workload, update workload, rollback workload, delete workload, update node
#[test]
fn a_change_is_one_call_and_a_dry_run_none() {
    let e = Estate::new("manager");
    for a in [&["restart", "workload", "--workload", WEB][..], &["scale", "workload", "--workload", WEB, "--replicas", "3"], &["update", "workload", "--workload", WEB, "--image", "alpine:3.21"], &["delete", "workload", "--workload", WEB], &["update", "node", "--node", "swarm://m1/node/node2", "--availability", "drain"]] {
        assert_eq!(e.ok(&[a, &["--dry-run", "true"]].concat())["changed"], false);
    }
    assert!(e.asked().is_empty());
    let body = |c: &str| serde_json::from_str::<Value>(c.splitn(3, ' ').nth(2).unwrap()).unwrap();
    e.ok(&["scale", "workload", "--workload", WEB, "--replicas", "3"]);
    let c = e.asked();
    assert!(c.len() == 1 && c[0].contains("/update?version="), "{c:?}");
    assert_eq!((body(&c[0])["Mode"]["Replicated"]["Replicas"].as_u64(), body(&c[0])["Name"].as_str()), (Some(3), Some("shop_web")));
    e.ok(&["restart", "workload", "--workload", "swarm://m1/shop_web.1"]);
    assert_eq!(body(&e.asked()[0])["TaskTemplate"]["ForceUpdate"], 1);
    let u = Estate::new("manager");
    let v = u.ok(&["update", "workload", "--workload", WEB, "--image", "alpine:3.21"]);
    assert_eq!((v["images_before"][0].as_str(), v["images"][0].as_str()), (Some("alpine:3.20"), Some("alpine:3.21")));
    let r = Estate::new("manager");
    assert!(r.no(&["rollback", "workload", "--workload", WEB]).contains("no former specification"));
    e.ok(&["update", "node", "--node", "swarm://m1/node/node2", "--availability", "drain"]);
    let n = body(&e.asked()[0]);
    assert_eq!((n["Availability"].as_str(), n["Role"].as_str()), (Some("drain"), Some("worker")), "the rest of the node's specification stays");
    e.ok(&["delete", "workload", "--workload", WEB]);
    assert_eq!(e.asked()[0].trim(), "DELETE /services/shop_web");
}

// tests: scale workload, update node, exec container, stop container, delete workload, add failover
#[test]
fn what_a_swarm_does_not_do_is_refused_with_the_reason() {
    let e = Estate::new("manager");
    assert!(e.no(&["scale", "workload", "--workload", "swarm://m1/service/logger", "--replicas", "3"]).contains("global service"));
    assert!(e.no(&["scale", "workload", "--workload", "swarm://m1/service/j1", "--replicas", "3"]).contains("job service"));
    assert!(e.no(&["update", "node", "--node", "swarm://m1/node/node2", "--availability", "off"]).contains("drain"));
    assert!(e.no(&["exec", "container", "--container", "swarm://m1/shop_web.2", "--command", "id"]).contains("node node2"));
    assert!(e.no(&["stop", "container", "--container", "swarm://m1/shop_web.2"]).contains("a container is a service's task"));
    assert!(e.no(&["delete", "workload", "--workload", "swarm://m1/shop_web.2"]).contains("starts another in its place"));
    assert!(e.no(&["delete", "workload", "--workload", "kubernetes://k:6443/shop/deployment/web"]).contains("not done on a Kubernetes platform"));
    let f = e.no(&["add", "failover", "--container", "swarm://m1/shop_web.2"]);
    assert!(f.contains("swarm") && f.contains("node"), "{f}");
    assert!(e.asked().is_empty());
    let w = Estate::new("worker");
    for a in [&["verify", "platform", "--platform", "swarm://m1"][..], &["restart", "workload", "--workload", WEB], &["update", "node", "--node", "swarm://m1/node/node1", "--availability", "pause"]] {
        let t = w.no(a);
        assert!(t.contains("node2 is a worker of its swarm") && t.contains("127.0.0.1:2377"), "{t}");
    }
    assert!(w.asked().is_empty());
}

// tests: list workloads, scale workload, update workload, rollback workload, delete workload, logs container, update node
#[test]
fn a_real_swarm_rolls_a_service_forward_back_and_away() {
    let Ok(sock) = std::env::var("AO_VCFT_LIVE_SWARM") else {
        eprintln!("AO_VCFT_LIVE_SWARM is not set: no real swarm is used");
        return;
    };
    let name = format!("vcft-live-{}", std::process::id());
    // the service is made as a user makes it, with the API; vcft creates none
    let spec = json!({ "Name": name, "TaskTemplate": { "ContainerSpec": { "Image": "alpine:3.20", "Args": ["sh", "-c", "echo up; exec sleep 100000"] }, "Networks": [{ "Target": "host" }] }, "Mode": { "Replicated": { "Replicas": 2 } }, "UpdateConfig": { "Parallelism": 2, "Monitor": 1_000_000_000u64, "FailureAction": "pause" } });
    let o = Command::new("curl").args(["-sS", "--fail-with-body", "--unix-socket", &sock, "-H", "Content-Type: application/json", "-d", &spec.to_string(), "http://d/services/create"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let e = Estate::at(&sock);
    let uri = format!("swarm://m1/service/{name}");
    let ready = |want: u64| {
        (0..120).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            e.ok(&["list", "workloads", "--platform", "swarm://m1"])["workloads"].as_array().unwrap().iter().any(|w| w["name"] == name.as_str() && w["ready"] == want && w["replicas"] == want)
        })
    };
    assert!(ready(2));
    e.ok(&["scale", "workload", "--workload", &uri, "--replicas", "3"]);
    assert!(ready(3));
    let v = e.ok(&["update", "workload", "--workload", &uri, "--image", "lane/alpine:2"]);
    assert_eq!(v["images"][0], "lane/alpine:2", "{v}");
    let v = e.ok(&["rollback", "workload", "--workload", &uri]);
    assert_eq!(v["images"][0], "alpine:3.20", "{v}");
    let o = e.run(&["logs", "container", "--container", &format!("swarm://m1/{name}.1")]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("up"), "{o:?}");
    e.ok(&["update", "node", "--node", "swarm://m1/node/node2", "--availability", "drain"]);
    let moved = (0..120).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let l = e.ok(&["list", "containers", "--platform", "swarm://m1"]);
        let mine: Vec<_> = l["containers"].as_array().unwrap().iter().filter(|c| c["workload"] == format!("service/{name}").as_str() && c["state"] == "running").cloned().collect();
        mine.len() == 3 && mine.iter().all(|c| c["node"] == "node1")
    });
    e.ok(&["update", "node", "--node", "swarm://m1/node/node2", "--availability", "active"]);
    assert!(moved, "a drained node's tasks run on the other one");
    e.ok(&["delete", "workload", "--workload", &uri]);
    assert!(e.no(&["restart", "workload", "--workload", &uri]).contains("VCFT1045E"));
}
