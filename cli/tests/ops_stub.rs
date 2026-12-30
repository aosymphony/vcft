//! THE OPERATIONS AGAINST A STAND-IN podman (tests/fixtures/podman-stub.sh:
//! the containers and images are files, every call is logged) — hermetic:
//! AO_HOME, AO_DATA, HOME under a temporary directory, this package's
//! binary only.
//!
//! * a container created from an image the engine does not hold: the image
//!   pulled by the digest the registry's index names, checked, tagged; a
//!   registry whose content differs refuses the pull and removes it;
//! * the power acts with the calls Podman takes, a state an act cannot act
//!   from refused, nothing to do said; the other syntax order is the command;
//! * an AO workload (label ao.owner) is refused; a dry run changes nothing
//!   and names the calls; every change is an event;
//! * snapshots: a commit taken, reverted (clone, delete, rename, start);
//!   a checkpoint on a rootless engine refused before the engine is asked;
//! * an unreachable engine is named with its reason; a provider without a
//!   client answers VCFT1015E, exit 2.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const STUB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/podman-stub.sh");
const DIGEST: &str = "sha256:77eb101c607d6e3d4f5ad0c8a02c2136c689b98aba1f359e6502ba517e5c57ec";

struct Estate {
    d: tempfile::TempDir,
}

impl Estate {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        for s in ["home", "data", "user", "stub"] {
            std::fs::create_dir_all(d.path().join(s)).unwrap();
        }
        let e = Estate { d };
        std::fs::write(e.stub().join("index-digest"), DIGEST).unwrap();
        e
    }
    fn stub(&self) -> PathBuf {
        self.d.path().join("stub")
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("AO_HOME", self.d.path().join("home"))
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env("AO_VCFT_PODMAN_BINARY", STUB)
            .env("AO_VCFT_PODMAN_TIMEOUT", "20")
            .env("STUB_DIR", self.stub())
            .env_remove("AO_SESSION")
            // hermetic: the runner's binaries and step identity never answer for the test's
            // stand-ins (a gate sets AO_PLUGIN_DIR and runs the suite as a workflow step)
            .env_remove("AO_PLUGIN_DIR")
            .env_remove("AO_WF_STEP")
            .env_remove("WLEN_JOB_ID")
            .env_remove("WLEN_FAST")
            .env_remove("AO_ACCESS_TOKEN")
            .env_remove("AO_ACCESS_CALLER")
            .env_remove("AO_RUN_ID")
            .env_remove("AO_STEP_ID")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT")
            // hermetic under the gate: its plugin directory holds the real
            // ao-user (the stand-in in $AO_HOME/bin must answer), and a
            // workflow step's environment changes what the command says
            .env_remove("AO_PLUGIN_DIR")
            .env_remove("WLEN_JOB_ID")
            .env_remove("WLEN_FAST")
            .env_remove("AO_WF_STEP");
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }
    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let o = self.run(&a);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", text(&o)))
    }
    fn container(&self, name: &str, state: &str, labels: &[(&str, &str)]) {
        std::fs::write(self.stub().join(format!("c.{name}")), format!("{state}\n")).unwrap();
        std::fs::write(self.stub().join(format!("img.{name}")), "docker.io/library/ubuntu:24.04\n").unwrap();
        let l: String = labels.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        if !l.is_empty() {
            std::fs::write(self.stub().join(format!("l.{name}")), l).unwrap();
        }
    }
    fn state(&self, name: &str) -> String {
        std::fs::read_to_string(self.stub().join(format!("c.{name}"))).unwrap_or_default().trim().to_string()
    }
    fn calls(&self) -> String {
        std::fs::read_to_string(self.stub().join("calls")).unwrap_or_default()
    }
    fn forget_calls(&self) {
        let _ = std::fs::remove_file(self.stub().join("calls"));
    }
    fn events(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.d.path().join("data/vcft/events.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

// tests: list events
#[test]
fn a_lost_engine_and_its_containers_are_one_correlated_event() {
    let e = Estate::new();
    let f = e.d.path().join("data/vcft/events.jsonl");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let line = |at: &str, target: &str, outcome: &str| serde_json::json!({ "at": at, "user": "bs29", "command": "watch events", "target": target, "outcome": outcome, "detail": "", "source": "engine" }).to_string() + "\n";
    std::fs::write(&f, [line("2026-12-25T10:01:00Z", "podman://h1/web", "unexpected"), line("2026-12-25T10:01:05Z", "podman://h1/db", "unexpected"), line("2026-12-25T10:01:30Z", "podman://h1", "lost"), line("2026-12-25T10:02:00Z", "podman://h2/app", "unexpected"), line("2026-12-25T10:03:00Z", "podman://h1/web", "event")].concat()).unwrap();
    let v = e.json(&["list", "events", "--correlated", "true"]);
    let c = v["correlated"].as_array().unwrap();
    assert_eq!(c.len(), 2, "{v}");
    let lost = c.iter().find(|c| c["root"] == "podman://h1").expect("the engine is the root");
    assert_eq!((lost["count"].as_u64(), lost["symptoms"].as_array().map(Vec::len), lost["members"].as_array().map(Vec::len)), (Some(3), Some(2), Some(3)), "{v}");
    let v = e.json(&["list", "events", "--correlated", "true", "--container", "podman://h2/app"]);
    assert_eq!(v["correlated"].as_array().unwrap().len(), 1, "{v}");
    // the estate's own rules: a file that is not read is an error
    let o = e.cmd(&["list", "events", "--correlated", "true"]).env("AO_VCFT_EVENTS_CORRELATION", "/nonexistent/correlation.yaml").output().unwrap();
    assert!(!o.status.success() && text(&o).contains("the correlation rules are not read"), "{}", text(&o));
}

// tests: create container, run container
#[test]
fn a_container_a_must_rule_keeps_off_its_host_is_not_made() {
    let e = Estate::new();
    let vift = e.d.path().join("aoex-vift");
    let ask = |strength: &str| {
        std::fs::write(&vift, format!("#!/bin/sh\necho '{{\"rules\":[{{\"name\":\"no-cache\",\"rule\":\"on\",\"workloads\":[\"app=cache\"],\"hosts\":[\"elsewhere\"],\"strength\":\"{strength}\"}}]}}'\n")).unwrap();
        std::fs::set_permissions(&vift, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        e.cmd(&["create", "container", "--container", "podman:///user/c1", "--image", "docker.io/library/ubuntu:24.04", "--label", "app=cache"]).env("AOEX_VIFT_BIN", &vift).output().unwrap()
    };
    let o = ask("must");
    assert!(o.status.code() == Some(1) && text(&o).contains("the rule no-cache: it runs on elsewhere only"), "{}", text(&o));
    assert!(!e.calls().contains("create|"), "{}", e.calls());
    let o = ask("should");
    assert!(o.status.success() && text(&o).contains("a should rule"), "{}", text(&o));
}

#[test]
fn a_container_from_an_image_the_engine_lacks_pulls_it_verified() {
    let e = Estate::new();
    let v = e.json(&["create", "container", "--container", "podman:///user/ao-example-ctr", "--image", "docker.io/library/ubuntu:24.04"]);
    assert_eq!(v["state"], "created");
    assert_eq!(v["pulled"]["digest"], DIGEST, "{v}");
    assert_eq!(v["pulled"]["verified"], "index");
    assert_eq!(v["cpus"], "", "the stand-in has no cpu controller: the limit is said, not set");
    assert!(v["notes"][0].as_str().unwrap().contains("no cpu controller"), "{v}");
    assert_eq!(v["memory"], "1GiB");
    let c = e.calls();
    assert!(c.contains("manifest|inspect|docker.io/library/ubuntu:24.04"), "{c}");
    assert!(c.contains(&format!("pull|--quiet|docker.io/library/ubuntu@{DIGEST}")), "pulled by its digest: {c}");
    assert!(c.contains(&format!("tag|docker.io/library/ubuntu@{DIGEST}|docker.io/library/ubuntu:24.04")), "{c}");
    assert!(c.contains("create|--name|ao-example-ctr|--interactive|--tty|--memory|1g|docker.io/library/ubuntu:24.04"), "a terminal by default: {c}");
    assert!(!c.contains("|start|"), "create does not start: {c}");
    // held now: not pulled again
    e.forget_calls();
    let v = e.json(&["pull", "image", "--source", "docker.io/library/ubuntu:24.04"]);
    assert_eq!(v["pulled"], false);
    assert!(!e.calls().contains("pull|"), "{}", e.calls());
    let ev = e.events();
    assert!(ev.iter().any(|x| x["command"] == "create container" && x["outcome"] == "ok"), "{ev:?}");
}

#[test]
fn a_registry_whose_content_differs_is_refused() {
    let e = Estate::new();
    std::fs::write(e.stub().join("pull-digest"), format!("sha256:{:064}", 9)).unwrap();
    let o = e.run(&["pull", "image", "--source", "docker.io/library/ubuntu:24.04"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("VCFT1061E"), "{}", text(&o));
    assert!(e.calls().contains("rmi|--force|"), "what was pulled is removed: {}", e.calls());
    assert!(!e.calls().contains("tag|"), "never tagged: {}", e.calls());
    // a pinned digest that is no digest
    let o = e.run(&["pull", "image", "--source", "ubuntu:24.04", "--digest", "sha256:abc"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("VCFT1034E"), "{}", text(&o));
    // no index to read: refused with the reason
    std::fs::remove_file(e.stub().join("index-digest")).unwrap();
    let o = e.run(&["pull", "image", "--source", "docker.io/library/debian:12"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("VCFT1062E") && text(&o).contains("manifest unknown"), "{}", text(&o));
}

#[test]
fn the_power_acts_from_each_state() {
    let e = Estate::new();
    e.container("web", "created", &[]);
    let v = e.json(&["start", "container", "--container", "web"]);
    assert_eq!((v["state_before"].as_str(), v["state"].as_str()), (Some("created"), Some("running")));
    assert!(e.calls().contains("start|web"));
    // the other order is the same command
    let v = e.json(&["container", "pause", "--container", "podman:///user/web"]);
    assert_eq!(v["state"], "paused");
    let o = e.run(&["start", "container", "--container", "web"]);
    assert_eq!(o.status.code(), Some(1), "a paused one is not started: {}", text(&o));
    assert!(text(&o).contains("VCFT1029E"), "{}", text(&o));
    e.json(&["resume", "container", "--container", "web"]);
    let v = e.json(&["start", "container", "--container", "web"]);
    assert_eq!(v["detail"], "nothing to do");
    let v = e.json(&["stop", "container", "--container", "web", "--timeout", "3"]);
    assert_eq!(v["state"], "exited");
    assert!(e.calls().contains("stop|--time|3|web"), "{}", e.calls());
    let o = e.run(&["kill", "container", "--container", "web"]);
    assert_eq!(o.status.code(), Some(1), "an exited one is not signalled: {}", text(&o));
    let o = e.run(&["delete", "container", "--container", "web"]);
    assert!(o.status.success(), "an exited one is deleted without --force: {}", text(&o));
    assert_eq!(e.state("web"), "");
    let ev = e.events();
    assert!(ev.iter().any(|x| x["command"] == "pause container"), "the other order is recorded by its command: {ev:?}");
    assert!(ev.iter().any(|x| x["outcome"] == "refused"), "{ev:?}");
}

// tests: list events
#[test]
fn an_act_under_a_session_is_recorded_under_the_sessions_account() {
    let e = Estate::new();
    // ao-user's stand-in ($AO_HOME/bin): whoami names the account of the session it is handed, and of no other
    let bin = e.d.path().join("home/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let who = bin.join("aoex-usrm");
    std::fs::write(&who, "#!/bin/sh\n[ \"$1\" = whoami ] || exit 2\n[ -e \"$AO_SESSION_FILE\" ] && exit 2\ncase \"$AO_SESSION\" in\n  tok-adm) echo '{\"user\":\"adm\",\"roles\":[\"administrator\"]}' ;;\n  *) echo 'the session is not valid' >&2; exit 1 ;;\nesac\n").unwrap();
    make_executable(&who);
    let act = |verb: &str, session: Option<&str>, user: Option<&str>| {
        let mut c = e.cmd(&[verb, "container", "--container", "web"]);
        c.env_remove("AO_USER").env_remove("USER").env_remove("LOGNAME");
        if let Some(s) = session {
            c.env("AO_SESSION", s);
        }
        if let Some(u) = user {
            c.env("USER", u);
        }
        let o = c.output().unwrap();
        assert!(o.status.success(), "{verb}: {}", text(&o));
        e.events().last().unwrap()["user"].as_str().unwrap().to_string()
    };
    e.container("web", "exited", &[]);
    // the GUI daemon's call: its service user's environment, the caller's session
    assert_eq!(act("start", Some("tok-adm"), Some("svc-guip")), "adm", "the session's account, not the daemon's OS user");
    // …and with no OS user in the environment (a unit without User=): never `unknown`
    assert_eq!(act("stop", Some("tok-adm"), None), "adm");
    // a session ao-user does not take names nobody: the OS user
    assert_eq!(act("start", Some("tok-gone"), Some("svc-guip")), "svc-guip");
    // no session: the OS user; neither: unknown
    assert_eq!(act("stop", None, Some("op")), "op");
    assert_eq!(act("start", None, None), "unknown");
}

#[test]
fn an_ao_workload_is_refused_and_a_dry_run_changes_nothing() {
    let e = Estate::new();
    e.container("drill1", "running", &[("ao.owner", "prot")]);
    let o = e.run(&["stop", "container", "--container", "drill1"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("VCFT1028E") && text(&o).contains("prot"), "{}", text(&o));
    assert_eq!(e.state("drill1"), "running");
    e.container("web", "running", &[]);
    e.forget_calls();
    let v = e.json(&["delete", "container", "--container", "web", "--force", "true", "--dry-run", "true"]);
    assert_eq!(v["dry_run"], true);
    assert!(v["would_run"][0].as_str().unwrap().ends_with("rm --force --time 0 web"), "{v}");
    assert_eq!(e.state("web"), "running");
    assert!(!e.calls().contains("rm|"), "{}", e.calls());
    let o = e.run(&["delete", "container", "--container", "web"]);
    assert_eq!(o.status.code(), Some(1), "a running one needs --force: {}", text(&o));
}

#[test]
fn snapshots_commit_and_revert_and_a_rootless_checkpoint_is_refused() {
    let e = Estate::new();
    e.container("web", "running", &[]);
    let v = e.json(&["create", "snapshot", "--container", "web", "--name", "before-patch"]);
    assert_eq!((v["kind"].as_str(), v["image"].as_str()), (Some("commit"), Some("localhost/vcft-snapshot/web:before-patch")));
    assert!(e.calls().contains("commit|--quiet|--change|LABEL ao.vcft.snapshot=before-patch|--change|LABEL ao.vcft.snapshot.of=podman:///user/web"), "{}", e.calls());
    e.forget_calls();
    let v = e.json(&["revert", "snapshot", "--container", "web", "--name", "before-patch"]);
    assert_eq!(v["state"], "running", "{v}");
    let c = e.calls();
    let order: Vec<&str> = c.lines().filter(|l| ["tag|", "container|clone|", "rm|", "rename|", "start|"].iter().any(|p| l.starts_with(p))).collect();
    assert_eq!(order, vec!["tag|localhost/vcft-snapshot/web:before-patch|localhost/vcft/web:reverted-before-patch", "container|clone|web|web-vcft-revert|localhost/vcft/web:reverted-before-patch", "rename|web|web-vcft-aside", "rename|web-vcft-revert|web", "start|web", "rm|--force|--time|0|web-vcft-aside"], "{c}");
    e.forget_calls();
    let o = e.run(&["create", "snapshot", "--container", "web", "--name", "cp1", "--snapshot-kind", "checkpoint"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("VCFT1052E"), "{}", text(&o));
    assert!(!e.calls().contains("checkpoint"), "the engine is not asked: {}", e.calls());
    // the released form of a checkpoint runs as its new form
    let o = e.run(&["container", "checkpoint", "--container", "web", "--name", "cp2"]);
    assert!(text(&o).contains("VCFT1010W") && text(&o).contains("create snapshot --snapshot-kind checkpoint") && text(&o).contains("VCFT1052E"), "{}", text(&o));
    // rootful: the checkpoint is taken
    std::fs::write(e.stub().join("rootful"), "").unwrap();
    let v = e.json(&["create", "snapshot", "--container", "web", "--name", "cp3", "--snapshot-kind", "checkpoint"]);
    assert_eq!(v["kind"], "checkpoint");
    assert!(e.calls().contains("container|checkpoint|--export|"), "{}", e.calls());
    let l = e.json(&["list", "snapshots", "--container", "web"]);
    assert!(l["snapshots"].as_array().unwrap().iter().any(|s| s["name"] == "cp3" && s["kind"] == "checkpoint"), "{l}");
}

/// AN ATTACH THAT FAILS IS A FAILED COMMAND: `attach container` ends with
/// podman's exit code (the main process's, or 125 where the attach itself
/// failed) — it always ended 0, whatever podman said; the session is
/// recorded closed with how it ended either way.
// tests: attach container
#[test]
fn an_attach_ends_with_the_engines_exit_code() {
    let e = Estate::new();
    e.container("web", "running", &[]);
    let o = e.run(&["attach", "container", "--container", "web"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(e.calls().contains("attach|web"), "{}", e.calls());
    for (rc, want) in [("125", 125), ("3", 3)] {
        std::fs::write(e.stub().join("attach-exit"), rc).unwrap();
        let o = e.run(&["attach", "container", "--container", "web"]);
        assert_eq!(o.status.code(), Some(want), "podman attach ended {rc}: {}", text(&o));
        assert!(text(&o).contains(&format!("exit {rc}")), "the session's end names it: {}", text(&o));
    }
    let closed: Vec<String> = e.events().iter().filter(|x| x["command"] == "attach container" && x["outcome"] == "closed").map(|x| x["detail"].as_str().unwrap_or_default().to_string()).collect();
    assert_eq!(closed, ["exit 0", "exit 125", "exit 3"], "every session is recorded closed");
    // a container that is not running is refused before the engine is asked
    e.container("off", "exited", &[]);
    let o = e.run(&["attach", "container", "--container", "off"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
}

#[test]
fn an_unreachable_engine_and_a_provider_not_built() {
    let e = Estate::new();
    std::fs::write(e.stub().join("unreachable"), "").unwrap();
    let v = e.json(&["list", "containers"]);
    assert_eq!(v["containers"].as_array().unwrap().len(), 0);
    assert!(v["unreached"][0]["reason"].as_str().unwrap().contains("unable to connect to Podman"), "{v}");
    let o = e.run(&["start", "container", "--container", "web"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("VCFT1012E"), "{}", text(&o));
    let o = e.run(&["start", "container", "--container", "openvz://n1/101"]);
    // every provider of the table has a client or is declared: a declared one is refused with its reason
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("VCFT1029E") && text(&o).contains("declared only"), "{}", text(&o));
    // verify engine on it: no client to reach — the provider is not built, exit 2 (not "not reached")
    let o = e.run(&["verify", "engine", "--engine", "openvz://n1"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("VCFT1015E") && text(&o).contains("closed source") && !text(&o).contains("VCFT1012E"), "{}", text(&o));
    let o = e.run(&["start", "container", "--container", "web; rm -rf /"]);
    assert_eq!(o.status.code(), Some(1), "a name is a name: {}", text(&o));
    assert!(text(&o).contains("VCFT1014E"), "{}", text(&o));
}

#[test]
fn the_engine_registry() {
    let e = Estate::new();
    let v = e.json(&["list", "engines"]);
    assert_eq!(v["engines"][0]["uri"], "podman:///user", "none registered: the default engine");
    assert_eq!(v["engines"][0]["registered"], false);
    e.json(&["add", "engine", "--engine", "podman://h1", "--name", "h1"]);
    let o = e.run(&["add", "engine", "--engine", "podman://h1"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let v = e.json(&["list", "engines"]);
    assert_eq!(v["engines"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["engines"][0]["name"], "h1");
    assert!(v["engines"][0]["connection"].as_str().unwrap().contains("ssh://h1/run/podman/podman.sock"), "{v}");
    let v = e.json(&["add", "engine", "--engine", "openvz://n2"]);
    assert_eq!(v["built"], false);
    e.json(&["remove", "engine", "--engine", "podman://h1"]);
    let o = e.run(&["remove", "engine", "--engine", "podman://h1"]);
    assert_eq!(o.status.code(), Some(1));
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
