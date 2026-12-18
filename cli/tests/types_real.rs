//! THE REAL ENGINES of the sandboxed and WebAssembly types — with
//! AO_VCFT_LIVE=1 and their programs in AO_VCFT_ENGINES_PATH (runsc,
//! firecracker, wasmedge, spin; an engine whose program is not there is
//! said and left out). AO_HOME and AO_DATA are the test's own; everything
//! it starts it ends.
//!
//! * WasmEdge: a WASI module (tests/fixtures/hello.wasm: it writes a line
//!   and waits) run, listed, its output read, stopped, started again;
//! * Firecracker: a Firecracker process of the test's own — its microVM
//!   listed as created, the acts Firecracker has not refused;
//! * Spin: the application AO_VCFT_SPIN_APP names (a directory with a
//!   spin.toml) run on 127.0.0.1:AO_VCFT_SPIN_PORT, listed with its
//!   address, stopped;
//! * gVisor: a sandbox of the image AO_VCFT_GVISOR_IMAGE (one the caller's
//!   rootless Podman holds) run with runsc, a command in it answered by
//!   gVisor's kernel, stopped, started, removed.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const MODULE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hello.wasm");

fn live() -> bool {
    if std::env::var("AO_VCFT_LIVE").as_deref() != Ok("1") {
        eprintln!("AO_VCFT_LIVE is not 1: the real engines are not used");
        return false;
    }
    true
}

/// A program of AO_VCFT_ENGINES_PATH (`None`: not there — said).
fn tool(name: &str) -> Option<PathBuf> {
    let found = std::env::var("AO_VCFT_ENGINES_PATH").unwrap_or_default().split(':').map(|d| PathBuf::from(d).join(name)).find(|p| p.is_file());
    if found.is_none() {
        eprintln!("{name} is not in AO_VCFT_ENGINES_PATH: its engine is left out");
    }
    found
}

struct Estate(tempfile::TempDir);

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

impl Estate {
    fn new() -> Self {
        Estate(tempfile::tempdir().unwrap())
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN).args(args).env("AO_HOME", self.0.path().join("home")).env("AO_DATA", self.0.path().join("data")).env("AO_USERS_FILE", self.0.path().join("no-accounts.toml")).env_remove("AO_SESSION").env_remove("AO_VCFT_ENGINE_DEFAULT").env_remove("AO_VCFT_ENGINES_FILE").output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        text(&o)
    }
    fn refused(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(!o.status.success(), "{args:?} went through: {}", text(&o));
        text(&o)
    }
    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(&a);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", text(&o)))
    }
    fn state(&self, target: &str) -> String {
        self.json(&["status", "container", "--container", target])["state"].as_str().unwrap_or("").to_string()
    }
}

// tests: verify engine, start container, list containers, logs container, stop container, status container, restart container
#[test]
fn a_wasm_module_runs_on_the_real_wasmedge() {
    if !live() || tool("wasmedge").is_none() {
        return;
    }
    let e = Estate::new();
    assert!(e.ok(&["verify", "engine", "--engine", "wasmedge:///user"]).contains("wasmedge version"));
    assert!(e.ok(&["start", "container", "--container", &format!("wasmedge:///user/hello?module={MODULE}")]).contains("absent → running"));
    let l = e.json(&["list", "containers", "--platform", "wasmedge:///user"]);
    assert_eq!((l["containers"][0]["name"].as_str(), l["containers"][0]["state"].as_str(), l["containers"][0]["type"].as_str()), (Some("hello"), Some("running"), Some("wasm")));
    let mut log = String::new();
    for _ in 0..50 {
        log = e.ok(&["logs", "container", "--container", "wasmedge:///user/hello"]);
        if !log.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(log, "hello from wasmedge\n");
    assert!(e.refused(&["exec", "container", "--container", "wasmedge:///user/hello", "--command", "sh", "--tty", "false"]).contains("no shell"));
    assert!(e.ok(&["restart", "container", "--container", "wasmedge:///user/hello"]).contains("running → running"));
    assert!(e.ok(&["stop", "container", "--container", "wasmedge:///user/hello"]).contains("running → exited"));
    assert_eq!(e.state("wasmedge:///user/hello"), "exited");
    assert!(e.ok(&["start", "container", "--container", "wasmedge:///user/hello"]).contains("exited → running"), "the recorded module again");
    e.ok(&["stop", "container", "--container", "wasmedge:///user/hello"]);
}

// tests: verify engine, list containers, show container, restart container, exec container, logs container
#[test]
fn a_firecracker_process_is_a_microvm_behind_its_socket() {
    let Some(fc) = tool("firecracker").filter(|_| live()) else { return };
    let e = Estate::new();
    let dir = e.0.path().join("fc");
    std::fs::create_dir_all(&dir).unwrap();
    let mut vmm = Command::new(fc).args(["--api-sock", dir.join("t1.socket").to_str().unwrap(), "--id", "t1"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let engine = format!("firecracker:///user?sockets={}", dir.display());
    let check = || {
        for _ in 0..50 {
            if dir.join("t1.socket").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(e.ok(&["add", "platform", "--platform", &engine, "--name", "fc"]).contains("Firecracker"));
        assert!(e.ok(&["verify", "engine", "--engine", &engine]).contains("1 socket under"));
        let l = e.json(&["list", "containers", "--platform", &engine]);
        let c = &l["containers"][0];
        assert_eq!((c["name"].as_str(), c["kind"].as_str(), c["state"].as_str(), c["type"].as_str()), (Some("t1"), Some("microvm"), Some("created"), Some("sandboxed")));
        let target = format!("{engine}/t1");
        assert!(e.ok(&["show", "container", "--container", &target]).contains("Not started"));
        // not configured: Firecracker itself refuses the start, and its words are passed on
        assert!(e.refused(&["start", "container", "--container", &target]).contains("without kernel configuration"), "no kernel was configured");
        assert!(e.refused(&["restart", "container", "--container", &target]).contains("no restart"));
        assert!(e.refused(&["exec", "container", "--container", &target, "--command", "true", "--tty", "false"]).contains("needs it running"));
        assert!(e.refused(&["logs", "container", "--container", &target]).contains("--log-path"));
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check));
    let _ = vmm.kill();
    let _ = vmm.wait();
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
    // the process is gone, its socket stays: listed as ended
    assert_eq!(e.state(&format!("{engine}/t1")), "exited");
}

// tests: start container, list containers, stop container
#[test]
fn a_spin_application_runs_and_answers() {
    if !live() || tool("spin").is_none() {
        return;
    }
    let Ok(app) = std::env::var("AO_VCFT_SPIN_APP") else {
        eprintln!("AO_VCFT_SPIN_APP names no application: Spin is left out");
        return;
    };
    let port = std::env::var("AO_VCFT_SPIN_PORT").unwrap_or_else(|_| "3119".into());
    let e = Estate::new();
    assert!(e.ok(&["verify", "engine", "--engine", "spin:///user"]).contains("spin "));
    assert!(e.ok(&["start", "container", "--container", &format!("spin:///user/app?from={app}&listen=127.0.0.1:{port}")]).contains("absent → running"));
    let l = e.json(&["list", "containers", "--platform", "spin:///user"]);
    assert_eq!(l["containers"][0]["addresses"][0], format!("127.0.0.1:{port}"));
    let mut served = false;
    for _ in 0..100 {
        if std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_ok() {
            served = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let stopped = e.ok(&["stop", "container", "--container", "spin:///user/app"]);
    assert!(served, "the application listens on its address");
    assert!(stopped.contains("running → exited"));
    assert!(std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_err(), "stopped: the address is closed");
}

// tests: start container, exec container, stop container, list containers
#[test]
fn a_sandbox_runs_on_the_real_gvisor() {
    if !live() || tool("runsc").is_none() {
        return;
    }
    let Ok(image) = std::env::var("AO_VCFT_GVISOR_IMAGE") else {
        eprintln!("AO_VCFT_GVISOR_IMAGE names no image: gVisor is left out");
        return;
    };
    let e = Estate::new();
    let name = format!("vcft-test-gv-{}", std::process::id());
    let target = format!("gvisor:///user/{name}");
    assert!(e.ok(&["verify", "engine", "--engine", "gvisor:///user"]).contains("runsc version"));
    let run = e.run(&["start", "container", "--container", &format!("{target}?image={image}&command=sleep+300")]);
    let check = || {
        assert!(run.status.success() && text(&run).contains("absent → running"), "{}", text(&run));
        let l = e.json(&["list", "containers", "--platform", "gvisor:///user"]);
        let c = l["containers"].as_array().unwrap().iter().find(|c| c["name"] == name.as_str()).expect("the sandbox is listed");
        assert_eq!((c["state"].as_str(), c["type"].as_str()), (Some("running"), Some("sandboxed")));
        assert!(c["labels"]["runtime"].as_str().is_some_and(|r| r.ends_with("runsc")));
        let x = e.ok(&["exec", "container", "--container", &target, "--command", "cat /proc/version", "--tty", "false"]);
        assert!(x.contains("gvisor"), "the kernel that answers is gVisor's: {x}");
        assert!(e.ok(&["stop", "container", "--container", &target, "--timeout", "2"]).contains("running → exited"));
        assert!(e.ok(&["start", "container", "--container", &target]).contains("exited → running"));
        e.ok(&["stop", "container", "--container", &target, "--timeout", "2"]);
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check));
    // vcft deletes no container here: the test removes its own through Podman
    let _ = Command::new("podman").args(["--cgroup-manager", "cgroupfs", "rm", "-f", &name]).output();
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}
