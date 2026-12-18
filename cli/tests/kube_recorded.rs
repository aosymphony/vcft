//! THE KUBERNETES COMMANDS, AGAINST RECORDED ANSWERS — the binary run as a
//! person runs it, its credentials naming a stand-in API on a local socket
//! that answers what a real cluster answered (lib/kube/tests/fixtures,
//! recorded from kind, Kubernetes v1.37.0) and keeps every request: the
//! lists and the shows read them, the changes make exactly the calls the
//! API takes — and a dry run makes none.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

const BIN: &str = env!("CARGO_BIN_EXE_aoex-vcft");
const POD: &str = "web-d7d9dff85-k8cfm";

macro_rules! fixture {
    ($n:literal) => {
        include_str!(concat!("../../lib/kube/tests/fixtures/", $n))
    };
}

/// One request the stand-in took: (method, path with query, authorization, body).
type Seen = Arc<Mutex<Vec<(String, String, String, String)>>>;

fn answer(method: &str, path: &str, body: &str, reader: bool) -> (u16, String) {
    let ns = "/api/v1/namespaces/vcft-test";
    let apps = "/apis/apps/v1/namespaces/vcft-test";
    let bare = path.split('?').next().unwrap_or(path);
    let ok = |s: &str| (200, s.to_string());
    let rs = format!("{apps}/replicasets/{}", POD.rsplit_once('-').unwrap().0);
    match (method, bare) {
        ("GET", "/version") => ok(fixture!("version.json")),
        ("GET", "/api/v1/namespaces") => ok(fixture!("namespaces.json")),
        ("GET", "/api/v1/nodes") => ok(r#"{"kind":"NodeList","items":[{"metadata":{"name":"vcft-k8s-control-plane"}}]}"#),
        ("GET", "/api/v1/pods") => ok(fixture!("pods.json")),
        ("GET", p) if p == format!("{ns}/pods") => ok(fixture!("pods.json")),
        ("GET", p) if p == format!("{ns}/pods/{POD}") => ok(fixture!("pod-web.json")),
        ("GET", p) if p == format!("{ns}/pods/bare") => ok(fixture!("pod-bare.json")),
        // a pod whose one container never started (the image is not pulled): not running, not ready
        ("GET", p) if p == format!("{ns}/pods/stuck") => ok(r#"{"kind":"Pod","metadata":{"namespace":"vcft-test","name":"stuck"},"spec":{"nodeName":"vcft-k8s-control-plane","containers":[{"name":"app","image":"registry.invalid/none:1"}]},"status":{"phase":"Pending","containerStatuses":[{"name":"app","ready":false,"restartCount":0,"state":{"waiting":{"reason":"ImagePullBackOff"}}}]}}"#),
        ("GET", p) if p == format!("{ns}/pods/{POD}/log") => ok(fixture!("log-web.txt")),
        ("DELETE", p) if p == format!("{ns}/pods/{POD}") && !reader => ok(fixture!("pod-web.json")),
        ("GET", "/apis/apps/v1/deployments") => ok(fixture!("deployments.json")),
        ("GET", "/apis/apps/v1/statefulsets") => ok(fixture!("statefulsets.json")),
        ("GET", "/apis/apps/v1/daemonsets") => ok(fixture!("daemonsets-kube-system.json")),
        ("GET", p) if p == format!("{apps}/deployments/web") => ok(fixture!("deployment-web.json")),
        ("GET", p) if p == rs => ok(fixture!("replicaset-web.json")),
        ("PATCH", p) if p == format!("{apps}/deployments/web") && !reader => ok(fixture!("deployment-web.json")),
        ("PATCH", p) if p == format!("{apps}/deployments/web/scale") && !reader => ok(&fixture!("scale-web.json").replace(r#""spec":{"replicas":2}"#, r#""spec":{"replicas":5}"#)),
        ("POST", "/apis/authorization.k8s.io/v1/selfsubjectaccessreviews") => {
            let asked: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
            let a = &asked["spec"]["resourceAttributes"];
            let reads = matches!(a["verb"].as_str(), Some("list" | "get")) && a["subresource"] != "exec";
            (201, if reads || !reader { fixture!("ssar-allowed.json") } else { fixture!("ssar-denied.json") }.to_string())
        }
        ("PATCH" | "DELETE", _) if reader => (403, fixture!("forbidden-anonymous.json").to_string()),
        _ => (404, r#"{"kind":"Status","status":"Failure","message":"the server could not find the requested resource","reason":"NotFound","code":404}"#.to_string()),
    }
}

/// The stand-in API: one request a connection, as curl makes them.
fn stand_in(reader: bool) -> (u16, Seen) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let seen: Seen = Arc::default();
    let keep = seen.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let keep = keep.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut w = s;
                let mut first = String::new();
                if r.read_line(&mut first).unwrap_or(0) == 0 {
                    return;
                }
                let (mut len, mut auth) = (0usize, String::new());
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        match k.to_ascii_lowercase().as_str() {
                            "content-length" => len = v.trim().parse().unwrap_or(0),
                            "authorization" => auth = v.trim().to_string(),
                            _ => {}
                        }
                    }
                }
                let mut body = vec![0u8; len];
                let _ = r.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).to_string();
                let mut words = first.split_whitespace();
                let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
                let (status, text) = answer(&method, &path, &body, reader);
                keep.lock().unwrap().push((method, path, auth, body));
                let _ = write!(w, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
            });
        }
    });
    (port, seen)
}

struct Estate {
    d: tempfile::TempDir,
    /// the platform's URI
    k: String,
    seen: Seen,
}

impl Estate {
    fn new(reader: bool) -> Estate {
        use std::os::unix::fs::PermissionsExt;
        let (port, seen) = stand_in(reader);
        let d = tempfile::tempdir().unwrap();
        let creds = d.path().join("home/config/vcft/credentials");
        std::fs::create_dir_all(&creds).unwrap();
        for s in ["data", "user"] {
            std::fs::create_dir_all(d.path().join(s)).unwrap();
        }
        let f = creds.join(format!("kubernetes_127.0.0.1_{port}.env"));
        std::fs::write(&f, format!("URL=http://127.0.0.1:{port}\nTOKEN=recorded-s3cr3t\n")).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        Estate { d, k: format!("kubernetes://127.0.0.1:{port}"), seen }
    }
    fn home(&self) -> PathBuf {
        self.d.path().join("home")
    }
    /// Run a command: (exit code, stdout, stderr).
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let o = Command::new(BIN)
            .args(args)
            .env("AO_HOME", self.home())
            .env("AO_DATA", self.d.path().join("data"))
            .env("HOME", self.d.path().join("user"))
            .env("AO_USERS_FILE", self.d.path().join("no-accounts.toml"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("AO_SESSION")
            .env_remove("AO_VCFT_ENGINE_DEFAULT")
            .env_remove("AO_VCFT_ENGINES_FILE")
            .env_remove("AO_VCFT_EVENTS_FILE")
            .env_remove("AO_CFGS_CATALOGUE_ROOT")
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
    }
    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut a = args.to_vec();
        a.extend(["--output", "json"]);
        let (code, out, err) = self.run(&a);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?} (exit {code}): {e}\n{out}\n{err}"))
    }
    /// The changing requests the stand-in took.
    fn changes(&self) -> Vec<(String, String, String)> {
        self.seen.lock().unwrap().iter().filter(|(m, p, _, _)| m != "GET" && !p.ends_with("/selfsubjectaccessreviews")).map(|(m, p, _, b)| (m.clone(), p.clone(), b.clone())).collect()
    }
}

// tests: verify engine
#[test]
fn verify_reaches_the_cluster_and_names_every_missing_grant() {
    let e = Estate::new(true);
    let (code, out, err) = e.run(&["verify", "engine", "--engine", &e.k]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(err.contains("VCFT1090S") && err.contains("reached: Kubernetes v1.37.0, by token, for the cluster; the levels its credentials hold: read"), "{err}");
    assert_eq!(err.matches("VCFT1091W").count(), 8, "{err}");
    assert!(err.contains(r#"may not patch deployments/scale in the cluster — `scale workload (a Deployment)` will be refused; the missing grant: apiGroups: ["apps"], resources: ["deployments/scale"], verbs: ["patch"]"#), "{err}");
    assert!(out.contains("1 node(s), 6 namespace(s), 6 container(s) in 4 pod(s)"), "{out}");
    assert!(!out.contains("recorded-s3cr3t") && !err.contains("recorded-s3cr3t"), "the token is never said");
    let v = e.json(&["verify", "engine", "--engine", &e.k]);
    assert_eq!((v["ok"].as_bool(), v["provider"].as_str(), v["type"].as_str(), v["version"].as_str(), v["missing"].as_u64(), v["auth"].as_str()), (Some(true), Some("kubernetes"), Some("orchestrator"), Some("v1.37.0"), Some(8), Some("token")));
    assert_eq!(v["rights"].as_array().unwrap().len(), 18);
    // every request carried the token as its bearer; the reviews stored nothing else
    assert!(e.seen.lock().unwrap().iter().all(|(_, _, auth, _)| auth == "Bearer recorded-s3cr3t"));
    assert!(e.changes().is_empty());
    // an operator's credentials hold every level
    let o = Estate::new(false);
    let v = o.json(&["verify", "engine", "--engine", &o.k]);
    assert_eq!((v["levels"].clone(), v["missing"].as_u64()), (serde_json::json!(["read", "operate", "console"]), Some(0)));
}

// tests: verify engine, list containers, probe engine
#[test]
fn a_platform_without_credentials_or_not_listening_says_why() {
    let e = Estate::new(true);
    let (code, _, err) = e.run(&["verify", "engine", "--engine", "kubernetes://nowhere.example"]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1012E") && err.contains("the platform has no credentials") && err.contains("nowhere.example.env"), "{err}");
    // credentials that name a port nothing listens on
    use std::os::unix::fs::PermissionsExt;
    let f = e.home().join("config/vcft/credentials/k8s_127.0.0.1_1.env");
    std::fs::write(&f, "URL=http://127.0.0.1:1\nTOKEN=x\n").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (code, _, err) = e.run(&["verify", "engine", "--engine", "k8s://127.0.0.1:1"]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1012E"), "{err}");
    let v = e.json(&["list", "containers", "--platform", "k8s://127.0.0.1:1"]);
    assert_eq!((v["containers"].as_array().unwrap().len(), v["unreached"][0]["engine"].as_str()), (0, Some("k8s://127.0.0.1:1")), "an unreached platform is named, nothing is made up");
    let v = e.json(&["probe", "engine", "--engine", "k8s://127.0.0.1:1"]);
    assert_eq!(v["engines"][0]["state"], "stopped");
    // credentials others may read are refused
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    let (_, _, err) = e.run(&["verify", "engine", "--engine", "k8s://127.0.0.1:1"]);
    assert!(err.contains("chmod 600"), "{err}");
}

// tests: list containers, list pods, list workloads, add engine, list engines, remove engine
#[test]
fn a_registered_cluster_joins_the_lists_of_every_engine() {
    let e = Estate::new(true);
    let (code, _, err) = e.run(&["add", "engine", "--engine", &e.k, "--name", "kind"]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("added as kind (Kubernetes"), "{err}");
    let (code, _, err) = e.run(&["add", "engine", "--engine", &format!("{}/vcft-test", e.k)]);
    assert_eq!(code, 1, "a namespace is no platform: {err}");
    let v = e.json(&["list", "engines"]);
    assert_eq!((v["engines"][0]["provider"].as_str(), v["engines"][0]["built"].as_bool(), v["engines"][0]["state"].as_str(), v["engines"][0]["reason"].as_str()), (Some("kubernetes"), Some(true), Some("running"), Some("Kubernetes v1.37.0")));
    let v = e.json(&["list", "containers"]);
    let rows = v["containers"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["name"].as_str().unwrap()).collect::<Vec<_>>(), ["bare/main", "db-0/db", "web-d7d9dff85-k8cfm/app", "web-d7d9dff85-k8cfm/side", "web-d7d9dff85-xc8z7/app", "web-d7d9dff85-xc8z7/side"]);
    let app = rows.iter().find(|r| r["name"] == format!("{POD}/app")).unwrap();
    assert_eq!(app["uri"], format!("{}/vcft-test/{POD}/app", e.k));
    assert_eq!((app["engine"].as_str(), app["state"].as_str(), app["image"].as_str(), app["pod"].as_str(), app["namespace"].as_str(), app["workload"].as_str()), (Some(e.k.as_str()), Some("running"), Some("docker.io/library/alpine:3.20"), Some(POD), Some("vcft-test"), Some("deployment/web")));
    assert_eq!(app["ports"], serde_json::json!(["8080/TCP"]));
    // by a label: the pods' labels
    let v = e.json(&["list", "containers", "--label", "app=db"]);
    assert_eq!(v["containers"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect::<Vec<_>>(), ["db-0/db"]);
    // one namespace of the platform
    let v = e.json(&["list", "pods", "--engine", &format!("{}/vcft-test", e.k)]);
    let pods = v["pods"].as_array().unwrap();
    assert!(pods.iter().any(|p| p["name"] == "bare" && p["workload"] == "" && p["status"] == "Running"));
    assert!(pods.iter().any(|p| p["name"] == POD && p["containers"].as_array().unwrap().len() == 2 && p["uri"] == format!("{}/vcft-test/pod/{POD}", e.k)));
    assert!(e.seen.lock().unwrap().iter().any(|(_, p, _, _)| p == "/api/v1/namespaces/vcft-test/pods"));
    let v = e.json(&["list", "workloads"]);
    let ws: Vec<_> = v["workloads"].as_array().unwrap().iter().map(|w| format!("{}/{}/{} {}/{}", w["namespace"].as_str().unwrap(), w["kind"].as_str().unwrap(), w["name"].as_str().unwrap(), w["ready"], w["replicas"])).collect();
    assert_eq!(ws, ["vcft-test/deployment/web 2/2", "vcft-test/statefulset/db 1/1", "kube-system/daemonset/kindnet 1/1", "kube-system/daemonset/kube-proxy 1/1"]);
    let (code, _, err) = e.run(&["list", "workloads", "--platform", "podman:///user"]);
    assert_eq!(code, 1, "the workloads are a cluster's: {err}");
    assert_eq!(e.run(&["remove", "engine", "--engine", &e.k]).0, 0);
    assert!(e.changes().is_empty(), "reading changes nothing");
}

// tests: add platform, list platforms, verify platform, remove platform
#[test]
fn a_cluster_is_a_platform_with_its_credentials_in_the_platforms_store() {
    use std::os::unix::fs::PermissionsExt;
    let e = Estate::new(false);
    // the store's file of the estate is taken away: the platform is added with its credentials
    let stored = e.home().join(format!("config/vcft/credentials/{}.env", e.k.replace("://", "_").replace(':', "_")));
    let given = e.d.path().join("given.env");
    std::fs::rename(&stored, &given).unwrap();
    let v = e.json(&["list", "platforms"]);
    let k = v["providers"].as_array().unwrap().iter().find(|p| p["id"] == "kubernetes").unwrap();
    assert_eq!((k["built"].as_bool(), k["type"].as_str(), k["type_title"].as_str()), (Some(true), Some("orchestrator"), Some("Container orchestrators")));
    assert!(k["keys"].as_array().unwrap().iter().any(|x| x == "KUBECONFIG") && k["form"].as_str().unwrap().starts_with("kubernetes://<api-server>"), "{k}");
    assert_eq!(k["schemes"], serde_json::json!(["kubernetes", "k8s", "openshift", "okd", "k3s"]));
    // credentials that name no way to log in, or a key that is none, are refused
    let bad = e.d.path().join("bad.env");
    for text in ["URL=http://127.0.0.1:1\n", "TOKEN=x\nPASSWORD=y\n", "TOKEN_FILE=relative/token\n"] {
        std::fs::write(&bad, text).unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o600)).unwrap();
        let (code, _, err) = e.run(&["add", "platform", "--platform", &e.k, "--credentials", bad.to_str().unwrap()]);
        assert_eq!(code, 1, "{text}: {err}");
        assert!(err.contains("VCFT1029E") && !err.contains("=x"), "{text}: {err}");
    }
    let (code, _, err) = e.run(&["add", "platform", "--platform", &format!("{}/vcft-test", e.k), "--credentials", given.to_str().unwrap()]);
    assert_eq!(code, 1, "a namespace is no platform: {err}");
    let v = e.json(&["add", "platform", "--platform", &e.k, "--name", "kind", "--credentials", given.to_str().unwrap()]);
    assert_eq!((v["added"].as_bool(), v["platform"]["provider"].as_str(), v["platform"]["state"].as_str(), v["platform"]["type"].as_str(), v["platform"]["credentials"].as_bool()), (Some(true), Some("kubernetes"), Some("configured"), Some("orchestrator"), Some(true)));
    assert_eq!(v["keys"], serde_json::json!(["TOKEN", "URL"]));
    assert_eq!(std::fs::metadata(&stored).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!v.to_string().contains("recorded-s3cr3t"), "the credentials are never answered");
    // verify platform is the cluster's verification: every right asked
    let v = e.json(&["verify", "platform", "--platform", &e.k]);
    assert_eq!((v["reached"].as_bool(), v["provider"].as_str(), v["type"].as_str(), v["missing"].as_u64(), v["rights"].as_array().map(Vec::len)), (Some(true), Some("kubernetes"), Some("orchestrator"), Some(0), Some(18)));
    let v = e.json(&["list", "platforms"]);
    assert_eq!((v["count"].as_u64(), v["platforms"][0]["name"].as_str(), v["platforms"][0]["transport"].as_str()), (Some(1), Some("kind"), Some("https")));
    let v = e.json(&["list", "containers"]);
    assert_eq!(v["containers"].as_array().unwrap().len(), 6);
    let v = e.json(&["remove", "platform", "--platform", &e.k]);
    assert_eq!((v["removed"].as_bool(), v["credentials_forgotten"].as_bool()), (Some(true), Some(true)));
    assert!(!stored.exists());
    let (code, _, err) = e.run(&["verify", "platform", "--platform", &e.k]);
    assert_eq!(code, 1);
    assert!(err.contains("the platform has no credentials"), "{err}");
}

// tests: show container, status container
#[test]
fn a_container_that_never_started_is_not_running_and_not_ready() {
    let e = Estate::new(true);
    let c = format!("{}/vcft-test/stuck/app", e.k);
    // show_container: running is false and the health "not ready" where the container waits (its state: created)
    let v = e.json(&["show", "container", "--container", &c]);
    assert_eq!((v["running"].as_bool(), v["state"].as_str()), (Some(false), Some("created")), "{v}");
    let v = e.json(&["status", "container", "--container", &c]);
    assert_eq!((v["running"].as_bool(), v["health"].as_str()), (Some(false), Some("not ready")), "{v}");
}

// tests: show container, status container, show pod, logs container
#[test]
fn a_container_is_shown_and_its_log_read() {
    let e = Estate::new(true);
    let c = format!("{}/vcft-test/{POD}/app", e.k);
    let (code, out, _) = e.run(&["show", "container", "--container", &c]);
    assert_eq!(code, 0);
    assert!(out.starts_with(&format!("app — {c}\nstate: running (Running)\nimage: docker.io/library/alpine:3.20\n")) && out.contains("workload: deployment/web") && out.contains("ports: 8080/TCP"), "{out}");
    // no container named: the pod's first
    let v = e.json(&["show", "container", "--container", &format!("{}/vcft-test/{POD}", e.k)]);
    assert_eq!((v["uri"].as_str(), v["container"].as_str(), v["running"].as_bool()), (Some(c.as_str()), Some("app"), Some(true)));
    let (code, out, err) = e.run(&["status", "container", "--container", &format!("{}/vcft-test/{POD}/side", e.k)]);
    assert_eq!(code, 0);
    assert!(out.trim().ends_with("/side: running") && err.contains("VCFT1033I"), "{out}{err}");
    let (code, _, err) = e.run(&["show", "container", "--container", &format!("{}/vcft-test/{POD}/nosuch", e.k)]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1013E") && err.contains("its containers: app, side"), "{err}");
    let (code, _, err) = e.run(&["show", "container", "--container", &format!("{}/vcft-test/nosuch", e.k)]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1045E") && err.contains("no pod vcft-test/nosuch"), "{err}");
    let v = e.json(&["show", "pod", "--pod", &format!("{}/vcft-test/pod/bare", e.k)]);
    assert_eq!((v["name"].as_str(), v["workload"].as_str(), v["pod"]["containers"][0]["name"].as_str()), (Some("bare"), Some(""), Some("main")));
    let (code, out, _) = e.run(&["logs", "container", "--container", &c, "--tail", "3"]);
    assert_eq!(code, 0);
    assert_eq!(out.lines().count(), 3);
    assert!(out.lines().all(|l| l.starts_with("web line ")));
    assert!(e.seen.lock().unwrap().iter().any(|(_, p, _, _)| *p == format!("/api/v1/namespaces/vcft-test/pods/{POD}/log?container=app&tailLines=3")));
    let v = e.json(&["logs", "container", "--container", &c]);
    assert_eq!(v["lines"].as_array().unwrap().len(), 3);
    let (code, out, _) = e.run(&["logs", "container", "--container", &c, "--follow", "true", "--tail", "1"]);
    assert_eq!(code, 0);
    assert!(out.contains("web line "), "{out}");
    assert!(e.seen.lock().unwrap().iter().any(|(_, p, _, _)| p.ends_with("&tailLines=1&follow=true")));
}

// tests: restart workload, restart container, restart pod
#[test]
fn a_restart_is_the_workloads_rollout_restart() {
    let e = Estate::new(false);
    let w = format!("{}/vcft-test/deployment/web", e.k);
    let (code, out, _) = e.run(&["restart", "workload", "--workload", &w, "--dry-run", "true"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("would call: PATCH http://127.0.0.1:") && out.contains("/apis/apps/v1/namespaces/vcft-test/deployments/web {\"spec\":{\"template\":{\"metadata\":{\"annotations\":{\"kubectl.kubernetes.io/restartedAt\":") && out.contains("state now: 2/2 ready") && out.contains("nothing was changed"), "{out}");
    assert!(e.changes().is_empty(), "a dry run asks, it changes nothing");
    let v = e.json(&["restart", "workload", "--workload", &w]);
    assert_eq!((v["ok"].as_bool(), v["state_before"].as_str(), v["state"].as_str(), v["target"].as_str()), (Some(true), Some("2/2 ready"), Some("restarting"), Some(w.as_str())));
    let ch = e.changes();
    assert_eq!(ch.len(), 1);
    assert_eq!((ch[0].0.as_str(), ch[0].1.as_str()), ("PATCH", "/apis/apps/v1/namespaces/vcft-test/deployments/web"));
    let body: serde_json::Value = serde_json::from_str(&ch[0].2).unwrap();
    assert_eq!(body["spec"]["template"]["metadata"]["annotations"]["kubectl.kubernetes.io/restartedAt"], v["restarted_at"]);
    // a container's restart is its workload's (the ReplicaSet names the Deployment)
    let (code, out, err) = e.run(&["restart", "container", "--container", &format!("{}/vcft-test/{POD}/app", e.k)]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(&format!("{w}: 2/2 ready → restarting")) && out.contains("the workload of"), "{out}");
    assert_eq!(e.changes().len(), 2);
    // a bare pod has no workload to start it again
    for verb in ["container", "pod", "workload"] {
        let (code, _, err) = e.run(&["restart", verb, &format!("--{verb}"), &format!("{}/vcft-test/pod/bare", e.k)]);
        assert_eq!(code, 1);
        assert!(err.contains("VCFT1029E") && err.contains("it is a bare pod"), "{err}");
    }
    assert_eq!(e.changes().len(), 2);
    // recorded: two done, the refusals
    let v = e.json(&["list", "events", "--container", &w]);
    assert_eq!(v["events"].as_array().unwrap().iter().filter(|x| x["outcome"] == "ok").count(), 2);
    // credentials that lack the right: the API's refusal, in its words
    let r = Estate::new(true);
    let (code, _, err) = r.run(&["restart", "workload", "--workload", &format!("{}/vcft-test/deployment/web", r.k)]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1018E") && err.contains("the credentials lack the right (HTTP 403)"), "{err}");
}

// tests: scale workload
#[test]
fn a_scale_patches_the_workloads_scale() {
    let e = Estate::new(false);
    let w = format!("{}/vcft-test/deployment/web", e.k);
    let (code, out, _) = e.run(&["scale", "workload", "--workload", &w, "--replicas", "5", "--dry-run", "true"]);
    assert_eq!(code, 0);
    assert!(out.contains("would be scaled from 2 to 5 replica(s)") && out.contains("/deployments/web/scale {\"spec\":{\"replicas\":5}}"), "{out}");
    assert!(e.changes().is_empty());
    let v = e.json(&["scale", "workload", "--workload", &w, "--replicas", "5"]);
    assert_eq!((v["state_before"].as_str(), v["state"].as_str(), v["replicas"].as_u64()), (Some("2 replica(s)"), Some("5 replica(s)"), Some(5)));
    assert_eq!(e.changes(), [("PATCH".to_string(), "/apis/apps/v1/namespaces/vcft-test/deployments/web/scale".to_string(), r#"{"spec":{"replicas":5}}"#.to_string())]);
    for (args, want) in [
        (vec!["--workload", "K/kube-system/daemonset/kube-proxy", "--replicas", "2"], "has no replicas to scale"),
        (vec!["--workload", "K/vcft-test/deployment/web", "--replicas", "many"], "VCFT1034E"),
        (vec!["--workload", "K/vcft-test/pod/bare", "--replicas", "1"], "VCFT1014E"),
        (vec!["--workload", "podman:///user/web", "--replicas", "1"], "VCFT1014E"),
    ] {
        let args: Vec<String> = ["scale", "workload"].iter().map(|s| s.to_string()).chain(args.iter().map(|a| a.replace("K/", &format!("{}/", e.k)))).collect();
        let (code, _, err) = e.run(&args.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(code, 1, "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
    assert_eq!(e.changes().len(), 1);
}

// tests: delete pod
#[test]
fn a_pod_is_deleted_and_its_workload_named() {
    let e = Estate::new(false);
    let p = format!("{}/vcft-test/pod/{POD}", e.k);
    let (code, out, _) = e.run(&["delete", "pod", "--pod", &p, "--dry-run", "true"]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("would call: DELETE http://127.0.0.1:")) && out.contains(&format!("/api/v1/namespaces/vcft-test/pods/{POD}\n")) && out.contains("its deployment/web starts another in its place"), "{out}");
    assert!(e.changes().is_empty());
    let (code, out, _) = e.run(&["delete", "pod", "--pod", &p]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("{p}: Running → deleted — its deployment/web starts another in its place")), "{out}");
    let (code, _, _) = e.run(&["delete", "pod", "--pod", &p, "--force", "true"]);
    assert_eq!(code, 0);
    assert_eq!(e.changes().iter().map(|c| format!("{} {}", c.0, c.1)).collect::<Vec<_>>(), [format!("DELETE /api/v1/namespaces/vcft-test/pods/{POD}"), format!("DELETE /api/v1/namespaces/vcft-test/pods/{POD}?gracePeriodSeconds=0")]);
    let (code, _, err) = e.run(&["delete", "pod", "--pod", &format!("{}/vcft-test/pod/nosuch", e.k)]);
    assert_eq!(code, 1);
    assert!(err.contains("VCFT1045E"), "{err}");
}

// tests: pause container, create container, delete container, exec container
#[test]
fn an_engines_verb_a_cluster_has_none_of_is_refused_and_asks_nothing() {
    let e = Estate::new(false);
    let c = format!("{}/vcft-test/{POD}/app", e.k);
    for args in [vec!["pause", "container"], vec!["stop", "container"], vec!["delete", "container"], vec!["commit", "container"], vec!["top", "container"]] {
        let mut a = args.clone();
        a.extend(["--container", &c]);
        let (code, _, err) = e.run(&a);
        assert_eq!(code, 1, "{args:?}");
        assert!(err.contains("VCFT1029E") && err.contains("is not done on a Kubernetes platform"), "{args:?}: {err}");
    }
    assert!(e.seen.lock().unwrap().is_empty(), "nothing was asked of the cluster");
    // a session in a container whose upgrade the stand-in does not speak: said, exit 1, no session recorded as opened
    let (code, _, err) = e.run(&["exec", "container", "--container", &c, "--command", "id"]);
    assert_eq!(code, 1, "{err}");
    assert!(!err.contains("VCFT1070I"), "{err}");
}
