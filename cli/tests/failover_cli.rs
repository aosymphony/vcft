//! CONTAINER FAILOVER THROUGH THE COMMAND, no engine asked (docs/md/
//! failover.md): a community estate refuses `add failover` and `watch
//! failovers`; a container of an orchestrator is never doubled; a floating
//! address is refused; `list failovers`, `status failover` read the shared
//! state the host watch writes (VMs beside containers), `verify start` gives
//! the gate's answer — on the host the state names and nowhere else.

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

struct Estate {
    d: tempfile::TempDir,
}

impl Estate {
    fn new(edition: &str) -> Estate {
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join("store");
        std::fs::create_dir_all(store.join("nodes")).unwrap();
        for n in ["ao01", "ao02", "ao03"] {
            std::fs::write(store.join("nodes").join(format!("{n}.yaml")), format!("node: {n}\napi: http://127.0.0.1:9\n")).unwrap();
        }
        let key = store.join("node.key");
        std::fs::write(&key, "0123456789abcdef0123456789abcdef0123").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        for p in ["home", "data", "user"] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        let ao = d.path().join("aoex");
        std::fs::write(&ao, format!("#!/bin/sh\necho '{{\"edition\": \"{edition}\", \"features\": {{}}}}'\n")).unwrap();
        std::fs::set_permissions(&ao, std::fs::Permissions::from_mode(0o755)).unwrap();
        Estate { d }
    }
    fn state(&self) -> PathBuf {
        self.d.path().join("store/vvft/failover")
    }
    fn run(&self, node: &str, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.d.path().join("home"))
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("AO_ESTATE_STORE", self.d.path().join("store"))
            .env("AO_VCFT_FAILOVER_STORE", format!("shared:{}", self.d.path().join("store").display()))
            .env("AO_NODE", node)
            .env("AO_VCFT_ESTATE_ACCOUNT", "aoadm")
            .env("AO_VCFT_ESTATE_TIMEOUT", "5")
            .env("AO_VCFT_PODMAN_BINARY", "/bin/false")
            .env("AOEX_AO_BIN", self.d.path().join("aoex"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ESTATE_STORE")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .output()
            .unwrap()
    }
}

fn json_of(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

// tests: add failover, watch failovers
#[test]
fn a_community_estate_refuses_it_and_an_orchestrators_container_is_never_doubled() {
    let e = Estate::new("community");
    let o = e.run("ao01", &["add", "failover", "--container", "podman+node://ao01/system/web"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("container failover is ") && err(&o).to_lowercase().contains("enterprise"), "{}", err(&o));
    let o = e.run("ao01", &["watch", "failovers"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).to_lowercase().contains("enterprise"), "{}", err(&o));
    // an orchestrator reschedules by itself — refused before the edition is asked
    let e = Estate::new("enterprise");
    let o = e.run("ao01", &["add", "failover", "--container", "kubernetes://api.k8s:6443/shop/web"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("vcft never starts a second copy"), "{}", err(&o));
    // a floating address is not built
    let o = e.run("ao01", &["add", "failover", "--container", "podman+node://ao01/system/web", "--address", "floating:10.0.0.9"]);
    assert_eq!(o.status.code(), Some(1), "{}", err(&o));
    assert!(err(&o).contains("floating address"), "{}", err(&o));
}

// tests: list failovers, status failover, verify start
#[test]
fn list_status_and_the_gate_read_the_one_state_of_vms_and_containers() {
    let e = Estate::new("enterprise");
    let v = json_of(&e.run("ao01", &["list", "failovers", "--output", "json"]));
    assert_eq!(v["failovers"], json!([]));
    let id = "container/system/web";
    vvft_failover::change_at(&e.state(), "test", "ao03", &|| "2026-12-06T12:00:00Z".into(), &mut |s| {
        s.vms.insert("u-1".into(), vvft_failover::Workload { name: "db".into(), host: "ao02".into(), run: true, ..Default::default() });
        s.containers.insert(id.into(), vvft_failover::Workload { name: "web".into(), kind: "container".into(), part: "system".into(), host: "ao01".into(), run: true, priority: 5, address: "route".into(), ..Default::default() });
        Ok(())
    })
    .unwrap();
    let v = json_of(&e.run("ao02", &["list", "failovers", "--output", "json"]));
    let rows = v["failovers"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "the VMs are vvft's: {v}");
    assert_eq!((rows[0]["host"].as_str(), rows[0]["state"].as_str(), rows[0]["uri"].as_str()), (Some("ao01"), Some("off"), Some("podman+node://ao01/system/web")), "no container watch beats: not known to run");
    let v = json_of(&e.run("ao02", &["status", "failover", "--output", "json"]));
    let ao01 = v["hosts"].as_array().unwrap().iter().find(|h| h["host"] == "ao01").unwrap().clone();
    assert_eq!((ao01["containers"].as_u64(), ao01["container_watch"].as_str()), (Some(1), Some("off")), "{v}");
    // the gate: on its host only
    let ok = e.run("ao01", &["verify", "start", "--container", "podman+node://ao01/system/web", "--output", "json"]);
    assert!(ok.status.success(), "{}", err(&ok));
    assert_eq!(json_of(&ok)["allowed"], true);
    let no = e.run("ao02", &["verify", "start", "--container", "podman+node://ao02/system/web", "--output", "json"]);
    assert_eq!(no.status.code(), Some(1));
    assert!(json_of(&no)["reason"].as_str().unwrap().contains("ao01"), "{}", String::from_utf8_lossy(&no.stdout));
    // ao01 fencing: nowhere, not even there
    vvft_failover::change_at(&e.state(), "test", "ao03", &|| "2026-12-06T12:00:01Z".into(), &mut |s| vvft_failover::decide::begin_fence(s, "ao01", "ao03", "a1", "now", &Default::default())).unwrap();
    assert_eq!(e.run("ao01", &["verify", "start", "--container", "podman+node://ao01/system/web"]).status.code(), Some(1));
    assert_eq!(json_of(&e.run("ao02", &["list", "failovers", "--output", "json"]))["failovers"][0]["state"], "unfenced");
}
