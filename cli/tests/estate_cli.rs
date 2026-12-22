//! THE ESTATE THROUGH THE COMMAND — an estate store the test writes (vvft's
//! files: `nodes/<node>.yaml`, `node.key`) and the node's own registry
//! before it: `import platforms` moves the node's platforms and their
//! credentials into the estate's (a dry run writes nothing, a second run
//! skips, the same address reached from another node is a conflict),
//! `list platforms` names every node's own Podman, `list containers` names
//! a node that does not answer and a store that is not there (docs/md/
//! estate.md). No engine and no peer is asked: the peers' addresses answer
//! nothing.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

struct Estate {
    d: tempfile::TempDir,
}

impl Estate {
    fn new() -> Estate {
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join("store");
        std::fs::create_dir_all(store.join("nodes")).unwrap();
        for n in ["ao01", "ao02"] {
            std::fs::write(store.join("nodes").join(format!("{n}.yaml")), format!("node: {n}\napi: http://127.0.0.1:9\n")).unwrap();
        }
        let key = store.join("node.key");
        std::fs::write(&key, "0123456789abcdef0123456789abcdef0123").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        for p in ["home/config/vcft/credentials/incus", "data", "user"] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        Estate { d }
    }
    fn store(&self) -> PathBuf {
        self.d.path().join("store")
    }
    fn home(&self) -> PathBuf {
        self.d.path().join("home")
    }
    fn run_with(&self, args: &[&str], store: &Path) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.home())
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("AO_ESTATE_STORE", store)
            .env("AO_NODE", "ao01")
            .env("AO_VCFT_ESTATE_ACCOUNT", "aoadm")
            .env("AO_VCFT_ESTATE_TIMEOUT", "5")
            .env("AO_ESTM_COLLECT_SYSTEM_PODMAN", "socket")
            .env("PATH", "/usr/bin:/bin")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ESTATE_STORE")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .output()
            .unwrap()
    }
    fn run(&self, args: &[&str]) -> Output {
        self.run_with(args, &self.store())
    }
}

fn json(o: &Output) -> serde_json::Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

// tests: import platforms, list platforms
#[test]
fn a_nodes_own_registry_moves_into_the_estates_with_its_credentials() {
    let e = Estate::new();
    let cfg = e.home().join("config/vcft");
    std::fs::write(cfg.join("engines.yaml"), "engines:\n- uri: incus://127.0.0.1:19110\n  name: incus-lab\n- uri: podman:///system\n  name: system\n  labels:\n    class: infra\n- uri: kubernetes://kubevirt-lab:16443\n  name: kubevirt-lab\n").unwrap();
    std::fs::write(cfg.join("credentials/kubernetes_kubevirt-lab_16443.env"), "TOKEN=x\n").unwrap();
    std::fs::write(cfg.join("credentials/incus/client.crt"), "cert\n").unwrap();
    // a dry run says what it would do and writes nothing
    let o = e.run(&["import", "platforms", "--dry-run", "true", "--output", "json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v = json(&o);
    assert_eq!(v["written"].as_array().unwrap().len(), 3);
    assert!(!e.store().join("estm/platforms.yaml").exists());
    assert!(v["copied"].as_array().unwrap().len() >= 2);
    // the import
    let v = json(&e.run(&["import", "platforms", "--output", "json"]));
    let by: std::collections::BTreeMap<String, serde_json::Value> = v["written"].as_array().unwrap().iter().map(|w| (w["from"].as_str().unwrap().to_string(), w.clone())).collect();
    assert_eq!(by["podman:///system"]["uri"], "podman+node://ao01/system", "the node's own rootful Podman, by its labels");
    assert_eq!(by["incus://127.0.0.1:19110"]["reach"], "ao01", "a lab on this node's loopback is reached from this node");
    assert_eq!(by["kubernetes://kubevirt-lab:16443"]["reach"], "");
    use std::os::unix::fs::PermissionsExt;
    let cred = e.store().join("vcft/credentials/kubernetes_kubevirt-lab_16443.env");
    assert_eq!(std::fs::metadata(&cred).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(e.store().join("vcft/credentials/incus/client.crt").is_file());
    // again: nothing new
    let v = json(&e.run(&["import", "platforms", "--output", "json"]));
    assert_eq!(v["written"].as_array().unwrap().len(), 0);
    assert_eq!(v["skipped"].as_array().unwrap().len(), 3);
    // the same address reached from another node: a conflict, nothing written
    let o = e.run(&["import", "platforms", "--reach", "ao02", "--output", "json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(json(&o)["conflicts"].as_array().unwrap().len(), 2);
    // another node's files are that node's
    assert_eq!(e.run(&["import", "platforms", "--target", "ao02"]).status.code(), Some(2));
    // the estate's registry: every node's own Podman, the imported ones
    let v = json(&e.run(&["list", "platforms", "--output", "json"]));
    let uris: Vec<&str> = v["platforms"].as_array().unwrap().iter().map(|p| p["uri"].as_str().unwrap()).collect();
    for u in ["podman+node://ao01/system", "podman+node://ao01/user?account=aoadm", "podman+node://ao02/system", "podman+node://ao02/user?account=aoadm", "incus://127.0.0.1:19110", "kubernetes://kubevirt-lab:16443"] {
        assert!(uris.contains(&u), "{u}: {uris:?}");
    }
    let sys = v["platforms"].as_array().unwrap().iter().find(|p| p["uri"] == "podman+node://ao01/system").unwrap();
    assert_eq!((sys["class"].as_str(), sys["auto"].as_bool()), (Some("infra"), Some(false)), "registered with its labels");
}

// tests: list containers
#[test]
fn a_node_that_does_not_answer_is_named_and_a_store_not_there_is_said() {
    let e = Estate::new();
    // ao02's platforms are asked of ao02, which does not answer: named, never left out
    let o = e.run(&["list", "containers", "--platform", "podman+node://ao02/system", "--output", "json"]);
    assert_eq!(o.status.code(), Some(1), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("VCFT1079E"), "{}", String::from_utf8_lossy(&o.stderr));
    // a session on another node is not handed over
    let o = e.run(&["exec", "container", "--container", "podman+node://ao02/system/keycloak-pg", "--command", "id"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("VCFT1078E"));
    // the estate store not mounted: said, nothing started on the local disk
    let gone = e.d.path().join("not-mounted");
    let o = e.run_with(&["list", "platforms"], &gone);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("is not there"));
    assert!(!gone.exists());
}

// tests: list platforms
/// Without the setting the node's own tree `$AO_DATA/estate` is the estate
/// store before a shared file system's directory, and it is read with that
/// directory gone.
#[test]
fn the_nodes_own_estate_tree_is_the_store_before_a_shared_filesystems() {
    let e = Estate::new();
    let data = e.d.path().join("data");
    let (own, shared) = (data.join("estate"), data.join("cephfs/estate"));
    for (dir, nodes) in [(&own, ["ao01", "ao02"]), (&shared, ["ao08", "ao09"])] {
        std::fs::create_dir_all(dir.join("nodes")).unwrap();
        for n in nodes {
            std::fs::write(dir.join("nodes").join(format!("{n}.yaml")), format!("node: {n}\napi: http://127.0.0.1:9\n")).unwrap();
        }
        std::fs::copy(e.store().join("node.key"), dir.join("node.key")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join("node.key"), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let bare = || {
        Command::new(BIN)
            .args(["list", "platforms", "--output", "json"])
            .env("AO_HOME", e.home())
            .env("AO_DATA", &data)
            .env("HOME", e.d.path().join("user"))
            .env("AO_USERS_FILE", e.d.path().join("no-accounts.toml"))
            .env("AO_NODE", "ao01")
            .env("AO_VCFT_ESTATE_ACCOUNT", "aoadm")
            .env("AO_VCFT_ESTATE_TIMEOUT", "5")
            .env("AO_ESTM_COLLECT_SYSTEM_PODMAN", "socket")
            .env("PATH", "/usr/bin:/bin")
            .env_remove("AO_SESSION")
            .env_remove("AO_ESTATE_STORE")
            .env_remove("AO_ESTM_ESTATE_STORE")
            .env_remove("AO_VCFT_ESTATE_STORE")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .output()
            .unwrap()
    };
    let o = bare();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{out}{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.contains("ao02") && !out.contains("ao09"), "the nodes of the own tree, not the shared directory's: {out}");
    // the shared file system gone: the same answer
    std::fs::remove_dir_all(data.join("cephfs")).unwrap();
    let o = bare();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("ao02"), "{}", String::from_utf8_lossy(&o.stderr));
}

// tests: list platforms, add engine, remove platform
#[test]
fn the_registry_vcft_kept_before_is_read_until_imported_and_each_row_says_its_engine_type() {
    let e = Estate::new();
    std::fs::create_dir_all(e.store().join("vcft")).unwrap();
    std::fs::write(e.store().join("vcft/platforms.yaml"), "# THE CONTAINER ENGINES vcft manages\nengines:\n- uri: kubernetes://kind-lab:16443\n  name: kind-lab\n  labels:\n    class: test\n    lab: anna\n  added: 2026-11-01T10:00:00Z\n  by: aoadm\n").unwrap();
    let o = e.run(&["list", "platforms", "--output", "json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(err.contains("VCFT1094W") && err.contains("aoex estm import registry --from vcft"), "{err}");
    assert!(json(&o)["platforms"].as_array().unwrap().iter().any(|p| p["uri"] == "kubernetes://kind-lab:16443"));
    assert!(!e.store().join("estm/platforms.yaml").exists(), "a read writes nothing");
    // the first change carries the old row over; each row carries its engine type
    let o = e.run(&["add", "engine", "--engine", "docker://dk1.example.internal:2376", "--name", "dk1"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let reg = std::fs::read_to_string(e.store().join("estm/platforms.yaml")).unwrap();
    let r: serde_yaml::Value = serde_yaml::from_str(&reg).unwrap();
    let row = |uri: &str| r["platforms"].as_sequence().unwrap().iter().find(|p| p["uri"] == uri).cloned().unwrap_or_else(|| panic!("{uri}: {reg}"));
    assert_eq!((row("kubernetes://kind-lab:16443")["engine"].as_str(), row("kubernetes://kind-lab:16443")["kind"].as_str()), (Some("orchestrator"), Some("container")));
    assert_eq!(row("docker://dk1.example.internal:2376")["engine"], "oci");
    assert_eq!(row("kubernetes://kind-lab:16443")["labels"]["lab"], "anna");
    assert_eq!(r["imported"]["vcft"]["how"], "first change");
    let o = e.run(&["list", "platforms"]);
    assert!(!String::from_utf8_lossy(&o.stderr).contains("VCFT1094W"));
}
