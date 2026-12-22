//! THE ENGINES BESIDE PODMAN THROUGH THE COMMAND — against stand-in
//! programs the test writes (a `machinectl` and `journalctl` that keep a
//! machine's state in a file, a `curl` that answers as the Incus API does,
//! an `incus` that runs a session's command here): what `aoex vcft` asks an
//! engine, what it says of the answers, what it records. The readers of the
//! real answers are tested in the crate vcft-engines against its recordings;
//! the real engines in engines_real.rs.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

const MACHINECTL: &str = r#"#!/bin/sh
echo "machinectl $*" >> "$STUB_DIR/asked"
case "$*" in
  "--version") echo "systemd 257 (stand-in)";;
  "list --output json --no-pager")
    if [ -f "$STUB_DIR/web.off" ]; then echo '[{"machine":"qemu-1-lab","class":"vm","service":"libvirt-qemu","os":null,"version":null,"addresses":null}]'
    else echo '[{"machine":"web","class":"container","service":"systemd-nspawn","os":"debian","version":"13","addresses":"10.0.0.2"},{"machine":"qemu-1-lab","class":"vm","service":"libvirt-qemu","os":null,"version":null,"addresses":null}]'; fi;;
  "list-images --output json --no-pager") echo '[{"name":".host","type":"directory","ro":false},{"name":"web","type":"directory","ro":false},{"name":"build","type":"raw","ro":false}]';;
  "--no-ask-password poweroff web") touch "$STUB_DIR/web.off";;
  "--no-ask-password start web") rm -f "$STUB_DIR/web.off";;
  "--no-ask-password reboot web") : ;;
  "--no-ask-password start build") echo "Failed to start unit: Access denied" >&2; exit 1;;
  "--no-ask-password --quiet shell web /bin/sh -c "*) exec sh -c "$7";;
  *) echo "machinectl stand-in: unexpected: $*" >&2; exit 64;;
esac
"#;

const JOURNALCTL: &str = r#"#!/bin/sh
echo "journalctl $*" >> "$STUB_DIR/asked"
[ "$2" = "systemd-nspawn@web.service" ] || { echo "No journal files were found." >&2; exit 1; }
printf 'Debian GNU/Linux 13 web console\nweb login: \n'
"#;

// the Incus API: an instance list whose state is a file, PUT …/state as an operation, its wait
const CURL: &str = r#"#!/bin/sh
echo "curl $*" >> "$STUB_DIR/asked"
for a in "$@"; do url="$a"; done
put=no; case " $* " in *" -X PUT "*) put=yes;; esac
state=Running; [ -f "$STUB_DIR/db1.off" ] && state=Stopped
ok() { printf '{"type":"sync","status":"Success","status_code":200,"metadata":%s}\n' "$1"; }
case "$put $url" in
  "no http://localhost/1.0") ok '{"api_version":"1.0","auth":"trusted","environment":{"server":"incus","server_version":"6.0.4"}}';;
  "no http://localhost/1.0/instances?recursion=2&all-projects=true")
    ok "[{\"name\":\"db1\",\"status\":\"$state\",\"type\":\"container\",\"project\":\"default\",\"created_at\":\"2026-11-20T09:14:03Z\",\"config\":{\"image.description\":\"Debian bookworm amd64\",\"user.ao.owner\":\"\"},\"state\":{\"pid\":4411,\"network\":null}},{\"name\":\"held\",\"status\":\"Running\",\"type\":\"container\",\"project\":\"default\",\"config\":{\"user.ao.owner\":\"prot\"},\"state\":{}},{\"name\":\"vm1\",\"status\":\"Running\",\"type\":\"virtual-machine\",\"project\":\"default\",\"config\":{},\"state\":{}}]";;
  "yes http://localhost/1.0/instances/db1/state?project=default")
    case " $* " in *'"action":"stop"'*) touch "$STUB_DIR/db1.off";; *'"action":"start"'*) rm -f "$STUB_DIR/db1.off";; esac
    printf '{"type":"async","status":"Operation created","status_code":100,"operation":"/1.0/operations/op-1","metadata":{"id":"op-1","status":"Running"}}\n';;
  "no http://localhost/1.0/operations/op-1/wait?timeout="*) ok '{"id":"op-1","status":"Success","status_code":200,"err":""}';;
  "no http://localhost/1.0/instances/db1/console?project=default") printf 'db1 login: \n';;
  *) printf '{"type":"error","error":"not found","error_code":404}\n';;
esac
"#;

const INCUS: &str = r#"#!/bin/sh
echo "incus $*" >> "$STUB_DIR/asked"
[ "$1 $2 $3 $5 $6 $7 $8" = "exec --project default db1 -- sh -c" ] || { echo "incus stand-in: unexpected: $*" >&2; exit 64; }
exec sh -c "$9"
"#;

struct Estate {
    d: tempfile::TempDir,
}

impl Estate {
    fn new() -> Estate {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(d.path().join("stub")).unwrap();
        for (name, text) in [("machinectl", MACHINECTL), ("journalctl", JOURNALCTL), ("curl", CURL), ("incus", INCUS)] {
            let p = bin.join(name);
            std::fs::write(&p, text).unwrap();
            make_executable(&p);
        }
        Estate { d }
    }
    fn stub(&self) -> PathBuf {
        self.d.path().join("stub")
    }
    fn asked(&self) -> String {
        std::fs::read_to_string(self.stub().join("asked")).unwrap_or_default()
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.d.path().join("home"))
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env("AO_VCFT_ENGINES_PATH", self.d.path().join("bin"))
            .env("STUB_DIR", self.stub())
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_VCFT_CONSOLE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT")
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
    fn no(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stderr).into_owned()
    }
}

// tests: list containers, show container, status container, start container, stop container, restart container, logs container, exec container, list engines, verify engine, list events
#[test]
fn a_systemd_nspawn_host_through_the_command() {
    let e = Estate::new();
    let engine = "nspawn:///system";
    e.ok(&["add", "engine", "--engine", engine, "--name", "machines"]);
    let engines = e.ok(&["list", "engines"]);
    assert_eq!((engines["engines"][0]["state"].as_str(), engines["engines"][0]["reason"].as_str(), engines["engines"][0]["built"].as_bool()), (Some("running"), Some("systemd-machined, systemd 257 (stand-in)"), Some(true)));
    assert_eq!(e.ok(&["verify", "engine", "--engine", engine])["ok"], true);
    // the containers of machined, never its VMs, with the images that rest
    let l = e.ok(&["list", "containers"]);
    let rows: Vec<(&str, &str, &str)> = l["containers"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), c["state"].as_str().unwrap(), c["uri"].as_str().unwrap())).collect();
    assert_eq!(rows, [("web", "running", "nspawn:///system/web"), ("build", "stopped", "nspawn:///system/build")]);
    let uri = "nspawn:///system/web";
    assert_eq!(e.ok(&["show", "container", "--container", uri])["ip_addresses"][0], "10.0.0.2");
    // a dry run shows machinectl's call and makes none
    let dry = e.ok(&["stop", "container", "--container", uri, "--dry-run", "true"]);
    assert!(dry["would_run"][0].as_str().unwrap().ends_with("machinectl --no-ask-password poweroff web"), "{dry}");
    assert!(!e.asked().contains("poweroff"), "a dry run asks nothing but the state");
    let stopped = e.ok(&["stop", "container", "--container", uri]);
    assert_eq!((stopped["state_before"].as_str(), stopped["state"].as_str()), (Some("running"), Some("stopped")));
    assert_eq!(e.ok(&["stop", "container", "--container", uri])["detail"], "nothing to do");
    assert!(e.no(&["exec", "container", "--container", uri, "--command", "id"]).contains("needs it running"));
    assert_eq!(e.ok(&["start", "container", "--container", uri])["state"], "running");
    assert_eq!(e.ok(&["restart", "container", "--container", uri])["state"], "running");
    assert!(e.asked().contains("machinectl --no-ask-password reboot web"));
    // no right in polkit: machined's refusal is the answer, recorded as refused
    let refused = e.no(&["start", "container", "--container", "nspawn:///system/build"]);
    assert!(refused.contains("VCFT1029E") && refused.contains("Access denied"), "{refused}");
    assert_eq!(e.ok(&["logs", "container", "--container", uri, "--tail", "2"])["lines"][1], "web login: ");
    assert!(e.asked().contains("journalctl --unit systemd-nspawn@web.service --no-pager --output cat --lines 2"));
    // the session: its command's output, opened and closed in the events
    let x = e.run(&["exec", "container", "--container", uri, "--command", "echo in-the-machine"]);
    assert!(x.status.success(), "{}", String::from_utf8_lossy(&x.stderr));
    assert_eq!(String::from_utf8_lossy(&x.stdout), "in-the-machine\n");
    let err = String::from_utf8_lossy(&x.stderr).into_owned();
    assert!(err.contains("VCFT1070I") && err.contains("VCFT1071I") && err.contains("exit 0"), "{err}");
    let ev = e.ok(&["list", "events", "--engine", uri]);
    let outcomes: Vec<&str> = ev["events"].as_array().unwrap().iter().filter(|x| x["command"] == "exec container").map(|x| x["outcome"].as_str().unwrap()).collect();
    assert!(outcomes.contains(&"opened") && outcomes.contains(&"closed") && outcomes.contains(&"refused"), "{ev}");
    // what vcft does not do on this engine says so
    assert!(e.no(&["pause", "container", "--container", uri]).contains("kill, pause and unpause are built for Podman engines"));
    assert!(e.no(&["top", "container", "--container", uri]).contains("built for Podman engines"));
    assert!(e.no(&["status", "container", "--container", "nspawn:///system/nosuch"]).contains("VCFT1013E"));
}

// tests: list containers, status container, start container, stop container, logs container, exec container, verify engine
#[test]
fn an_incus_server_through_the_command() {
    let e = Estate::new();
    let engine = "incus:///system";
    // the daemon's socket is the stand-in's: any file there
    let socket = e.d.path().join("unix.socket");
    std::fs::write(&socket, "").unwrap();
    let engine_uri = format!("{engine}?socket={}", socket.display());
    e.ok(&["add", "engine", "--engine", &engine_uri, "--name", "incus1"]);
    assert_eq!(e.ok(&["verify", "engine", "--engine", &engine_uri])["version"], "incus 6.0.4, API 1.0");
    let l = e.ok(&["list", "containers"]);
    let names: Vec<&str> = l["containers"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["db1", "held"], "the virtual machine is vvft's");
    assert!(e.asked().contains(&format!("--unix-socket {} http://localhost/1.0/instances?recursion=2&all-projects=true", socket.display())));
    let uri = format!("{engine_uri}/db1");
    assert_eq!(e.ok(&["status", "container", "--container", &uri])["state"], "running");
    let dry = e.ok(&["stop", "container", "--container", &uri, "--timeout", "30", "--dry-run", "true"]);
    assert!(dry["would_run"][0].as_str().unwrap().contains("-X PUT") && dry["would_run"][0].as_str().unwrap().contains("/1.0/instances/db1/state?project=default"), "{dry}");
    // the state API, its operation waited for, the state read again
    let stopped = e.ok(&["stop", "container", "--container", &uri, "--timeout", "30"]);
    assert_eq!((stopped["state_before"].as_str(), stopped["state"].as_str()), (Some("running"), Some("stopped")));
    let asked = e.asked();
    assert!(asked.contains(r#"{"action":"stop","force":false,"timeout":30}"#) && asked.contains("/1.0/operations/op-1/wait?timeout="), "{asked}");
    assert_eq!(e.ok(&["start", "container", "--container", &uri])["state"], "running");
    // an AO workload is its owner's
    assert!(e.no(&["stop", "container", "--container", &format!("{engine_uri}/held")]).contains("prot"));
    assert_eq!(e.ok(&["logs", "container", "--container", &uri])["lines"][0], "db1 login: ");
    let x = e.run(&["exec", "container", "--container", &uri, "--command", "echo in-db1"]);
    assert_eq!(String::from_utf8_lossy(&x.stdout), "in-db1\n", "{}", String::from_utf8_lossy(&x.stderr));
    assert!(e.asked().contains("incus exec --project default --force-noninteractive db1 -- sh -c echo in-db1"));
    assert!(e.no(&["status", "container", "--container", &format!("{engine_uri}/gone")]).contains("VCFT1013E"));
}

/// MAKE A FILE THIS TEST WROTE RUNNABLE, without "Text file busy": a file
/// written by this process is, for a moment, open for writing in every child
/// another test's thread forks just then (the descriptor is closed at that
/// child's exec, not at its fork) — and running a file someone holds open for
/// writing is ETXTBSY. So the file that is run is a fresh copy a child process
/// (`install`) writes and this process only renames into place: no process of
/// this test ever holds the executable open for writing.
fn make_executable(path: impl AsRef<std::path::Path>) {
    let path = path.as_ref();
    let mut fresh = path.as_os_str().to_owned();
    fresh.push(".fresh");
    let st = std::process::Command::new("install").args(["-m", "755"]).arg(path).arg(&fresh).status().expect("run install");
    assert!(st.success(), "install {} failed", path.display());
    std::fs::rename(&fresh, path).unwrap();
}
