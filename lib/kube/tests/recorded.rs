//! THE API, FROM RECORDED ANSWERS — what a real cluster (kind, Kubernetes
//! v1.37.0; the namespace vcft-test of specs/test/cli/fixtures/
//! kubernetes-workloads.yaml) answered, read by the client: the version,
//! the namespaces, the pods with their containers and their workloads,
//! the Deployments, StatefulSets and DaemonSets, a log — and the calls a
//! change makes, read back from the transport: the rollout restart's
//! patch, the scale's, the pod's delete, the reviews of the rights.

use std::sync::Arc;

use vcft_kube::api::{Client, RIGHTS};
use vcft_kube::cred::Access;
use vcft_kube::http::{Http, Recorded, Req, Resp};
use vcft_kube::{ErrorKind, WorkloadKind};

const BASE: &str = "https://127.0.0.1:6443";
const POD: &str = "web-d7d9dff85-k8cfm";

macro_rules! fixture {
    ($n:literal) => {
        include_str!(concat!("fixtures/", $n))
    };
}

/// The transport, shared with the test so it reads the calls made.
struct Shared(Arc<Recorded>);

impl Http for Shared {
    fn call(&self, r: &Req) -> Result<Resp, String> {
        self.0.call(r)
    }
    fn stream(&self, r: &Req, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), String> {
        self.0.stream(r, sink)
    }
}

fn recorded() -> Recorded {
    let ns = "/api/v1/namespaces/vcft-test";
    let apps = "/apis/apps/v1/namespaces/vcft-test";
    Recorded::new(BASE)
        .answer("GET", "/version", 200, fixture!("version.json"))
        .answer("GET", "/api/v1/namespaces", 200, fixture!("namespaces.json"))
        .answer("GET", "/api/v1/pods", 200, fixture!("pods.json"))
        .answer("GET", &format!("{ns}/pods"), 200, fixture!("pods.json"))
        .answer("GET", &format!("{ns}/pods/{POD}"), 200, fixture!("pod-web.json"))
        .answer("GET", &format!("{ns}/pods/bare"), 200, fixture!("pod-bare.json"))
        .answer("GET", &format!("{ns}/pods/{POD}/log"), 200, fixture!("log-web.txt"))
        .answer("DELETE", &format!("{ns}/pods/bare"), 200, fixture!("pod-bare.json"))
        .answer("GET", &format!("{apps}/deployments"), 200, fixture!("deployments.json"))
        .answer("GET", &format!("{apps}/statefulsets"), 200, fixture!("statefulsets.json"))
        .answer("GET", &format!("{apps}/daemonsets"), 200, fixture!("daemonsets.json"))
        .answer("GET", "/apis/apps/v1/namespaces/kube-system/daemonsets", 200, fixture!("daemonsets-kube-system.json"))
        .answer("GET", &format!("{apps}/deployments/web"), 200, fixture!("deployment-web.json"))
        .answer("PATCH", &format!("{apps}/deployments/web"), 200, fixture!("deployment-web.json"))
        .answer("PATCH", &format!("{apps}/deployments/web/scale"), 200, fixture!("scale-web.json"))
        .answer("GET", &format!("{apps}/replicasets/{}", POD.rsplit_once('-').unwrap().0), 200, fixture!("replicaset-web.json"))
}

fn client_of(r: Recorded) -> (Client, Arc<Recorded>) {
    let r = Arc::new(r);
    (Client::new(vcft_kube::platform_of("kubernetes://127.0.0.1").unwrap(), Access::open(BASE).with_token("recorded-token"), Box::new(Shared(r.clone()))), r)
}

#[test]
fn the_version_and_the_namespaces_are_read() {
    let (c, r) = client_of(recorded());
    let v = c.version().unwrap();
    assert_eq!((v.git_version.as_str(), v.platform.as_str(), v.distribution.as_str()), ("v1.37.0", "linux/amd64", "Kubernetes"));
    let ns = c.namespaces().unwrap();
    assert!(ns.contains(&"vcft-test".to_string()) && ns.contains(&"kube-system".to_string()), "{ns:?}");
    // every call carries the token in its headers, never in its URL
    let calls = r.calls.lock().unwrap();
    assert!(calls.iter().all(|q| q.headers.contains(&("Authorization".to_string(), "Bearer recorded-token".to_string())) && !q.url.contains("recorded-token")));
}

#[test]
fn the_pods_are_read_with_their_containers_and_their_workloads() {
    let (c, _) = client_of(recorded());
    let pods = c.pods(Some("vcft-test")).unwrap();
    assert_eq!(pods.iter().map(|p| p.name.as_str()).filter(|n| !n.starts_with("web-")).collect::<Vec<_>>(), ["bare", "db-0"]);
    let web = pods.iter().find(|p| p.name == POD).unwrap();
    assert_eq!((web.namespace.as_str(), web.phase.as_str(), web.status.as_str(), web.workload.as_str()), ("vcft-test", "Running", "Running", "deployment/web"));
    assert_eq!(web.labels.get("app").map(String::as_str), Some("web"));
    assert_eq!(web.containers.iter().map(|x| (x.name.as_str(), x.kind.as_str(), x.state.as_str(), x.ready)).collect::<Vec<_>>(), [("app", "container", "running", true), ("side", "container", "running", true)]);
    let app = &web.containers[0];
    assert_eq!((app.image.as_str(), app.ports.as_slice(), app.restarts), ("docker.io/library/alpine:3.20", &["8080/TCP".to_string()][..], 0));
    assert!(app.command.starts_with(&["sh".to_string(), "-c".to_string()]) && !app.id.is_empty() && !app.id.contains("://") && !app.started.is_empty());
    assert_eq!(pods.iter().find(|p| p.name == "db-0").unwrap().workload, "statefulset/db");
    let bare = pods.iter().find(|p| p.name == "bare").unwrap();
    assert_eq!((bare.workload.as_str(), bare.containers.len()), ("", 1), "a bare pod has no workload");
    // with no namespace named the whole cluster is asked
    assert_eq!(c.pods(None).unwrap().len(), pods.len());
}

#[test]
fn a_pods_workload_is_asked_of_the_api() {
    let (c, r) = client_of(recorded());
    let web = c.pod("vcft-test", POD).unwrap();
    assert_eq!(c.owner(&web).unwrap(), Some((WorkloadKind::Deployment, "web".to_string())));
    assert!(r.made().iter().any(|m| m.starts_with("GET /apis/apps/v1/namespaces/vcft-test/replicasets/web-")), "the ReplicaSet names its Deployment: {:?}", r.made());
    let bare = c.pod("vcft-test", "bare").unwrap();
    assert_eq!(c.owner(&bare).unwrap(), None);
    let e = c.pod("vcft-test", "nosuch").unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
}

#[test]
fn the_workloads_are_read_with_their_replicas() {
    let (c, _) = client_of(recorded());
    let ws = c.workloads(Some("vcft-test")).unwrap();
    assert_eq!(ws.iter().map(|w| (w.kind.as_str(), w.name.as_str(), w.replicas, w.ready)).collect::<Vec<_>>(), [("deployment", "web", 2, 2), ("statefulset", "db", 1, 1)]);
    assert_eq!(ws[0].images, ["docker.io/library/alpine:3.20", "docker.io/library/alpine:3.20"]);
    assert!(!ws[0].restarted.is_empty(), "the recorded Deployment was restarted by a rollout restart");
    let ds: Vec<_> = serde_json::from_str::<serde_json::Value>(fixture!("daemonsets-kube-system.json")).unwrap()["items"].as_array().unwrap().iter().map(|v| vcft_kube::api::workload_row(WorkloadKind::DaemonSet, v)).collect();
    assert_eq!(ds.iter().map(|w| (w.name.as_str(), w.replicas, w.ready)).collect::<Vec<_>>(), [("kindnet", 1, 1), ("kube-proxy", 1, 1)], "a DaemonSet's replicas are the nodes it is scheduled on");
}

#[test]
fn a_log_is_read_and_followed() {
    let (c, r) = client_of(recorded());
    let log = c.logs("vcft-test", POD, "app", 3).unwrap();
    assert_eq!(log.lines().count(), 3);
    assert!(log.lines().all(|l| l.starts_with("web line ")));
    let mut got = Vec::new();
    c.follow("vcft-test", POD, "app", 1, &mut |b| {
        got.extend_from_slice(b);
        got.iter().filter(|x| **x == b'\n').count() < 2
    })
    .unwrap();
    assert_eq!(got.iter().filter(|x| **x == b'\n').count(), 2, "the reader stopped the stream");
    assert_eq!(r.made(), [format!("GET /api/v1/namespaces/vcft-test/pods/{POD}/log?container=app&tailLines=3"), format!("GET /api/v1/namespaces/vcft-test/pods/{POD}/log?container=app&tailLines=1&follow=true")]);
}

#[test]
fn a_restart_is_the_rollout_restarts_patch() {
    let (c, r) = client_of(recorded());
    let w = c.restart("vcft-test", WorkloadKind::Deployment, "web", "2026-11-25T22:00:00Z").unwrap();
    assert_eq!(w.name, "web");
    let calls = r.calls.lock().unwrap();
    let q = calls.last().unwrap();
    assert_eq!((q.method.as_str(), q.url.as_str()), ("PATCH", "https://127.0.0.1:6443/apis/apps/v1/namespaces/vcft-test/deployments/web"));
    assert!(q.headers.contains(&("Content-Type".to_string(), "application/strategic-merge-patch+json".to_string())));
    assert_eq!(q.body.as_deref(), Some(r#"{"spec":{"template":{"metadata":{"annotations":{"kubectl.kubernetes.io/restartedAt":"2026-11-25T22:00:00Z"}}}}}"#));
}

#[test]
fn a_scale_patches_the_scale_and_a_daemonset_has_none() {
    let (c, r) = client_of(recorded());
    assert_eq!(c.scale("vcft-test", WorkloadKind::Deployment, "web", 2).unwrap(), 2, "the replicas the API answers");
    {
        let calls = r.calls.lock().unwrap();
        let q = calls.last().unwrap();
        assert_eq!((q.method.as_str(), q.url.as_str(), q.body.as_deref()), ("PATCH", "https://127.0.0.1:6443/apis/apps/v1/namespaces/vcft-test/deployments/web/scale", Some(r#"{"spec":{"replicas":2}}"#)));
        assert!(q.headers.contains(&("Content-Type".to_string(), "application/merge-patch+json".to_string())));
    }
    let before = r.made().len();
    let e = c.scale("kube-system", WorkloadKind::DaemonSet, "kube-proxy", 3).unwrap_err();
    assert!(e.message.contains("no replicas"));
    assert_eq!(r.made().len(), before, "nothing was asked of the cluster");
}

#[test]
fn a_pod_is_deleted_with_or_without_its_grace_period() {
    let (c, r) = client_of(recorded());
    c.delete_pod("vcft-test", "bare", false).unwrap();
    assert_eq!(r.made().last().unwrap(), "DELETE /api/v1/namespaces/vcft-test/pods/bare");
    assert_eq!(Client::delete_pod_call("vcft-test", "bare", true).1, "/api/v1/namespaces/vcft-test/pods/bare?gracePeriodSeconds=0");
    assert_eq!(c.delete_pod("vcft-test", "nosuch", false).unwrap_err().kind, ErrorKind::NotFound);
}

/// The reviews answered as the recorded cluster answered its reader:
/// reading allowed, everything else not.
fn reader(r: &Req) -> Option<(u16, String)> {
    if !r.url.ends_with("/selfsubjectaccessreviews") {
        return None;
    }
    let asked: serde_json::Value = serde_json::from_str(r.body.as_deref()?).ok()?;
    let verb = asked["spec"]["resourceAttributes"]["verb"].as_str()?;
    let sub = asked["spec"]["resourceAttributes"]["subresource"].as_str().unwrap_or("");
    let allowed = matches!(verb, "list" | "get") && sub != "exec";
    Some((201, if allowed { fixture!("ssar-allowed.json") } else { fixture!("ssar-denied.json") }.to_string()))
}

#[test]
fn verify_asks_every_right_and_names_the_missing_grants() {
    let (c, r) = client_of(recorded().rule(reader));
    let v = c.verify().unwrap();
    assert_eq!(v.rights.len(), RIGHTS.len());
    assert_eq!(v.levels, ["read"], "a reader holds the read level only");
    assert_eq!(v.missing, 8);
    let missing: Vec<_> = v.rights.iter().filter(|h| !h.allowed).map(|h| (h.level.as_str(), h.grant.as_str())).collect();
    assert!(missing.contains(&("operate", r#"apiGroups: ["apps"], resources: ["deployments/scale"], verbs: ["patch"]"#)), "{missing:?}");
    assert!(missing.contains(&("operate", r#"apiGroups: [""], resources: ["pods"], verbs: ["delete"]"#)));
    assert!(missing.contains(&("console", r#"apiGroups: [""], resources: ["pods/exec"], verbs: ["get"]"#)));
    assert!(v.rights.iter().filter(|h| h.allowed).all(|h| h.grant.is_empty() && h.scope == "the cluster"));
    // one review a right, each a question with its verb, group, resource and subresource
    let calls = r.calls.lock().unwrap();
    let reviews: Vec<serde_json::Value> = calls.iter().filter(|q| q.method == "POST").map(|q| serde_json::from_str(q.body.as_deref().unwrap()).unwrap()).collect();
    assert_eq!(reviews.len(), RIGHTS.len());
    assert!(reviews.iter().all(|b| b["kind"] == "SelfSubjectAccessReview" && b["spec"]["resourceAttributes"]["namespace"].is_null()));
    assert!(reviews.iter().any(|b| b["spec"]["resourceAttributes"] == serde_json::json!({ "verb": "patch", "group": "apps", "resource": "statefulsets", "subresource": "scale" })));
}

#[test]
fn credentials_of_one_namespace_are_asked_in_it() {
    let r = Arc::new(recorded().rule(reader));
    let c = Client::new(vcft_kube::platform_of("openshift://127.0.0.1").unwrap(), Access::open(BASE).with_token("t").in_namespace("vcft-test"), Box::new(Shared(r.clone())));
    let v = c.verify().unwrap();
    assert_eq!(v.version.distribution, "OpenShift", "the URI's scheme names the distribution");
    assert!(v.rights.iter().filter(|h| h.resource != "namespaces" && h.resource != "nodes").all(|h| h.scope == "namespace vcft-test"));
    let calls = r.calls.lock().unwrap();
    let in_ns = calls.iter().filter(|q| q.method == "POST").filter(|q| q.body.as_deref().unwrap().contains(r#""namespace":"vcft-test""#)).count();
    assert_eq!(in_ns, RIGHTS.len() - 2, "the cluster-wide rights (namespaces, nodes) are not asked in a namespace");
    drop(calls);
    assert_eq!(c.namespaces().unwrap(), ["vcft-test"]);
    assert_eq!(c.pods(None).unwrap().len(), 4);
    assert!(r.made().last().unwrap().starts_with("GET /api/v1/namespaces/vcft-test/pods"), "a list stays in the namespace");
}

#[test]
fn a_refusal_is_said_in_the_apis_words_by_its_kind() {
    let (c, _) = client_of(Recorded::new(BASE).answer("GET", "/api/v1/pods", 403, fixture!("forbidden-anonymous.json")).answer("GET", "/version", 401, r#"{"kind":"Status","status":"Failure","message":"Unauthorized","reason":"Unauthorized","code":401}"#));
    let e = c.pods(None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Forbidden);
    assert!(e.message.contains("HTTP 403") && e.message.contains("system:anonymous") && e.message.contains("cannot get resource"), "{e}");
    let e = c.version().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unauthorized);
    assert!(e.message.contains("the credentials are not accepted"));
    assert_eq!(c.verify().unwrap_err().kind, ErrorKind::Unauthorized, "a cluster that takes no credentials is not verified");
}

// tests: update workload, rollback workload
#[test]
fn an_update_is_the_templates_image_and_a_rollback_its_former_template() {
    let lane = "/apis/apps/v1/namespaces/lane";
    let (c, _) = client_of(
        Recorded::new(BASE)
            .answer("GET", &format!("{lane}/deployments/web"), 200, fixture!("deployment-lane.json"))
            .answer("GET", &format!("{lane}/statefulsets/db"), 200, fixture!("statefulset-lane.json"))
            .answer("GET", &format!("{lane}/replicasets"), 200, fixture!("replicasets.json"))
            .answer("GET", &format!("{lane}/controllerrevisions"), 200, fixture!("controllerrevisions.json")),
    );
    let u = Client::image_call("lane", WorkloadKind::Deployment, "web", &[("app".into(), "nginx:2".into())]);
    assert_eq!((u.path.as_str(), u.body.to_string().as_str()), ("/apis/apps/v1/namespaces/lane/deployments/web", r#"{"spec":{"template":{"spec":{"containers":[{"image":"nginx:2","name":"app"}]}}}}"#));
    let w = c.workload_raw("lane", WorkloadKind::Deployment, "web").unwrap();
    assert_eq!(vcft_kube::api::rolled_out(WorkloadKind::Deployment, &w), Ok(true));
    let r = c.revisions(&w, WorkloadKind::Deployment).unwrap();
    assert!(r.windows(2).all(|p| p[0].number > p[1].number), "the newest first: {r:?}");
    // the ReplicaSet's own label is none of the Deployment's template
    assert!(r.iter().all(|r| r.change.body[0]["path"] == "/spec/template" && r.change.body[0]["value"]["metadata"]["labels"].get("pod-template-hash").is_none()));
    let w = c.workload_raw("lane", WorkloadKind::StatefulSet, "db").unwrap();
    let r = c.revisions(&w, WorkloadKind::StatefulSet).unwrap();
    assert_eq!((r.len(), r[0].images[0].as_str(), &r[0].change.body["spec"]["template"]["$patch"]), (1, "docker.io/library/nginx:1.28-alpine", &serde_json::json!("replace")));
}

#[test]
fn a_rollout_that_stands_still_says_why() {
    let v = serde_json::json!({ "metadata": { "generation": 2 }, "spec": { "replicas": 1 }, "status": { "observedGeneration": 2, "replicas": 2, "updatedReplicas": 1, "readyReplicas": 1 } });
    assert_eq!(vcft_kube::api::rolled_out(WorkloadKind::Deployment, &v), Ok(false), "a former pod is still there");
    let mut late = v.clone();
    late["status"]["conditions"] = serde_json::json!([{ "reason": "ProgressDeadlineExceeded", "message": "has timed out progressing" }]);
    assert_eq!(vcft_kube::api::rolled_out(WorkloadKind::Deployment, &late), Err("has timed out progressing".into()));
}

#[test]
fn the_watch_of_the_pods_is_handed_on_until_its_reader_has_enough() {
    let two = "{\"type\":\"ADDED\"}\n{\"type\":\"DELETED\"}\n";
    let (c, r) = client_of(recorded().answer("GET", "/api/v1/namespaces/shop/pods?watch=true&timeoutSeconds=300", 200, two).answer("GET", "/api/v1/pods?watch=true&timeoutSeconds=9", 403, "{}"));
    let mut n = 0;
    c.watch_pods(Some("shop"), 300, &mut |_| {
        n += 1;
        n < 2
    })
    .unwrap();
    assert_eq!(n, 2);
    assert!(c.watch_pods(None, 9, &mut |_| true).is_err(), "a cluster that refuses the watch");
    assert!(r.made().iter().any(|m| m == "GET /api/v1/namespaces/shop/pods?watch=true&timeoutSeconds=300"));
}
