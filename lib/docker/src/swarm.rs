//! DOCKER SWARM — the engines of a swarm as one orchestrator, through the
//! Docker Engine API of a manager: its nodes, its services with their tasks,
//! its networks, the names of its secrets and configs; a service scaled,
//! restarted, given another image, rolled back and deleted, a node's
//! availability set. Only a manager answers for the swarm: a worker's
//! engine, and one in no swarm, refuse with what they are.
//!
//! A CHANGE is the object's whole specification sent back with the version
//! it was read at (`POST /services/{id}/update?version=`): one changed in
//! between is refused by the manager, never overwritten.
//!
//! A SWARM'S URI: `swarm:///system`, `swarm:///user`, `swarm://<host>[:2376]`,
//! `swarm+ssh://[<user>@]<host>[:<port>]` — the Docker URIs of one of its
//! managers, with the same credentials.

use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

use vcft_wire::http::{self, Req, Resp};

use crate::{demux, enc, err, s, Docker, Error, ErrorKind, Result};

pub const FORM: &str = "swarm:///system, swarm:///user, swarm://<host>[:2376], swarm+ssh://[<user>@]<host>[:<port>]";
pub const SERVICE_FORM: &str = "<swarm>/service/<name>, e.g. swarm://manager1/service/shop_web";
pub const NODE_FORM: &str = "<swarm>/node/<host name or id>, e.g. swarm://manager1/node/worker3";
pub const TASK_FORM: &str = "<swarm>/<service>.<slot>[.<task id>], e.g. swarm://manager1/shop_web.2";
/// The label of the stack a service, a network, a secret or a config is of.
pub const STACK: &str = "com.docker.stack.namespace";

/// Is the URI a swarm's?
pub fn is(uri: &str) -> bool {
    matches!(uri.trim().split_once("://").map(|(x, _)| x), Some("swarm" | "swarm+ssh"))
}

/// The Docker engine URI of the manager a swarm's URI names.
pub fn engine_uri(uri: &str) -> String {
    uri.replacen("swarm", "docker", 1)
}

/// A swarm's URI split from what follows it.
pub fn split(uri: &str) -> Option<(String, String)> {
    if !is(uri) {
        return None;
    }
    let (e, p) = crate::uri::split(&engine_uri(uri.trim()))?;
    Some((e.replacen("docker", "swarm", 1), p))
}

/// What a URI names in a swarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obj {
    Swarm,
    Service(String),
    Node(String),
    /// a task's container: its service, its slot (of a global service its node's id), its id where named
    Task(String),
}

pub fn object(path: &str) -> Option<Obj> {
    let p: Vec<&str> = path.split('/').collect();
    Some(match p.as_slice() {
        [""] => Obj::Swarm,
        ["service", n] if !n.is_empty() => Obj::Service(n.to_string()),
        ["node", n] if !n.is_empty() => Obj::Node(n.to_string()),
        [n] if n.contains('.') => Obj::Task(n.to_string()),
        _ => return None,
    })
}

/// What the engine says of the swarm it is in (`/info`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct State {
    /// the swarm's id
    pub id: String,
    pub node_id: String,
    pub managers: u64,
    pub nodes: u64,
    pub autolock: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub hostname: String,
    /// manager · worker
    pub role: String,
    /// active · pause · drain
    pub availability: String,
    /// ready · down · disconnected · unknown
    pub state: String,
    pub address: String,
    pub leader: bool,
    /// a manager's: reachable · unreachable
    pub reachability: String,
    /// the engine's version
    pub engine_version: String,
    pub os: String,
    pub arch: String,
    /// thousandths of a core
    pub cpu_milli: u64,
    pub memory: u64,
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub stack: String,
    /// replicated · global · replicated-job · global-job
    pub mode: String,
    pub image: String,
    pub wanted: u64,
    pub running: u64,
    pub completed: u64,
    pub created: String,
    pub updated: String,
    pub ports: Vec<String>,
    pub labels: BTreeMap<String, String>,
    /// the state of its last update: updating · paused · completed · rollback_…
    pub update: String,
    pub update_message: String,
    pub former_image: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: String,
    /// the container's name: `<service>.<slot or node>.<id>`
    pub name: String,
    pub service: String,
    pub service_id: String,
    pub slot: String,
    pub node_id: String,
    pub node: String,
    pub image: String,
    /// new · pending · assigned · preparing · starting · running · complete · shutdown · failed · rejected · orphaned
    pub state: String,
    pub desired: String,
    pub message: String,
    pub error: String,
    pub container: String,
    /// a job's: each of its tasks is one completion
    pub job: bool,
    pub exit: Option<i64>,
    pub created: String,
    pub since: String,
    pub command: Vec<String>,
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub name: String,
    pub stack: String,
    pub created: String,
    pub labels: BTreeMap<String, String>,
}

fn labels(v: &Value) -> BTreeMap<String, String> {
    v.as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
}

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// `alpine:3.20@sha256:…` without the digest the manager pinned it with.
pub fn plain(image: &str) -> String {
    image.split('@').next().unwrap_or(image).to_string()
}

pub fn nodes_of(v: &Value) -> Vec<Node> {
    let mut l: Vec<Node> = rows(v)
        .map(|n| {
            let (spec, d, m) = (&n["Spec"], &n["Description"], &n["ManagerStatus"]);
            Node {
                id: s(n, "ID"),
                hostname: s(d, "Hostname"),
                role: s(spec, "Role"),
                availability: s(spec, "Availability"),
                state: s(&n["Status"], "State"),
                address: s(&n["Status"], "Addr"),
                leader: m["Leader"].as_bool().unwrap_or(false),
                reachability: s(m, "Reachability"),
                engine_version: s(&d["Engine"], "EngineVersion"),
                os: s(&d["Platform"], "OS"),
                arch: s(&d["Platform"], "Architecture"),
                cpu_milli: d["Resources"]["NanoCPUs"].as_u64().unwrap_or(0) / 1_000_000,
                memory: d["Resources"]["MemoryBytes"].as_u64().unwrap_or(0),
                labels: labels(&spec["Labels"]),
            }
        })
        .collect();
    l.sort_by(|a, b| (&a.hostname, &a.id).cmp(&(&b.hostname, &b.id)));
    l
}

/// One service; where the manager gives no count (an API before 1.41), its
/// tasks are counted by [`Docker::services`].
pub fn service_of(v: &Value) -> Service {
    let spec = &v["Spec"];
    let m = &spec["Mode"];
    let st = &v["ServiceStatus"];
    let mode = match m.as_object().and_then(|o| o.keys().next()).map(String::as_str) {
        Some("Global") => "global",
        Some("ReplicatedJob") => "replicated-job",
        Some("GlobalJob") => "global-job",
        _ => "replicated",
    };
    let wanted = match mode {
        "replicated" => m["Replicated"]["Replicas"].as_u64().unwrap_or(1),
        "replicated-job" => m["ReplicatedJob"]["TotalCompletions"].as_u64().unwrap_or(1),
        _ => st["DesiredTasks"].as_u64().unwrap_or(0),
    };
    let l = labels(&spec["Labels"]);
    Service {
        id: s(v, "ID"),
        name: s(spec, "Name"),
        stack: l.get(STACK).cloned().unwrap_or_default(),
        mode: mode.into(),
        image: plain(spec["TaskTemplate"]["ContainerSpec"]["Image"].as_str().unwrap_or("")),
        wanted,
        running: st["RunningTasks"].as_u64().unwrap_or(0),
        completed: st["CompletedTasks"].as_u64().unwrap_or(0),
        created: s(v, "CreatedAt"),
        updated: s(v, "UpdatedAt"),
        ports: rows(&v["Endpoint"]["Ports"]).map(|p| format!("{}:{}->{}/{}", p["PublishMode"].as_str().unwrap_or("ingress"), p["PublishedPort"].as_u64().unwrap_or(0), p["TargetPort"].as_u64().unwrap_or(0), p["Protocol"].as_str().unwrap_or("tcp"))).collect(),
        labels: l,
        update: s(&v["UpdateStatus"], "State"),
        update_message: s(&v["UpdateStatus"], "Message"),
        former_image: plain(v["PreviousSpec"]["TaskTemplate"]["ContainerSpec"]["Image"].as_str().unwrap_or("")),
    }
}

/// The tasks, each with its service's name and its node's host name.
pub fn tasks_of(v: &Value, services: &[Service], nodes: &[Node]) -> Vec<Task> {
    rows(v)
        .map(|t| {
            let sv = services.iter().find(|x| x.id == s(t, "ServiceID"));
            let name = sv.map(|x| x.name.clone()).unwrap_or_else(|| s(t, "ServiceID"));
            let node = s(t, "NodeID");
            let global = sv.is_some_and(|x| x.mode.starts_with("global"));
            let slot = match t["Slot"].as_u64() {
                Some(n) if n > 0 && !global => n.to_string(),
                _ => node.clone(),
            };
            let (st, c) = (&t["Status"], &t["Status"]["ContainerStatus"]);
            let state = s(st, "State");
            Task {
                name: format!("{name}.{slot}.{}", s(t, "ID")),
                id: s(t, "ID"),
                service: name,
                service_id: s(t, "ServiceID"),
                slot,
                node: nodes.iter().find(|n| n.id == node).map(|n| n.hostname.clone()).unwrap_or_default(),
                node_id: node,
                image: plain(t["Spec"]["ContainerSpec"]["Image"].as_str().unwrap_or("")),
                exit: matches!(state.as_str(), "complete" | "failed" | "shutdown").then(|| c["ExitCode"].as_i64()).flatten(),
                state,
                desired: s(t, "DesiredState"),
                message: s(st, "Message"),
                error: s(st, "Err"),
                container: s(c, "ContainerID"),
                job: sv.is_some_and(|x| x.mode.ends_with("job")),
                created: s(t, "CreatedAt"),
                since: s(st, "Timestamp"),
                command: ["Command", "Args"].iter().flat_map(|k| rows(&t["Spec"]["ContainerSpec"][*k])).filter_map(|x| x.as_str().map(str::to_string)).collect(),
                labels: sv.map(|x| x.labels.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

/// Of each service and slot the task that counts: the newest; of a job all.
pub fn current(mut l: Vec<Task>) -> Vec<Task> {
    l.sort_by(|a, b| (&a.service, a.slot.parse::<u64>().unwrap_or(0), &a.slot, &b.created).cmp(&(&b.service, b.slot.parse::<u64>().unwrap_or(0), &b.slot, &a.created)));
    l.dedup_by(|b, a| !a.job && (&a.service_id, &a.slot) == (&b.service_id, &b.slot));
    l
}

/// Names only: a config's answer holds its content, which is not read.
pub fn named_of(v: &Value) -> Vec<Named> {
    let mut l: Vec<Named> = rows(v)
        .map(|x| {
            let lb = labels(&x["Spec"]["Labels"]);
            Named { id: s(x, "ID"), name: s(&x["Spec"], "Name"), stack: lb.get(STACK).cloned().unwrap_or_default(), created: s(x, "CreatedAt"), labels: lb }
        })
        .collect();
    l.sort_by(|a, b| a.name.cmp(&b.name));
    l
}

/// What an update did so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rolled {
    Done,
    Going,
    Stopped(String),
}

/// The state of the update that began after `before` (the former update's start).
pub fn rolled(v: &Value, before: &str) -> Rolled {
    let u = &v["UpdateStatus"];
    if u.is_null() || s(u, "StartedAt") == before {
        return Rolled::Going;
    }
    match u["State"].as_str().unwrap_or("") {
        "completed" | "rollback_completed" => Rolled::Done,
        "paused" | "rollback_paused" => Rolled::Stopped(s(u, "Message")),
        "rollback_started" if !s(u, "Message").is_empty() && s(u, "Message").contains("fail") => Rolled::Stopped(format!("{} — the swarm returns to the former one by itself", s(u, "Message"))),
        _ => Rolled::Going,
    }
}

impl Docker {
    /// The swarm this engine manages, or why it does not answer for one.
    pub fn swarm(&self) -> Result<State> {
        let v = self.get("/info")?;
        let w = &v["Swarm"];
        let me = s(&v, "Name");
        let state = s(w, "LocalNodeState");
        if state != "active" {
            let why = s(w, "Error");
            return Err(err(ErrorKind::Failed, format!("the engine {me} is in no swarm (its state: {}{}) — docker swarm init or docker swarm join on it makes it a node of one", if state.is_empty() { "no swarm mode" } else { &state }, if why.is_empty() { String::new() } else { format!(", {why}") })));
        }
        if !w["ControlAvailable"].as_bool().unwrap_or(false) {
            let m: Vec<String> = rows(&w["RemoteManagers"]).map(|m| s(m, "Addr")).filter(|a| !a.is_empty()).collect();
            return Err(err(ErrorKind::Failed, format!("{me} is a worker of its swarm and cannot answer for it: reach one of its managers{}", if m.is_empty() { String::new() } else { format!(" ({})", m.join(", ")) })));
        }
        Ok(State { id: s(&w["Cluster"], "ID"), node_id: s(w, "NodeID"), managers: w["Managers"].as_u64().unwrap_or(0), nodes: w["Nodes"].as_u64().unwrap_or(0), autolock: w["Cluster"]["Spec"]["EncryptionConfig"]["AutoLockManagers"].as_bool().unwrap_or(false) })
    }

    pub fn swarm_nodes(&self) -> Result<Vec<Node>> {
        Ok(nodes_of(&self.get("/nodes")?))
    }

    /// Every service; counted by the manager, else from its tasks.
    pub fn services(&self) -> Result<Vec<Service>> {
        let v = self.get("/services?status=true")?;
        let mut l: Vec<Service> = rows(&v).map(service_of).collect();
        if rows(&v).any(|x| x["ServiceStatus"].is_null()) {
            let t = tasks_of(&self.get("/tasks")?, &l, &[]);
            for x in l.iter_mut() {
                x.running = t.iter().filter(|t| t.service_id == x.id && t.state == "running").count() as u64;
                if x.mode == "global" {
                    x.wanted = t.iter().filter(|t| t.service_id == x.id && t.desired == "running").count() as u64;
                }
            }
        }
        l.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(l)
    }

    /// A service as the manager has it.
    pub fn service(&self, name: &str) -> Result<Value> {
        self.get(&format!("/services/{}?insertDefaults=false", enc(name)))
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        let (sv, n) = (self.services()?, self.swarm_nodes()?);
        Ok(tasks_of(&self.get("/tasks")?, &sv, &n))
    }

    /// The swarm's networks: (name, driver, subnets, internal, labels), the ingress network with them.
    pub fn swarm_networks(&self) -> Result<Vec<(Named, String, Vec<String>, bool)>> {
        let v = self.get("/networks")?;
        Ok(rows(&v)
            .filter(|n| s(n, "Scope") == "swarm")
            .map(|n| {
                let lb = labels(&n["Labels"]);
                (Named { id: s(n, "Id"), name: s(n, "Name"), stack: lb.get(STACK).cloned().unwrap_or_default(), created: s(n, "Created"), labels: lb }, s(n, "Driver"), rows(&n["IPAM"]["Config"]).map(|c| s(c, "Subnet")).collect(), n["Internal"].as_bool().unwrap_or(false))
            })
            .collect())
    }

    /// The names of the secrets (the API never gives a secret's content).
    pub fn secrets(&self) -> Result<Vec<Named>> {
        Ok(named_of(&self.get("/secrets")?))
    }

    /// The names of the configs; their content is not kept.
    pub fn configs(&self) -> Result<Vec<Named>> {
        Ok(named_of(&self.get("/configs")?))
    }

    /// The call that changes a service: its path and its body.
    pub fn service_call(v: &Value, spec: &Value, rollback: bool) -> (String, Value) {
        (format!("/services/{}/update?version={}{}", s(v, "ID"), v["Version"]["Index"].as_u64().unwrap_or(0), if rollback { "&rollback=previous" } else { "&registryAuthFrom=spec" }), spec.clone())
    }

    pub fn node_call(v: &Value, availability: &str) -> (String, Value) {
        let mut spec = v["Spec"].clone();
        spec["Availability"] = json!(availability);
        (format!("/nodes/{}/update?version={}", s(v, "ID"), v["Version"]["Index"].as_u64().unwrap_or(0)), spec)
    }

    /// Send a change; what the manager warns of.
    pub fn send(&self, what: &str, call: &(String, Value)) -> Result<Vec<String>> {
        let r = self.call(&Req::new("POST", call.0.clone()).json(call.1.to_string()))?;
        if !r.ok() {
            return Err(self.failed(what, &r));
        }
        Ok(serde_json::from_slice::<Value>(&r.body).map(|v| rows(&v["Warnings"]).filter_map(|w| w.as_str().map(str::to_string)).collect()).unwrap_or_default())
    }

    /// The digest the image's registry gives the manager now, if it does.
    pub fn digest(&self, image: &str) -> Option<String> {
        let path: Vec<String> = image.split('/').map(enc).collect();
        self.get(&format!("/distribution/{}/json", path.join("/"))).ok().map(|v| s(&v["Descriptor"], "digest")).filter(|d| d.starts_with("sha256:"))
    }

    pub fn service_delete(&self, name: &str) -> Result<()> {
        let r = self.call(&Req::new("DELETE", format!("/services/{}", enc(name))))?;
        if r.ok() { Ok(()) } else { Err(self.failed(&format!("delete service {name}"), &r)) }
    }

    /// A node as the manager has it, by its id or its host name.
    pub fn swarm_node(&self, name: &str) -> Result<Value> {
        let v = self.get("/nodes")?;
        let l: Vec<&Value> = rows(&v).filter(|n| s(n, "ID") == name || s(&n["Description"], "Hostname") == name).collect();
        match l.as_slice() {
            [n] => Ok((*n).clone()),
            [] => Err(err(ErrorKind::NotFound, format!("no node {name}"))),
            _ => Err(err(ErrorKind::Failed, format!("{} nodes are called {name}: name one by its id ({})", l.len(), l.iter().map(|n| s(n, "ID")).collect::<Vec<_>>().join(", ")))),
        }
    }

    /// A task's log, read by the manager from the node it ran on.
    pub fn task_logs(&self, id: &str, tail: Option<u64>, follow: bool, out: &mut dyn FnMut(u8, &[u8])) -> Result<()> {
        use std::io::Read;
        let path = format!("/tasks/{}/logs?stdout=true&stderr=true&follow={follow}&tail={}", enc(id), tail.map(|t| t.to_string()).unwrap_or_else(|| "all".into()));
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        if follow {
            st.no_timeout();
        }
        let mut o = http::open(st, &self.endpoint.host(), &Req::new("GET", path)).map_err(|e| self.unreached(e))?;
        if !o.head.ok() {
            let mut b = Vec::new();
            let _ = (&mut o.body).take(4096).read_to_end(&mut b);
            return Err(self.failed("logs", &Resp { head: o.head.clone(), body: b }));
        }
        demux(&mut o.body, out).map_err(|e| err(ErrorKind::Failed, format!("logs: {e}")))
    }
}

/// How long between two looks at an update.
pub const LOOK: Duration = Duration::from_secs(1);

/// An error's words where the version had moved on.
pub fn moved(e: &Error) -> bool {
    e.message.contains("update out of sequence")
}

#[cfg(test)]
mod tests {
    use super::*;

    // recorded from a swarm of two Docker 29.10 engines (node1 its manager, node2 a worker)
    fn rec(k: &str) -> Value {
        serde_json::from_str::<Value>(include_str!("../fixtures/swarm.json")).unwrap()[k].clone()
    }

    #[test]
    fn a_uri_names_the_swarm_a_service_a_node_or_a_task() {
        assert_eq!(split("swarm://m1:2376/service/web"), Some(("swarm://m1:2376".into(), "service/web".into())));
        assert_eq!(split("swarm+ssh://ops@m1/node/w1"), Some(("swarm+ssh://ops@m1".into(), "node/w1".into())));
        assert_eq!(split("docker://m1"), None);
        assert_eq!(engine_uri("swarm:///user"), "docker:///user");
        assert_eq!(object("service/shop_web"), Some(Obj::Service("shop_web".into())));
        assert_eq!(object("shop_web.2"), Some(Obj::Task("shop_web.2".into())));
        assert_eq!((object(""), object("web"), object("service/")), (Some(Obj::Swarm), None, None));
    }

    // tests: list nodes, list workloads
    #[test]
    fn the_nodes_services_and_tasks_are_read_as_the_manager_gives_them() {
        let n = nodes_of(&rec("nodes"));
        assert_eq!(n.iter().map(|n| (n.hostname.as_str(), n.role.as_str(), n.availability.as_str(), n.state.as_str(), n.leader)).collect::<Vec<_>>(), [("node1", "manager", "active", "ready", true), ("node2", "worker", "active", "ready", false)]);
        let sv: Vec<Service> = rec("services").as_array().unwrap().iter().map(service_of).collect();
        let by = |x: &str| sv.iter().find(|s| s.name == x).unwrap();
        assert_eq!((by("shop_web").mode.as_str(), by("shop_web").wanted, by("shop_web").running, by("shop_web").stack.as_str()), ("replicated", 2, 2, "shop"));
        assert_eq!((by("logger").mode.as_str(), by("logger").wanted, by("logger").running), ("global", 2, 2));
        assert_eq!((by("j1").mode.as_str(), by("j1").wanted, by("j1").running), ("replicated-job", 1, 0));
        let t = current(tasks_of(&rec("tasks"), &sv, &n));
        assert_eq!(t.len(), 5);
        let j = t.iter().find(|t| t.service == "j1").unwrap();
        assert_eq!((j.state.as_str(), j.exit, j.error.as_str()), ("failed", Some(7), "task: non-zero exit (7)"));
        let w: Vec<_> = t.iter().filter(|t| t.service == "shop_web").collect();
        assert_eq!(w.iter().map(|t| (t.slot.as_str(), t.state.as_str())).collect::<Vec<_>>(), [("1", "running"), ("2", "running")]);
        assert!(w[0].name.starts_with("shop_web.1.") && w[0].exit.is_none());
        let l = t.iter().find(|t| t.service == "logger").unwrap();
        assert_eq!(l.slot, l.node_id, "a global service's slot is its node, as in the container's name");
    }

    // tests: list secrets, list configs
    #[test]
    fn a_secret_and_a_config_are_names_only() {
        assert!(rec("configs").to_string().contains("\"Data\""), "the API gives a config's content");
        let l = [named_of(&rec("configs")), named_of(&rec("secrets"))].concat();
        assert_eq!(l.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["shop_conf", "shop_key"]);
        let t = serde_json::to_string(&l).unwrap();
        assert!(!t.contains("Data") && !t.contains("Yz0xCg"), "{t}");
    }

    // tests: update node, update workload
    #[test]
    fn a_change_is_the_whole_specification_at_the_version_read() {
        let v = rec("services").as_array().unwrap().iter().find(|s| s["Spec"]["Name"] == "shop_web").unwrap().clone();
        let (p, b) = Docker::service_call(&v, &v["Spec"], false);
        assert!(p.ends_with(&format!("/update?version={}&registryAuthFrom=spec", v["Version"]["Index"])) && b == v["Spec"], "{p}");
        assert!(Docker::service_call(&v, &v["Spec"], true).0.ends_with("&rollback=previous"));
        let n = rec("nodes")[0].clone();
        let (p, b) = Docker::node_call(&n, "drain");
        assert!(p.contains("/update?version="));
        assert_eq!((b["Availability"].as_str(), &b["Role"]), (Some("drain"), &n["Spec"]["Role"]));
    }

    // tests: delete workload
    #[test]
    fn a_service_is_deleted_by_its_name_and_a_refusal_says_why() {
        use std::io::{Read, Write};
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("m1.sock");
        let l = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let manager = std::thread::spawn(move || {
            ["HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", "HTTP/1.1 404 Not Found\r\nContent-Length: 34\r\n\r\n{\"message\":\"service web not found\"}"]
                .map(|answer| {
                    let mut c = l.accept().unwrap().0;
                    let (mut got, mut b) = (Vec::new(), [0u8; 1024]);
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        let n = c.read(&mut b).unwrap();
                        got.extend_from_slice(&b[..n]);
                    }
                    c.write_all(answer.as_bytes()).unwrap();
                    String::from_utf8_lossy(&got).lines().next().unwrap().to_string()
                })
        });
        let d = Docker::new(crate::Endpoint::Unix(sock), std::time::Duration::from_secs(5));
        d.service_delete("shop web").unwrap();
        let e = d.service_delete("web").unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
        assert!(e.message.contains("service web not found"), "{}", e.message);
        assert_eq!(manager.join().unwrap(), ["DELETE /services/shop%20web HTTP/1.1", "DELETE /services/web HTTP/1.1"]);
    }

    #[test]
    fn an_update_is_done_when_the_swarm_says_so_of_this_one() {
        let u = |state: &str, at: &str, m: &str| json!({ "UpdateStatus": { "State": state, "StartedAt": at, "Message": m } });
        assert_eq!(rolled(&json!({}), ""), Rolled::Going);
        assert_eq!(rolled(&u("completed", "t1", ""), "t1"), Rolled::Going, "the former update's");
        assert_eq!(rolled(&u("updating", "t2", ""), "t1"), Rolled::Going);
        assert_eq!(rolled(&u("completed", "t2", ""), "t1"), Rolled::Done);
        assert_eq!(rolled(&u("rollback_completed", "t2", ""), "t1"), Rolled::Done);
        assert_eq!(rolled(&u("paused", "t2", "update paused due to failure"), "t1"), Rolled::Stopped("update paused due to failure".into()));
    }
}
