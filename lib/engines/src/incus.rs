//! INCUS and LXD — system containers through the daemon's REST API
//! (`/1.0/instances`, the same in both): asked with curl on the daemon's
//! unix socket (`incus:///system`, `incus:///user`) or over HTTPS with
//! vcft's client certificate (`incus://<host>[:8443]`; the certificate and
//! key are `<credentials>/<scheme>/client.crt|key`, the server's pinned
//! certificate `<credentials>/<scheme>/<host>.crt`). Only containers are
//! vcft's — the virtual machines of the same daemon are vvft's. A power act
//! is the API's `PUT …/state`, an operation waited for. A session is the
//! daemon's exec websocket, spoken by the engine's own client (`incus exec`,
//! `lxc exec`); a container in another project is `<project>/<name>`.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::{call, failed, refused, shell_line, tail_of, Act, Base, Call, Client, Error, ErrorKind, Instance, Mode, New, Result, Snap, SnapAct};

pub struct Incus(pub Base);

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// An API answer's envelope read: its metadata, or the daemon's error.
pub fn envelope(text: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(text).map_err(|e| failed(ErrorKind::Failed, format!("the daemon's answer does not parse: {e}")))?;
    if v["type"] == "error" {
        return Err(api_error(v["error"].as_str().unwrap_or("the daemon refused the call"), v["error_code"].as_u64().unwrap_or(0)));
    }
    Ok(v)
}

fn api_error(message: &str, code: u64) -> Error {
    failed(
        match code {
            404 => ErrorKind::NotFound,
            401 | 403 => ErrorKind::Refused,
            _ => ErrorKind::Failed,
        },
        message,
    )
}

impl Incus {
    fn lxd(&self) -> bool {
        self.0.conn.scheme == "lxd"
    }
    fn title(&self) -> &'static str {
        if self.lxd() {
            "LXD"
        } else {
            "Incus"
        }
    }

    /// The daemon's unix socket here.
    pub fn socket(&self) -> String {
        if let Some(s) = self.0.conn.option("socket") {
            return s.to_string();
        }
        let user = self.0.conn.mode == Mode::User;
        if self.lxd() {
            let snap = if user { "/var/snap/lxd/common/lxd-user/unix.socket" } else { "/var/snap/lxd/common/lxd/unix.socket" };
            if user || std::path::Path::new(snap).exists() {
                snap.into()
            } else {
                "/var/lib/lxd/unix.socket".into()
            }
        } else if user {
            "/var/lib/incus/unix.socket.user".into()
        } else {
            "/var/lib/incus/unix.socket".into()
        }
    }

    /// curl up to the URL of `path` (the API path with its query).
    fn curl(&self, path: &str) -> Call {
        let b = &self.0;
        let mut a = vec![b.set.path.iter().map(|d| d.join("curl")).find(|p| p.is_file()).map(|p| p.display().to_string()).unwrap_or_else(|| "curl".into()), "-sS".into(), "--max-time".into(), b.set.timeout.as_secs().to_string()];
        if b.conn.mode == Mode::Remote {
            let dir = b.set.credentials.join(&b.conn.scheme);
            let host = b.conn.host.split(':').next().unwrap_or("");
            a.extend(["--cert".to_string(), dir.join("client.crt").display().to_string(), "--key".into(), dir.join("client.key").display().to_string()]);
            let pinned = dir.join(format!("{host}.crt"));
            if pinned.is_file() {
                a.extend(["--cacert".to_string(), pinned.display().to_string()]);
            }
            let authority = if b.conn.host.contains(':') { b.conn.host.clone() } else { format!("{}:8443", b.conn.host) };
            a.push(format!("https://{authority}{path}"));
        } else {
            a.extend(["--unix-socket".to_string(), self.socket(), format!("http://localhost{path}")]);
        }
        a
    }

    /// Ask the daemon; a socket that is not there is said as that (curl
    /// only says it could not connect).
    fn ask(&self, argv: &[String]) -> Result<String> {
        self.0.ask(argv).map_err(|e| {
            let socket = self.socket();
            if self.0.conn.mode != Mode::Remote && e.kind != ErrorKind::NotInstalled && !std::path::Path::new(&socket).exists() {
                failed(ErrorKind::Unreachable, format!("{} does not run here: no socket {socket}", self.title()))
            } else {
                e
            }
        })
    }

    fn get(&self, path: &str) -> Result<Value> {
        envelope(&self.ask(&self.curl(path))?)
    }

    /// A container's project and its bare name (`lab/db1` → (`lab`, `db1`)).
    fn place<'a>(&'a self, name: &'a str) -> (&'a str, &'a str) {
        match name.split_once('/') {
            Some((p, n)) => (p, n),
            None => (self.0.conn.option("project").unwrap_or("default"), name),
        }
    }
}

/// `GET /1.0/instances?recursion=2` read: the containers (never the virtual
/// machines); one in another project than `home` is named `<project>/<name>`.
pub fn instances(metadata: &Value, home: &str) -> Vec<Instance> {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    metadata
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|i| i["type"].as_str().unwrap_or("container") == "container")
                .map(|i| {
                    let status = s(i, "status");
                    let project = Some(s(i, "project")).filter(|p| !p.is_empty()).unwrap_or_else(|| home.to_string());
                    let mut addresses = Vec::new();
                    if let Some(nets) = i["state"]["network"].as_object() {
                        for (dev, n) in nets {
                            if dev == "lo" {
                                continue;
                            }
                            for ad in n["addresses"].as_array().into_iter().flatten() {
                                if ad["scope"] == "global" {
                                    addresses.push(s(ad, "address"));
                                }
                            }
                        }
                    }
                    let cfg = &i["config"];
                    let labels: BTreeMap<String, String> = cfg.as_object().map(|m| m.iter().filter_map(|(k, v)| k.strip_prefix("user.").map(|k| (k.to_string(), v.as_str().unwrap_or("").to_string()))).collect()).unwrap_or_default();
                    Instance {
                        name: if project == home { s(i, "name") } else { format!("{project}/{}", s(i, "name")) },
                        id: String::new(),
                        kind: "container".into(),
                        state: match status.as_str() {
                            "Running" => "running",
                            "Stopped" => "stopped",
                            "Frozen" => "paused",
                            _ => "unknown",
                        }
                        .into(),
                        status,
                        image: Some(s(cfg, "image.description")).filter(|d| !d.is_empty()).unwrap_or_else(|| [s(cfg, "image.os"), s(cfg, "image.release")].join(" ").trim().to_string()),
                        created: s(i, "created_at"),
                        pod: String::new(),
                        addresses,
                        labels,
                        pid: i["state"]["pid"].as_u64().unwrap_or(0),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `GET …/snapshots?recursion=1` read. A snapshot's name stands alone or as
/// `<container>/<name>`; a time of the year 1 is none.
fn snaps(metadata: &Value) -> Vec<Snap> {
    let s = |v: &Value, k: &str| v[k].as_str().filter(|t| !t.starts_with("0001-")).unwrap_or("").to_string();
    metadata
        .as_array()
        .map(|a| a.iter().map(|x| Snap { name: s(x, "name").rsplit('/').next().unwrap_or("").to_string(), created: s(x, "created_at"), expires: s(x, "expires_at"), stateful: x["stateful"] == true, bytes: x["size"].as_u64().unwrap_or(0) }).collect())
        .unwrap_or_default()
}

impl Client for Incus {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let v = self.get("/1.0")?;
        let m = &v["metadata"];
        if m["auth"].as_str().is_some_and(|a| a != "trusted") {
            return Err(refused(format!("{} answers, but does not trust vcft's client certificate (add it to the server's trust store)", self.title())));
        }
        let env = &m["environment"];
        Ok(format!("{} {}, API {}", env["server"].as_str().unwrap_or(self.title()), env["server_version"].as_str().unwrap_or("?"), m["api_version"].as_str().unwrap_or("?")))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let home = self.0.conn.option("project").unwrap_or("default");
        let q = match self.0.conn.option("project") {
            Some(p) => format!("project={}", enc(p)),
            None => "all-projects=true".into(),
        };
        Ok(instances(&self.get(&format!("/1.0/instances?recursion=2&{q}"))?["metadata"], home))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let action = match act {
            Act::Start if i.running() => return Ok(vec![]),
            Act::Start if i.stopped() => "start",
            Act::Stop if i.stopped() => return Ok(vec![]),
            Act::Stop if i.running() || i.state == "paused" => "stop",
            Act::Restart if i.running() => "restart",
            Act::Restart if i.stopped() => "start",
            _ => return Err(refused(format!("the container is {} ({}); {} does not {} it from that state — a frozen one is unfrozen first", i.state, i.status, self.title(), act.word()))),
        };
        let (project, bare) = self.place(&i.name);
        let mut c = self.curl(&format!("/1.0/instances/{}/state?project={}", enc(bare), enc(project)));
        let url = c.pop().unwrap_or_default();
        c.extend(call(&["-X", "PUT", "-H", "Content-Type: application/json", "-d", &json!({ "action": action, "timeout": timeout, "force": false }).to_string()]));
        c.push(url);
        Ok(vec![c])
    }

    /// `POST /1.0/instances`: from the public image server, or from an image
    /// the daemon holds.
    fn plan_create(&self, name: &str, new: &New) -> Option<Result<Vec<Call>>> {
        let (project, bare) = self.place(name);
        // the server's own rule, said before it is asked
        if bare.len() > 63 || !bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || !bare.starts_with(|c: char| c.is_ascii_alphabetic()) || bare.ends_with('-') {
            return Some(Err(refused(format!("{} names a container with letters, digits and '-', a letter first: {bare}", self.title()))));
        }
        let source = match new.image.split_once(':') {
            Some(("local", alias)) => json!({ "type": "image", "alias": alias }),
            other => {
                let alias = match other {
                    None => new.image.as_str(),
                    Some(("images", a)) => a,
                    Some((s, _)) => return Some(Err(refused(format!("an image server {s} is not known here: images:<alias> (the public one) or local:<alias>")))),
                };
                let server = if self.lxd() { "https://images.lxd.canonical.com" } else { "https://images.linuxcontainers.org" };
                json!({ "type": "image", "protocol": "simplestreams", "server": server, "alias": alias })
            }
        };
        let mut config: BTreeMap<String, String> = new.labels.iter().map(|(k, v)| (format!("user.{k}"), v.clone())).collect();
        config.extend(new.env.iter().map(|(k, v)| (format!("environment.{k}"), v.clone())));
        match new.cpus.parse::<f64>() {
            Ok(c) if c.fract() == 0.0 => config.insert("limits.cpu".into(), format!("{c:.0}")),
            // a part of a CPU is a share of its time
            Ok(c) => config.insert("limits.cpu.allowance".into(), format!("{:.0}ms/100ms", c * 100.0)),
            Err(_) => None,
        };
        if new.memory > 0 {
            config.insert("limits.memory".into(), new.memory.to_string());
        }
        let mut c = self.curl(&format!("/1.0/instances?project={}", enc(project)));
        let url = c.pop().unwrap_or_default();
        c.extend(call(&["-X", "POST", "-H", "Content-Type: application/json", "-d", &json!({ "name": bare, "type": "container", "source": source, "config": config }).to_string()]));
        c.push(url);
        Some(Ok(vec![c]))
    }

    /// `DELETE /1.0/instances/<name>`; a running one is stopped first (the
    /// daemon deletes none that runs). Its snapshots go with it.
    fn plan_delete(&self, i: &Instance, force: bool) -> Option<Result<Vec<Call>>> {
        let (project, bare) = self.place(&i.name);
        let q = format!("project={}", enc(project));
        let mut calls = Vec::new();
        if force && !i.stopped() {
            let mut c = self.curl(&format!("/1.0/instances/{}/state?{q}", enc(bare)));
            let url = c.pop().unwrap_or_default();
            c.extend(call(&["-X", "PUT", "-H", "Content-Type: application/json", "-d", &json!({ "action": "stop", "timeout": 10, "force": true }).to_string()]));
            c.push(url);
            calls.push(c);
        }
        let mut c = self.curl(&format!("/1.0/instances/{}?{q}", enc(bare)));
        let url = c.pop().unwrap_or_default();
        c.extend(call(&["-X", "DELETE"]));
        c.push(url);
        calls.push(c);
        Some(Ok(calls))
    }

    /// Each call is an API call: refused by the daemon's error, and an
    /// operation it started is waited for.
    fn run(&self, calls: &[Call]) -> Result<()> {
        self.run_long(calls, self.0.set.timeout)
    }

    fn run_long(&self, calls: &[Call], limit: std::time::Duration) -> Result<()> {
        let one = self.0.set.timeout.as_secs();
        for c in calls {
            let v = envelope(&self.ask(c)?)?;
            if v["type"] == "async" {
                let id = v["metadata"]["id"].as_str().unwrap_or("");
                if id.is_empty() {
                    return Err(failed(ErrorKind::Failed, "the daemon started an operation without an id"));
                }
                let began = std::time::Instant::now();
                let m = loop {
                    let done = self.get(&format!("/1.0/operations/{}/wait?timeout={one}", enc(id)))?;
                    let m = done["metadata"].clone();
                    if !matches!(m["status"].as_str(), Some("Running" | "Pending")) || began.elapsed() + self.0.set.timeout > limit {
                        break m;
                    }
                };
                match m["status"].as_str().unwrap_or("") {
                    "Success" => {}
                    "Running" | "Pending" => return Err(failed(ErrorKind::Timeout, format!("the operation {id} is still running after {} s", limit.as_secs()))),
                    st => return Err(failed(ErrorKind::Failed, Some(m["err"].as_str().unwrap_or("")).filter(|e| !e.is_empty()).map(str::to_string).unwrap_or_else(|| format!("the operation ended as {st}")))),
                }
            }
        }
        Ok(())
    }

    fn snapshots(&self, i: &Instance) -> Option<Result<Vec<Snap>>> {
        let (project, bare) = self.place(&i.name);
        Some(self.get(&format!("/1.0/instances/{}/snapshots?recursion=1&project={}", enc(bare), enc(project))).map(|v| snaps(&v["metadata"])))
    }

    /// `POST …/snapshots`, `PUT …` with `restore` (the daemon stops a running
    /// container for it and starts it again), `DELETE …/snapshots/<name>`.
    fn plan_snapshot(&self, i: &Instance, name: &str, act: SnapAct) -> Result<Vec<Call>> {
        let (project, bare) = self.place(&i.name);
        let (n, q) = (enc(bare), format!("?project={}", enc(project)));
        let (method, path, body) = match act {
            SnapAct::Create("") => ("POST", format!("/1.0/instances/{n}/snapshots{q}"), json!({ "name": name, "stateful": false })),
            SnapAct::Create(until) => ("POST", format!("/1.0/instances/{n}/snapshots{q}"), json!({ "name": name, "stateful": false, "expires_at": until })),
            SnapAct::Restore => ("PUT", format!("/1.0/instances/{n}{q}"), json!({ "restore": name, "stateful": false })),
            SnapAct::Delete => ("DELETE", format!("/1.0/instances/{n}/snapshots/{}{q}", enc(name)), Value::Null),
        };
        let mut c = self.curl(&path);
        let url = c.pop().unwrap_or_default();
        c.extend(call(&["-X", method]));
        if !body.is_null() {
            c.extend(call(&["-H", "Content-Type: application/json", "-d", &body.to_string()]));
        }
        c.push(url);
        Ok(vec![c])
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let (project, bare) = self.place(&i.name);
        let out = self.ask(&self.curl(&format!("/1.0/instances/{}/console?project={}", enc(bare), enc(project))))?;
        if out.trim_start().starts_with("{\"type\":\"error\"") || out.trim_start().starts_with("{\"error\"") {
            envelope(&out)?;
        }
        Ok(tail_of(&out, tail))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if !i.running() {
            return Err(refused(format!("the container is {}; a session needs it running (start container)", i.state)));
        }
        let cli = if self.lxd() { "lxc" } else { "incus" };
        let (project, bare) = self.place(&i.name);
        let target = match (self.0.conn.mode, self.0.conn.option("remote")) {
            (Mode::Remote, Some(r)) => format!("{r}:{bare}"),
            (Mode::Remote, None) => {
                return Err(refused(format!(
                    "a session is the daemon's exec websocket, which the {cli} client speaks: add this server to it ({cli} remote add <name> {}) and register the engine with ?remote=<name> — list, power and logs need only the API",
                    self.0.conn.host
                )))
            }
            _ => bare.to_string(),
        };
        let mut a = vec![self.0.bin(cli), "exec".to_string(), "--project".into(), project.to_string(), if tty { "--force-interactive" } else { "--force-noninteractive" }.into(), target];
        a.extend(call(&["--", "sh", "-c", &shell_line(command)]));
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind, New, Snap, SnapAct};

    // tested against recordings only: the documented answers of the REST API
    // (Incus 6.0 LTS; LXD 5.21 LTS answers the same shapes)
    const REC: &str = include_str!("../fixtures/incus.json");

    #[test]
    fn containers_are_listed_and_virtual_machines_are_not() {
        let (c, r) = replay("incus:///system", REC);
        assert_eq!(c.version().unwrap(), "incus 6.0.4, API 1.0");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str())).collect::<Vec<_>>(), [("web1", "running"), ("db1", "stopped"), ("cold", "paused"), ("lab/build7", "running")], "vm1 is vvft's; another project's is <project>/<name>");
        assert_eq!(l[0].addresses, ["10.158.33.21", "fd42:9d1a:3c6e:8c2f:216:3eff:fe8b:1d02"]);
        assert_eq!(l[0].image, "Debian bookworm amd64 (20261120_05:24)");
        assert_eq!(l[0].labels.get("owner").map(String::as_str), Some("team-a"));
        assert!(r.asked()[1].ends_with("--unix-socket /var/lib/incus/unix.socket http://localhost/1.0/instances?recursion=2&all-projects=true"));
    }

    #[test]
    fn a_power_act_is_the_state_api_and_its_operation_is_waited_for() {
        let (c, r) = replay("incus:///system", REC);
        let l = c.list().unwrap();
        let plan = c.plan(&l[0], Act::Stop, 30).unwrap();
        assert_eq!(plan[0][6..].join(" "), "-X PUT -H Content-Type: application/json -d {\"action\":\"stop\",\"force\":false,\"timeout\":30} http://localhost/1.0/instances/web1/state?project=default");
        c.run(&plan).unwrap();
        assert!(r.asked().last().unwrap().ends_with("/1.0/operations/5b0a1b6e-7f0a-4e2f-9d6b-2f3c1a4d5e6f/wait?timeout=60"));
        // an operation that failed says the daemon's reason
        let start = c.plan(&l[1], Act::Start, 30).unwrap();
        let e = c.run(&start).unwrap_err();
        assert_eq!((e.kind, e.message.as_str()), (ErrorKind::Failed, "Failed to start device \"eth0\": network \"incusbr0\" unavailable"));
        assert!(c.plan(&l[0], Act::Start, 30).unwrap().is_empty());
        assert_eq!(c.plan(&l[2], Act::Start, 30).unwrap_err().kind, ErrorKind::Refused, "a frozen one is not started");
        // another project's container is asked for in its project
        assert!(c.plan(&l[3], Act::Restart, 5).unwrap()[0].last().unwrap().ends_with("/1.0/instances/build7/state?project=lab"));
        // a container that went meanwhile: the daemon's 404
        let gone = crate::Instance { name: "gone".into(), state: "running".into(), ..Default::default() };
        assert_eq!(c.run(&c.plan(&gone, Act::Stop, 30).unwrap()).unwrap_err().kind, ErrorKind::NotFound);
    }

    #[test]
    fn a_container_is_made_from_an_image_and_deleted() {
        let (c, _) = replay("incus:///system", REC);
        let new = New { image: "debian/12".into(), cpus: "0.5".into(), memory: 1 << 30, labels: [("env".to_string(), "test".to_string())].into(), env: [("TZ".to_string(), "UTC".to_string())].into() };
        let line = |n: &str, w: &New| c.plan_create(n, w).unwrap().map(|p| p[0][6..].join(" ")).map_err(|e| e.message);
        let l = line("lab/web2", &new).unwrap();
        for w in ["-X POST", "/1.0/instances?project=lab", "\"alias\":\"debian/12\"", "\"server\":\"https://images.linuxcontainers.org\"", "\"limits.cpu.allowance\":\"50ms/100ms\"", "\"limits.memory\":\"1073741824\"", "\"user.env\":\"test\"", "\"environment.TZ\":\"UTC\"", "\"name\":\"web2\""] {
            assert!(l.contains(w), "{w}: {l}");
        }
        let own = line("web2", &New { image: "local:golden".into(), cpus: "2".into(), ..Default::default() }).unwrap();
        assert!(own.contains("\"source\":{\"alias\":\"golden\",\"type\":\"image\"}") && own.contains("\"limits.cpu\":\"2\"") && !own.contains("limits.memory"), "{own}");
        assert!(line("web_2", &new).unwrap_err().contains("a letter first"));
        assert!(line("web2", &New { image: "hub:x".into(), ..Default::default() }).unwrap_err().contains("not known here"));
        let i = c.list().unwrap();
        let gone = |n: usize, f| c.plan_delete(&i[n], f).unwrap().unwrap().iter().map(|p| p[6..].join(" ")).collect::<Vec<_>>();
        assert_eq!(gone(1, true), ["-X DELETE http://localhost/1.0/instances/db1?project=default"], "a stopped one is only deleted");
        assert_eq!(gone(0, true).len(), 2, "a running one is stopped first");
        assert_eq!(gone(0, false).len(), 1);
    }

    #[test]
    fn a_snapshot_is_taken_restored_and_deleted_by_the_daemon() {
        let (c, _) = replay("incus:///system", REC);
        let l = c.list().unwrap();
        let line = |i: usize, a: SnapAct| c.plan_snapshot(&l[i], "before", a).unwrap()[0][6..].join(" ");
        assert_eq!(line(0, SnapAct::Create("2026-12-30T10:00:00Z")), "-X POST -H Content-Type: application/json -d {\"expires_at\":\"2026-12-30T10:00:00Z\",\"name\":\"before\",\"stateful\":false} http://localhost/1.0/instances/web1/snapshots?project=default");
        assert!(!line(0, SnapAct::Create("")).contains("expires_at"));
        assert_eq!(line(3, SnapAct::Restore), "-X PUT -H Content-Type: application/json -d {\"restore\":\"before\",\"stateful\":false} http://localhost/1.0/instances/build7?project=lab");
        assert_eq!(line(0, SnapAct::Delete), "-X DELETE http://localhost/1.0/instances/web1/snapshots/before?project=default");
        let s = super::snaps(&serde_json::json!([{ "name": "web1/before", "created_at": "2026-12-28T10:00:00Z", "expires_at": "0001-01-01T00:00:00Z", "stateful": false, "size": 4096 }]));
        assert_eq!(s, [Snap { name: "before".into(), created: "2026-12-28T10:00:00Z".into(), expires: String::new(), stateful: false, bytes: 4096 }]);
    }

    #[test]
    fn logs_are_the_console_log_and_a_session_is_the_clients_exec() {
        let (c, _) = replay("incus:///system", REC);
        let l = c.list().unwrap();
        assert_eq!(c.logs(&l[0], 1).unwrap(), "web1 login: \n");
        assert_eq!(c.console(&l[0], "", true).unwrap()[..6].join(" "), "incus exec --project default --force-interactive web1");
        assert_eq!(c.console(&l[3], "uptime", false).unwrap().join(" "), "incus exec --project lab --force-noninteractive build7 -- sh -c uptime");
        assert_eq!(c.console(&l[1], "", true).unwrap_err().kind, ErrorKind::Refused, "stopped: no session");
    }

    #[test]
    fn lxd_is_asked_the_same_over_https_with_the_client_certificate() {
        let (c, r) = replay("lxd://h2?project=lab", REC);
        let e = c.version().unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("does not trust"), "{e}");
        let asked = r.asked().join("\n");
        assert!(asked.contains("--cert /appl/ao/config/vcft/credentials/lxd/client.crt --key /appl/ao/config/vcft/credentials/lxd/client.key https://h2:8443/1.0"), "{asked}");
        let i = crate::Instance { name: "build7".into(), state: "running".into(), ..Default::default() };
        assert!(c.console(&i, "", true).unwrap_err().message.contains("lxc remote add"));
        let (c, _) = replay("lxd://h2?remote=h2lab", REC);
        assert_eq!(c.console(&i, "", true).unwrap()[..6].join(" "), "lxc exec --project default --force-interactive h2lab:build7");
    }
}
