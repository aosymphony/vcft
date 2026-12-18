//! THE REAL PODMAN — with AO_VCFT_LIVE=1 and a store of the test's own
//! (CONTAINERS_STORAGE_CONF and CONTAINERS_CONF set: the operator's images,
//! containers and volumes are never touched; without them the test says so
//! and does nothing): a tiny alpine container through its whole life —
//! pulled by its digest, created, started, a command inside, paused,
//! resumed, a commit snapshot taken and reverted, stopped, deleted; a
//! volume and a network made and deleted. Everything it made is removed.

use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const IMAGE: &str = "docker.io/library/alpine:latest";

fn live() -> bool {
    if std::env::var("AO_VCFT_LIVE").as_deref() != Ok("1") {
        eprintln!("AO_VCFT_LIVE is not 1: the real podman is not used");
        return false;
    }
    if std::env::var("CONTAINERS_STORAGE_CONF").is_err() || std::env::var("CONTAINERS_CONF").is_err() {
        eprintln!("CONTAINERS_STORAGE_CONF and CONTAINERS_CONF must name a store of the test's own: nothing is done");
        return false;
    }
    true
}

struct Estate(tempfile::TempDir);

impl Estate {
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.0.path().join("home"))
            .env("AO_DATA", self.0.path().join("data"))
            .env("AO_USERS_FILE", self.0.path().join("no-accounts.toml"))
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(&a);
        assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap_or(serde_json::Value::Null)
    }
}

#[test]
fn a_container_through_its_whole_life() {
    if !live() {
        return;
    }
    let e = Estate(tempfile::tempdir().unwrap());
    let ctr = format!("vcft-live-{}", std::process::id());
    let t = format!("podman:///user/{ctr}");
    let vol = format!("{ctr}-vol");
    let net = format!("{ctr}-net");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let p = e.ok(&["pull", "image", "--source", IMAGE]);
        assert!(p["digest"].as_str().is_some_and(|d| d.starts_with("sha256:")), "{p}");
        e.ok(&["create", "volume", "--volume", &vol]);
        e.ok(&["create", "network", "--network", &net]);
        let c = e.ok(&["run", "container", "--container", &t, "--image", IMAGE, "--volume", &format!("{vol}:/data"), "--memory", "256MiB"]);
        assert_eq!(c["state"], "running", "{c}");
        let o = e.run(&["exec", "container", "--container", &t, "--command", "echo snap > /marker && cat /etc/alpine-release"]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        e.ok(&["pause", "container", "--container", &t]);
        assert_eq!(e.ok(&["status", "container", "--container", &t])["state"], "paused");
        e.ok(&["resume", "container", "--container", &t]);
        e.ok(&["create", "snapshot", "--container", &t, "--name", "s1"]);
        let o = e.run(&["exec", "container", "--container", &t, "--command", "rm /marker"]);
        assert!(o.status.success());
        let r = e.ok(&["revert", "snapshot", "--container", &t, "--name", "s1"]);
        assert_eq!(r["state"], "running", "{r}");
        let o = e.run(&["exec", "container", "--container", &t, "--command", "cat /marker"]);
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "snap", "the snapshot's file is back");
        let s = e.ok(&["list", "snapshots", "--container", &t]);
        assert_eq!(s["snapshots"][0]["name"], "s1", "{s}");
        e.ok(&["stop", "container", "--container", &t, "--timeout", "1"]);
        e.ok(&["delete", "snapshot", "--container", &t, "--name", "s1"]);
        e.ok(&["delete", "container", "--container", &t]);
    }));
    // whatever happened, what the test made goes
    let _ = e.run(&["delete", "container", "--container", &t, "--force", "true"]);
    let _ = e.run(&["delete", "network", "--network", &net, "--force", "true"]);
    let _ = e.run(&["delete", "volume", "--volume", &vol, "--force", "true"]);
    let _ = Command::new("podman").args(["rmi", "--force", &format!("localhost/vcft-snapshot/{ctr}:s1"), &format!("localhost/vcft/{ctr}:reverted-s1")]).output();
    if let Err(p) = result {
        std::panic::resume_unwind(p);
    }
}
