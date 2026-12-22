//! THE PLATFORMS against a recorded Docker engine on a unix socket —
//! hermetic: AO_HOME, AO_DATA, HOME under a temporary directory, this
//! package's binary only.
//!
//! * `add platform --credentials`: checked (a file others may read, an
//!   unknown key, a login that is not complete are refused), written 0600
//!   in a 0700 directory, the TLS file it names copied in; on a registered
//!   platform they replace its credentials; no value is ever answered,
//!   said or recorded;
//! * `list platforms`: the registered platforms and every provider of the
//!   table with its type, built or with its phase;
//! * `verify platform`: the engine's version and its counts; an engine that
//!   is not there is named with the reason, exit 1;
//! * the containers of the platform join `list containers`; start, logs and
//!   exec are the engine's calls; a command not offered there is VCFT1077E,
//!   exit 2;
//! * `remove platform` forgets the credentials.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

struct Estate {
    d: tempfile::TempDir,
    calls: Arc<Mutex<Vec<String>>>,
}

fn ok(body: &str) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

fn framed(parts: &[(u8, &str)]) -> Vec<u8> {
    let mut b = Vec::new();
    for (s, t) in parts {
        b.extend_from_slice(&[*s, 0, 0, 0]);
        b.extend_from_slice(&(t.len() as u32).to_be_bytes());
        b.extend_from_slice(t.as_bytes());
    }
    b
}

impl Estate {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        for s in ["home", "data", "user", "in"] {
            std::fs::create_dir_all(d.path().join(s)).unwrap();
        }
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let l = UnixListener::bind(d.path().join("docker.sock")).unwrap();
        let log = calls.clone();
        std::thread::spawn(move || {
            let list = r#"[{"Id":"abc123","Names":["/web"],"Image":"nginx:1.27","State":"running","Status":"Up 2 hours","Created":1764000000,"Command":"nginx","Ports":[{"IP":"0.0.0.0","PrivatePort":80,"PublicPort":8080,"Type":"tcp"}],"Labels":{"tier":"web"},"NetworkSettings":{"Networks":{"bridge":{}}}},{"Id":"def456","Names":["/job"],"Image":"alpine:3","State":"exited","Status":"Exited (0)","Created":1764000100,"Labels":{}}]"#;
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let mut len = 0usize;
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
                log.lock().unwrap().push(format!("{} {}", line.trim().trim_end_matches(" HTTP/1.1"), String::from_utf8_lossy(&body)));
                let one = |state: &str, running: bool| ok(&format!(r#"{{"Id":"abc123","Name":"/web","Config":{{"Tty":false,"Image":"nginx:1.27","Labels":{{"tier":"web"}}}},"State":{{"Status":"{state}","Running":{running}}}}}"#));
                let answer: Vec<u8> = match line.split(' ').take(2).collect::<Vec<_>>().join(" ").as_str() {
                    "GET /version" => ok(r#"{"Platform":{"Name":"Docker Engine - Community"},"Version":"27.3.1","ApiVersion":"1.47","Os":"linux","Arch":"amd64"}"#),
                    "GET /containers/json?all=true" => ok(list),
                    "GET /images/json" => ok(r#"[{"Id":"sha256:1111111111112222","RepoTags":["nginx:1.27"],"RepoDigests":["nginx@sha256:9"],"Size":187000000,"Created":1763000000,"Containers":1}]"#),
                    "GET /containers/web/json" => one("running", true),
                    "GET /containers/job/json" => ok(r#"{"Id":"def456","Name":"/job","Config":{"Tty":false,"Image":"alpine:3","Labels":{}},"State":{"Status":"exited","Running":false}}"#),
                    "POST /containers/job/start" => b"HTTP/1.1 204 No Content\r\n\r\n".to_vec(),
                    p if p.starts_with("GET /containers/web/logs") => {
                        let f = framed(&[(1, "line one\n"), (2, "a warning\n")]);
                        let mut a = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", f.len()).into_bytes();
                        a.extend(f);
                        a
                    }
                    "POST /containers/web/exec" => ok(r#"{"Id":"e1"}"#),
                    "POST /exec/e1/start" => {
                        let mut a = b"HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n".to_vec();
                        a.extend(framed(&[(1, "hello from web\n")]));
                        a
                    }
                    "GET /exec/e1/json" => ok(r#"{"Running":false,"ExitCode":3}"#),
                    _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 31\r\n\r\n{\"message\":\"no such container\"}".to_vec(),
                };
                let _ = c.write_all(&answer);
            }
        });
        Estate { d, calls }
    }
    fn path(&self, p: &str) -> PathBuf {
        self.d.path().join(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.path("home"))
            .env("AO_DATA", self.path("data"))
            .env("HOME", self.path("user"))
            .env("AO_USERS_FILE", self.path("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT")
            .output()
            .unwrap()
    }
    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(&a);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", text(&o)))
    }
    /// A credentials file of the caller's (mode 0600).
    fn cred(&self, name: &str, text: &str, mode: u32) -> String {
        let f = self.path("in").join(name);
        std::fs::write(&f, text).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
        f.display().to_string()
    }
    fn docker_cred(&self) -> String {
        self.cred("docker.env", &format!("URL=unix://{}\n", self.path("docker.sock").display()), 0o600)
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn everything_written(&self) -> String {
        let mut all = String::new();
        for dir in ["data", "home"] {
            let mut stack = vec![self.path(dir)];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if !p.to_string_lossy().contains("/credentials/") {
                        all.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                    }
                }
            }
        }
        all
    }
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn mode(p: &std::path::Path) -> u32 {
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

// tests: add platform, list platforms, remove platform
#[test]
fn a_platform_is_added_with_its_credentials_listed_edited_and_removed() {
    let e = Estate::new();
    let v = e.json(&["list", "platforms"]);
    assert_eq!(v["count"], 0);
    // every provider of the table is offered, with its type; one not built with its phase
    let provs = v["providers"].as_array().unwrap();
    assert!(provs.len() >= 13);
    let of = |id: &str| provs.iter().find(|p| p["id"] == id).unwrap_or_else(|| panic!("{id}")).clone();
    assert_eq!((of("docker")["built"].as_bool(), of("docker")["type"].as_str()), (Some(true), Some("oci")));
    assert_eq!((of("proxmox-lxc")["built"].as_bool(), of("proxmox-lxc")["type_title"].as_str()), (Some(true), Some("System containers")));
    assert_eq!((of("openvz")["built"].as_bool(), of("openvz")["phase"].as_str()), (Some(false), Some("P3")));
    assert_eq!(v["types"].as_array().unwrap().len(), 7);

    // a dry run writes nothing
    let cred = e.docker_cred();
    let d = e.json(&["add", "platform", "--platform", "docker://lab", "--name", "lab", "--credentials", &cred, "--dry-run", "true"]);
    assert_eq!((d["dry_run"].as_bool(), d["changed"].as_bool()), (Some(true), Some(false)));
    assert!(!e.path("home/config/vcft/credentials").exists());

    let a = e.json(&["add", "platform", "--platform", "docker://lab", "--name", "lab", "--credentials", &cred]);
    assert_eq!((a["added"].as_bool(), a["platform"]["state"].as_str(), a["platform"]["transport"].as_str()), (Some(true), Some("configured"), Some("unix")));
    assert_eq!(a["keys"], serde_json::json!(["URL"]));
    let dir = e.path("home/config/vcft/credentials");
    assert_eq!((mode(&dir), mode(&dir.join("docker_lab.env"))), (0o700, 0o600));
    let v = e.json(&["list", "platforms"]);
    assert_eq!((v["count"].as_u64(), v["platforms"][0]["name"].as_str(), v["platforms"][0]["credentials"].as_bool(), v["platforms"][0]["type"].as_str()), (Some(1), Some("lab"), Some(true), Some("oci")));

    // registered already, no credentials given: refused; with credentials: replaced (Edit)
    assert_eq!(e.run(&["add", "platform", "--platform", "docker://lab"]).status.code(), Some(1));
    std::fs::write(e.path("in/ca.pem"), "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n").unwrap();
    let with_ca = e.cred("docker2.env", &format!("URL=unix://{}\nCA_FILE={}\n", e.path("docker.sock").display(), e.path("in/ca.pem").display()), 0o600);
    let r = e.json(&["add", "platform", "--platform", "docker://lab", "--credentials", &with_ca]);
    assert_eq!((r["replaced"].as_bool(), r["platform"]["name"].as_str()), (Some(true), Some("lab")));
    assert_eq!(mode(&dir.join("docker_lab.ca.pem")), 0o600, "the CA is copied in");
    assert!(std::fs::read_to_string(dir.join("docker_lab.env")).unwrap().contains(&format!("CA_FILE={}", dir.join("docker_lab.ca.pem").display())));

    // removed: off the registry, the credentials and the CA forgotten
    let r = e.json(&["remove", "platform", "--platform", "docker://lab"]);
    assert_eq!(r["credentials_forgotten"], true);
    assert!(!dir.join("docker_lab.env").exists() && !dir.join("docker_lab.ca.pem").exists());
    assert_eq!(e.run(&["remove", "platform", "--platform", "docker://lab"]).status.code(), Some(1));
}

// tests: add platform
#[test]
fn credentials_are_refused_by_their_keys_and_never_said() {
    let e = Estate::new();
    let secret = "s3cr3t-T0ken-value";
    // a file others may read
    let open = e.cred("open.env", &format!("TOKEN_ID=ao@pve!c\nTOKEN={secret}\n"), 0o644);
    let o = e.run(&["add", "platform", "--platform", "proxmox://pve1", "--credentials", &open]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("chmod 600"), "{}", text(&o));
    // an unknown key, a login that is not complete, a client certificate on Proxmox, a path after the platform
    for (body, target) in [("TOKEN_ID=a\nTOKEN=b\nAPI_KEY=x\n", "proxmox://pve1"), (&*format!("TOKEN_ID=ao@pve!c\nPASSWORD={secret}\n"), "proxmox://pve1"), ("PASSWORD=x\n", "docker://lab"), ("URL=ftp://h\n", "docker://lab")] {
        let f = e.cred("bad.env", body, 0o600);
        let o = e.run(&["add", "platform", "--platform", target, "--credentials", &f]);
        assert_eq!(o.status.code(), Some(1), "{body}: {}", text(&o));
        assert!(!text(&o).contains(secret), "{}", text(&o));
    }
    let good = e.cred("pve.env", &format!("TOKEN_ID=ao@pve!c\nTOKEN={secret}\nINSECURE=true\n"), 0o600);
    assert_eq!(e.run(&["add", "platform", "--platform", "proxmox://pve1/pve/200", "--credentials", &good]).status.code(), Some(1), "a container is no platform");
    assert_eq!(e.run(&["add", "platform", "--platform", "podman:///user", "--credentials", &good]).status.code(), Some(1), "Podman takes none");
    assert_eq!(e.run(&["add", "platform", "--platform", "nosuch://x"]).status.code(), Some(1));
    // stored: the answer, the messages and the events name the keys, never a value
    let o = e.run(&["add", "platform", "--platform", "proxmox://pve1", "--credentials", &good, "--output", "json"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("TOKEN_ID") && !text(&o).contains(secret), "{}", text(&o));
    let o = e.run(&["list", "platforms", "--output", "json"]);
    assert!(!text(&o).contains(secret));
    assert!(!e.everything_written().contains(secret), "no event, no message file carries the secret");
    assert!(std::fs::read_to_string(e.path("home/config/vcft/credentials/proxmox_pve1.env")).unwrap().contains(secret));
    // a Proxmox platform without credentials is registered and says so
    let a = e.json(&["add", "platform", "--platform", "proxmox://pve2"]);
    assert_eq!(a["platform"]["state"], "no credentials");
    let o = e.run(&["list", "containers", "--platform", "proxmox://pve2", "--output", "json"]);
    assert!(text(&o).contains("no credentials are stored"), "{}", text(&o));
}

// tests: verify platform, list containers, list images, show container, status container, start container, logs container, exec container
#[test]
fn a_docker_platform_is_verified_and_its_containers_listed_started_and_entered() {
    let e = Estate::new();
    let cred = e.docker_cred();
    e.json(&["add", "platform", "--platform", "docker://lab", "--name", "lab", "--credentials", &cred]);
    let v = e.json(&["verify", "platform", "--platform", "docker://lab"]);
    assert_eq!((v["reached"].as_bool(), v["version"].as_str(), v["api_version"].as_str(), v["containers"].as_u64(), v["images"].as_u64(), v["transport"].as_str()), (Some(true), Some("27.3.1"), Some("1.47"), Some(2), Some(1), Some("unix")));

    let v = e.json(&["list", "containers"]);
    let rows = v["containers"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| (r["uri"].as_str().unwrap(), r["state"].as_str().unwrap())).collect::<Vec<_>>(), [("docker://lab/web", "running"), ("docker://lab/job", "exited")]);
    assert_eq!(rows[0]["ports"][0], "0.0.0.0:8080->80/tcp");
    let v = e.json(&["list", "containers", "--platform", "docker://lab", "--label", "tier=web"]);
    assert_eq!(v["containers"].as_array().unwrap().len(), 1);
    let v = e.json(&["list", "images", "--engine", "docker://lab"]);
    assert_eq!((v["images"][0]["names"][0].as_str(), v["images"][0]["size"].as_u64()), (Some("nginx:1.27"), Some(187000000)));
    assert_eq!(e.json(&["status", "container", "--container", "docker://lab/web"])["state"], "running");
    assert_eq!(e.json(&["show", "container", "--container", "docker://lab/web"])["image"], "nginx:1.27");

    // a dry run names the call and makes none; the run makes it; nothing to do is said
    let d = e.json(&["start", "container", "--container", "docker://lab/job", "--dry-run", "true"]);
    assert!(d["would_run"][0].as_str().unwrap().ends_with("/containers/job/start"), "{d}");
    assert!(!e.calls().iter().any(|c| c.starts_with("POST ")));
    assert!(e.run(&["start", "container", "--container", "docker://lab/job"]).status.success());
    assert!(e.calls().iter().any(|c| c.starts_with("POST /containers/job/start")));
    let o = e.run(&["start", "container", "--container", "docker://lab/web"]);
    assert!(o.status.success() && text(&o).contains("nothing to do"), "{}", text(&o));

    // the log: standard output and standard error apart
    let o = e.run(&["logs", "container", "--container", "docker://lab/web", "--tail", "5"]);
    assert_eq!((String::from_utf8_lossy(&o.stdout).as_ref(), String::from_utf8_lossy(&o.stderr).contains("a warning")), ("line one\n", true));
    // a command inside: its output, its exit code, the session recorded
    let o = e.run(&["exec", "container", "--container", "docker://lab/web", "--command", "echo hello", "--tty", "false"]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("hello from web"));
    assert!(e.calls().iter().any(|c| c.starts_with("POST /containers/web/exec") && c.contains("\"echo hello\"")), "{:?}", e.calls());
    let events = std::fs::read_to_string(e.path("data/vcft/events.jsonl")).unwrap();
    assert!(events.contains("\"outcome\":\"closed\"") && events.contains("exit 3"), "{events}");

    // not there, not offered, not reached
    let o = e.run(&["show", "container", "--container", "docker://lab/nosuch"]);
    assert!(o.status.code() == Some(1) && text(&o).contains("VCFT1013E"), "{}", text(&o));
    let o = e.run(&["delete", "container", "--container", "docker://lab/web"]);
    assert!(o.status.code() == Some(2) && text(&o).contains("VCFT1077E"), "{}", text(&o));
    let o = e.run(&["create", "volume", "--volume", "docker://lab/volume/data"]);
    assert!(o.status.code() == Some(2) && text(&o).contains("VCFT1077E"), "{}", text(&o));
    let gone = e.cred("gone.env", "URL=unix:///nonexistent/docker.sock\n", 0o600);
    e.json(&["add", "platform", "--platform", "docker://gone", "--credentials", &gone]);
    let o = e.run(&["verify", "platform", "--platform", "docker://gone"]);
    assert!(o.status.code() == Some(1) && text(&o).contains("VCFT1012E"), "{}", text(&o));
    let v = e.json(&["list", "containers"]);
    assert_eq!((v["containers"].as_array().unwrap().len(), v["unreached"][0]["engine"].as_str()), (2, Some("docker://gone")));
}
