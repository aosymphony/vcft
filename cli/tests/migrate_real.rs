//! A CONTAINER AND A POD MOVED WITH THE REAL PODMAN (docs/md/migration.md) —
//! with AO_VCFT_LIVE=1, between two stand-in nodes (lab/mod.rs). ao02 does
//! its steps itself, asked through the node API's stand-in.
//!
//! - every reason against a move is named, and nothing changed
//! - a container moves with its image by digest, its settings, its volume's
//!   data; it is gone here and runs there
//! - an image no registry has is copied with it
//! - one that does not run there is taken back and runs here again
//! - a pod moves with its containers
//! - a failover container moves: the estate has it on the other node, and the
//!   container watches leave it there

mod lab;

use lab::{Lab, IMAGE};

#[test]
// tests: migrate container, migrate pod, receive container
fn a_container_moves_to_the_other_node_and_one_that_does_not_run_there_comes_back() {
    if std::env::var("AO_VCFT_LIVE").as_deref() != Ok("1") {
        eprintln!("AO_VCFT_LIVE is not 1: the real podman is not used");
        return;
    }
    let mut lab = Lab::new();
    lab.serve_ao02();
    let lab = lab;
    let ran = |n: &str, a: &[&str]| {
        let o = lab.podman(n, a);
        assert!(o.status.success(), "{n} podman {a:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let refused = |a: &[&str], want: &str| {
        let o = lab.run("ao01", a, &[]);
        let t = String::from_utf8_lossy(&o.stderr).to_string();
        assert!(o.status.code() == Some(1) && t.contains(want), "{a:?} should say {want:?}: {t}");
    };
    ran("ao01", &["volume", "create", "--label", "team=a", "web-data"]);
    ran("ao01", &["run", "-d", "--name", "web", "--restart", "always", "--memory", "64m", "--stop-timeout", "1", "--label", "app=web", "-e", "MODE=prod", "-p", "127.0.0.1:18099:80", "-v", "web-data:/data", IMAGE, "sh", "-c", "echo kept >> /data/log; exec sleep 3600"]);
    let web = lab.target("ao01", "web");

    // AGAINST IT, by name: its volume, its own layer, the host, the place it is in
    refused(&["migrate", "container", "--container", &web, "--host", "host:ao02"], "the volume web-data is on this host's disk: --copy-storage");
    refused(&["migrate", "container", "--container", &web, "--host", "host:nosuch"], "no engine of host:nosuch");
    refused(&["migrate", "container", "--container", &web, "--host", "host:ao01"], "already");
    ran("ao01", &["exec", "web", "touch", "/etc/mine"]);
    refused(&["migrate", "container", "--container", &web, "--host", "host:ao02", "--copy-storage", "true"], "/etc/mine");
    ran("ao01", &["exec", "web", "rm", "/etc/mine"]);
    // … and there: the port
    ran("ao02", &["run", "-d", "--name", "other", "--stop-timeout", "1", "-p", "127.0.0.2:18099:80", IMAGE, "sleep", "3600"]);
    refused(&["migrate", "container", "--container", &web, "--host", "host:ao02", "--copy-storage", "true", "--discard-changes", "true"], "the port 18099/tcp is taken there by other");
    ran("ao02", &["rm", "-f", "other"]);

    // a must rule of the suite against the other host (a stand-in of `aoex vift list placement-rules`)
    let vift = std::env::temp_dir().join(format!("aoex-vift-rules-{}", std::process::id()));
    std::fs::write(&vift, "#!/bin/sh\necho '{\"rules\":[{\"name\":\"keep-off\",\"rule\":\"off\",\"workloads\":[\"app=web\"],\"hosts\":[\"ao02\"],\"strength\":\"must\"}]}'\n").unwrap();
    std::fs::set_permissions(&vift, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let o = lab.run("ao01", &["migrate", "container", "--container", &web, "--host", "host:ao02", "--copy-storage", "true", "--discard-changes", "true"], &[("AOEX_VIFT_BIN", vift.to_str().unwrap())]);
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(o.status.code() == Some(1) && said.contains("the rule keep-off: it keeps off ao02"), "{said}");
    let _ = std::fs::remove_file(&vift);

    // THE DRY RUN changes nothing
    let v = lab.ok("ao01", &["migrate", "container", "--container", &web, "--host", "host:ao02", "--copy-storage", "true", "--discard-changes", "true", "--dry-run", "true"]);
    assert_eq!(v["dry_run"], true, "{v}");
    assert!(v["would_run"].to_string().contains("volume export"), "{v}");
    assert_eq!((lab.state_of("ao01", "web"), lab.state_of("ao02", "web")), ("running".into(), "gone".into()));

    // IT MOVES
    let v = lab.ok("ao01", &["migrate", "container", "--container", &web, "--host", "host:ao02", "--copy-storage", "true", "--discard-changes", "true"]);
    assert_eq!((v["ok"].as_bool(), v["state"].as_str()), (Some(true), Some("running")), "{v}");
    assert_eq!(v["moved_to"], lab.target("ao02", "web").as_str());
    assert_eq!(v["copied_volumes"][0], "web-data");
    assert_eq!((lab.state_of("ao01", "web"), lab.state_of("ao02", "web")), ("gone".into(), "running".into()));
    assert_eq!(ran("ao02", &["exec", "web", "cat", "/data/log"]), "kept\nkept", "its data went along, and it started anew");
    assert_eq!(ran("ao02", &["container", "inspect", "--format", "{{.HostConfig.RestartPolicy.Name}} {{.HostConfig.Memory}} {{.Config.Labels.app}} {{.ImageName}}", "web"]), format!("always 67108864 web {IMAGE}"));
    assert!(ran("ao02", &["exec", "web", "env"]).contains("MODE=prod"));
    assert_eq!(ran("ao02", &["volume", "inspect", "--format", "{{.Labels.team}}", "web-data"]), "a");
    assert_eq!(ran("ao01", &["volume", "ls", "-q"]), "web-data", "its volume stays here");
    assert!(!lab.store().join("vcft/moves").read_dir().unwrap().flatten().any(|_| true), "the move's files are gone");
    assert!(lab.events("ao01").iter().any(|e| e["command"] == "migrate container" && e["outcome"] == "ok"));
    assert!(lab.events("ao02").iter().any(|e| e["command"] == "receive container" && e["outcome"] == "ok"));

    // AN IMAGE ONLY THIS HOST HAS, and a container that does not run there
    ran("ao01", &["tag", IMAGE, "localhost/own:1"]);
    ran("ao01", &["commit", "-q", "--change", "LABEL own=1", &ran("ao01", &["create", IMAGE, "true"]), "localhost/own:1"]);
    ran("ao01", &["run", "-d", "--name", "picky", "--stop-timeout", "1", "-v", "web-data:/data", "localhost/own:1", "sh", "-c", "grep -q twice /data/log && exit 7; echo twice >> /data/log; exec sleep 3600"]);
    let picky = lab.target("ao01", "picky");
    refused(&["migrate", "container", "--container", &picky, "--host", "host:ao02"], "is on this host only: --copy-storage");
    refused(&["migrate", "container", "--container", &picky, "--host", "host:ao02", "--copy-storage", "true"], "a volume web-data is there already");
    ran("ao02", &["rm", "-f", "web"]);
    ran("ao02", &["volume", "rm", "web-data"]);
    let o = lab.run("ao01", &["migrate", "container", "--container", &picky, "--host", "host:ao02", "--copy-storage", "true", "--output", "json"], &[]);
    let t = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(o.status.code() == Some(1) && t.contains("exit 7"), "{t}");
    assert_eq!(lab.state_of("ao02", "picky"), "gone");
    assert_eq!(ran("ao02", &["volume", "ls", "-q"]), "", "what was made there is taken back");
    assert!(t.contains("it runs here again"), "{t}");
    ran("ao01", &["rm", "-f", "picky"]);
    ran("ao01", &["run", "-d", "--name", "own", "--stop-timeout", "1", "localhost/own:1", "sleep", "3600"]);
    let v = lab.ok("ao01", &["migrate", "container", "--container", &lab.target("ao01", "own"), "--host", "host:ao02", "--copy-storage", "true"]);
    assert_eq!(v["copied_images"][0], "localhost/own:1", "{v}");
    assert_eq!(ran("ao02", &["container", "inspect", "--format", "{{.Config.Labels.own}}", "own"]), "1");

    // A POD with its containers
    ran("ao01", &["pod", "create", "--name", "app", "--label", "app=two", "-p", "127.0.0.1:18098:80"]);
    for c in ["app-a", "app-b"] {
        ran("ao01", &["run", "-d", "--pod", "app", "--name", c, "--stop-timeout", "1", IMAGE, "sleep", "3600"]);
    }
    refused(&["migrate", "container", "--container", &lab.target("ao01", "app-a"), "--host", "host:ao02"], "it is in the pod app");
    let v = lab.ok("ao01", &["migrate", "pod", "--pod", &lab.target("ao01", "pod/app"), "--host", "host:ao02"]);
    assert_eq!(v["state"], "running", "{v}");
    for c in ["app-a", "app-b"] {
        assert_eq!((lab.state_of("ao01", c), lab.state_of("ao02", c)), ("gone".into(), "running".into()));
    }
    assert_eq!(ran("ao02", &["pod", "inspect", "--format", "{{index .Labels \"app\"}} {{.State}}", "app"]), "two Running");
    assert_eq!(ran("ao01", &["pod", "ls", "-q"]), "");

    // ONE THAT FAILS OVER: the estate has it there
    ran("ao01", &["run", "-d", "--name", "db", "--stop-timeout", "1", IMAGE, "sleep", "3600"]);
    let (db, id) = (lab.target("ao01", "db"), lab.id("db"));
    lab.ok("ao01", &["add", "failover", "--container", &db]);
    refused(&["migrate", "container", "--container", &db, "--host", "host:ao02"], "the container watch does not run on ao02");
    lab.round("ao02", 1);
    lab.ok("ao01", &["migrate", "container", "--container", &db, "--host", "host:ao02"]);
    let st = vvft_failover::read_at(&lab.state()).unwrap();
    assert_eq!((st.containers[&id].host.as_str(), st.containers[&id].to.as_str(), st.containers[&id].moved_why.as_str()), ("ao02", "", "migrated"));
    lab.round("ao01", 1);
    lab.round("ao02", 2);
    assert_eq!((lab.state_of("ao01", "db"), lab.state_of("ao02", "db")), ("gone".into(), "running".into()));
}
