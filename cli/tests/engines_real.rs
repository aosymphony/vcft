//! THE REAL ENGINES BESIDE PODMAN — with AO_VCFT_LIVE_ENGINES naming the
//! directories of their programs (`:`-separated; it becomes
//! vcft.engines.path), each engine found there is driven through `aoex
//! vcft` itself: registered, verified, its containers listed, one started,
//! asked for its state and output, a command run in it, stopped. An engine
//! whose program is not there is said and left out; without the variable
//! nothing is done. The test only touches what it made: a container
//! `vcft-live-<pid>` (containerd), an instance of the same name (Apptainer;
//! AO_VCFT_LIVE_SIF names the image), a module of the same name (wasmtime,
//! WasmEdge), a
//! root filesystem and a podman-hpc container of the same name (Enroot,
//! podman-hpc), the SIF and the squashfs converted from alpine:3.20.
//!
//! containerd is the caller's rootless one (XDG_RUNTIME_DIR as its
//! RootlessKit was started with); the image `docker.io/library/alpine:3.20`
//! must be in its store (the test pulls nothing).

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

fn dirs() -> Option<Vec<PathBuf>> {
    match std::env::var("AO_VCFT_LIVE_ENGINES") {
        Ok(v) if !v.trim().is_empty() => Some(v.split(':').map(PathBuf::from).collect()),
        _ => {
            eprintln!("AO_VCFT_LIVE_ENGINES is not set: the real engines are not used");
            None
        }
    }
}

fn program(name: &str) -> Option<PathBuf> {
    let found = dirs()?.into_iter().map(|d| d.join(name)).find(|p| p.is_file());
    if found.is_none() {
        eprintln!("no {name} in AO_VCFT_LIVE_ENGINES: this engine is not tested live");
    }
    found
}

struct Estate(tempfile::TempDir);

impl Estate {
    fn new() -> Estate {
        Estate(tempfile::tempdir().unwrap())
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.0.path().join("home"))
            .env("AO_DATA", self.0.path().join("data"))
            .env("AO_USERS_FILE", self.0.path().join("no-accounts.toml"))
            .env("AO_VCFT_ENGINES_PATH", std::env::var("AO_VCFT_LIVE_ENGINES").unwrap_or_default())
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .output()
            .unwrap()
    }
    /// as `run`, with one more variable of the command's environment
    fn run_with(&self, args: &[&str], var: (&str, &str)) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.0.path().join("home"))
            .env("AO_DATA", self.0.path().join("data"))
            .env("AO_USERS_FILE", self.0.path().join("no-accounts.toml"))
            .env(var.0, var.1)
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
    /// Refused or failed: exit 1, the words on stderr.
    fn no(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stderr).into_owned()
    }
    fn state(&self, uri: &str) -> String {
        self.ok(&["status", "container", "--container", uri])["state"].as_str().unwrap_or("").to_string()
    }
    fn listed(&self, engine: &str, name: &str) -> Option<serde_json::Value> {
        self.ok(&["list", "containers", "--platform", engine])["containers"].as_array().and_then(|a| a.iter().find(|c| c["name"] == name).cloned())
    }
}

fn name() -> String {
    format!("vcft-live-{}", std::process::id())
}

// tests: list containers, show container, status container, start container, stop container, restart container, logs container, exec container, verify engine
#[test]
fn containerd_rootless_through_nerdctl() {
    let Some(nerdctl) = program("nerdctl") else { return };
    let e = Estate::new();
    let engine = "containerd:///user";
    let v = e.ok(&["verify", "engine", "--engine", engine]);
    assert!(v["version"].as_str().unwrap_or("").starts_with("containerd v"), "{v}");
    let n = name();
    let uri = format!("{engine}/{n}");
    // the test's own container, made with the engine's tool (create is not vcft's on this engine)
    let made = Command::new(&nerdctl).args(["create", "--name", &n, "--net", "none", "docker.io/library/alpine:3.20", "sh", "-c", "echo up-and-running; exec sleep 600"]).output().unwrap();
    assert!(made.status.success(), "nerdctl create: {}", String::from_utf8_lossy(&made.stderr));
    let run = || {
        let row = e.listed(engine, &n).expect("listed");
        assert_eq!((row["state"].as_str(), row["image"].as_str(), row["uri"].as_str()), (Some("created"), Some("docker.io/library/alpine:3.20"), Some(uri.as_str())));
        let dry = e.ok(&["start", "container", "--container", &uri, "--dry-run", "true"]);
        assert!(dry["would_run"][0].as_str().unwrap_or("").ends_with(&format!("nerdctl start {n}")), "{dry}");
        assert_eq!(e.state(&uri), "created", "a dry run changes nothing");
        assert_eq!(e.ok(&["start", "container", "--container", &uri])["state"], "running");
        assert_eq!(e.ok(&["start", "container", "--container", &uri])["detail"], "nothing to do");
        assert_eq!(e.ok(&["show", "container", "--container", &uri])["running"], true);
        assert_eq!(e.ok(&["logs", "container", "--container", &uri])["lines"][0], "up-and-running");
        let x = e.run(&["exec", "container", "--container", &uri, "--command", "cat /etc/alpine-release"]);
        assert!(x.status.success() && String::from_utf8_lossy(&x.stdout).starts_with("3.20"), "{}", String::from_utf8_lossy(&x.stderr));
        assert_eq!(e.ok(&["restart", "container", "--container", &uri, "--timeout", "1"])["state"], "running");
        assert_eq!(e.ok(&["stop", "container", "--container", &uri, "--timeout", "1"])["state"], "exited");
        assert!(e.no(&["exec", "container", "--container", &uri, "--command", "id"]).contains("needs it running"));
        assert!(e.no(&["pause", "container", "--container", &uri]).contains("VCFT1029E"));
        assert!(e.no(&["status", "container", "--container", &format!("{engine}/nosuch-{n}")]).contains("VCFT1013E"));
        // the acts are in vcft's events
        let ev = e.ok(&["list", "events", "--engine", &uri]);
        assert!(ev["events"].as_array().is_some_and(|a| a.iter().any(|x| x["command"] == "stop container" && x["outcome"] == "ok")), "{ev}");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    let _ = Command::new(&nerdctl).args(["rm", "--force", &n]).output();
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

// tests: list containers, list pods, verify engine
#[test]
fn the_cri_of_rootless_containerd_through_crictl() {
    if program("crictl").is_none() || program("nerdctl").is_none() {
        return;
    }
    let e = Estate::new();
    let engine = "containerd+cri:///user";
    let v = e.ok(&["verify", "engine", "--engine", engine]);
    assert!(v["version"].as_str().unwrap_or("").contains("CRI v1"), "{v}");
    // a rootless CRI holds no kubelet's pods here: the lists are the CRI's own, empty, answers
    assert!(e.ok(&["list", "pods", "--engine", engine])["unreached"].as_array().is_some_and(|u| u.is_empty()));
    let l = e.ok(&["list", "containers", "--platform", engine]);
    assert!(l["unreached"].as_array().is_some_and(|u| u.is_empty()) && l["containers"].is_array(), "{l}");
}

// tests: list containers, status container, start container, stop container, restart container, logs container, exec container, verify engine
#[test]
fn apptainer_instances() {
    if program("apptainer").is_none() {
        return;
    }
    let Ok(sif) = std::env::var("AO_VCFT_LIVE_SIF") else {
        eprintln!("AO_VCFT_LIVE_SIF names no image: Apptainer is not tested live");
        return;
    };
    let e = Estate::new();
    let engine = "apptainer:///user";
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("apptainer "));
    let n = name();
    let uri = format!("{engine}/{n}");
    assert!(e.no(&["start", "container", "--container", &uri]).contains("?image="), "an instance that does not run needs its image");
    let run = || {
        let started = e.ok(&["start", "container", "--container", &format!("{uri}?image={sif}")]);
        assert_eq!((started["state_before"].as_str(), started["state"].as_str(), started["target"].as_str()), (Some("absent"), Some("running"), Some(uri.as_str())));
        assert_eq!(e.listed(engine, &n).expect("listed")["image"], sif.as_str());
        let x = e.run(&["exec", "container", "--container", &uri, "--command", "echo inside-$((6*7))"]);
        assert_eq!(String::from_utf8_lossy(&x.stdout).trim(), "inside-42", "{}", String::from_utf8_lossy(&x.stderr));
        assert!(e.ok(&["logs", "container", "--container", &uri])["lines"].is_array());
        assert_eq!(e.ok(&["restart", "container", "--container", &uri])["state"], "running");
        assert_eq!(e.ok(&["stop", "container", "--container", &uri])["state"], "absent");
        assert!(e.listed(engine, &n).is_none(), "a stopped instance is gone");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    if e.listed(engine, &n).is_some() {
        let _ = e.run(&["stop", "container", "--container", &uri]);
    }
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

// tests: list containers, status container, start container, stop container, restart container, logs container, exec container, verify engine
#[test]
fn wasm_modules_under_wasmtime() {
    if program("wasmtime").is_none() {
        return;
    }
    let e = Estate::new();
    let engine = "wasm:///user";
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("wasmtime "));
    let n = name();
    let uri = format!("{engine}/{n}");
    let module = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wasm/sleeper.wat");
    assert!(e.no(&["start", "container", "--container", &uri]).contains("?module="));
    let run = || {
        assert_eq!(e.ok(&["start", "container", "--container", &format!("{uri}?module={module}")])["state"], "running");
        let row = e.listed(engine, &n).expect("listed");
        assert_eq!((row["state"].as_str(), row["image"].as_str()), (Some("running"), Some(module)));
        let pid = row["pid"].as_u64().unwrap_or(0);
        assert!(pid > 0 && std::path::Path::new(&format!("/proc/{pid}")).exists());
        // the module says hello, then sleeps
        let mut lines = serde_json::Value::Null;
        for _ in 0..50 {
            lines = e.ok(&["logs", "container", "--container", &uri])["lines"].clone();
            if lines.as_array().is_some_and(|l| !l.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(lines[0], "hello from a wasm module");
        assert!(e.no(&["exec", "container", "--container", &uri, "--command", "id"]).contains("no shell"));
        assert_eq!(e.ok(&["stop", "container", "--container", &uri])["state"], "exited");
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "that very process ended");
        assert_eq!(e.ok(&["restart", "container", "--container", &uri])["state"], "running");
        assert_ne!(e.listed(engine, &n).expect("listed")["pid"].as_u64(), Some(pid));
        assert_eq!(e.ok(&["stop", "container", "--container", &uri])["state"], "exited");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    if e.listed(engine, &n).is_some_and(|r| r["state"] == "running") {
        let _ = e.run(&["stop", "container", "--container", &uri]);
    }
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

/// WasmEdge runs binary modules only: sleeper.wasm is sleeper.wat assembled
/// (`wasm-tools parse sleeper.wat -o sleeper.wasm`).
// tests: list containers, status container, start container, stop container, restart container, logs container, exec container, verify engine
#[test]
fn wasm_modules_under_wasmedge() {
    if program("wasmedge").is_none() {
        return;
    }
    let e = Estate::new();
    let engine = "wasmedge:///user";
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("wasmedge "));
    let n = name();
    let uri = format!("{engine}/{n}");
    let module = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wasm/sleeper.wasm");
    assert!(e.no(&["start", "container", "--container", &uri]).contains("?module="));
    let run = || {
        assert_eq!(e.ok(&["start", "container", "--container", &format!("{uri}?module={module}")])["state"], "running");
        let row = e.listed(engine, &n).expect("listed");
        assert_eq!((row["state"].as_str(), row["image"].as_str()), (Some("running"), Some(module)));
        let pid = row["pid"].as_u64().unwrap_or(0);
        assert!(pid > 0 && std::path::Path::new(&format!("/proc/{pid}")).exists());
        // the module says hello, then sleeps
        let mut lines = serde_json::Value::Null;
        for _ in 0..50 {
            lines = e.ok(&["logs", "container", "--container", &uri])["lines"].clone();
            if lines.as_array().is_some_and(|l| !l.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(lines[0], "hello from a wasm module");
        assert!(e.no(&["exec", "container", "--container", &uri, "--command", "id"]).contains("no shell"));
        assert_eq!(e.ok(&["stop", "container", "--container", &uri])["state"], "exited");
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "that very process ended");
        assert_eq!(e.ok(&["restart", "container", "--container", &uri])["state"], "running");
        assert_ne!(e.listed(engine, &n).expect("listed")["pid"].as_u64(), Some(pid));
        assert_eq!(e.ok(&["stop", "container", "--container", &uri])["state"], "exited");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    if e.listed(engine, &n).is_some_and(|r| r["state"] == "running") {
        let _ = e.run(&["stop", "container", "--container", &uri]);
    }
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

// tests: list containers, verify engine, start container
#[test]
fn systemd_nspawn_through_machinectl() {
    if dirs().is_none() {
        return;
    }
    if !std::path::Path::new("/usr/bin/machinectl").is_file() {
        eprintln!("no machinectl here: systemd-nspawn is not tested live");
        return;
    }
    let e = Estate::new();
    let engine = "nspawn:///system";
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("systemd-machined, systemd "));
    // what machined holds: every row a container (the registered VMs are vvft's)
    let l = e.ok(&["list", "containers", "--platform", engine]);
    assert!(l["unreached"].as_array().is_some_and(|u| u.is_empty()), "{l}");
    assert!(l["containers"].as_array().is_some_and(|a| a.iter().all(|c| !c["name"].as_str().unwrap_or("").starts_with("qemu-"))), "{l}");
    assert!(e.no(&["start", "container", "--container", &format!("{engine}/nosuch-{}", name())]).contains("VCFT1013E"));
}

// tests: list engines, add engine, probe engine, start container
#[test]
fn declared_and_absent_engines_answer_what_they_are() {
    if dirs().is_none() {
        return;
    }
    let e = Estate::new();
    for u in ["openvz://node1", "wasm:///user"] {
        e.ok(&["add", "engine", "--engine", u]);
    }
    let rows = e.ok(&["list", "engines"]);
    let by = |u: &str| rows["engines"].as_array().and_then(|a| a.iter().find(|r| r["uri"] == u).cloned()).unwrap_or_default();
    assert_eq!(by("openvz://node1")["state"], "declared");
    assert!(by("openvz://node1")["reason"].as_str().unwrap_or("").contains("Enterprise edition"));
    assert!(e.no(&["start", "container", "--container", "openvz://node1/job1"]).contains("declared only"));
    assert!(e.no(&["add", "engine", "--engine", "nspawn:///elsewhere"]).contains("VCFT1014E"));
}

const ALPINE: &str = "podman:///user/image/docker.io/library/alpine:3.20";

fn tool(p: &std::path::Path, args: &[&str]) -> Output {
    let o = Command::new(p).args(args).output().unwrap();
    assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    o
}

// tests: convert image, verify engine, list containers, exec container, stop container, delete container
/// An image becomes Enroot's squashfs, its root filesystem is listed at
/// rest and with a container on it, a command runs in that one, and it is
/// deleted when nothing runs on it.
#[test]
fn enroot_lists_what_runs_and_deletes_what_rests() {
    let Some(enroot) = program("enroot") else { return };
    let (e, n, engine) = (Estate::new(), name(), "enroot:///user");
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("enroot "));
    let file = e.0.path().join("a.sqsh").display().to_string();
    let plan = e.ok(&["convert", "image", "--image", ALPINE, "--format", "enroot", "--archive", &file, "--dry-run", "true"]);
    assert!(plan.to_string().contains("import --output") && !std::path::Path::new(&file).exists(), "{plan}");
    assert!(e.ok(&["convert", "image", "--image", ALPINE, "--format", "enroot", "--archive", &file])["bytes"].as_u64() > Some(1 << 20));
    assert!(!std::path::Path::new(&format!("{file}.path")).exists());
    assert!(e.no(&["convert", "image", "--image", ALPINE, "--format", "enroot", "--archive", &file]).contains("already there"));
    tool(&enroot, &["create", "--name", &n, &file]);
    let uri = format!("{engine}/{n}");
    assert_eq!(e.state(&uri), "stopped");
    assert!(e.no(&["exec", "container", "--container", &uri, "--command", "id"]).contains("no process runs"));
    let mut job = Command::new(&enroot).args(["start", &n, "sleep", "60"]).spawn().unwrap();
    let up = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        e.state(&uri) == "running"
    });
    assert!(up, "the container runs on {n}");
    let o = e.run(&["exec", "container", "--container", &uri, "--command", "cat /etc/alpine-release"]);
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("3.20"), "{o:?}");
    assert!(e.no(&["stop", "container", "--container", &uri]).contains("process of its job"));
    assert!(e.no(&["logs", "container", "--container", &uri]).contains("output of its job"));
    assert!(e.no(&["delete", "container", "--container", &uri, "--force", "true"]).contains("running processes"));
    let _ = job.kill();
    let _ = job.wait();
    let rests = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        e.state(&uri) == "stopped"
    });
    assert!(rests, "nothing runs on {n} any more");
    e.ok(&["delete", "container", "--container", &uri]);
    assert!(e.listed(engine, &n).is_none());
}

// tests: verify engine, list containers, start container, stop container, restart container, logs container, exec container, delete container
#[test]
fn podman_hpc_s_containers_are_powered_read_and_deleted() {
    let Some(hpc) = program("podman-hpc") else { return };
    let (e, n, engine) = (Estate::new(), name(), "podman-hpc:///user");
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("Podman-HPC "));
    tool(&hpc, &["run", "-d", "--name", &n, "docker.io/library/alpine:3.20", "sh", "-c", "echo out; echo err >&2; exec sleep 300"]);
    let uri = format!("{engine}/{n}");
    assert_eq!(e.state(&uri), "running");
    let o = e.run(&["logs", "container", "--container", &uri]);
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success() && t.contains("out") && t.contains("err"), "{o:?}");
    let o = e.run(&["exec", "container", "--container", &uri, "--command", "cat /etc/alpine-release"]);
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("3.20"), "{o:?}");
    assert!(e.no(&["delete", "container", "--container", &uri]).contains("stop it first"));
    e.ok(&["stop", "container", "--container", &uri, "--timeout", "1"]);
    assert_ne!(e.state(&uri), "running");
    e.ok(&["start", "container", "--container", &uri]);
    e.ok(&["restart", "container", "--container", &uri, "--timeout", "1"]);
    assert_eq!(e.state(&uri), "running");
    e.ok(&["delete", "container", "--container", &uri, "--force", "true"]);
    assert!(e.listed(engine, &n).is_none());
}

// tests: convert image
#[test]
fn an_image_becomes_a_sif_that_starts() {
    let Some(made) = program("apptainer").or_else(|| program("singularity")) else { return };
    let e = Estate::new();
    let file = e.0.path().join("a.sif").display().to_string();
    let v = e.ok(&["convert", "image", "--image", ALPINE, "--archive", &file]);
    assert_eq!((v["format"].as_str(), v["file"].as_str()), (Some("sif"), Some(file.as_str())));
    assert!(!std::path::Path::new(&format!("{file}.oci.tar")).exists(), "the archive between is gone");
    let o = tool(&made, &["exec", &file, "cat", "/etc/alpine-release"]);
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("3.20"));
}

// tests: verify engine, list containers, exec container, stop container, delete container
/// The images of ch-image's storage: listed, a session in a container of
/// one, deleted. CH_IMAGE_STORAGE names the storage, ALPINE_ROOT_TAR the
/// tarball of a root filesystem to import.
#[test]
fn charliecloud_s_images_are_listed_run_and_deleted() {
    let (Some(ch), Ok(tar)) = (program("ch-image"), std::env::var("ALPINE_ROOT_TAR")) else { return };
    let (e, n, engine) = (Estate::new(), name(), "charliecloud:///user");
    assert!(e.ok(&["verify", "engine", "--engine", engine])["version"].as_str().unwrap_or("").starts_with("Charliecloud "));
    let image = format!("tools/{n}:1");
    tool(&ch, &["import", &tar, &image]);
    let uri = format!("{engine}/{image}");
    assert_eq!(e.listed(engine, &image).expect("listed")["uri"], uri.as_str());
    let o = e.run(&["exec", "container", "--container", &uri, "--command", "cat /etc/alpine-release"]);
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("3.20"), "{o:?}");
    assert!(e.no(&["stop", "container", "--container", &uri]).contains("process of its job"));
    assert!(e.no(&["delete", "container", "--container", &format!("{engine}/tools/none:1")]).contains("VCFT1013E"));
    e.ok(&["delete", "container", "--container", &uri]);
    assert!(e.listed(engine, &image).is_none());
}

// tests: verify engine, list containers, list images, status container, start container, stop container, restart container, logs container, exec container
/// A REAL DOCKER ENGINE over its unix socket: AO_VCFT_LIVE_DOCKER names the
/// directory of the engine's docker.sock (it becomes XDG_RUNTIME_DIR of
/// `docker:///user`), AO_VCFT_LIVE_DOCKER_CLI the docker CLI that makes the
/// test's container (vcft does not create; `docker.io/library/alpine:3.20`
/// must be in the engine's store, the network `none`). The test touches only
/// the container `vcft-live-<pid>` and removes it.
#[test]
fn a_docker_engine_over_its_socket() {
    let (Ok(dir), Ok(cli)) = (std::env::var("AO_VCFT_LIVE_DOCKER"), std::env::var("AO_VCFT_LIVE_DOCKER_CLI")) else {
        eprintln!("AO_VCFT_LIVE_DOCKER / AO_VCFT_LIVE_DOCKER_CLI not set: no Docker Engine is used");
        return;
    };
    let sock = format!("unix://{dir}/docker.sock");
    let d = |args: &[&str]| Command::new(&cli).args(args).env("DOCKER_HOST", &sock).output().unwrap();
    let (e, n, engine) = (Estate::new(), name(), "docker:///user");
    let ok = |args: &[&str]| -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = e.run_with(&a, ("XDG_RUNTIME_DIR", &dir));
        assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap_or(serde_json::Value::Null)
    };
    let created = d(&["create", "--name", &n, "--network", "none", "docker.io/library/alpine:3.20", "sh", "-c", "echo hello from docker; exec sleep 600"]);
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
    let run = || {
        let v = ok(&["verify", "engine", "--engine", engine]);
        assert!(!v["version"].as_str().unwrap_or("").is_empty(), "{v}");
        let listed = |n: &str| ok(&["list", "containers", "--platform", engine])["containers"].as_array().and_then(|a| a.iter().find(|c| c["name"] == n).cloned());
        assert!(listed(&n).is_some(), "the created container is listed");
        let images = ok(&["list", "images", "--engine", engine]);
        assert!(images.to_string().contains("alpine"), "{images}");
        let uri = format!("{engine}/{n}");
        assert_eq!(ok(&["start", "container", "--container", &uri])["state"], "running");
        assert_eq!(listed(&n).expect("listed")["state"], "running");
        let mut lines = serde_json::Value::Null;
        for _ in 0..50 {
            lines = ok(&["logs", "container", "--container", &uri])["lines"].clone();
            if lines.as_array().is_some_and(|l| !l.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(lines[0], "hello from docker");
        let x = e.run_with(&["exec", "container", "--container", &uri, "--command", "echo inside-$((6*7))"], ("XDG_RUNTIME_DIR", &dir));
        assert_eq!(String::from_utf8_lossy(&x.stdout).trim(), "inside-42", "{}", String::from_utf8_lossy(&x.stderr));
        assert_eq!(ok(&["restart", "container", "--container", &uri])["state"], "running");
        assert_eq!(ok(&["stop", "container", "--container", &uri])["state"], "exited");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    let _ = d(&["rm", "-f", &n]);
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}
