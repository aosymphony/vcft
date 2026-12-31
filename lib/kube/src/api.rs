//! THE API — what vcft reads from a cluster and the calls a change makes.
//!
//! | what | call |
//! |---|---|
//! | the cluster's version | `GET /version` |
//! | namespaces, nodes | `GET /api/v1/namespaces`, `/api/v1/nodes` |
//! | pods (the containers inside) | `GET /api/v1/pods` (one namespace: `/api/v1/namespaces/<ns>/pods`) |
//! | Deployments, StatefulSets, DaemonSets | `GET /apis/apps/v1/<resource>` |
//! | restart a workload | `PATCH` its pod template's annotation `kubectl.kubernetes.io/restartedAt` (the rollout restart of kubectl) |
//! | scale a workload | `PATCH …/scale` `{"spec":{"replicas":n}}` |
//! | delete a pod | `DELETE /api/v1/namespaces/<ns>/pods/<pod>` |
//! | a container's log | `GET …/pods/<pod>/log?container=…&tailLines=…[&follow=true]` |
//! | the rights of the credentials | `POST /apis/authorization.k8s.io/v1/selfsubjectaccessreviews` (a question: nothing is stored) |

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{json, Value};

use crate::cred::Access;
use crate::http::{Http, Req};
use crate::{enc, failed, snippet, Error, ErrorKind, Platform, Result, WorkloadKind};

pub struct Client {
    pub platform: Platform,
    pub access: Access,
    pub http: Box<dyn Http>,
}

/// The cluster as `/version` names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Version {
    /// `v1.37.0`, `v1.33.5+k3s1`
    pub git_version: String,
    pub platform: String,
    /// Kubernetes · K3s · RKE2 · OpenShift · OKD · EKS · GKE · AKS (by the version's suffix and the URI's scheme)
    pub distribution: String,
}

/// One container of a pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ctr {
    pub name: String,
    /// container · init · ephemeral
    pub kind: String,
    pub image: String,
    pub id: String,
    /// running · created (waiting) · exited (terminated) · unknown
    pub state: String,
    /// the API's reason where there is one (`CrashLoopBackOff`, `Completed`, `OOMKilled`)
    pub reason: String,
    pub ready: bool,
    pub restarts: u64,
    pub started: String,
    pub exit_code: Option<i64>,
    pub ports: Vec<String>,
    pub command: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pod {
    pub namespace: String,
    pub name: String,
    pub uid: String,
    /// the API's phase (Pending, Running, Succeeded, Failed, Unknown)
    pub phase: String,
    /// what a person reads: the phase, or the reason that explains it (`CrashLoopBackOff`, `Terminating`)
    pub status: String,
    pub node: String,
    pub ip: String,
    pub created: String,
    pub started: String,
    pub labels: BTreeMap<String, String>,
    /// the workload that owns it: `deployment/web`, `statefulset/db`, `daemonset/kindnet`, `job/x`; empty = a bare pod
    pub workload: String,
    pub containers: Vec<Ctr>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Workload {
    pub namespace: String,
    /// deployment · statefulset · daemonset
    pub kind: String,
    pub name: String,
    /// the replicas wanted (a DaemonSet: the nodes it is scheduled on)
    pub replicas: u64,
    pub ready: u64,
    pub updated: u64,
    pub available: u64,
    pub images: Vec<String>,
    pub created: String,
    pub labels: BTreeMap<String, String>,
    /// when it was last restarted by a rollout restart
    pub restarted: String,
}

/// A PATCH of a workload.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub path: String,
    pub media: &'static str,
    pub body: Value,
}

/// A former revision of a workload, and the change that brings it back.
#[derive(Debug, Clone, PartialEq)]
pub struct Revision {
    pub number: u64,
    pub images: Vec<String>,
    pub change: Change,
}

/// Is the rollout done? `Ok(false)` = under way; `Err` = why it will not be.
pub fn rolled_out(kind: WorkloadKind, v: &Value) -> std::result::Result<bool, String> {
    let w = workload_row(kind, v);
    if let Some(c) = v["status"]["conditions"].as_array().and_then(|a| a.iter().find(|c| c["reason"] == "ProgressDeadlineExceeded")) {
        return Err(s(&c["message"]));
    }
    let seen = v["status"]["observedGeneration"].as_u64() >= v["metadata"]["generation"].as_u64();
    // the pods of the former template are gone too
    let left = kind == WorkloadKind::Deployment && v["status"]["replicas"].as_u64().unwrap_or(0) > w.updated;
    Ok(seen && !left && w.updated >= w.replicas && w.ready >= w.replicas)
}

fn images(template: &Value) -> Vec<String> {
    template["spec"]["containers"].as_array().map(|a| a.iter().map(|c| s(&c["image"])).collect()).unwrap_or_default()
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn labels(v: &Value) -> BTreeMap<String, String> {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), s(v))).collect()).unwrap_or_default()
}

fn ctr(spec: &Value, status: Option<&Value>, kind: &str) -> Ctr {
    let st = status.map(|x| &x["state"]).unwrap_or(&Value::Null);
    let (state, reason, started, exit_code) = if st["running"].is_object() {
        ("running", String::new(), s(&st["running"]["startedAt"]), None)
    } else if st["terminated"].is_object() {
        ("exited", s(&st["terminated"]["reason"]), s(&st["terminated"]["startedAt"]), st["terminated"]["exitCode"].as_i64())
    } else if st["waiting"].is_object() {
        ("created", s(&st["waiting"]["reason"]), String::new(), None)
    } else {
        ("unknown", String::new(), String::new(), None)
    };
    let ports = spec["ports"].as_array().map(|ps| ps.iter().map(|p| format!("{}/{}", p["containerPort"], p["protocol"].as_str().unwrap_or("TCP"))).collect()).unwrap_or_default();
    let words = |k: &str| spec[k].as_array().map(|a| a.iter().map(s).collect::<Vec<_>>()).unwrap_or_default();
    let mut command = words("command");
    command.extend(words("args"));
    Ctr {
        name: s(&spec["name"]),
        kind: kind.to_string(),
        image: s(&spec["image"]),
        id: status.map(|x| s(&x["containerID"])).unwrap_or_default().rsplit("://").next().unwrap_or("").to_string(),
        state: state.to_string(),
        reason,
        ready: status.and_then(|x| x["ready"].as_bool()).unwrap_or(false),
        restarts: status.and_then(|x| x["restartCount"].as_u64()).unwrap_or(0),
        started,
        exit_code,
        ports,
        command,
    }
}

/// The workload a pod belongs to, from its owner (a ReplicaSet's name is
/// its Deployment's and the pod's template hash).
fn workload_of(meta: &Value) -> String {
    let Some(o) = meta["ownerReferences"].as_array().and_then(|a| a.iter().find(|o| o["controller"].as_bool().unwrap_or(false)).or(a.first())) else {
        return String::new();
    };
    let (kind, name) = (o["kind"].as_str().unwrap_or(""), o["name"].as_str().unwrap_or(""));
    match kind {
        "ReplicaSet" => match meta["labels"]["pod-template-hash"].as_str().and_then(|h| name.strip_suffix(&format!("-{h}"))) {
            Some(d) => format!("deployment/{d}"),
            None => format!("replicaset/{name}"),
        },
        "" => String::new(),
        k => format!("{}/{name}", k.to_ascii_lowercase()),
    }
}

pub fn pod_of(v: &Value) -> Pod {
    let (meta, spec, status) = (&v["metadata"], &v["spec"], &v["status"]);
    let mut containers = Vec::new();
    for (list, statuses, kind) in [("initContainers", "initContainerStatuses", "init"), ("containers", "containerStatuses", "container"), ("ephemeralContainers", "ephemeralContainerStatuses", "ephemeral")] {
        for c in spec[list].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let st = status[statuses].as_array().and_then(|a| a.iter().find(|x| x["name"] == c["name"]));
            containers.push(ctr(c, st, kind));
        }
    }
    let phase = s(&status["phase"]);
    // what kubectl shows: the reason that explains the phase
    let mut shown = if !status["reason"].is_null() { s(&status["reason"]) } else { phase.clone() };
    for c in containers.iter().filter(|c| c.kind != "ephemeral") {
        if c.state == "created" && !c.reason.is_empty() && c.reason != "ContainerCreating" || (c.state == "created" && c.reason == "ContainerCreating" && phase == "Pending") {
            shown = c.reason.clone();
        } else if c.state == "exited" && c.kind == "container" && !c.reason.is_empty() && phase != "Succeeded" && c.reason != "Completed" {
            shown = c.reason.clone();
        }
    }
    if !meta["deletionTimestamp"].is_null() {
        shown = "Terminating".into();
    }
    Pod {
        namespace: s(&meta["namespace"]),
        name: s(&meta["name"]),
        uid: s(&meta["uid"]),
        phase,
        status: shown,
        node: s(&spec["nodeName"]),
        ip: s(&status["podIP"]),
        created: s(&meta["creationTimestamp"]),
        started: s(&status["startTime"]),
        labels: labels(&meta["labels"]),
        workload: workload_of(meta),
        containers,
    }
}

pub fn workload_row(kind: WorkloadKind, v: &Value) -> Workload {
    let (meta, spec, status) = (&v["metadata"], &v["spec"], &v["status"]);
    let n = |x: &Value| x.as_u64().unwrap_or(0);
    let (replicas, ready, updated, available) = match kind {
        WorkloadKind::DaemonSet => (n(&status["desiredNumberScheduled"]), n(&status["numberReady"]), n(&status["updatedNumberScheduled"]), n(&status["numberAvailable"])),
        _ => (spec["replicas"].as_u64().unwrap_or(1), n(&status["readyReplicas"]), n(&status["updatedReplicas"]), n(&status["availableReplicas"])),
    };
    Workload {
        namespace: s(&meta["namespace"]),
        kind: kind.word().to_string(),
        name: s(&meta["name"]),
        replicas,
        ready,
        updated,
        available,
        images: images(&spec["template"]),
        created: s(&meta["creationTimestamp"]),
        labels: labels(&meta["labels"]),
        restarted: s(&spec["template"]["metadata"]["annotations"]["kubectl.kubernetes.io/restartedAt"]),
    }
}

/// One right vcft uses on a cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Right {
    /// read · operate · console
    pub level: &'static str,
    pub verb: &'static str,
    pub group: &'static str,
    pub resource: &'static str,
    pub subresource: &'static str,
    /// cluster-wide only (namespaces, nodes): not asked in one namespace
    pub cluster: bool,
    /// what vcft does with it
    pub what: &'static str,
}

const fn right(level: &'static str, verb: &'static str, group: &'static str, resource: &'static str, subresource: &'static str, cluster: bool, what: &'static str) -> Right {
    Right { level, verb, group, resource, subresource, cluster, what }
}

/// THE RIGHTS vcft uses, each asked by `verify`.
pub const RIGHTS: &[Right] = &[
    right("read", "list", "", "namespaces", "", true, "list the namespaces"),
    right("read", "list", "", "nodes", "", true, "count the nodes"),
    right("read", "list", "", "pods", "", false, "list containers, list pods"),
    right("read", "get", "", "pods", "", false, "show container, status container"),
    right("read", "get", "", "pods", "log", false, "logs container"),
    right("read", "list", "apps", "deployments", "", false, "list workloads"),
    right("read", "list", "apps", "statefulsets", "", false, "list workloads"),
    right("read", "list", "apps", "daemonsets", "", false, "list workloads"),
    right("operate", "patch", "apps", "deployments", "", false, "restart, update and rollback workload (a Deployment)"),
    right("operate", "patch", "apps", "statefulsets", "", false, "restart, update and rollback workload (a StatefulSet)"),
    right("operate", "patch", "apps", "daemonsets", "", false, "restart, update and rollback workload (a DaemonSet)"),
    right("operate", "patch", "apps", "deployments", "scale", false, "scale workload (a Deployment)"),
    right("operate", "patch", "apps", "statefulsets", "scale", false, "scale workload (a StatefulSet)"),
    right("operate", "list", "apps", "replicasets", "", false, "rollback workload (a Deployment's revisions)"),
    right("operate", "list", "apps", "controllerrevisions", "", false, "rollback workload (a StatefulSet's and a DaemonSet's revisions)"),
    right("operate", "delete", "", "pods", "", false, "delete pod"),
    right("console", "get", "", "pods", "exec", false, "exec container, the console (the websocket's upgrade)"),
    right("console", "create", "", "pods", "exec", false, "exec container, the console"),
];

impl Right {
    /// `pods/exec`
    pub fn object(&self) -> String {
        if self.subresource.is_empty() {
            self.resource.to_string()
        } else {
            format!("{}/{}", self.resource, self.subresource)
        }
    }
    /// The rule of a Role or ClusterRole that grants it.
    pub fn grant(&self) -> String {
        format!("apiGroups: [\"{}\"], resources: [\"{}\"], verbs: [\"{}\"]", self.group, self.object(), self.verb)
    }
}

/// What the cluster answered for one right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Held {
    pub level: String,
    pub verb: String,
    pub group: String,
    pub resource: String,
    pub what: String,
    /// the cluster · the namespace asked for
    pub scope: String,
    pub allowed: bool,
    /// the grant that is missing (a rule of a Role or ClusterRole); empty when allowed
    pub grant: String,
    /// why the cluster did not answer, where it did not
    pub reason: String,
}

/// What `verify` learned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verified {
    pub version: Version,
    pub rights: Vec<Held>,
    /// the levels fully held: read, operate, console
    pub levels: Vec<String>,
    pub missing: usize,
}

fn distribution(scheme: &str, git: &str) -> String {
    let g = git.to_ascii_lowercase();
    let by_version = if g.contains("+k3s") {
        "K3s"
    } else if g.contains("+rke2") {
        "RKE2"
    } else if g.contains("-eks") {
        "EKS"
    } else if g.contains("-gke") {
        "GKE"
    } else {
        ""
    };
    match (scheme, by_version) {
        ("openshift", _) => "OpenShift".into(),
        ("okd", _) => "OKD".into(),
        (_, d) if !d.is_empty() => d.into(),
        (sch, _) => crate::title(sch).into(),
    }
}

impl Client {
    pub fn new(platform: Platform, access: Access, http: Box<dyn Http>) -> Client {
        Client { platform, access, http }
    }

    fn req(&self, method: &str, path: &str) -> Result<Req> {
        Ok(Req::new(method, format!("{}{path}", self.access.base)).headers(&self.access.headers()?).header("Accept", "application/json"))
    }

    /// One call; the API's refusal in its own words.
    pub fn call(&self, method: &str, path: &str, body: Option<(&str, Value)>) -> Result<Value> {
        let mut r = self.req(method, path)?;
        if let Some((ct, b)) = body {
            r = r.body(ct, b.to_string());
        }
        let a = self.http.call(&r).map_err(|e| failed(ErrorKind::Unreachable, e))?;
        if (200..300).contains(&a.status) {
            if a.body.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&a.body).map_err(|_| failed(ErrorKind::Failed, format!("{method} {path}: no JSON — {}", snippet(&a.body))));
        }
        Err(refusal(method, path, a.status, &a.body))
    }

    pub fn version(&self) -> Result<Version> {
        let v = self.call("GET", "/version", None)?;
        let git = s(&v["gitVersion"]);
        if git.is_empty() {
            return Err(failed(ErrorKind::Failed, format!("{} answered /version without a version — is it a Kubernetes API?", self.access.base)));
        }
        Ok(Version { distribution: distribution(&self.platform.scheme, &git), git_version: git, platform: s(&v["platform"]) })
    }

    fn items(&self, path: &str) -> Result<Vec<Value>> {
        let v = self.call("GET", path, None)?;
        Ok(v["items"].as_array().cloned().unwrap_or_default())
    }

    /// The namespace a call is for: the one given, else the credentials' own.
    fn scope<'a>(&'a self, ns: Option<&'a str>) -> Option<&'a str> {
        ns.filter(|n| !n.is_empty()).or(self.access.namespace.as_deref())
    }

    pub fn namespaces(&self) -> Result<Vec<String>> {
        if let Some(ns) = &self.access.namespace {
            return Ok(vec![ns.clone()]);
        }
        Ok(self.items("/api/v1/namespaces")?.iter().map(|n| s(&n["metadata"]["name"])).collect())
    }

    /// The number of nodes.
    pub fn nodes(&self) -> Result<usize> {
        Ok(self.items("/api/v1/nodes")?.len())
    }

    pub fn pods(&self, ns: Option<&str>) -> Result<Vec<Pod>> {
        let path = match self.scope(ns) {
            Some(n) => format!("/api/v1/namespaces/{}/pods", enc(n)),
            None => "/api/v1/pods".to_string(),
        };
        Ok(self.items(&path)?.iter().map(pod_of).collect())
    }

    pub fn pod(&self, ns: &str, name: &str) -> Result<Pod> {
        Ok(pod_of(&self.call("GET", &format!("/api/v1/namespaces/{}/pods/{}", enc(ns), enc(name)), None)?))
    }

    pub fn workloads(&self, ns: Option<&str>) -> Result<Vec<Workload>> {
        let mut out = Vec::new();
        for kind in WorkloadKind::ALL {
            let path = match self.scope(ns) {
                Some(n) => format!("/apis/apps/v1/namespaces/{}/{}", enc(n), kind.resource()),
                None => format!("/apis/apps/v1/{}", kind.resource()),
            };
            out.extend(self.items(&path)?.iter().map(|v| workload_row(kind, v)));
        }
        Ok(out)
    }

    fn workload_path(ns: &str, kind: WorkloadKind, name: &str) -> String {
        format!("/apis/apps/v1/namespaces/{}/{}/{}", enc(ns), kind.resource(), enc(name))
    }

    pub fn workload(&self, ns: &str, kind: WorkloadKind, name: &str) -> Result<Workload> {
        Ok(workload_row(kind, &self.call("GET", &Self::workload_path(ns, kind, name), None)?))
    }

    /// The Deployment, StatefulSet or DaemonSet that owns a pod — asked of
    /// the API (a ReplicaSet's owner), not guessed from a name.
    pub fn owner(&self, pod: &Pod) -> Result<Option<(WorkloadKind, String)>> {
        let Some((kind, name)) = pod.workload.split_once('/') else {
            return Ok(None);
        };
        if let Some(k) = WorkloadKind::of(kind).filter(|k| *k != WorkloadKind::Deployment) {
            return Ok(Some((k, name.to_string())));
        }
        if kind != "deployment" && kind != "replicaset" {
            return Ok(None);
        }
        // the pod's ReplicaSet names its Deployment
        let p = self.call("GET", &format!("/api/v1/namespaces/{}/pods/{}", enc(&pod.namespace), enc(&pod.name)), None)?;
        let Some(rs) = p["metadata"]["ownerReferences"].as_array().and_then(|a| a.iter().find(|o| o["kind"] == "ReplicaSet")).map(|o| s(&o["name"])) else {
            return Ok(None);
        };
        let r = self.call("GET", &format!("/apis/apps/v1/namespaces/{}/replicasets/{}", enc(&pod.namespace), enc(&rs)), None)?;
        Ok(r["metadata"]["ownerReferences"].as_array().and_then(|a| a.iter().find(|o| o["kind"] == "Deployment")).map(|o| (WorkloadKind::Deployment, s(&o["name"]))))
    }

    /// THE ROLLOUT RESTART: the pod template's `restartedAt` annotation set
    /// to `now` (RFC 3339) — the controller replaces the pods in its own order.
    pub fn restart_call(ns: &str, kind: WorkloadKind, name: &str, now: &str) -> (String, String, Value) {
        ("PATCH".into(), Self::workload_path(ns, kind, name), json!({ "spec": { "template": { "metadata": { "annotations": { "kubectl.kubernetes.io/restartedAt": now } } } } }))
    }

    pub fn restart(&self, ns: &str, kind: WorkloadKind, name: &str, now: &str) -> Result<Workload> {
        let (m, path, body) = Self::restart_call(ns, kind, name, now);
        Ok(workload_row(kind, &self.call(&m, &path, Some(("application/strategic-merge-patch+json", body)))?))
    }

    /// The workload as the API has it.
    pub fn workload_raw(&self, ns: &str, kind: WorkloadKind, name: &str) -> Result<Value> {
        self.call("GET", &Self::workload_path(ns, kind, name), None)
    }

    /// THE ROLLING UPDATE: the pod template's containers given another image.
    pub fn image_call(ns: &str, kind: WorkloadKind, name: &str, images: &[(String, String)]) -> Change {
        let l: Vec<Value> = images.iter().map(|(c, i)| json!({ "name": c, "image": i })).collect();
        Change { path: Self::workload_path(ns, kind, name), media: "application/strategic-merge-patch+json", body: json!({ "spec": { "template": { "spec": { "containers": l } } } }) }
    }

    pub fn change(&self, c: &Change) -> Result<Value> {
        self.call("PATCH", &c.path, Some((c.media, c.body.clone())))
    }

    /// THE FORMER REVISIONS of a workload, newest first, the one in force
    /// left out: a Deployment keeps them as its ReplicaSets, a StatefulSet
    /// and a DaemonSet as ControllerRevisions.
    pub fn revisions(&self, w: &Value, kind: WorkloadKind) -> Result<Vec<Revision>> {
        let (ns, name, uid) = (s(&w["metadata"]["namespace"]), s(&w["metadata"]["name"]), &w["metadata"]["uid"]);
        let what = if kind == WorkloadKind::Deployment { "replicasets" } else { "controllerrevisions" };
        let mut out: Vec<Revision> = self
            .items(&format!("/apis/apps/v1/namespaces/{}/{what}", enc(&ns)))?
            .iter()
            .filter(|r| r["metadata"]["ownerReferences"].as_array().is_some_and(|o| o.iter().any(|o| o["uid"] == *uid)))
            .map(|r| {
                let path = Self::workload_path(&ns, kind, &name);
                if kind == WorkloadKind::Deployment {
                    let mut t = r["spec"]["template"].clone();
                    if let Some(l) = t["metadata"]["labels"].as_object_mut() {
                        l.remove("pod-template-hash");
                    }
                    let number = r["metadata"]["annotations"]["deployment.kubernetes.io/revision"].as_str().and_then(|n| n.parse().ok()).unwrap_or(0);
                    Revision { number, images: images(&t), change: Change { path, media: "application/json-patch+json", body: json!([{ "op": "replace", "path": "/spec/template", "value": t }]) } }
                } else {
                    Revision { number: r["revision"].as_u64().unwrap_or(0), images: images(&r["data"]["spec"]["template"]), change: Change { path, media: "application/strategic-merge-patch+json", body: r["data"].clone() } }
                }
            })
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.number));
        // the newest is the one in force
        Ok(out.into_iter().skip(1).collect())
    }

    pub fn scale_call(ns: &str, kind: WorkloadKind, name: &str, replicas: u64) -> (String, String, Value) {
        ("PATCH".into(), format!("{}/scale", Self::workload_path(ns, kind, name)), json!({ "spec": { "replicas": replicas } }))
    }

    /// Scale a Deployment or a StatefulSet; the replicas the API now wants.
    pub fn scale(&self, ns: &str, kind: WorkloadKind, name: &str, replicas: u64) -> Result<u64> {
        if kind == WorkloadKind::DaemonSet {
            return Err(failed(ErrorKind::Failed, "a DaemonSet runs one pod on every node it selects — it has no replicas to scale"));
        }
        let (m, path, body) = Self::scale_call(ns, kind, name, replicas);
        let v = self.call(&m, &path, Some(("application/merge-patch+json", body)))?;
        Ok(v["spec"]["replicas"].as_u64().unwrap_or(replicas))
    }

    pub fn delete_pod_call(ns: &str, name: &str, now: bool) -> (String, String) {
        ("DELETE".into(), format!("/api/v1/namespaces/{}/pods/{}{}", enc(ns), enc(name), if now { "?gracePeriodSeconds=0" } else { "" }))
    }

    pub fn delete_pod(&self, ns: &str, name: &str, now: bool) -> Result<()> {
        let (m, path) = Self::delete_pod_call(ns, name, now);
        self.call(&m, &path, None).map(|_| ())
    }

    fn log_path(ns: &str, pod: &str, container: &str, tail: u64, follow: bool) -> String {
        let mut p = format!("/api/v1/namespaces/{}/pods/{}/log?container={}", enc(ns), enc(pod), enc(container));
        if tail > 0 {
            p.push_str(&format!("&tailLines={tail}"));
        }
        if follow {
            p.push_str("&follow=true");
        }
        p
    }

    /// A container's log: its last `tail` lines (0 = the whole log).
    pub fn logs(&self, ns: &str, pod: &str, container: &str, tail: u64) -> Result<String> {
        let path = Self::log_path(ns, pod, container, tail, false);
        let r = self.req("GET", &path)?;
        let a = self.http.call(&r).map_err(|e| failed(ErrorKind::Unreachable, e))?;
        if (200..300).contains(&a.status) {
            return Ok(a.body);
        }
        Err(refusal("GET", crate::http::strip_query(&path), a.status, &a.body))
    }

    /// A container's log as it comes, until the container ends or `sink` says stop.
    pub fn follow(&self, ns: &str, pod: &str, container: &str, tail: u64, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<()> {
        let r = self.req("GET", &Self::log_path(ns, pod, container, tail, true))?;
        self.http.stream(&r, sink).map_err(|e| failed(ErrorKind::Unreachable, e))
    }

    /// The changes of the pods as they happen, one JSON object a line (the
    /// first ones say what is there), until the cluster ends the answer —
    /// after `seconds` at the latest — or `sink` says stop.
    pub fn watch_pods(&self, ns: Option<&str>, seconds: u32, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<()> {
        let at = ns.map_or_else(|| "/api/v1/pods".to_string(), |ns| format!("/api/v1/namespaces/{}/pods", enc(ns)));
        let r = self.req("GET", &format!("{at}?watch=true&timeoutSeconds={seconds}"))?;
        self.http.stream(&r, sink).map_err(|e| failed(ErrorKind::Unreachable, e))
    }

    /// Ask the cluster for one right (a SelfSubjectAccessReview — a
    /// question: the cluster stores nothing).
    pub fn may(&self, r: &Right, namespace: Option<&str>) -> Result<bool> {
        let mut attrs = json!({ "verb": r.verb, "group": r.group, "resource": r.resource });
        if !r.subresource.is_empty() {
            attrs["subresource"] = json!(r.subresource);
        }
        if let Some(ns) = namespace.filter(|_| !r.cluster) {
            attrs["namespace"] = json!(ns);
        }
        let v = self.call("POST", "/apis/authorization.k8s.io/v1/selfsubjectaccessreviews", Some(("application/json", json!({ "apiVersion": "authorization.k8s.io/v1", "kind": "SelfSubjectAccessReview", "spec": { "resourceAttributes": attrs } }))))?;
        Ok(v["status"]["allowed"].as_bool().unwrap_or(false))
    }

    /// THE VERIFICATION: the cluster reached, and every right of [`RIGHTS`]
    /// asked — in the credentials' namespace where they are for one.
    pub fn verify(&self) -> Result<Verified> {
        let version = self.version()?;
        let ns = self.access.namespace.as_deref();
        let scope = |r: &Right| match ns {
            Some(n) if !r.cluster => format!("namespace {n}"),
            _ => "the cluster".to_string(),
        };
        let mut rights = Vec::new();
        for r in RIGHTS {
            let (allowed, reason) = match self.may(r, ns) {
                Ok(a) => (a, String::new()),
                Err(e) if matches!(e.kind, ErrorKind::Unauthorized | ErrorKind::Unreachable) => return Err(e),
                Err(e) => (false, e.message),
            };
            rights.push(Held {
                level: r.level.into(),
                verb: r.verb.into(),
                group: r.group.into(),
                resource: r.object(),
                what: r.what.into(),
                scope: scope(r),
                allowed,
                grant: if allowed { String::new() } else { r.grant() },
                reason,
            });
        }
        // the console needs the websocket's upgrade (get) — and create where
        // the cluster asks it too; one of the two missing is said, both held = the level
        let levels = ["read", "operate", "console"].iter().filter(|l| rights.iter().filter(|h| h.level == **l).all(|h| h.allowed || (h.resource == "nodes" || h.resource == "namespaces"))).map(|l| l.to_string()).collect();
        let missing = rights.iter().filter(|h| !h.allowed).count();
        Ok(Verified { version, rights, levels, missing })
    }
}

/// The API's refusal as an error: its kind by the status, its message in
/// the API's words.
pub fn refusal(method: &str, path: &str, status: u16, body: &str) -> Error {
    let said = serde_json::from_str::<Value>(body).ok().and_then(|v| v["message"].as_str().map(str::to_string)).unwrap_or_else(|| snippet(body));
    let kind = match status {
        401 => ErrorKind::Unauthorized,
        403 => ErrorKind::Forbidden,
        404 => ErrorKind::NotFound,
        _ => ErrorKind::Failed,
    };
    let lead = match status {
        401 => "the credentials are not accepted (HTTP 401)".to_string(),
        403 => "the credentials lack the right (HTTP 403)".to_string(),
        n => format!("HTTP {n}"),
    };
    failed(kind, format!("{method} {path}: {lead} — {said}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: restart workload, restart container, restart pod
    #[test]
    fn the_rollout_restart_is_one_patch_of_the_pod_templates_annotation() {
        let (m, path, body) = Client::restart_call("shop", WorkloadKind::StatefulSet, "db", "2026-01-02T03:04:05Z");
        assert_eq!((m.as_str(), path.as_str()), ("PATCH", "/apis/apps/v1/namespaces/shop/statefulsets/db"));
        assert_eq!(body.to_string(), r#"{"spec":{"template":{"metadata":{"annotations":{"kubectl.kubernetes.io/restartedAt":"2026-01-02T03:04:05Z"}}}}}"#);
    }

    // tests: scale workload
    #[test]
    fn a_scale_is_one_patch_of_the_scale_subresource() {
        let (m, path, body) = Client::scale_call("shop", WorkloadKind::Deployment, "web", 0);
        assert_eq!((m.as_str(), path.as_str(), body.to_string().as_str()), ("PATCH", "/apis/apps/v1/namespaces/shop/deployments/web/scale", r#"{"spec":{"replicas":0}}"#));
    }

    // tests: update workload, rollback workload
    #[test]
    fn a_workloads_images_are_changed_in_its_template() {
        let c = Client::image_call("shop", WorkloadKind::DaemonSet, "agent", &[("a".into(), "x:2".into()), ("b".into(), "y:3".into())]);
        assert_eq!((c.path.as_str(), c.media), ("/apis/apps/v1/namespaces/shop/daemonsets/agent", "application/strategic-merge-patch+json"));
        assert_eq!(images(&c.body["spec"]["template"]), ["x:2", "y:3"], "a former revision's images are read the same way");
    }
    // tests: delete pod
    #[test]
    fn a_pods_delete_names_its_grace_period_only_when_forced() {
        assert_eq!(Client::delete_pod_call("shop", "web-1", false), ("DELETE".to_string(), "/api/v1/namespaces/shop/pods/web-1".to_string()));
        assert_eq!(Client::delete_pod_call("shop", "web-1", true).1, "/api/v1/namespaces/shop/pods/web-1?gracePeriodSeconds=0");
    }

    // tests: list workloads
    #[test]
    fn a_workloads_row_reads_its_replicas_by_its_kind() {
        let d = json!({ "metadata": { "namespace": "shop", "name": "web", "labels": { "app": "web" } }, "spec": { "replicas": 3, "template": { "spec": { "containers": [{ "image": "nginx:1.27" }] } } }, "status": { "readyReplicas": 2, "updatedReplicas": 3, "availableReplicas": 2 } });
        let w = workload_row(WorkloadKind::Deployment, &d);
        assert_eq!((w.kind.as_str(), w.replicas, w.ready, w.updated, w.available, w.images.as_slice()), ("deployment", 3, 2, 3, 2, &["nginx:1.27".to_string()][..]));
        let ds = json!({ "metadata": { "namespace": "kube-system", "name": "proxy" }, "status": { "desiredNumberScheduled": 5, "numberReady": 4 } });
        let w = workload_row(WorkloadKind::DaemonSet, &ds);
        assert_eq!((w.kind.as_str(), w.replicas, w.ready), ("daemonset", 5, 4), "a DaemonSet's replicas are the nodes it is scheduled on");
    }

    // tests: list containers, list pods, show container, status container
    #[test]
    fn a_container_without_a_status_is_not_ready() {
        // ctr: ready is false where the pod reports no status of the container yet, and where it says so
        assert!(!ctr(&json!({ "name": "app", "image": "app:1" }), None, "container").ready);
        let waiting = json!({ "name": "app", "ready": false, "state": { "waiting": { "reason": "ContainerCreating" } } });
        let c = ctr(&json!({ "name": "app", "image": "app:1" }), Some(&waiting), "container");
        assert_eq!((c.ready, c.state.as_str(), c.reason.as_str()), (false, "created", "ContainerCreating"));
    }

    #[test]
    fn a_pods_status_is_the_reason_that_explains_its_phase() {
        let p = pod_of(&json!({
            "metadata": { "namespace": "shop", "name": "web-5d4f8c7b9-x2x4q", "labels": { "pod-template-hash": "5d4f8c7b9" }, "ownerReferences": [{ "kind": "ReplicaSet", "name": "web-5d4f8c7b9", "controller": true }] },
            "spec": { "nodeName": "n1", "initContainers": [{ "name": "init", "image": "busybox" }], "containers": [{ "name": "app", "image": "app:1", "command": ["run"], "args": ["--fast"], "ports": [{ "containerPort": 80 }, { "containerPort": 53, "protocol": "UDP" }] }] },
            "status": { "phase": "Running", "containerStatuses": [{ "name": "app", "ready": false, "restartCount": 7, "containerID": "containerd://abc", "state": { "waiting": { "reason": "CrashLoopBackOff" } } }], "initContainerStatuses": [{ "name": "init", "state": { "terminated": { "exitCode": 0, "reason": "Completed" } } }] }
        }));
        assert_eq!((p.status.as_str(), p.phase.as_str(), p.workload.as_str(), p.node.as_str()), ("CrashLoopBackOff", "Running", "deployment/web", "n1"));
        let c: Vec<_> = p.containers.iter().map(|c| (c.name.as_str(), c.kind.as_str(), c.state.as_str(), c.reason.as_str(), c.restarts, c.exit_code)).collect();
        assert_eq!(c, [("init", "init", "exited", "Completed", 0, Some(0)), ("app", "container", "created", "CrashLoopBackOff", 7, None)]);
        assert_eq!((p.containers[1].id.as_str(), p.containers[1].ports.as_slice(), p.containers[1].command.as_slice()), ("abc", &["80/TCP".to_string(), "53/UDP".to_string()][..], &["run".to_string(), "--fast".to_string()][..]));
        // a pod being deleted says so; a pod of a StatefulSet names it
        let t = pod_of(&json!({ "metadata": { "name": "db-0", "deletionTimestamp": "2026-01-01T00:00:00Z", "ownerReferences": [{ "kind": "StatefulSet", "name": "db" }] }, "status": { "phase": "Running" } }));
        assert_eq!((t.status.as_str(), t.workload.as_str()), ("Terminating", "statefulset/db"));
    }

    // tests: verify engine
    #[test]
    fn a_right_names_the_rule_that_grants_it() {
        let r = RIGHTS.iter().find(|r| r.resource == "pods" && r.subresource == "exec" && r.verb == "create").unwrap();
        assert_eq!((r.level, r.object().as_str(), r.grant().as_str()), ("console", "pods/exec", r#"apiGroups: [""], resources: ["pods/exec"], verbs: ["create"]"#));
        assert_eq!(RIGHTS.len(), 18);
        assert_eq!(RIGHTS.iter().filter(|r| r.cluster).map(|r| r.resource).collect::<Vec<_>>(), ["namespaces", "nodes"]);
        assert_eq!(distribution("kubernetes", "v1.33.5+k3s1"), "K3s");
        assert_eq!(distribution("k3s", "v1.33.5"), "K3s");
        assert_eq!(distribution("kubernetes", "v1.32.4+rke2r1"), "RKE2");
        assert_eq!(distribution("okd", "v1.31.0"), "OKD");
        assert_eq!(distribution("k8s", "v1.37.0"), "Kubernetes");
        let e = refusal("GET", "/api/v1/pods", 403, r#"{"message":"pods is forbidden"}"#);
        assert_eq!((e.kind, e.message.as_str()), (ErrorKind::Forbidden, "GET /api/v1/pods: the credentials lack the right (HTTP 403) — pods is forbidden"));
    }
}
