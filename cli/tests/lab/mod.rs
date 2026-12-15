//! TWO STAND-IN NODES WITH THE REAL PODMAN on this machine, for the tests
//! that need a container's host and another one (failover, a move): each its
//! own Podman store (a wrapper sets CONTAINERS_STORAGE_CONF and
//! CONTAINERS_CONF, the operator's images and containers are never touched),
//! its own $AO_DATA, one estate store. Everything is removed with it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

pub const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
pub const IMAGE: &str = "docker.io/library/alpine:3.20";

pub struct Lab {
    pub d: tempfile::TempDir,
    pub me: String,
    timeout: &'static str,
    /// ao02's node API, when it has one (a stand-in of its GUI daemon)
    peer: Option<std::process::Child>,
}

impl Lab {
    pub fn new() -> Lab {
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
        Lab { d, me, timeout: "5", peer: None }
    }
    /// AO02 ANSWERS ITS PEERS: the node API the estate's nodes hand commands
    /// over by (specs/test/cli/fixtures/node-api-stand-in.py checks the
    /// signature as the daemon does, then runs vcft as ao02).
    pub fn serve_ao02(&mut self) {
        let api = concat!(env!("CARGO_MANIFEST_DIR"), "/../specs/test/cli/fixtures/node-api-stand-in.py");
        let (n, port) = (self.d.path().join("ao02"), self.d.path().join("port"));
        let mut c = self.command("ao02");
        let real = std::mem::replace(&mut c, Command::new("python3"));
        for (k, v) in real.get_envs() {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        let api_log = self.d.path().join("node-api.log");
        self.peer = Some(c.arg(api).args([&port, &api_log, &self.store()]).arg("ao02").arg(BIN).arg(n.join("stub")).spawn().unwrap());
        let t = std::time::Instant::now();
        while !port.exists() {
            assert!(t.elapsed().as_secs() < 20, "ao02's node API does not come up");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::fs::write(self.store().join("nodes/ao02.yaml"), format!("node: ao02\napi: http://127.0.0.1:{}\n", std::fs::read_to_string(&port).unwrap())).unwrap();
        self.timeout = "120";
    }
    pub fn store(&self) -> PathBuf {
        self.d.path().join("store")
    }
    pub fn state(&self) -> PathBuf {
        self.store().join("vvft/failover")
    }
    pub fn podman(&self, node: &str, args: &[&str]) -> Output {
        Command::new(self.d.path().join(node).join("podman")).args(args).output().unwrap()
    }
    pub fn target(&self, node: &str, name: &str) -> String {
        format!("podman+node://{node}/user?account={}/{name}", self.me)
    }
    pub fn id(&self, name: &str) -> String {
        format!("container/user?account={}/{name}", self.me)
    }
    /// vcft as `node`
    pub fn command(&self, node: &str) -> Command {
        let n = self.d.path().join(node);
        let mut c = Command::new(BIN);
        c.env("AO_HOME", n.join("home"))
            .env("AO_DATA", n.join("data"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("AO_ESTATE_STORE", self.store())
            .env("AO_VCFT_FAILOVER_STORE", format!("shared:{}", self.store().display()))
            .env("AO_NODE", node)
            .env("AO_VCFT_ESTATE_ACCOUNT", &self.me)
            .env("AO_VCFT_ESTATE_TIMEOUT", self.timeout)
            .env("AO_VCFT_PODMAN_BINARY", n.join("podman"))
            .env("AO_VCFT_FAILOVER_AFTER", "10s")
            .env("AOEX_AO_BIN", self.d.path().join("aoex"))
            .env("AO_VCFT_MOUNTINFO", "/proc/self/mountinfo")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ESTATE_STORE")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE");
        c
    }
    pub fn run(&self, node: &str, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let mut c = self.command(node);
        c.args(args);
        for (k, v) in extra {
            c.env(k, v);
        }
        c.output().unwrap()
    }
    pub fn ok(&self, node: &str, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(node, &a, &[]);
        assert!(o.status.success(), "{node} {args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap_or(Value::Null)
    }
    pub fn round(&self, node: &str, rounds: u32) -> String {
        let o = self.run(node, &["watch", "failovers"], &[("AO_VCFT_FAILOVER_ROUNDS", &rounds.to_string())]);
        let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(o.status.success(), "{node} watch failovers: {t}");
        t
    }
    pub fn state_of(&self, node: &str, name: &str) -> String {
        let o = self.podman(node, &["container", "inspect", "--format", "{{.State.Status}}", name]);
        if o.status.success() { String::from_utf8_lossy(&o.stdout).trim().to_string() } else { "gone".into() }
    }
    pub fn change(&self, f: &mut dyn FnMut(&mut vvft_failover::State) -> Result<(), String>) {
        vvft_failover::change_at(&self.state(), "the test plays the host watch", "ao03", &|| "2026-12-06T12:00:00Z".to_string(), f).unwrap();
    }
    pub fn events(&self, node: &str) -> Vec<Value> {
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
        if let Some(p) = &mut self.peer {
            let _ = p.kill();
            let _ = p.wait();
        }
        for n in ["ao01", "ao02"] {
            let _ = self.podman(n, &["system", "reset", "--force"]);
        }
    }
}

pub fn write_exec(p: &Path, text: &str) {
    std::fs::write(p, text).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn walk(d: &Path) -> Vec<PathBuf> {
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

