//! CONTAINER FAILOVER WITH THE REAL PODMAN (docs/md/failover.md) — with
//! AO_VCFT_LIVE=1. Two stand-in nodes on this machine: each its own Podman
//! store (a wrapper sets CONTAINERS_STORAGE_CONF and CONTAINERS_CONF, the
//! operator's images and containers are never touched), its own $AO_DATA,
//! one estate store of three nodes. The test plays the host watch (`aoex
//! vvft watch hosts`): it begins and confirms the fence of ao01 and places
//! the container through the shared core, as the host watch does.
//!
//! - what may not fail over is refused, each reason by name
//! - before the fence is confirmed nothing is placed and ao02 starts nothing
//! - after it ao02's container watch makes the container from its definition
//!   (its image by digest) and starts it; the journal says moved, from, to, why
//! - ao01, fenced, puts its copy down; let in again, removes it
//! - `start container` and `verify start` on ao01 refuse a copy that is ao02's
//! - the host watch's put-down stops the container on ao02; it starts again after
//!
//! Everything it made is removed (`podman system reset` of the two stores).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const IMAGE: &str = "docker.io/library/alpine:3.20";

struct Lab {
    d: tempfile::TempDir,
    me: String,
}

impl Lab {
    fn new() -> Lab {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let store = p.join("store");
        std::fs::create_dir_all(store.join("nodes")).unwrap();
        for n in ["ao01", "ao02", "ao03"] {
            std::fs::write(store.join("nodes").join(format!("{n}.yaml")), format!("node: {n}\napi: http://127.0.0.1:9\n")).unwrap();
            for x in ["data", "home", "user", "net", "tmp"] {
                std::fs::create_dir_all(p.join(n).join(x)).unwrap();
            }
            let s = p.join(n);
            std::fs::write(s.join("storage.conf"), format!("[storage]\ndriver = \"overlay\"\ngraphroot = \"{0}/graph\"\nrunroot = \"{0}/run\"\n", s.display())).unwrap();
            std::fs::write(s.join("containers.conf"), format!("[engine]\ntmp_dir = \"{0}/tmp\"\n[network]\nnetwork_config_dir = \"{0}/net\"\n", s.display())).unwrap();
            write_exec(&s.join("podman"), &format!("#!/bin/sh\nexport CONTAINERS_STORAGE_CONF={0}/storage.conf CONTAINERS_CONF={0}/containers.conf\nexec /usr/bin/podman \"$@\"\n", s.display()));
        }
        let key = store.join("node.key");
        std::fs::write(&key, "0123456789abcdef0123456789abcdef0123").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        // the estate's edition: enterprise (sdlc's answer)
        write_exec(&p.join("aoex"), "#!/bin/sh\necho '{\"edition\": \"enterprise\", \"features\": {}}'\n");
        let me = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap().trim().to_string();
        Lab { d, me }
    }
    fn store(&self) -> PathBuf {
        self.d.path().join("store")
    }
    fn state(&self) -> PathBuf {
        self.store().join("vvft/failover")
    }
    fn podman(&self, node: &str, args: &[&str]) -> Output {
        Command::new(self.d.path().join(node).join("podman")).args(args).output().unwrap()
    }
    fn target(&self, node: &str, name: &str) -> String {
        format!("podman+node://{node}/user?account={}/{name}", self.me)
    }
    fn id(&self, name: &str) -> String {
        format!("container/user?account={}/{name}", self.me)
    }
    fn run(&self, node: &str, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let n = self.d.path().join(node);
        let mut c = Command::new(BIN);
        c.args(args)
            .env("AO_HOME", n.join("home"))
            .env("AO_DATA", n.join("data"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("AO_ESTATE_STORE", self.store())
            .env("AO_NODE", node)
            .env("AO_VCFT_ESTATE_ACCOUNT", &self.me)
            .env("AO_VCFT_ESTATE_TIMEOUT", "5")
            .env("AO_VCFT_PODMAN_BINARY", n.join("podman"))
            .env("AO_VCFT_FAILOVER_AFTER", "10s")
            .env("AOEX_AO_BIN", self.d.path().join("aoex"))
            .env("AO_VCFT_MOUNTINFO", "/proc/self/mountinfo")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ESTATE_STORE")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE");
        for (k, v) in extra {
            c.env(k, v);
        }
        c.output().unwrap()
    }
    fn ok(&self, node: &str, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(node, &a, &[]);
        assert!(o.status.success(), "{node} {args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap_or(Value::Null)
    }
    fn round(&self, node: &str, rounds: u32) -> String {
        let o = self.run(node, &["watch", "failovers"], &[("AO_VCFT_FAILOVER_ROUNDS", &rounds.to_string())]);
        let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(o.status.success(), "{node} watch failovers: {t}");
        t
    }
    fn state_of(&self, node: &str, name: &str) -> String {
        let o = self.podman(node, &["container", "inspect", "--format", "{{.State.Status}}", name]);
        if o.status.success() { String::from_utf8_lossy(&o.stdout).trim().to_string() } else { "gone".into() }
    }
    fn change(&self, f: &mut dyn FnMut(&mut vvft_failover::State) -> Result<(), String>) {
        vvft_failover::change_at(&self.state(), "the test plays the host watch", "ao03", &|| "2026-12-06T12:00:00Z".to_string(), f).unwrap();
    }
    fn events(&self, node: &str) -> Vec<Value> {
        let mut all = Vec::new();
        for f in walk(&self.d.path().join(node).join("data")) {
            if f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("events")) {
                all.extend(std::fs::read_to_string(&f).unwrap_or_default().lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()));
            }
        }
        all
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        for n in ["ao01", "ao02"] {
            let _ = self.podman(n, &["system", "reset", "--force"]);
        }
    }
}

fn write_exec(p: &Path, text: &str) {
    std::fs::write(p, text).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

// tests: add failover, remove failover, watch failovers, verify start, list failovers, status failover, start container
#[test]
fn a_container_starts_on_the_next_host_only_after_its_host_is_fenced_and_never_twice() {
    if std::env::var("AO_VCFT_LIVE").as_deref() != Ok("1") {
        eprintln!("AO_VCFT_LIVE is not 1: the real podman is not used");
        return;
    }
    let lab = Lab::new();
    let web = lab.target("ao01", "web");
    let id = lab.id("web");
    let ran = |n: &str, a: &[&str]| {
        let o = lab.podman(n, a);
        assert!(o.status.success(), "podman {a:?}: {}", String::from_utf8_lossy(&o.stderr));
    };
    ran("ao01", &["run", "-d", "--name", "web", "--restart", "no", "--memory", "64m", "--label", "app=web", IMAGE, "sleep", "3600"]);
    ran("ao01", &["create", "--name", "always", "--restart", "always", IMAGE, "sleep", "3600"]);
    ran("ao01", &["volume", "create", "cache"]);
    ran("ao01", &["create", "--name", "cached", "-v", "cache:/c", IMAGE, "sleep", "3600"]);

    // WHAT MAY NOT FAIL OVER is refused, each reason by name
    let o = lab.run("ao01", &["add", "failover", "--target", &lab.target("ao01", "always")], &[]);
    assert_eq!(o.status.code(), Some(1), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("restart policy is always"), "{}", String::from_utf8_lossy(&o.stderr));
    let o = lab.run("ao01", &["add", "failover", "--target", &lab.target("ao01", "cached")], &[]);
    assert!(String::from_utf8_lossy(&o.stderr).contains("the volume cache is on this host's disk"), "{}", String::from_utf8_lossy(&o.stderr));
    let v = lab.ok("ao01", &["add", "failover", "--target", &lab.target("ao01", "cached"), "--starts-empty", "--dry-run"]);
    assert!(v.to_string().contains("would"), "a dry run says what it would do: {v}");
    // a community estate refuses it
    let o = lab.run("ao01", &["add", "failover", "--target", &web], &[("AOEX_AO_BIN", "/bin/true")]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("enterprise feature"), "{}", String::from_utf8_lossy(&o.stderr));
    // another node's container is added on that node
    assert_ne!(lab.run("ao02", &["add", "failover", "--target", &web], &[]).status.code(), Some(0));

    // ADDED: its definition kept, its image by digest
    let v = lab.ok("ao01", &["add", "failover", "--target", &web, "--priority", "10", "--ready", "exec:true", "--ready-within", "30s"]);
    assert_eq!(v["id"], id.as_str());
    assert_eq!(v["memory_mib"], 64);
    assert!(v["images"][0].as_str().unwrap().starts_with("docker.io/library/alpine@sha256:"), "{v}");
    let st = vvft_failover::read_at(&lab.state()).unwrap();
    assert_eq!(st.containers[&id].host, "ao01");
    assert!(st.vms.is_empty(), "one state: the containers beside the VMs");
    // both container watches beat; ao01's runs it
    lab.round("ao01", 1);
    lab.round("ao02", 1);
    let rows = lab.ok("ao02", &["list", "failovers"]);
    assert_eq!(rows["failovers"][0]["state"], "running", "{rows}");
    assert_eq!(rows["failovers"][0]["host"], "ao01");
    let s = lab.ok("ao02", &["status", "failover"]);
    assert_eq!(s["containers"], 1, "{s}");
    // on ao02 it may not start
    let o = lab.run("ao02", &["verify", "start", "--target", &lab.target("ao02", "web")], &[]);
    assert_eq!(o.status.code(), Some(1));

    // AO01 FAILS — the fence begins but is not confirmed: nothing is placed, ao02 starts nothing
    let live = std::collections::BTreeSet::from(["ao02".to_string(), "ao03".to_string()]);
    lab.change(&mut |s| vvft_failover::decide::begin_fence(s, "ao01", "ao03", "a1", "2026-12-06T12:00:00Z", &live));
    let mut refused = String::new();
    let _ = vvft_failover::change_at(&lab.state(), "place", "ao03", &|| "t".into(), &mut |s| {
        refused = vvft_failover::decide::assign(s, &id, "ao02").err().unwrap_or_default();
        Ok(())
    });
    assert!(refused.contains("not fenced"), "no confirmed fence, no placement: {refused}");
    lab.round("ao02", 1);
    assert_eq!(lab.state_of("ao02", "web"), "gone", "no second copy without a confirmed fence");
    assert_eq!(lab.ok("ao02", &["list", "failovers"])["failovers"][0]["state"], "unfenced");

    // THE FENCE IS CONFIRMED, the host watch places it on ao02
    lab.change(&mut |s| vvft_failover::decide::confirm_fence(s, "ao01", "a1", "test", "the test", &[], "2026-12-06T12:00:01Z"));
    lab.change(&mut |s| vvft_failover::decide::assign(s, &id, "ao02"));
    let said = lab.round("ao02", 1);
    assert_eq!(lab.state_of("ao02", "web"), "running", "made from its definition and started: {said}");
    let made = lab.podman("ao02", &["container", "inspect", "--format", "{{index .Config.Labels \"ao.failover.from\"}} {{index .Config.Labels \"app\"}} {{.HostConfig.Memory}}", "web"]);
    assert_eq!(String::from_utf8_lossy(&made.stdout).trim(), "ao01 web 67108864", "its labels and limits as podman made it");
    let st = vvft_failover::read_at(&lab.state()).unwrap();
    let w = &st.containers[&id];
    assert_eq!((w.host.as_str(), w.from.as_str(), w.moved_why.as_str(), w.start), ("ao02", "ao01", "ao01 was fenced", false));
    let started = lab.events("ao02").into_iter().find(|e| e["event"] == "container-started").expect("the journal says it started");
    assert_eq!(started["moved"], serde_json::json!({ "from": "ao01", "to": "ao02", "why": "ao01 was fenced" }));
    // its check answers (exec:true): recovered
    lab.run("ao02", &["watch", "failovers"], &[("AO_VCFT_FAILOVER_ROUNDS", "1"), ("AO_VCFT_FAILOVER_WAIT_CHECKS", "1")]);
    assert!(lab.events("ao02").iter().any(|e| e["event"] == "container-recovered"), "{:?}", lab.events("ao02"));

    // AO01, FENCED, puts its copy down; LET IN again, removes it
    assert_eq!(lab.state_of("ao01", "web"), "running", "ao01 only hung: its copy still runs");
    lab.round("ao01", 1);
    assert_ne!(lab.state_of("ao01", "web"), "running", "a fenced host stops its failover containers");
    let o = lab.run("ao01", &["start", "container", "--target", &web], &[]);
    assert_ne!(o.status.code(), Some(0), "start container asks the state: {}", String::from_utf8_lossy(&o.stderr));
    assert_ne!(lab.state_of("ao01", "web"), "running");
    lab.change(&mut |s| {
        vvft_failover::decide::let_in(s, "ao01", "boot-2", "2026-12-06T12:05:00Z");
        Ok(())
    });
    lab.round("ao01", 1);
    assert_eq!(lab.state_of("ao01", "web"), "gone", "a copy that is another host's is removed");
    assert_eq!(lab.state_of("ao02", "web"), "running", "never twice, and the one copy runs");

    // THE HOST WATCH PUTS AO02'S WORKLOADS DOWN (no majority heard): the container too; after, it starts again
    let down = lab.d.path().join("ao02/data/vvft/failover-down");
    std::fs::create_dir_all(down.parent().unwrap()).unwrap();
    std::fs::write(&down, "the test\n").unwrap();
    lab.round("ao02", 1);
    assert_ne!(lab.state_of("ao02", "web"), "running", "put down with the host watch's VMs");
    std::fs::remove_file(&down).unwrap();
    lab.round("ao02", 2);
    assert_eq!(lab.state_of("ao02", "web"), "running", "started again once the host watch hears the majority");

    // REMOVED on its host: it stays down when its host fails
    lab.ok("ao02", &["remove", "failover", "--target", &lab.target("ao02", "web")]);
    assert!(vvft_failover::read_at(&lab.state()).unwrap().containers.is_empty());
}
