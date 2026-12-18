//! A KNOWN REGISTRY CHANGED, against a stand-in OCI registry
//! (specs/test/cli/fixtures/registry-stand-in.py, a real HTTP server on this
//! host) — hermetic: AO_HOME, AO_DATA, HOME under a temporary directory,
//! this package's binary only.
//!
//! * `update registry` renames a registry vcft keeps, asks it again before
//!   it is kept, keeps its login reference, and is an event;
//! * a dry run changes nothing; an update of a registry vcft does not know,
//!   one with nothing to change and one to another registry's name are
//!   refused and leave the file as it was.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const STAND_IN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../specs/test/cli/fixtures/registry-stand-in.py");

struct Estate {
    d: tempfile::TempDir,
    registries: Vec<Child>,
}

impl Drop for Estate {
    fn drop(&mut self) {
        for c in &mut self.registries {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Estate {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        for s in ["home", "data", "user"] {
            std::fs::create_dir_all(d.path().join(s)).unwrap();
        }
        Estate { d, registries: Vec::new() }
    }
    /// A stand-in registry on a port of its own: its `oci://` address.
    fn registry(&mut self, name: &str) -> String {
        let dir = self.d.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        self.registries.push(Command::new("python3").arg(STAND_IN).arg(&dir).spawn().expect("python3 runs the stand-in registry"));
        let port = wait_for(&dir.join("port"));
        format!("oci://127.0.0.1:{port}")
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("AO_HOME", self.d.path().join("home"))
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("REGISTRY_AUTH_FILE", self.d.path().join("no-auth.json"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("AO_SESSION")
            .env_remove("AO_PLUGIN_DIR")
            .env_remove("AO_WF_STEP")
            .env_remove("WLEN_JOB_ID")
            .env_remove("WLEN_FAST")
            .env_remove("AO_ACCESS_TOKEN")
            .env_remove("AO_ACCESS_CALLER")
            .env_remove("AO_RUN_ID")
            .env_remove("AO_STEP_ID")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT");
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
    fn refused(&self, args: &[&str], want: &str) {
        let o = self.run(args);
        assert!(!o.status.success(), "not refused: {args:?}");
        assert!(text(&o).contains(want), "{args:?} lacks `{want}`: {}", text(&o));
    }
    fn kept(&self) -> PathBuf {
        PathBuf::from(self.json(&["list", "registries"])["file"].as_str().unwrap())
    }
}

fn wait_for(p: &Path) -> String {
    for _ in 0..200 {
        if let Ok(t) = std::fs::read_to_string(p) {
            if !t.trim().is_empty() {
                return t.trim().to_string();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("{}: the stand-in registry did not start", p.display());
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

// tests: update registry, add registry, list registries
#[test]
fn an_update_renames_a_known_registry_after_asking_it_again() {
    let mut e = Estate::new();
    let (a, b) = (e.registry("reg-a"), e.registry("reg-b"));
    e.json(&["add", "registry", "--registry", &a, "--name", "rega"]);
    e.json(&["add", "registry", "--registry", &b, "--name", "regb"]);
    let file = e.kept();
    let before = std::fs::read_to_string(&file).unwrap();

    // a dry run says what would change and changes nothing
    let dry = e.json(&["update", "registry", "--registry", &a, "--name", "mirror", "--dry-run", "true"]);
    assert_eq!((dry["dry_run"].as_bool(), dry["registry"]["name"].as_str()), (Some(true), Some("mirror")));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    // refused, the file untouched: an unknown registry, nothing to change, another's name
    e.refused(&["update", "registry", "--registry", "oci://127.0.0.1:9", "--name", "x"], "no such registry");
    e.refused(&["update", "registry", "--registry", &a], "nothing to change");
    e.refused(&["update", "registry", "--registry", &a, "--name", "regb"], "the name regb is");
    e.refused(&["update", "registry", "--registry", &format!("{a}/team/web"), "--name", "x"], "a registry is its host alone");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    // the update: the registry is asked again, the new name kept, the other registry as it was
    let asked = std::fs::read_to_string(e.d.path().join("reg-a/asked")).unwrap_or_default().matches("/v2/").count();
    let up = e.json(&["update", "registry", "--registry", &a, "--name", "mirror"]);
    assert_eq!((up["ok"].as_bool(), up["changed"].as_bool(), up["registry"]["name"].as_str(), up["now"]["reached"].as_bool()), (Some(true), Some(true), Some("mirror"), Some(true)));
    assert!(std::fs::read_to_string(e.d.path().join("reg-a/asked")).unwrap().matches("/v2/").count() > asked, "asked before it is kept");
    let list = e.json(&["list", "registries"]);
    let names: Vec<(&str, &str)> = list["registries"].as_array().unwrap().iter().map(|r| (r["uri"].as_str().unwrap(), r["name"].as_str().unwrap())).collect();
    assert_eq!(names, [(a.as_str(), "mirror"), (b.as_str(), "regb")]);
    let ev = std::fs::read_to_string(e.d.path().join("data/vcft/events.jsonl")).unwrap_or_default();
    assert!(ev.lines().any(|l| l.contains("update registry") && l.contains(&a)), "the update is an event: {ev}");

    // a registry that no longer answers is not changed
    let mut c = e.registries.remove(1);
    let _ = c.kill();
    let _ = c.wait();
    e.refused(&["update", "registry", "--registry", &b, "--name", "gone"], "failed");
    assert!(std::fs::read_to_string(&file).unwrap().contains("regb"));
}
