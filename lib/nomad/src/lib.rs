//! NOMAD — vcft's provider `nomad`: a HashiCorp Nomad cluster as a
//! container platform, over the HTTP API of one of its agents (TCP with
//! TLS, or a socket), with an ACL token where the cluster asks for one.
//!
//! | what | call |
//! |---|---|
//! | the agent, the servers | `GET /v1/agent/self`, `/v1/agent/members` |
//! | nodes | `GET /v1/nodes` |
//! | jobs (a workload is one task group of a job) | `GET /v1/jobs?meta=true`, `/v1/job/<id>` |
//! | the tasks (the containers) | `GET /v1/allocations?task_states=true`, their images from `/v1/job/<id>/versions` |
//! | a task's log | `GET /v1/client/fs/logs/<allocation>` |
//! | restart | `POST /v1/client/allocation/<id>/restart`, one allocation after the other |
//! | scale | `POST /v1/job/<id>/scale` |
//! | another image | `POST /v1/job/<id>` with the job's index (one changed meanwhile is refused) |
//! | the former version | `POST /v1/job/<id>/revert` |
//! | delete (stop) a job | `DELETE /v1/job/<id>` |
//! | a node | `POST /v1/node/<id>/eligibility`, `/v1/node/<id>/drain` |
//!
//! The token goes in a header of the request, never on a command line.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
pub use vcft_docker::{enc, Error, ErrorKind, Result};
use vcft_wire::http::{self, Req, Resp};
use vcft_wire::Endpoint;

pub const FORM: &str = "nomad://<server>[:4646]";
pub const JOB_FORM: &str = "<nomad>/<namespace>/job/<job>/<group>, e.g. nomad://server1/default/job/web/front";
pub const TASK_FORM: &str = "<nomad>/<namespace>/<allocation>/<task>, e.g. nomad://server1/default/265dea51/app";
pub const NODE_FORM: &str = "<nomad>/node/<name or id>";

/// The credentials' keys beside the endpoint's (`URL`, `CA_FILE`, `CERT_FILE`, `KEY_FILE`, `INSECURE`).
pub const CRED_KEYS: &[&str] = &["URL", "CA_FILE", "CERT_FILE", "KEY_FILE", "INSECURE", "TOKEN"];

pub fn is(uri: &str) -> bool {
    uri.trim().starts_with("nomad://")
}

/// What stands after the cluster's URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obj {
    Cluster,
    /// namespace, job, group (empty = its only one)
    Job(String, String, String),
    /// namespace, allocation (its id or the start of it), task (empty = its only one)
    Task(String, String, String),
    Node(String),
}

fn dec(t: &str) -> String {
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A URI split into its cluster and the object on it.
pub fn split(uri: &str) -> Option<(String, Obj)> {
    let rest = uri.trim().strip_prefix("nomad://")?;
    let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
    if auth.is_empty() || auth.chars().any(|c| c.is_whitespace() || c.is_control() || "?#@".contains(c)) {
        return None;
    }
    let w: Vec<String> = path.trim_matches('/').split('/').filter(|p| !p.is_empty()).map(dec).collect();
    let w: Vec<&str> = w.iter().map(String::as_str).collect();
    let s = str::to_string;
    let obj = match w.as_slice() {
        [] => Obj::Cluster,
        ["node", n] => Obj::Node(s(n)),
        [ns, "job", j] => Obj::Job(s(ns), s(j), String::new()),
        [ns, "job", j, g] => Obj::Job(s(ns), s(j), s(g)),
        [ns, a] => Obj::Task(s(ns), s(a), String::new()),
        [ns, a, t] => Obj::Task(s(ns), s(a), s(t)),
        _ => return None,
    };
    Some((format!("nomad://{auth}"), obj))
}

/// The endpoint: the credentials' `URL`, else TLS to the URI's host, port 4646.
pub fn endpoint(uri: &str, cred: &BTreeMap<String, String>) -> std::result::Result<Endpoint, String> {
    let (c, _) = split(uri).ok_or_else(|| format!("`{uri}` is no Nomad cluster ({FORM})"))?;
    let auth = c.trim_start_matches("nomad://");
    let with_port = auth.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok());
    let mut cred = cred.clone();
    if let Some(u) = cred.get_mut("URL").filter(|u| u.starts_with("http") && u.trim_end_matches('/').rsplit(':').next().is_none_or(|p| p.parse::<u16>().is_err())) {
        *u = format!("{}:4646", u.trim_end_matches('/'));
    }
    vcft_docker::uri::endpoint(&format!("docker://{auth}{}", if with_port { "" } else { ":4646" }), &cred, None)
}

pub struct Nomad {
    pub endpoint: Endpoint,
    timeout: Duration,
    token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub hostname: String,
    pub role: String,
    /// active · pause (not eligible) · drain
    pub availability: String,
    /// ready · down · initializing · disconnected
    pub state: String,
    pub address: String,
    pub engine_version: String,
    pub datacenter: String,
}

/// One task group of a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Workload {
    pub namespace: String,
    pub job: String,
    pub group: String,
    /// service · batch · system · sysbatch
    pub mode: String,
    pub wanted: u64,
    pub running: u64,
    pub failed: u64,
    pub completed: u64,
    pub images: Vec<String>,
    pub status: String,
    pub version: u64,
    pub created: String,
    pub labels: BTreeMap<String, String>,
}

/// One task of an allocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub namespace: String,
    pub allocation: String,
    pub name: String,
    pub job: String,
    pub group: String,
    /// `web.front[0]`
    pub alloc_name: String,
    pub node: String,
    pub node_id: String,
    pub driver: String,
    pub image: String,
    pub command: Vec<String>,
    /// pending · running · dead
    pub state: String,
    /// shall it run (false = another is taking its place, or it is stopped)
    pub wanted: bool,
    pub failed: bool,
    pub exit: Option<i64>,
    /// the last thing the client said of it
    pub message: String,
    pub restarts: u64,
    pub created: String,
    pub started: String,
    pub labels: BTreeMap<String, String>,
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn n(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}

fn err(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error { kind, message: message.into() }
}

/// Nanoseconds since 1970 as the API writes a time.
fn at(ns: &Value) -> String {
    let secs = ns.as_i64().unwrap_or(0) / 1_000_000_000;
    if secs <= 0 {
        return String::new();
    }
    fndn_prim::time::rfc3339(secs)
}

fn meta(of: &[&Value]) -> BTreeMap<String, String> {
    of.iter().filter_map(|m| m.as_object()).flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub fn nodes_of(v: &Value) -> Vec<Node> {
    list(v)
        .map(|x| Node {
            id: s(x, "ID"),
            hostname: s(x, "Name"),
            role: "client".into(),
            availability: if x["Drain"] == true { "drain" } else if x["SchedulingEligibility"] == "ineligible" { "pause" } else { "active" }.into(),
            state: s(x, "Status"),
            address: s(x, "Address"),
            engine_version: s(x, "Version"),
            datacenter: s(x, "Datacenter"),
        })
        .collect()
}

/// The labels of a group: the job's, the group's and its containers'.
fn labels(job: &Value, group: &Value) -> BTreeMap<String, String> {
    let mut l = meta(&[&job["Meta"], &group["Meta"]]);
    for t in list(&group["Tasks"]) {
        l.extend(task_labels(t));
    }
    l
}

/// A task's labels: its meta, and the docker and podman drivers' `labels`.
fn task_labels(t: &Value) -> BTreeMap<String, String> {
    let mut l = meta(&[&t["Meta"], &t["Config"]["labels"]]);
    list(&t["Config"]["labels"]).for_each(|x| l.extend(meta(&[x])));
    l
}

fn group<'a>(job: &'a Value, name: &str) -> Option<&'a Value> {
    list(&job["TaskGroups"]).find(|g| g["Name"] == name)
}

/// The groups of one job (`stub`: its row of the jobs' list, with the counts).
pub fn workloads_of(stub: &Value, job: &Value) -> Vec<Workload> {
    list(&job["TaskGroups"])
        .map(|g| {
            let c = &stub["JobSummary"]["Summary"][g["Name"].as_str().unwrap_or("")];
            let (mode, running) = (s(job, "Type"), n(c, "Running"));
            let every_node = mode.starts_with("sys");
            Workload {
                namespace: s(job, "Namespace"),
                job: s(job, "ID"),
                group: s(g, "Name"),
                wanted: if job["Stop"] == true { 0 } else if every_node { running + n(c, "Starting") + n(c, "Queued") } else { n(g, "Count") },
                mode,
                running,
                failed: n(c, "Failed"),
                completed: n(c, "Complete"),
                images: list(&g["Tasks"]).map(|t| s(&t["Config"], "image")).filter(|i| !i.is_empty()).collect(),
                status: s(stub, "Status"),
                version: n(job, "Version"),
                created: at(&job["SubmitTime"]),
                labels: labels(job, g),
            }
        })
        .collect()
}

/// The tasks of the allocations that count: those that shall run or do, and
/// of a batch job those that ended. One another took the place of is left out.
pub fn tasks_of(allocs: &Value, jobs: &dyn Fn(&str, &str, u64) -> Option<Value>) -> Vec<Task> {
    let mut out = Vec::new();
    for a in list(allocs).filter(|a| s(a, "NextAllocation").is_empty()) {
        let live = matches!(a["ClientStatus"].as_str(), Some("running" | "pending"));
        if !live && a["DesiredStatus"] != "run" {
            continue;
        }
        let (ns, id, gname) = (s(a, "Namespace"), s(a, "JobID"), s(a, "TaskGroup"));
        let job = jobs(&ns, &id, n(a, "JobVersion")).unwrap_or(Value::Null);
        let g = group(&job, &gname).cloned().unwrap_or(Value::Null);
        let none = BTreeMap::new();
        let states: BTreeMap<String, &Value> = a["TaskStates"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v)).collect()).unwrap_or(none);
        // an allocation no client has taken yet has no states: its tasks are the group's
        let names: Vec<String> = if states.is_empty() { list(&g["Tasks"]).map(|t| s(t, "Name")).collect() } else { states.keys().cloned().collect() };
        for name in names {
            let t = list(&g["Tasks"]).find(|t| t["Name"] == name.as_str()).cloned().unwrap_or(Value::Null);
            let st = states.get(&name).map(|v| (*v).clone()).unwrap_or(Value::Null);
            let events: Vec<&Value> = list(&st["Events"]).collect();
            let mut l = meta(&[&job["Meta"], &g["Meta"]]);
            l.extend(task_labels(&t));
            let mut command: Vec<String> = t["Config"]["command"].as_str().map(str::to_string).into_iter().collect();
            command.extend(list(&t["Config"]["args"]).filter_map(Value::as_str).map(str::to_string));
            out.push(Task {
                namespace: ns.clone(),
                allocation: s(a, "ID"),
                job: id.clone(),
                group: gname.clone(),
                alloc_name: s(a, "Name"),
                node: s(a, "NodeName"),
                node_id: s(a, "NodeID"),
                driver: s(&t, "Driver"),
                image: s(&t["Config"], "image"),
                command,
                state: if st.is_null() { "pending".into() } else { s(&st, "State") },
                wanted: a["DesiredStatus"] == "run",
                failed: st["Failed"] == true || a["ClientStatus"] == "failed",
                exit: events.iter().rev().find(|e| e["Type"] == "Terminated").and_then(|e| e["ExitCode"].as_i64()),
                // of one that does not run: why, not that it will be tried again
                message: events.iter().rev().find(|e| st["State"] == "running" || !matches!(e["Type"].as_str(), Some("Restarting" | "Not Restarting" | "Received" | "Task Setup"))).or(events.last()).map(|e| s(e, "DisplayMessage")).filter(|m| !m.is_empty()).unwrap_or_else(|| s(a, "ClientDescription")),
                restarts: n(&st, "Restarts"),
                created: at(&a["CreateTime"]),
                started: s(&st, "StartedAt"),
                labels: l,
                name,
            });
        }
    }
    out.sort_by(|a, b| (&a.alloc_name, &a.name).cmp(&(&b.alloc_name, &b.name)));
    out
}

/// What a job's deployment says after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rolled {
    Done,
    Going,
    Stopped(String),
}

/// `version`: the job's after the change; an older deployment is not its.
pub fn rolled(d: &Value, version: u64) -> Rolled {
    if d.is_null() || n(d, "JobVersion") < version {
        return Rolled::Going;
    }
    match d["Status"].as_str().unwrap_or("") {
        "successful" => Rolled::Done,
        "failed" | "cancelled" | "blocked" => Rolled::Stopped(s(d, "StatusDescription")),
        "paused" => Rolled::Stopped(format!("{} — it waits for a person (a canary to promote, or a pause)", s(d, "StatusDescription"))),
        _ => Rolled::Going,
    }
}

/// The job with another image in one task of a group (empty = its only
/// task with an image); the former image.
pub fn with_image(job: &Value, gname: &str, task: &str, image: &str) -> std::result::Result<(Value, String), String> {
    let mut j = job.clone();
    let g = j["TaskGroups"].as_array_mut().and_then(|l| l.iter_mut().find(|g| g["Name"] == gname)).ok_or_else(|| format!("the job has no group {gname}"))?;
    let mut l: Vec<&mut Value> = g["Tasks"].as_array_mut().map(|l| l.iter_mut().filter(|t| t["Config"]["image"].is_string()).collect()).unwrap_or_default();
    let names: Vec<String> = l.iter().map(|t| s(t, "Name")).collect();
    let t = match (task, l.len()) {
        (_, 0) => return Err(format!("no task of the group {gname} runs an image")),
        ("", 1) => l.remove(0),
        ("", _) => return Err(format!("the group {gname} has several tasks: --image <task>=<image>, of {}", names.join(", "))),
        _ => l.into_iter().find(|t| t["Name"] == task).ok_or_else(|| format!("the group {gname} has no task {task}; it has {}", names.join(", ")))?,
    };
    let was = s(&t["Config"], "image");
    t["Config"]["image"] = json!(image);
    Ok((j, was))
}

impl Nomad {
    pub fn new(endpoint: Endpoint, timeout: Duration, token: &str) -> Nomad {
        Nomad { endpoint, timeout, token: token.trim().to_string() }
    }

    fn unreached(&self, e: String) -> Error {
        err(ErrorKind::Unreachable, format!("{}: {e}", self.endpoint.address()))
    }

    fn req(&self, method: &str, path: &str) -> Req {
        let r = Req::new(method, path);
        if self.token.is_empty() { r } else { r.header("X-Nomad-Token", &self.token) }
    }

    /// Nomad answers an error in plain words.
    fn failed(what: &str, r: &Resp) -> Error {
        let m: String = r.text().trim().chars().take(300).collect();
        let kind = if r.head.status == 404 || m.contains("not found") { ErrorKind::NotFound } else { ErrorKind::Failed };
        let hint = if r.head.status == 403 { " (the credentials' TOKEN lacks the right)" } else { "" };
        err(kind, format!("{what}: HTTP {} — {}{hint}", r.head.status, if m.is_empty() { "(no message)" } else { &m }))
    }

    fn call(&self, req: &Req, what: &str) -> Result<Value> {
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        let r = http::call(st, &self.endpoint.host(), req, 64 << 20).map_err(|e| self.unreached(e))?;
        if !r.ok() {
            return Err(Self::failed(what, &r));
        }
        if r.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&r.body).map_err(|e| err(ErrorKind::Failed, format!("{what}: the answer is no JSON ({e})")))
    }

    fn get(&self, path: &str) -> Result<Value> {
        self.call(&self.req("GET", path), &format!("GET {}", path.split('?').next().unwrap_or(path)))
    }

    /// A change: `(method, path, body)`.
    pub fn send(&self, c: &(&'static str, String, Value)) -> Result<Value> {
        let r = self.req(c.0, &c.1);
        let r = if c.2.is_null() { r } else { r.json(c.2.to_string()) };
        self.call(&r, &format!("{} {}", c.0, c.1.split('?').next().unwrap_or(&c.1)))
    }

    /// (the agent's version, its region, the servers alive, the servers)
    pub fn cluster(&self) -> Result<(String, String, u64, u64)> {
        let v = self.get("/v1/agent/self")?;
        let m = self.get("/v1/agent/members")?;
        let servers: Vec<&Value> = list(&m["Members"]).filter(|x| x["Tags"]["role"] == "nomad").collect();
        let version = v["config"]["Version"]["Version"].as_str().unwrap_or("").to_string();
        Ok((version, s(&m, "ServerRegion"), servers.iter().filter(|x| x["Status"] == "alive").count() as u64, servers.len() as u64))
    }

    pub fn nodes(&self) -> Result<Vec<Node>> {
        Ok(nodes_of(&self.get("/v1/nodes")?))
    }

    pub fn node(&self, name: &str) -> Result<Node> {
        let l: Vec<Node> = self.nodes()?.into_iter().filter(|x| x.hostname == name || (name.len() >= 4 && x.id.starts_with(name))).collect();
        match l.len() {
            1 => Ok(l.into_iter().next().expect("one")),
            0 => Err(err(ErrorKind::NotFound, format!("no node {name}"))),
            k => Err(err(ErrorKind::Failed, format!("{k} nodes are called {name}: name one by its id ({})", l.iter().map(|x| x.id.as_str()).collect::<Vec<_>>().join(", ")))),
        }
    }

    pub fn job(&self, ns: &str, id: &str) -> Result<Value> {
        self.get(&format!("/v1/job/{}?namespace={}", enc(id), enc(ns)))
    }

    /// Every version the cluster keeps of a job, the newest first.
    pub fn versions(&self, ns: &str, id: &str) -> Result<Vec<Value>> {
        Ok(list(&self.get(&format!("/v1/job/{}/versions?namespace={}", enc(id), enc(ns)))?["Versions"]).cloned().collect())
    }

    pub fn workloads(&self) -> Result<Vec<Workload>> {
        let mut out = Vec::new();
        for j in list(&self.get("/v1/jobs?namespace=*&meta=true")?) {
            match self.job(&s(j, "Namespace"), &s(j, "ID")) {
                Ok(v) => out.extend(workloads_of(j, &v)),
                // gone since the list was read
                Err(e) if e.kind == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        let allocs = self.get("/v1/allocations?namespace=*&task_states=true")?;
        let mut jobs: BTreeMap<(String, String), Vec<Value>> = BTreeMap::new();
        for a in list(&allocs) {
            let k = (s(a, "Namespace"), s(a, "JobID"));
            if !jobs.contains_key(&k) {
                let v = match self.versions(&k.0, &k.1) {
                    Ok(v) => v,
                    Err(e) if e.kind == ErrorKind::NotFound => Vec::new(),
                    Err(e) => return Err(e),
                };
                jobs.insert(k, v);
            }
        }
        Ok(tasks_of(&allocs, &|ns, id, ver| jobs.get(&(ns.to_string(), id.to_string())).and_then(|l| l.iter().find(|j| n(j, "Version") == ver).or(l.first())).cloned()))
    }

    /// The job's newest deployment (`null` = it has none).
    pub fn deployment(&self, ns: &str, id: &str) -> Result<Value> {
        self.get(&format!("/v1/job/{}/deployment?namespace={}", enc(id), enc(ns)))
    }

    /// A task's log, its last `tail` lines of each stream; `follow`: the
    /// standard output as it comes.
    pub fn logs(&self, t: &Task, tail: Option<u64>, follow: bool, out: &mut dyn FnMut(u8, &[u8])) -> Result<()> {
        for (n, kind) in [(2u8, "stderr"), (1, "stdout")] {
            let path = format!("/v1/client/fs/logs/{}?task={}&type={kind}&plain=true&origin=start&namespace={}", enc(&t.allocation), enc(&t.name), enc(&t.namespace));
            let mut b = Vec::new();
            self.stream(&path, "the task's log", false, &mut |c| b.extend_from_slice(c))?;
            let from = tail.map_or(0, |k| tail_at(&b, k as usize));
            out(n, &b[from..]);
            if follow && n == 1 {
                let path = format!("/v1/client/fs/logs/{}?task={}&type=stdout&plain=true&follow=true&origin=start&offset={}&namespace={}", enc(&t.allocation), enc(&t.name), b.len(), enc(&t.namespace));
                self.stream(&path, "the task's log", true, &mut |c| out(1, c))?;
            }
        }
        Ok(())
    }

    /// The changes of the allocations as they happen, one JSON object a line
    /// (`{}` = the cluster's sign that it is still there), until the cluster
    /// ends the answer.
    pub fn watch_allocations(&self, out: &mut dyn FnMut(&[u8])) -> Result<()> {
        self.stream("/v1/event/stream?topic=Allocation&namespace=*", "the event stream", true, out)
    }

    fn stream(&self, path: &str, what: &str, follow: bool, out: &mut dyn FnMut(&[u8])) -> Result<()> {
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        if follow {
            st.no_timeout();
        }
        let mut o = http::open(st, &self.endpoint.host(), &self.req("GET", path)).map_err(|e| self.unreached(e))?;
        if !o.head.ok() {
            let mut b = Vec::new();
            let _ = (&mut o.body).take(4096).read_to_end(&mut b);
            return Err(Self::failed(what, &Resp { head: o.head.clone(), body: b }));
        }
        let mut buf = [0u8; 8192];
        loop {
            match o.body.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => out(&buf[..n]),
                Err(e) => return Err(err(ErrorKind::Failed, format!("{what}: {e}"))),
            }
        }
    }
}

/// Where the last `k` lines begin.
fn tail_at(b: &[u8], k: usize) -> usize {
    if k == 0 {
        return b.len();
    }
    let end = b.len() - usize::from(b.last() == Some(&b'\n'));
    b[..end].iter().enumerate().rev().filter(|(_, c)| **c == b'\n').nth(k - 1).map_or(0, |(i, _)| i + 1)
}

/// The calls of the changes.
pub fn scale(ns: &str, job: &str, group: &str, n: u64) -> (&'static str, String, Value) {
    ("POST", format!("/v1/job/{}/scale?namespace={}", enc(job), enc(ns)), json!({ "Count": n, "Target": { "Group": group }, "Message": "aoex vcft scale workload" }))
}

pub fn register(job: &Value) -> (&'static str, String, Value) {
    ("POST", format!("/v1/job/{}?namespace={}", enc(&s(job, "ID")), enc(&s(job, "Namespace"))), json!({ "Job": job, "EnforceIndex": true, "JobModifyIndex": job["JobModifyIndex"] }))
}

pub fn revert(job: &Value, to: u64) -> (&'static str, String, Value) {
    ("POST", format!("/v1/job/{}/revert?namespace={}", enc(&s(job, "ID")), enc(&s(job, "Namespace"))), json!({ "JobID": job["ID"], "JobVersion": to, "EnforcePriorVersion": job["Version"] }))
}

pub fn stop(ns: &str, job: &str) -> (&'static str, String, Value) {
    ("DELETE", format!("/v1/job/{}?namespace={}", enc(job), enc(ns)), Value::Null)
}

pub fn restart(ns: &str, alloc: &str) -> (&'static str, String, Value) {
    ("POST", format!("/v1/client/allocation/{}/restart?namespace={}", enc(alloc), enc(ns)), json!({ "AllTasks": true }))
}

/// active · pause · drain, as the calls of Nomad; a drain has no deadline of
/// vcft's: each group's `migrate` block decides how fast it goes.
pub fn availability(node: &Node, want: &str) -> Vec<(&'static str, String, Value)> {
    let eligible = |e: &str| ("POST", format!("/v1/node/{}/eligibility", enc(&node.id)), json!({ "Eligibility": e }));
    let drain = |spec: Value, eligible: bool| ("POST", format!("/v1/node/{}/drain", enc(&node.id)), json!({ "DrainSpec": spec, "MarkEligible": eligible }));
    match (node.availability.as_str(), want) {
        (_, "drain") => vec![drain(json!({ "Deadline": 0, "IgnoreSystemJobs": false }), false)],
        ("drain", _) => vec![drain(Value::Null, want == "active")],
        _ => vec![eligible(if want == "active" { "eligible" } else { "ineligible" })],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec() -> Value {
        serde_json::from_str(include_str!("../fixtures/nomad.json")).unwrap()
    }

    // tests: watch events
    #[test]
    fn the_allocations_changes_come_as_they_happen_and_a_refusal_is_said() {
        use std::io::Write as _;
        let ask = |answer: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", l.local_addr().unwrap());
            let served = std::thread::spawn(move || {
                let (mut s, _) = l.accept().unwrap();
                let (mut asked, mut b) = (Vec::new(), [0u8; 512]);
                while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = s.read(&mut b).unwrap();
                    asked.extend_from_slice(&b[..n]);
                }
                s.write_all(answer.as_bytes()).unwrap();
                String::from_utf8(asked).unwrap()
            });
            let ep = endpoint("nomad://lab", &BTreeMap::from([("URL".to_string(), url)])).unwrap();
            let mut got = Vec::new();
            let r = Nomad::new(ep, Duration::from_secs(5), "t0k").watch_allocations(&mut |c| got.extend_from_slice(c));
            (served.join().unwrap(), String::from_utf8(got).unwrap(), r.map_err(|e| e.message))
        };
        let (asked, got, r) = ask("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}\n{\"Index\":7,\"Events\":[{\"Topic\":\"Allocation\"}]}\n");
        assert!(asked.starts_with("GET /v1/event/stream?topic=Allocation&namespace=* ") && asked.contains("X-Nomad-Token: t0k"), "{asked}");
        assert_eq!((got.lines().count(), r), (2, Ok(())));
        let (_, _, r) = ask("HTTP/1.1 403 Forbidden\r\nContent-Length: 17\r\nConnection: close\r\n\r\nPermission denied");
        assert!(r.unwrap_err().contains("the event stream: HTTP 403"));
    }

    #[test]
    fn a_uri_names_its_object() {
        let o = |u: &str| split(u).map(|x| x.1);
        assert_eq!(split("nomad://s1:4646/default/job/web/front"), Some(("nomad://s1:4646".into(), Obj::Job("default".into(), "web".into(), "front".into()))));
        assert_eq!(o("nomad://s1/default/job/a%2Fb"), Some(Obj::Job("default".into(), "a/b".into(), String::new())));
        assert_eq!(o("nomad://s1/default/265dea51/app"), Some(Obj::Task("default".into(), "265dea51".into(), "app".into())));
        assert_eq!(o("nomad://s1/node/w1"), Some(Obj::Node("w1".into())));
        assert_eq!((o("nomad://s1"), o("nomad:///x"), o("docker://s1")), (Some(Obj::Cluster), None, None));
    }

    #[test]
    fn the_endpoint_is_tls_on_4646() {
        let c = |kv: &[(&str, &str)]| kv.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
        assert!(matches!(endpoint("nomad://s1", &c(&[])), Ok(Endpoint::Tls { port: 4646, .. })));
        assert!(matches!(endpoint("nomad://s1:8443", &c(&[])), Ok(Endpoint::Tls { port: 8443, .. })));
        assert!(matches!(endpoint("nomad://lab", &c(&[("URL", "http://127.0.0.1")])), Ok(Endpoint::Tcp { port: 4646, .. })));
        assert!(matches!(endpoint("nomad://lab", &c(&[("URL", "https://10.0.0.1:4747")])), Ok(Endpoint::Tls { port: 4747, .. })));
    }

    #[test]
    fn the_recorded_cluster_is_read() {
        let r = rec();
        let l = nodes_of(&r["nodes"]);
        assert_eq!((l.len(), l[0].availability.as_str(), l[0].state.as_str(), l[0].engine_version.as_str()), (1, "active", "ready", "2.1.1"));
        let stub = list(&r["jobs"]).find(|j| j["ID"] == "web").unwrap();
        let w = workloads_of(stub, &r["job/web"]);
        assert_eq!((w[0].group.as_str(), w[0].mode.as_str(), w[0].wanted, w[0].running, w[0].images[0].as_str(), w[0].labels["team"].as_str()), ("front", "service", 2, 2, "alpine:3.20", "shop"));
        let jobs = |_: &str, id: &str, _: u64| Some(r[format!("job/{id}")].clone());
        let t = tasks_of(&r["allocations"], &jobs);
        assert_eq!(t.iter().map(|t| (t.alloc_name.as_str(), t.name.as_str(), t.state.as_str(), t.exit, t.failed)).collect::<Vec<_>>(), [("once.g[0]", "t", "dead", Some(7), true), ("web.front[0]", "app", "running", None, false), ("web.front[1]", "app", "running", None, false)]);
        assert_eq!((t[1].image.as_str(), t[1].created.as_str()), ("alpine:3.20", "2026-12-15T10:49:12Z"));
    }

    #[test]
    fn a_rollout_is_the_deployments() {
        let r = rec();
        assert_eq!(rolled(&r["deployment"], 0), Rolled::Done);
        assert_eq!(rolled(&r["deployment"], 1), Rolled::Going, "the former version's");
        assert_eq!(rolled(&r["deployment_bad"], 1), Rolled::Going);
        assert!(matches!(rolled(&json!({"JobVersion": 1, "Status": "failed", "StatusDescription": "Failed due to progress deadline"}), 1), Rolled::Stopped(w) if w.contains("deadline")));
    }

    #[test]
    fn the_changes_name_what_they_change() {
        let r = rec();
        let (j, was) = with_image(&r["job/web"], "front", "", "alpine:3.21").unwrap();
        assert_eq!((was.as_str(), j["TaskGroups"][0]["Tasks"][0]["Config"]["image"].as_str()), ("alpine:3.20", Some("alpine:3.21")));
        assert!(with_image(&r["job/web"], "front", "db", "a:1").unwrap_err().contains("it has app"));
        let c = register(&j);
        assert_eq!((c.1.as_str(), &c.2["EnforceIndex"], &c.2["JobModifyIndex"]), ("/v1/job/web?namespace=default", &json!(true), &r["job/web"]["JobModifyIndex"]));
        let mut node = nodes_of(&r["nodes"]).remove(0);
        assert!(availability(&node, "pause")[0].2["Eligibility"] == "ineligible" && availability(&node, "drain")[0].1.ends_with("/drain"));
        node.availability = "drain".into();
        assert_eq!(availability(&node, "active")[0].2, json!({ "DrainSpec": null, "MarkEligible": true }));
        assert_eq!(tail_at(b"a\nb\nc\n", 2), 2);
        assert_eq!((tail_at(b"a\nb", 1), tail_at(b"a\nb", 9), tail_at(b"a\n", 0)), (2, 0, 2));
    }
}
