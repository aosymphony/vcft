//! # vcft-docker — the Docker Engine provider
//!
//! The Docker Engine API (any engine that speaks it) over the engine's
//! unix socket, TCP with TLS — the client's certificate where the engine
//! asks one — or ssh (`docker system dial-stdio` on the engine's host):
//! the engine's version, its containers and images, the power acts, a
//! container's log and a shell inside it (exec — the console).
//!
//! AN ENGINE'S URI: `docker:///system` (the socket /var/run/docker.sock),
//! `docker:///user` (the caller's rootless engine,
//! `$XDG_RUNTIME_DIR/docker.sock`), `docker://<host>[:2376]` (TLS),
//! `docker+ssh://[user@]<host>[:port]`. A container on it is
//! `<engine-uri>/<name>`. The connection a platform's credentials name
//! (`URL`: `unix:///path`, `tcp://host:2375`, `https://host:2376`,
//! `ssh://user@host`) goes before the one the URI implies; `CA_FILE`,
//! `CERT_FILE`, `KEY_FILE` are the TLS files, `INSECURE=true` leaves a
//! lab's certificate unchecked, `SSH_DIAL` is the command that joins ssh
//! to the engine's socket where it is not `docker system dial-stdio`.

#![forbid(unsafe_code)]

mod moves;
pub mod swarm;
pub mod uri;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use vcft_wire::http::{self, Raw, Req, Resp};
use vcft_wire::Endpoint;

/// The keys a Docker platform's credentials may hold.
pub const CRED_KEYS: &[&str] = &["URL", "CA_FILE", "CERT_FILE", "KEY_FILE", "INSECURE", "SSH_DIAL"];

/// Why a call did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// the engine is not reached (no socket, refused, TLS, ssh)
    Unreachable,
    /// no such container, image or exec
    NotFound,
    /// the engine refused or failed the call
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn err(kind: ErrorKind, m: impl Into<String>) -> Error {
    Error { kind, message: m.into() }
}

/// A Docker engine as vcft reaches it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Docker {
    pub endpoint: Endpoint,
    pub timeout: Duration,
}

/// What the engine says of itself (`/version`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Version {
    /// the engine's own name where it gives one (Docker Engine - Community, Podman Engine)
    pub product: String,
    pub version: String,
    pub api_version: String,
    pub os: String,
    pub arch: String,
}

/// A container as `/containers/json` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, created, paused, restarting, dead
    pub state: String,
    pub status: String,
    pub created: i64,
    pub command: String,
    pub ports: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub networks: Vec<String>,
}

/// One container (`/containers/{name}/json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Detail {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub state: String,
    pub running: bool,
    pub paused: bool,
    pub exit_code: i64,
    pub error: String,
    pub tty: bool,
    pub created: String,
    pub started: String,
    pub finished: String,
    pub command: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub hostname: String,
    pub restart_count: i64,
}

/// An image as `/images/json` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Image {
    pub id: String,
    pub tags: Vec<String>,
    pub digests: Vec<String>,
    pub size: u64,
    pub created: i64,
    pub containers: i64,
}

/// A power act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Start,
    Stop,
    Restart,
    Kill,
    Pause,
    Unpause,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Start => "start",
            Act::Stop => "stop",
            Act::Restart => "restart",
            Act::Kill => "kill",
            Act::Pause => "pause",
            Act::Unpause => "unpause",
        }
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn labels(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
}

/// Percent-encode a path segment or a query value.
pub fn enc(t: &str) -> String {
    let mut o = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// The containers of a `/containers/json` answer.
pub fn containers_of(v: &Value) -> Vec<Container> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| Container {
                    id: s(c, "Id"),
                    name: c["Names"].as_array().and_then(|n| n.first()).and_then(Value::as_str).unwrap_or("").trim_start_matches('/').to_string(),
                    image: s(c, "Image"),
                    state: s(c, "State").to_ascii_lowercase(),
                    status: s(c, "Status"),
                    created: c["Created"].as_i64().unwrap_or(0),
                    command: s(c, "Command"),
                    ports: c["Ports"]
                        .as_array()
                        .map(|ps| {
                            ps.iter()
                                .map(|p| {
                                    let (private, kind) = (p["PrivatePort"].as_u64().unwrap_or(0), p["Type"].as_str().unwrap_or("tcp"));
                                    match p["PublicPort"].as_u64().filter(|n| *n > 0) {
                                        Some(public) => format!("{}:{public}->{private}/{kind}", p["IP"].as_str().filter(|i| !i.is_empty()).unwrap_or("0.0.0.0")),
                                        None => format!("{private}/{kind}"),
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    labels: labels(c.get("Labels")),
                    networks: c["NetworkSettings"]["Networks"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The container of a `/containers/{name}/json` answer.
pub fn detail_of(v: &Value) -> Detail {
    let st = &v["State"];
    let strings = |x: &Value| x.as_array().map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
    let mut command = strings(&v["Config"]["Entrypoint"]);
    command.extend(strings(&v["Config"]["Cmd"]));
    Detail {
        id: s(v, "Id"),
        name: s(v, "Name").trim_start_matches('/').to_string(),
        image: s(&v["Config"], "Image"),
        image_id: s(v, "Image"),
        state: s(st, "Status").to_ascii_lowercase(),
        running: st["Running"].as_bool().unwrap_or(false),
        paused: st["Paused"].as_bool().unwrap_or(false),
        exit_code: st["ExitCode"].as_i64().unwrap_or(0),
        error: s(st, "Error"),
        tty: v["Config"]["Tty"].as_bool().unwrap_or(false),
        created: s(v, "Created"),
        started: s(st, "StartedAt"),
        finished: s(st, "FinishedAt"),
        command,
        labels: labels(v["Config"].get("Labels")),
        hostname: s(&v["Config"], "Hostname"),
        restart_count: v["RestartCount"].as_i64().unwrap_or(0),
    }
}

/// The images of an `/images/json` answer.
pub fn images_of(v: &Value) -> Vec<Image> {
    let strings = |x: &Value| x.as_array().map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).filter(|t| t != "<none>:<none>" && t != "<none>@<none>").collect::<Vec<_>>()).unwrap_or_default();
    v.as_array()
        .map(|a| a.iter().map(|i| Image { id: s(i, "Id"), tags: strings(&i["RepoTags"]), digests: strings(&i["RepoDigests"]), size: i["Size"].as_u64().unwrap_or(0), created: i["Created"].as_i64().unwrap_or(0), containers: i["Containers"].as_i64().unwrap_or(0) }).collect())
        .unwrap_or_default()
}

/// One frame of a log or of an exec without a terminal: the stream (1 =
/// standard output, 2 = standard error) and how many bytes follow.
pub fn frame_head(h: &[u8; 8]) -> (u8, usize) {
    (h[0], u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize)
}

/// Read the engine's multiplexed stream, each frame handed to `out`
/// (stream, bytes) until the stream ends.
pub fn demux(r: &mut dyn Read, out: &mut dyn FnMut(u8, &[u8])) -> std::io::Result<()> {
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let mut h = [0u8; 8];
        match r.read_exact(&mut h) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        }
        let (stream, mut left) = frame_head(&h);
        while left > 0 {
            let want = left.min(buf.len());
            let n = r.read(&mut buf[..want])?;
            if n == 0 {
                return Ok(());
            }
            out(stream, &buf[..n]);
            left -= n;
        }
    }
}

impl Docker {
    pub fn new(endpoint: Endpoint, timeout: Duration) -> Docker {
        Docker { endpoint, timeout }
    }

    fn unreached(&self, e: String) -> Error {
        err(ErrorKind::Unreachable, format!("{}: {e}", self.endpoint.address()))
    }

    fn call(&self, req: &Req) -> Result<Resp> {
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        http::call(st, &self.endpoint.host(), req, 64 << 20).map_err(|e| self.unreached(e))
    }

    /// The engine's own message of a failed call.
    fn failed(&self, what: &str, r: &Resp) -> Error {
        let text = r.text();
        let m = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["message"].as_str().or(v["cause"].as_str()).map(str::to_string)).unwrap_or_else(|| text.trim().chars().take(240).collect());
        let kind = if r.head.status == 404 { ErrorKind::NotFound } else { ErrorKind::Failed };
        err(kind, format!("{what}: HTTP {} — {}", r.head.status, if m.is_empty() { "(no message)".into() } else { m }))
    }

    fn get(&self, path: &str) -> Result<Value> {
        let r = self.call(&Req::new("GET", path))?;
        if !r.ok() {
            return Err(self.failed(&format!("GET {}", path.split('?').next().unwrap_or(path)), &r));
        }
        serde_json::from_slice(&r.body).map_err(|e| err(ErrorKind::Failed, format!("GET {path}: the answer is no JSON ({e})")))
    }

    pub fn version(&self) -> Result<Version> {
        let v = self.get("/version")?;
        // Docker names its product as the platform; an engine that puts its OS there (Podman's API) names itself as its first component
        let product = v["Platform"]["Name"].as_str().filter(|n| !n.is_empty() && !n.contains('/')).or_else(|| v["Components"][0]["Name"].as_str()).unwrap_or("").to_string();
        Ok(Version { product, version: s(&v, "Version"), api_version: s(&v, "ApiVersion"), os: s(&v, "Os"), arch: s(&v, "Arch") })
    }

    pub fn containers(&self) -> Result<Vec<Container>> {
        Ok(containers_of(&self.get("/containers/json?all=true")?))
    }

    pub fn container(&self, name: &str) -> Result<Detail> {
        Ok(detail_of(&self.get(&format!("/containers/{}/json", enc(name)))?))
    }

    pub fn images(&self) -> Result<Vec<Image>> {
        Ok(images_of(&self.get("/images/json")?))
    }

    /// The path of a power act (`timeout`: seconds until a stop kills).
    pub fn act_path(name: &str, act: Act, timeout: Option<u64>, signal: Option<&str>) -> String {
        let mut p = format!("/containers/{}/{}", enc(name), act.word());
        match (act, timeout, signal) {
            (Act::Stop | Act::Restart, Some(t), _) => p.push_str(&format!("?t={t}")),
            (Act::Kill, _, Some(sig)) => p.push_str(&format!("?signal={}", enc(sig))),
            _ => {}
        }
        p
    }

    /// A power act; `Ok(false)` = the container was already so (304).
    pub fn power(&self, name: &str, act: Act, timeout: Option<u64>, signal: Option<&str>) -> Result<bool> {
        let mut me = self.clone();
        // a stop waits for the container: the call's own time on top
        me.timeout = self.timeout + Duration::from_secs(timeout.unwrap_or(10));
        let r = me.call(&Req::new("POST", Self::act_path(name, act, timeout, signal)))?;
        match r.head.status {
            204 | 200 => Ok(true),
            304 => Ok(false),
            _ => Err(self.failed(&format!("{} {name}", act.word()), &r)),
        }
    }

    /// The container's log, each piece handed to `out` (1 = standard
    /// output, 2 = standard error); with `follow` until the container ends.
    pub fn logs(&self, name: &str, tail: Option<u64>, follow: bool, out: &mut dyn FnMut(u8, &[u8])) -> Result<()> {
        let tty = self.container(name)?.tty;
        let path = format!("/containers/{}/logs?stdout=true&stderr=true&follow={follow}&tail={}", enc(name), tail.map(|t| t.to_string()).unwrap_or_else(|| "all".into()));
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        if follow {
            st.no_timeout();
        }
        let mut o = http::open(st, &self.endpoint.host(), &Req::new("GET", path)).map_err(|e| self.unreached(e))?;
        if !o.head.ok() {
            let mut b = Vec::new();
            let _ = (&mut o.body).take(4096).read_to_end(&mut b);
            return Err(self.failed(&format!("logs {name}"), &Resp { head: o.head.clone(), body: b }));
        }
        let r = if tty {
            let mut buf = [0u8; 8192];
            loop {
                match o.body.read(&mut buf) {
                    Ok(0) => break Ok(()),
                    Ok(n) => out(1, &buf[..n]),
                    Err(e) => break Err(e),
                }
            }
        } else {
            demux(&mut o.body, out)
        };
        r.map_err(|e| err(ErrorKind::Failed, format!("logs {name}: {e}")))
    }

    /// The engine's events of its containers, one JSON object a line, from
    /// now on or since `since` (seconds since the epoch, its clock). Read
    /// until it ends, or is silent for longer than the engine's time limit:
    /// ask again with the time of the last one.
    pub fn events(&self, since: Option<i64>) -> Result<http::Opened> {
        let path = format!("/events?filters={}{}", enc(r#"{"type":["container"]}"#), since.map(|s| format!("&since={s}")).unwrap_or_default());
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        let mut o = http::open(st, &self.endpoint.host(), &Req::new("GET", path)).map_err(|e| self.unreached(e))?;
        if !o.head.ok() {
            let mut b = Vec::new();
            let _ = (&mut o.body).take(4096).read_to_end(&mut b);
            return Err(self.failed("events", &Resp { head: o.head.clone(), body: b }));
        }
        Ok(o)
    }

    /// Make an exec in a running container; its id.
    pub fn exec_create(&self, name: &str, command: &[String], tty: bool, stdin: bool) -> Result<String> {
        let body = json!({ "AttachStdin": stdin, "AttachStdout": true, "AttachStderr": true, "Tty": tty, "Cmd": command });
        let r = self.call(&Req::new("POST", format!("/containers/{}/exec", enc(name))).json(body.to_string()))?;
        if !r.ok() {
            return Err(self.failed(&format!("exec {name}"), &r));
        }
        serde_json::from_slice::<Value>(&r.body).ok().and_then(|v| v["Id"].as_str().map(str::to_string)).ok_or_else(|| err(ErrorKind::Failed, "the engine named no exec"))
    }

    /// Start the exec: the connection becomes its stream (raw with a
    /// terminal, multiplexed without).
    pub fn exec_start(&self, id: &str, tty: bool) -> Result<Raw> {
        let st = self.endpoint.dial(self.timeout).map_err(|e| self.unreached(e))?;
        http::upgrade(st, &self.endpoint.host(), &Req::new("POST", format!("/exec/{}/start", enc(id))).json(json!({ "Detach": false, "Tty": tty }).to_string()), "tcp").map_err(|e| err(ErrorKind::Failed, format!("exec start: {e}")))
    }

    pub fn exec_resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        self.call(&Req::new("POST", format!("/exec/{}/resize?h={rows}&w={cols}", enc(id)))).map(|_| ())
    }

    /// The exec's exit code once it ended (`None` while it runs).
    pub fn exec_exit(&self, id: &str) -> Result<Option<i64>> {
        let v = self.get(&format!("/exec/{}/json", enc(id)))?;
        Ok(if v["Running"].as_bool().unwrap_or(false) { None } else { v["ExitCode"].as_i64() })
    }
}

/// Write to a stream's writer, flushed (a key typed goes at once).
pub fn put(w: &mut dyn Write, b: &[u8]) -> std::io::Result<()> {
    w.write_all(b)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;

    /// An engine of recorded answers on a unix socket: each connection is
    /// one request, answered by the first route its request line starts with.
    fn engine(routes: Vec<(&'static str, String)>) -> (tempfile::TempDir, Docker, std::sync::mpsc::Receiver<String>) {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("docker.sock");
        let l = UnixListener::bind(&sock).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0u8; len];
                r.read_exact(&mut body).unwrap();
                let _ = tx.send(format!("{} {}", line.trim(), String::from_utf8_lossy(&body)));
                let answer = routes.iter().find(|(p, _)| line.starts_with(p)).map(|(_, a)| a.clone()).unwrap_or_else(|| "HTTP/1.1 404 Not Found\r\nContent-Length: 30\r\n\r\n{\"message\":\"no such container\"}".into());
                let _ = c.write_all(answer.as_bytes());
            }
        });
        let d = Docker::new(Endpoint::Unix(sock), Duration::from_secs(5));
        (dir, d, rx)
    }

    fn ok(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn a_container_the_engine_calls_not_running_is_not_running() {
        // detail_of: running is false where the engine says so, and where its answer names no Running at all
        let d = detail_of(&json!({ "Id": "abc", "Name": "/web", "State": { "Status": "exited", "Running": false, "ExitCode": 3 } }));
        assert_eq!((d.running, d.state.as_str(), d.exit_code), (false, "exited", 3));
        assert!(!detail_of(&json!({ "Id": "abc", "Name": "/web", "State": { "Status": "created" } })).running);
        assert!(!detail_of(&json!({ "Id": "abc" })).running, "detail_of: running absent is not running");
    }

    #[test]
    fn the_engine_is_read_over_its_socket() {
        let list = r#"[{"Id":"abc123","Names":["/web"],"Image":"nginx:1.27","State":"running","Status":"Up 2 hours","Created":1764000000,"Command":"nginx -g 'daemon off;'","Ports":[{"IP":"0.0.0.0","PrivatePort":80,"PublicPort":8080,"Type":"tcp"},{"PrivatePort":443,"Type":"tcp"}],"Labels":{"tier":"web"},"NetworkSettings":{"Networks":{"bridge":{}}}}]"#;
        let (_d, e, _rx) = engine(vec![
            ("GET /version", ok(r#"{"Platform":{"Name":"Docker Engine - Community"},"Version":"27.3.1","ApiVersion":"1.47","Os":"linux","Arch":"amd64"}"#)),
            ("GET /containers/json", ok(list)),
            ("GET /images/json", ok(r#"[{"Id":"sha256:1","RepoTags":["nginx:1.27"],"RepoDigests":["nginx@sha256:9"],"Size":187000000,"Created":1763000000,"Containers":1},{"Id":"sha256:2","RepoTags":["<none>:<none>"],"Size":5}]"#)),
        ]);
        let v = e.version().unwrap();
        assert_eq!((v.product.as_str(), v.version.as_str(), v.api_version.as_str()), ("Docker Engine - Community", "27.3.1", "1.47"));
        let cs = e.containers().unwrap();
        assert_eq!(cs.len(), 1);
        assert_eq!((cs[0].name.as_str(), cs[0].state.as_str(), cs[0].image.as_str()), ("web", "running", "nginx:1.27"));
        assert_eq!(cs[0].ports, ["0.0.0.0:8080->80/tcp", "443/tcp"]);
        assert_eq!((cs[0].labels.get("tier").map(String::as_str), cs[0].networks.as_slice()), (Some("web"), &["bridge".to_string()][..]));
        let im = e.images().unwrap();
        assert_eq!((im.len(), im[0].tags.as_slice(), im[1].tags.len()), (2, &["nginx:1.27".to_string()][..], 0));
        // a container that is not there is told apart from an engine not reached
        assert_eq!(e.container("nosuch").unwrap_err().kind, ErrorKind::NotFound);
        let gone = Docker::new(Endpoint::Unix("/nonexistent/docker.sock".into()), Duration::from_secs(1));
        assert_eq!(gone.version().unwrap_err().kind, ErrorKind::Unreachable);
    }

    #[test]
    fn the_power_acts_are_the_engines_calls() {
        assert_eq!(Docker::act_path("web", Act::Stop, Some(10), None), "/containers/web/stop?t=10");
        assert_eq!(Docker::act_path("a b", Act::Start, Some(10), None), "/containers/a%20b/start");
        assert_eq!(Docker::act_path("web", Act::Kill, None, Some("TERM")), "/containers/web/kill?signal=TERM");
        let (_d, e, rx) = engine(vec![
            ("POST /containers/web/start", "HTTP/1.1 204 No Content\r\n\r\n".into()),
            ("POST /containers/web/stop", "HTTP/1.1 304 Not Modified\r\n\r\n".into()),
            ("POST /containers/web/restart", "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 26\r\n\r\n{\"message\":\"oci failed x\"}".into()),
        ]);
        assert_eq!(e.power("web", Act::Start, None, None), Ok(true));
        assert!(rx.recv().unwrap().starts_with("POST /containers/web/start HTTP/1.1"));
        assert_eq!(e.power("web", Act::Stop, Some(3), None), Ok(false), "already stopped");
        assert!(rx.recv().unwrap().starts_with("POST /containers/web/stop?t=3 "));
        let f = e.power("web", Act::Restart, None, None).unwrap_err();
        assert_eq!(f.kind, ErrorKind::Failed);
        assert!(f.message.contains("oci failed x"), "{}", f.message);
    }

    #[test]
    fn a_log_is_demultiplexed_and_an_exec_becomes_a_stream() {
        let mut framed = vec![1, 0, 0, 0, 0, 0, 0, 3];
        framed.extend_from_slice(b"out");
        framed.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 3]);
        framed.extend_from_slice(b"err");
        let mut got = Vec::new();
        demux(&mut &framed[..], &mut |s, b| got.push((s, String::from_utf8_lossy(b).into_owned()))).unwrap();
        assert_eq!(got, [(1, "out".to_string()), (2, "err".to_string())]);

        let log = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", framed.len(), String::from_utf8(framed.clone()).unwrap());
        let (_d, e, rx) = engine(vec![
            ("GET /containers/web/json", ok(r#"{"Id":"abc","Name":"/web","Config":{"Tty":false,"Image":"nginx"},"State":{"Status":"running","Running":true}}"#)),
            ("GET /containers/web/logs", log),
            ("POST /containers/web/exec", ok(r#"{"Id":"e1"}"#)),
            ("POST /exec/e1/start", "HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n/ # ".into()),
        ]);
        let mut got = Vec::new();
        e.logs("web", Some(50), false, &mut |s, b| got.push((s, String::from_utf8_lossy(b).into_owned()))).unwrap();
        assert_eq!(got, [(1, "out".to_string()), (2, "err".to_string())]);
        let _ = rx.recv();
        assert!(rx.recv().unwrap().contains("/containers/web/logs?stdout=true&stderr=true&follow=false&tail=50"));
        let id = e.exec_create("web", &["/bin/sh".into()], true, true).unwrap();
        assert_eq!(id, "e1");
        let made = rx.recv().unwrap();
        assert!(made.contains("\"Cmd\":[\"/bin/sh\"]") && made.contains("\"Tty\":true"), "{made}");
        let mut raw = e.exec_start(&id, true).unwrap();
        let mut b = [0u8; 4];
        raw.r.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"/ # ");
    }
}
