//! THE CONTAINER TYPES BESIDE OCI AND SYSTEM, THROUGH THE COMMAND, AGAINST
//! STAND-IN PROGRAMS — hermetic: AO_HOME, AO_DATA, HOME under a temporary
//! directory; the engines' programs (zoneadm, zlogin, jls, jail, jexec,
//! shifterimg, shifter, nerdctl, kata-runtime, docker) are scripts of the
//! test's own in AO_VCFT_ENGINES_PATH that answer as the documented tools
//! do and log every call.
//!
//! * a zone host: verified, its zones listed with type and state, a zone
//!   booted and halted (the dry run names the call and makes none), a
//!   command run in it as an audited session, a zone that is not installed
//!   refused, every other command refused;
//! * a FreeBSD host: running and configured jails listed, a stopped one
//!   started from its configuration;
//! * Shifter: the gateway's images listed as images, power refused with the
//!   reason, a session as a container of the image;
//! * Kata Containers under containerd and Windows containers on a Windows
//!   engine: only the engine's own containers listed, with runtime and
//!   isolation; a Linux engine is no Windows one.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");

struct Estate {
    d: tempfile::TempDir,
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

impl Estate {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        for s in ["home", "data", "user", "bin"] {
            std::fs::create_dir_all(d.path().join(s)).unwrap();
        }
        Estate { d }
    }
    fn bin(&self) -> PathBuf {
        self.d.path().join("bin")
    }
    /// A stand-in program: logs its call, then runs `body` (sh).
    fn tool(&self, name: &str, body: &str) {
        let p = self.bin().join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho \"{name} $*\" >> \"$(dirname \"$0\")/calls.log\"\n{body}\n")).unwrap();
        make_executable(&p);
    }
    fn calls(&self) -> String {
        std::fs::read_to_string(self.bin().join("calls.log")).unwrap_or_default()
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.d.path().join("home"))
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env("AO_VCFT_ENGINES_PATH", self.bin())
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT")
            .output()
            .unwrap()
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
}

fn rows<'a>(v: &'a serde_json::Value, key: &str) -> Vec<(&'a str, &'a str)> {
    v["containers"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), c[key].as_str().unwrap())).collect()
}

// tests: add platform, verify platform, list platforms, list containers, show container, status container, start container, stop container, restart container, exec container, logs container
#[test]
fn the_zones_of_a_host_are_listed_powered_and_entered() {
    let e = Estate::new();
    e.tool("uname", "echo 'SunOS omnios-r151050-b3e8b04a7c'");
    // the state of zone db is a file: boot and halt move it
    e.tool(
        "zoneadm",
        r#"S="$(dirname "$0")/db.state"; [ -f "$S" ] || echo installed > "$S"
case "$*" in
  "list -cp") echo '0:global:running:/::ipkg:shared:0'; echo '3:web:running:/zones/web:6f0c2e1a-0000-4000-8000-00144ff8c1a3:lipkg:excl:0'
     if [ "$(cat "$S")" = running ]; then echo '4:db:running:/zones/db:0b8f6c52-0000-4000-8000-00144ff8c1a4:pkgsrc:excl:0'; else echo '-:db:installed:/zones/db:0b8f6c52-0000-4000-8000-00144ff8c1a4:pkgsrc:excl:0'; fi
     echo '-:draft:configured:/zones/draft::sparse:excl:0' ;;
  "-z db boot") echo running > "$S" ;;
  "-z db halt") echo installed > "$S" ;;
  "-z web reboot") : ;;
  *) echo "zoneadm: $2: No such zone configured" >&2; exit 1 ;;
esac"#,
    );
    e.tool("zlogin", r#"z="$1"; shift; case "$1" in tail) echo "Nov 25 21:02:11 $z sshd[812]: Server listening on :: port 22." ;; *) echo "in zone $z: $*" ;; esac"#);

    assert!(e.ok(&["add", "platform", "--platform", "zone:///system", "--name", "omni"]).contains("Solaris / illumos zones"));
    assert!(e.ok(&["verify", "platform", "--platform", "zone:///system"]).contains("SunOS omnios-r151050-b3e8b04a7c, zones"));
    let p = e.json(&["list", "platforms"]);
    assert_eq!((p["platforms"][0]["provider"].as_str(), p["platforms"][0]["type"].as_str()), (Some("solaris-zones"), Some("non-linux")));
    for (id, ty) in [("gvisor", "sandboxed"), ("kata-containers", "sandboxed"), ("firecracker", "sandboxed"), ("wasmedge", "wasm"), ("spin", "wasm"), ("shifter", "hpc"), ("freebsd-jails", "non-linux"), ("solaris-zones", "non-linux"), ("windows-containers", "non-linux")] {
        let row = p["providers"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("{id} is offered"));
        assert_eq!((row["type"].as_str(), row["built"].as_bool()), (Some(ty), Some(true)), "{id}");
        assert!(row["form"].as_str().is_some_and(|f| f.contains("://")), "{id} names its URI");
    }

    let l = e.json(&["list", "containers"]);
    assert_eq!(rows(&l, "state"), [("web", "running"), ("db", "stopped"), ("draft", "created")], "the global zone is the host");
    assert_eq!(rows(&l, "type"), [("web", "non-linux"), ("db", "non-linux"), ("draft", "non-linux")]);
    assert_eq!(l["containers"][0]["uri"], "zone:///system/web");
    assert!(e.ok(&["show", "container", "--container", "zone:///system/web"]).contains("zonepath=/zones/web"));
    assert_eq!(e.json(&["status", "container", "--container", "zone:///system/db"])["state"], "stopped");

    // the dry run names the call and makes none
    let dry = e.ok(&["start", "container", "--container", "zone:///system/db", "--dry-run", "true"]);
    assert!(dry.contains("zoneadm -z db boot") && !e.calls().contains("zoneadm -z db boot"), "{dry}");
    assert!(e.ok(&["start", "container", "--container", "zone:///system/db"]).contains("stopped → running"));
    assert!(e.ok(&["start", "container", "--container", "zone:///system/db"]).contains("nothing to do"));
    assert!(e.ok(&["stop", "container", "--container", "zone:///system/db"]).contains("running → stopped"));
    assert!(e.ok(&["restart", "container", "--container", "zone:///system/web"]).contains("zone:///system/web"));
    assert!(e.calls().contains("zoneadm -z web reboot"));

    // a command in the zone, as an audited session; its log
    let x = e.ok(&["exec", "container", "--container", "zone:///system/web", "--command", "svcs -x", "--tty", "false"]);
    assert!(x.contains("in zone web: /bin/sh -c svcs -x") && x.contains("opened by") && x.contains("closed after"), "{x}");
    assert!(e.ok(&["logs", "container", "--container", "zone:///system/web", "--tail", "3"]).contains("web sshd[812]"));
    assert!(e.calls().contains("zlogin web tail -3 /var/adm/messages"));

    // what a zone host does not have is said
    assert!(e.refused(&["start", "container", "--container", "zone:///system/draft"]).contains("not installed"));
    assert!(e.refused(&["exec", "container", "--container", "zone:///system/db", "--command", "true", "--tty", "false"]).contains("needs it running"));
    assert!(e.refused(&["show", "container", "--container", "zone:///system/nosuch"]).contains("nosuch"));
    assert!(e.refused(&["pause", "container", "--container", "zone:///system/web"]).contains("kill, pause and unpause"));
    assert!(e.refused(&["delete", "container", "--container", "zone:///system/web"]).contains("built for Podman engines"));
    assert!(e.refused(&["add", "platform", "--platform", "zone:///user"]).contains("zone://"), "a zone host is the system's or another host");
}

// tests: list containers, start container, stop container, verify engine
#[test]
fn the_jails_of_a_host_are_listed_running_and_configured() {
    let e = Estate::new();
    e.tool("freebsd-version", "echo 14.1-RELEASE-p5");
    e.tool(
        "jls",
        r#"echo 'devfs_ruleset=4 nodying host=new ip4=new jid=3 name=web osrelease=14.1-RELEASE-p5 path=/usr/local/jails/web persist vnet=inherit host.hostname=web.example.org ip4.addr=192.0.2.10 ip6.addr='
[ -f "$(dirname "$0")/db.up" ] && echo 'devfs_ruleset=4 nodying jid=9 name=db osrelease=14.1-RELEASE-p5 path=/usr/local/jails/db nopersist vnet=inherit host.hostname=db.example.org ip4.addr=192.0.2.20 ip6.addr='
exit 0"#,
    );
    e.tool(
        "jail",
        r#"case "$1" in
  -e) printf 'name=web\tpath=/usr/local/jails/web\thost.hostname=web.example.org\tip4.addr=em0|192.0.2.10/24\n'; printf 'name=db\tpath=/usr/local/jails/db\thost.hostname=db.example.org\tip4.addr=em0|192.0.2.20/24\texec.start=/bin/sh /etc/rc\n' ;;
  -c) touch "$(dirname "$0")/$2.up" ;;
  -r) rm -f "$(dirname "$0")/$2.up" ;;
  *) echo "jail: unknown" >&2; exit 1 ;;
esac"#,
    );
    assert!(e.ok(&["verify", "engine", "--engine", "jail:///system"]).contains("FreeBSD 14.1-RELEASE-p5, jails"));
    let l = e.json(&["list", "containers", "--platform", "jail:///system"]);
    assert_eq!(rows(&l, "state"), [("web", "running"), ("db", "stopped")], "a configured jail that does not run is listed stopped");
    assert_eq!(l["containers"][0]["addresses"][0], "192.0.2.10");
    assert!(e.ok(&["start", "container", "--container", "jail:///system/db"]).contains("stopped → running"));
    assert!(e.calls().contains("jail -c db"));
    assert_eq!(rows(&e.json(&["list", "containers", "--platform", "jail:///system"]), "id"), [("web", "3"), ("db", "9")]);
    assert!(e.ok(&["stop", "container", "--container", "jail:///system/db"]).contains("running → stopped"));
    assert!(e.calls().contains("jail -r db"));
}

// tests: list containers, start container, logs container, exec container
#[test]
fn shifter_lists_the_gateways_images_and_a_session_is_a_container_of_one() {
    let e = Estate::new();
    e.tool("shifterimg", "echo 'perlmutter docker     READY    ad9d66f5ac   2026-10-11T12:20:45 ubuntu:22.04'; echo 'perlmutter docker     PULLING  0000000000   2026-11-25T21:58:02 lammps/lammps:stable'");
    e.tool("shifter", r#"[ "$1" = --version ] && { echo 22.02.1; exit 0; }; echo "container of ${1#--image=}: $5""#);
    assert!(e.ok(&["verify", "engine", "--engine", "shifter:///system"]).contains("Shifter 22.02.1"));
    let l = e.json(&["list", "containers", "--platform", "shifter:///system"]);
    assert_eq!(rows(&l, "kind"), [("docker:ubuntu:22.04", "image"), ("docker:lammps/lammps:stable", "image")]);
    assert_eq!(rows(&l, "status"), [("docker:ubuntu:22.04", "image READY"), ("docker:lammps/lammps:stable", "image PULLING")]);
    assert_eq!(rows(&l, "type")[0].1, "hpc");
    let r = e.refused(&["start", "container", "--container", "shifter:///system/docker:ubuntu:22.04"]);
    assert!(r.contains("batch job"), "{r}");
    assert!(e.refused(&["logs", "container", "--container", "shifter:///system/docker:ubuntu:22.04"]).contains("the job's"));
    let x = e.ok(&["exec", "container", "--container", "shifter:///system/docker:ubuntu:22.04", "--command", "cat /etc/os-release", "--tty", "false"]);
    assert!(x.contains("container of docker:ubuntu:22.04: cat /etc/os-release"), "{x}");
    let r = e.refused(&["exec", "container", "--container", "shifter:///system/docker:lammps/lammps:stable", "--command", "true", "--tty", "false"]);
    assert!(r.contains("needs it READY"), "{r}");
}

// tests: list containers, stop container, verify engine
#[test]
fn kata_and_windows_containers_are_their_host_engines_own() {
    let e = Estate::new();
    e.tool("kata-runtime", "echo 'kata-runtime  : 3.21.0'");
    e.tool(
        "nerdctl",
        r#"case "$1" in
  --version) echo 'nerdctl version 2.1.6' ;;
  ps) echo '{"ID":"5b0c6d1f0f3a","Image":"docker.io/library/nginx:alpine","Status":"Up","Names":"web-kata","Labels":"app=web"}'; echo '{"ID":"0a0b0c0d0e0f","Image":"docker.io/library/redis:7","Status":"Up","Names":"cache","Labels":""}' ;;
  inspect) echo '5b0c6d1f0f3a io.containerd.kata.v2'; echo '0a0b0c0d0e0f io.containerd.runc.v2' ;;
  stop) : ;;
  *) exit 1 ;;
esac"#,
    );
    assert!(e.ok(&["verify", "engine", "--engine", "kata:///system"]).contains("kata-runtime  : 3.21.0 under nerdctl version 2.1.6"));
    let l = e.json(&["list", "containers", "--platform", "kata:///system"]);
    assert_eq!(rows(&l, "type"), [("web-kata", "sandboxed")], "the runc container is containerd's, not Kata's");
    assert_eq!(l["containers"][0]["labels"]["runtime"], "io.containerd.kata.v2");
    assert!(e.ok(&["stop", "container", "--container", "kata:///system/web-kata", "--timeout", "5", "--dry-run", "true"]).contains("nerdctl stop -t 5 web-kata"));

    // a Windows engine, asked with the docker client
    e.tool(
        "docker",
        r#"host="$2"; shift 2
case "$1" in
  version) case "$host" in tcp://lin1:2375) echo 'linux/amd64 27.5.1' ;; *) echo 'windows/amd64 27.5.1' ;; esac ;;
  info) echo process ;;
  ps) echo '{"ID":"7c1f0a2b3c4d","Image":"mcr.microsoft.com/windows/servercore/iis:windowsservercore-ltsc2022","State":"running","Status":"Up 39 hours","Names":"iis","Labels":""}'; echo '{"ID":"1a2b3c4d5e6f","Image":"registry.example.org/legacy/app:2016","State":"running","Status":"Up 3 hours","Names":"legacy-app","Labels":""}' ;;
  inspect) echo '7c1f0a2b3c4d process'; echo '1a2b3c4d5e6f hyperv' ;;
  *) exit 1 ;;
esac"#,
    );
    assert!(e.ok(&["verify", "engine", "--engine", "windows://win1"]).contains("Docker Engine windows/amd64 27.5.1, default isolation process"));
    let l = e.json(&["list", "containers", "--platform", "windows://win1"]);
    assert_eq!(rows(&l, "status"), [("iis", "Up 39 hours (process isolation)"), ("legacy-app", "Up 3 hours (hyperv isolation)")]);
    assert_eq!(rows(&l, "type")[0].1, "non-linux");
    assert!(e.calls().contains("docker -H tcp://win1:2375 ps --all --no-trunc --format {{json .}}"));
    let r = e.refused(&["verify", "engine", "--engine", "windows://lin1"]);
    assert!(r.contains("not Windows ones") && r.contains("docker://lin1"), "{r}");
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
