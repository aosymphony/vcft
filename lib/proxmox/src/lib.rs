//! # vcft-proxmox — the Proxmox LXC provider
//!
//! The system containers (LXC) of a Proxmox VE node or cluster over its
//! REST API — with vvft's Proxmox transport and login (`vvft-remote`:
//! in this process; an API token, or a user and
//! password whose ticket Proxmox's terminal asks for): the containers
//! (`/cluster/resources`, type lxc), one container's state
//! (`/nodes/{node}/lxc/{vmid}/status/current`), the power acts
//! (`status/start`, `shutdown`, `stop`, `reboot` — each a task vcft waits
//! for) and THE CONSOLE (`termproxy`: a one-time ticket, then the websocket
//! `vncwebsocket` carrying Proxmox's terminal protocol).
//!
//! A PLATFORM'S URI is `proxmox://<host>[:8006]` — the same a VM platform
//! of vvft has; a container on it is `proxmox://<host>:8006/<node>/<vmid>`
//! (also `…/<node>/lxc/<vmid>`, or `…/<vmid>` and `…/<name>`, its node read
//! from the cluster). The credentials are vvft's keys: `TOKEN_ID` and
//! `TOKEN`, or `USER` and `PASSWORD`; `CA_FILE`, `INSECURE`, `URL`.
//!
//! ITS SNAPSHOTS (`…/lxc/{vmid}/snapshot`): listed, taken, rolled back to,
//! deleted — tasks as well.
//!
//! vcft never creates or deletes a container here: it lists, starts, stops,
//! restarts, snapshots and opens the console.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use vcft_wire::{http::Raw, ws, Endpoint};
use vvft_remote::{
    enc,
    proxmox::{self as pve, get, post},
    Client, Cred,
};

/// The keys a Proxmox platform's credentials may hold (vvft's).
pub const CRED_KEYS: &[&str] = &["URL", "USER", "PASSWORD", "TOKEN_ID", "TOKEN", "CA_FILE", "INSECURE"];

pub const FORM: &str = "proxmox://<host>[:8006]";

/// A container as the cluster lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Ct {
    pub vmid: String,
    pub name: String,
    pub node: String,
    /// vcft's words: running, exited, paused, unknown
    pub state: String,
    /// Proxmox's own status (running, stopped)
    pub status: String,
    pub cpus: u64,
    pub memory_bytes: u64,
    pub uptime: u64,
    pub tags: Vec<String>,
    pub template: bool,
}

/// A snapshot Proxmox VE keeps of a container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Snap {
    pub name: String,
    pub description: String,
    /// seconds since 1970
    pub at: i64,
}

/// The snapshots of the answer: its row `current` is the container itself.
pub fn snaps_of(rows: &Value) -> Vec<Snap> {
    let s = |r: &Value, k: &str| r[k].as_str().unwrap_or("").trim().to_string();
    rows.as_array().map(|a| a.iter().filter(|r| r["name"] != "current").map(|r| Snap { name: s(r, "name"), description: s(r, "description"), at: r["snaptime"].as_i64().unwrap_or(0) }).collect()).unwrap_or_default()
}

pub fn snapshots(c: &Client, ct: &Ct) -> Result<Vec<Snap>, String> {
    let a = pve::auth(c)?;
    Ok(snaps_of(&get(c, &a, &format!("{}/snapshot", lxc(ct)))?))
}

/// What is done with a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapAct<'a> {
    /// taken, with this description
    Create(&'a str),
    /// rolled back to: Proxmox stops the container for it
    Rollback,
    Delete,
}

/// The call of a snapshot act: its method, its path under the container and
/// its form.
pub fn snap_call(ct: &Ct, name: &str, act: SnapAct) -> (&'static str, String, Vec<(&'static str, String)>) {
    match act {
        SnapAct::Create(d) => ("POST", "snapshot".into(), vec![("snapname", name.to_string()), ("description", d.to_string())]),
        // one that ran runs again afterwards
        SnapAct::Rollback => ("POST", format!("snapshot/{}/rollback", enc(name)), if ct.status == "running" { vec![("start", "1".to_string())] } else { vec![] }),
        SnapAct::Delete => ("DELETE", format!("snapshot/{}", enc(name)), vec![]),
    }
}

/// A snapshot act, its task waited for.
pub fn snapshot(c: &Client, ct: &Ct, name: &str, act: SnapAct, within: u64) -> Result<(), String> {
    let a = pve::auth(c)?;
    let (method, path, form) = snap_call(ct, name, act);
    let d = pve::call(c, &a, method, &format!("{}/{path}", lxc(ct)), &form)?;
    ended(c, &a, ct, &d, within)
}

/// A power act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Start,
    /// a clean shutdown, stopped hard after `timeout`
    Shutdown,
    /// stopped at once
    Stop,
    Reboot,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Start => "start",
            Act::Shutdown => "shutdown",
            Act::Stop => "stop",
            Act::Reboot => "reboot",
        }
    }
}

/// vcft's word for a Proxmox container status (a stopped container is
/// `exited`, as an OCI container's is).
pub fn state_word(status: &str, lock: &str) -> String {
    match (status, lock) {
        ("running", "suspended" | "suspending") => "paused".into(),
        ("running", _) => "running".into(),
        ("stopped", _) => "exited".into(),
        ("", _) => "unknown".into(),
        (o, _) => o.into(),
    }
}

/// The path of a container URI after its platform: (node, vmid or name).
/// `pve/200`, `pve/lxc/200`, `200`, `web1`.
pub fn ct_path(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').filter(|p| !p.is_empty()).collect();
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
    match parts.as_slice() {
        [id] if ok(id) => Some((String::new(), id.to_string())),
        [node, id] | [node, "lxc", id] if ok(node) && ok(id) && *node != "lxc" => Some((node.to_string(), id.to_string())),
        _ => None,
    }
}

/// The containers of a `/cluster/resources?type=vm` answer.
pub fn cts_of(rows: &Value) -> Vec<Ct> {
    rows.as_array()
        .map(|rs| {
            rs.iter()
                .filter(|r| r["type"] == "lxc")
                .map(|r| {
                    let vmid = r["vmid"].as_u64().map(|n| n.to_string()).or_else(|| r["vmid"].as_str().map(str::to_string)).unwrap_or_default();
                    let status = r["status"].as_str().unwrap_or("").to_string();
                    Ct {
                        name: r["name"].as_str().unwrap_or(&vmid).to_string(),
                        node: r["node"].as_str().unwrap_or("").to_string(),
                        state: state_word(&status, r["lock"].as_str().unwrap_or("")),
                        status,
                        cpus: r["maxcpu"].as_u64().unwrap_or(0),
                        memory_bytes: r["maxmem"].as_u64().unwrap_or(0),
                        uptime: r["uptime"].as_u64().unwrap_or(0),
                        tags: r["tags"].as_str().map(|t| t.split([';', ',']).filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default(),
                        template: r["template"].as_u64().unwrap_or(0) == 1,
                        vmid,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a connection test read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct About {
    pub version: String,
    pub nodes: Option<usize>,
    pub containers: usize,
}

/// THE CONNECTION TEST (read-only): the version, the nodes, the containers.
pub fn about(c: &Client) -> Result<About, String> {
    let (version, nodes) = pve::about(c)?;
    Ok(About { version, nodes, containers: containers(c)?.len() })
}

/// The cluster's containers (templates left out).
pub fn containers(c: &Client) -> Result<Vec<Ct>, String> {
    let a = pve::auth(c)?;
    Ok(cts_of(&get(c, &a, "/cluster/resources?type=vm")?).into_iter().filter(|ct| !ct.template).collect())
}

/// The container a path names — by node and vmid, or by its vmid or name
/// alone (its node read from the cluster).
pub fn find(c: &Client, node: &str, id: &str) -> Result<Ct, String> {
    let all = containers(c)?;
    all.iter()
        .find(|ct| (node.is_empty() || ct.node == node) && ct.vmid == id)
        .or_else(|| all.iter().find(|ct| (node.is_empty() || ct.node == node) && ct.name == id))
        .cloned()
        .ok_or_else(|| format!("no container {id}{}", if node.is_empty() { String::new() } else { format!(" on node {node}") }))
}

/// The container with its state as its node has it now: the cluster's
/// resource list lags a power act by some seconds, `status/current` does not.
pub fn current(c: &Client, mut ct: Ct) -> Result<Ct, String> {
    let st = state(c, &ct)?;
    if let Some(s) = st["status"].as_str() {
        ct.status = s.to_string();
        ct.state = state_word(s, st["lock"].as_str().unwrap_or(""));
        ct.uptime = st["uptime"].as_u64().unwrap_or(0);
    }
    Ok(ct)
}

fn lxc(ct: &Ct) -> String {
    format!("/nodes/{}/lxc/{}", enc(&ct.node), enc(&ct.vmid))
}

/// The container's state now (`status/current`).
pub fn state(c: &Client, ct: &Ct) -> Result<Value, String> {
    let a = pve::auth(c)?;
    get(c, &a, &format!("{}/status/current", lxc(ct)))
}

/// The call of a power act: its path under the container and its form.
pub fn act_call(act: Act, timeout: u64) -> (String, String) {
    match act {
        Act::Shutdown => ("status/shutdown".into(), format!("forceStop=1&timeout={timeout}")),
        Act::Reboot => ("status/reboot".into(), format!("timeout={timeout}")),
        a => (format!("status/{}", a.word()), String::new()),
    }
}

/// A power act, waited for: Proxmox answers a task, whose end tells
/// whether the act was done (`OK`) or why not.
pub fn power(c: &Client, ct: &Ct, act: Act, timeout: u64) -> Result<(), String> {
    let a = pve::auth(c)?;
    let (path, form) = act_call(act, timeout);
    let d = post(c, &a, &format!("{}/{path}", lxc(ct)), &form)?;
    ended(c, &a, ct, &d, timeout + 30)
}

/// The task an act answered, waited for.
fn ended(c: &Client, a: &[(String, String)], ct: &Ct, d: &Value, within: u64) -> Result<(), String> {
    let Some(upid) = d.as_str().filter(|u| u.starts_with("UPID:")) else {
        return Ok(());
    };
    let until = Instant::now() + Duration::from_secs(within);
    loop {
        let t = get(c, a, &format!("/nodes/{}/tasks/{}/status", enc(&ct.node), enc(upid)))?;
        if t["status"] == "stopped" {
            return match t["exitstatus"].as_str().unwrap_or("") {
                "OK" => Ok(()),
                o => Err(format!("Proxmox's task ended: {o}")),
            };
        }
        if Instant::now() > until {
            return Err(format!("Proxmox's task did not end within {within}s"));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// The TLS endpoint of the platform's API (its websockets).
pub fn endpoint(c: &Client) -> Result<Endpoint, String> {
    let base = c.base();
    let (scheme, rest) = base.split_once("://").ok_or_else(|| format!("{base} is no URL"))?;
    let auth = rest.split('/').next().unwrap_or(rest);
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse::<u16>().unwrap_or(8006)),
        _ => (auth.to_string(), if scheme == "http" { 80 } else { 8006 }),
    };
    Ok(match scheme {
        "http" => Endpoint::Tcp { host, port },
        _ => Endpoint::Tls { host, port, ca: c.cred.ca_file().map(Into::into), cert: None, key: None, insecure: c.cred.insecure() },
    })
}

/// An open console: the websocket after Proxmox took the login.
pub struct Console {
    pub raw: Raw,
    /// as a person may read it (no ticket)
    pub address: String,
}

/// Open the container's console: `termproxy` hands out a port and a
/// one-time ticket, the websocket carries the terminal, its first line the
/// login (`user:ticket`), answered `OK`.
pub fn console(c: &Client, cred: &Cred, ct: &Ct) -> Result<Console, String> {
    if ct.status != "running" {
        return Err(format!("the container is {}; a console is a running container's", ct.state));
    }
    // Proxmox VE 8's termproxy websocket refuses API tokens: the password
    // ticket where the credentials have USER and PASSWORD
    let t = pve::ticket(c, pve::auth_as(c, true)?, &lxc(ct), "termproxy", "")?;
    let (port, login) = (t.port, login(&t, cred));
    let ep = endpoint(c)?;
    let stream = ep.dial(Duration::from_secs(15))?;
    let mut raw = ws::connect(stream, &ep.host(), &t.path, &t.headers, Some("binary")).map_err(|e| format!("the console's websocket: {e}"))?;
    ws::send(&mut *raw.w, login.as_bytes()).map_err(|e| format!("the console's login: {e}"))?;
    Ok(Console { raw, address: format!("{} {}/{} (termproxy port {port})", ep.host(), ct.node, ct.vmid) })
}

/// The first line of the terminal: who the ticket is for — as Proxmox says
/// it, else as the credentials name the account — and the ticket.
fn login(t: &pve::Ticket, cred: &Cred) -> String {
    format!("{}:{}\n", t.user.as_deref().or(cred.get("USER")).or(cred.get("TOKEN_ID")).unwrap_or(""), t.ticket)
}

/// A key press as Proxmox's terminal takes it: `0:<length>:<bytes>`.
pub fn keys(b: &[u8]) -> Vec<u8> {
    let mut m = format!("0:{}:", b.len()).into_bytes();
    m.extend_from_slice(b);
    m
}

/// The terminal's size: `1:<columns>:<rows>:`.
pub fn size(cols: u16, rows: u16) -> Vec<u8> {
    format!("1:{cols}:{rows}:").into_bytes()
}

/// The keep-alive Proxmox's terminal expects now and then.
pub const PING: &[u8] = b"2";

#[cfg(test)]
mod tests {
    use super::*;
    use vvft_remote::{platform_of, Recorded};

    fn cred(kv: &[(&str, &str)]) -> Cred {
        Cred { values: kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), file: "/x/pve.env".into() }
    }

    const RES: &str = r#"{"data":[{"type":"qemu","vmid":100,"name":"alpine-run","node":"pve","status":"running"},{"type":"lxc","vmid":200,"name":"ct-alpine","node":"pve","status":"running","maxcpu":1,"maxmem":268435456,"uptime":77,"tags":"lab;ao"},{"type":"lxc","vmid":201,"name":"ct-off","node":"pve","status":"stopped"},{"type":"lxc","vmid":900,"name":"tmpl","node":"pve","status":"stopped","template":1}]}"#;

    #[test]
    fn the_containers_are_the_clusters_lxc_guests() {
        let http = Recorded::default().on("GET", "https://pve1:8006/api2/json/cluster/resources", 200, RES).on("GET", "https://pve1:8006/api2/json/version", 200, r#"{"data":{"version":"8.4.0"}}"#).on("GET", "https://pve1:8006/api2/json/nodes", 200, r#"{"data":[{"node":"pve"}]}"#);
        let cr = cred(&[("TOKEN_ID", "ao@pve!ro"), ("TOKEN", "s3")]);
        let c = Client::new(&http, &cr, platform_of("proxmox://pve1").unwrap());
        let cts = containers(&c).unwrap();
        assert_eq!(cts.iter().map(|c| (c.vmid.as_str(), c.name.as_str(), c.state.as_str())).collect::<Vec<_>>(), [("200", "ct-alpine", "running"), ("201", "ct-off", "exited")], "no VM, no template");
        assert_eq!((cts[0].memory_bytes, cts[0].tags.as_slice()), (268435456, &["lab".to_string(), "ao".to_string()][..]));
        assert_eq!(about(&c).unwrap(), About { version: "8.4.0".into(), nodes: Some(1), containers: 2 });
        assert_eq!(find(&c, "pve", "200").unwrap().name, "ct-alpine");
        assert_eq!(find(&c, "", "ct-off").unwrap().vmid, "201", "by its name, the node read from the cluster");
        assert!(find(&c, "pve", "100").is_err(), "a VM is no container");
        assert!(find(&c, "other", "200").is_err());
        // the node's own word goes before the cluster's (which lags a power act)
        let http = Recorded::default().on("GET", "https://pve1:8006/api2/json/nodes/pve/lxc/200/status/current", 200, r#"{"data":{"status":"stopped","uptime":0}}"#);
        let c = Client::new(&http, &cr, platform_of("proxmox://pve1").unwrap());
        let now = current(&c, cts[0].clone()).unwrap();
        assert_eq!((now.status.as_str(), now.state.as_str()), ("stopped", "exited"));
    }

    #[test]
    fn a_power_act_is_a_task_waited_for() {
        assert_eq!(act_call(Act::Shutdown, 30), ("status/shutdown".into(), "forceStop=1&timeout=30".into()));
        assert_eq!(act_call(Act::Start, 30), ("status/start".into(), String::new()));
        assert_eq!(act_call(Act::Reboot, 5).0, "status/reboot");
        let ct = Ct { vmid: "200".into(), node: "pve".into(), status: "stopped".into(), ..Ct::default() };
        let cr = cred(&[("TOKEN_ID", "ao@pve!c"), ("TOKEN", "s3")]);
        let ok = Recorded::default().on("POST", "https://pve1:8006/api2/json/nodes/pve/lxc/200/status/start", 200, r#"{"data":"UPID:pve:0001:start"}"#).on("GET", "https://pve1:8006/api2/json/nodes/pve/tasks/UPID%3Apve%3A0001%3Astart/status", 200, r#"{"data":{"status":"stopped","exitstatus":"OK"}}"#);
        assert_eq!(power(&Client::new(&ok, &cr, platform_of("proxmox://pve1").unwrap()), &ct, Act::Start, 10), Ok(()));
        let bad = Recorded::default().on("POST", "https://pve1:8006/api2/json/nodes/pve/lxc/200/status/start", 200, r#"{"data":"UPID:pve:0002:start"}"#).on("GET", "https://pve1:8006/api2/json/nodes/pve/tasks/", 200, r#"{"data":{"status":"stopped","exitstatus":"CT 200 already running"}}"#);
        assert!(power(&Client::new(&bad, &cr, platform_of("proxmox://pve1").unwrap()), &ct, Act::Start, 10).unwrap_err().contains("already running"));
        let no = Recorded::default().on("POST", "https://pve1:8006/api2/json/nodes/pve/lxc/200/status/start", 403, r#"{"data":null}"#);
        assert!(power(&Client::new(&no, &cr, platform_of("proxmox://pve1").unwrap()), &ct, Act::Start, 10).unwrap_err().contains("403"));
    }

    #[test]
    fn the_console_logs_in_as_the_ticket_says_else_as_the_credentials_name_the_account() {
        let ask = |user: &str, kv: &[(&str, &str)]| {
            let http = Recorded::default().on("POST", "https://pve1:8006/api2/json/nodes/pve/lxc/200/termproxy", 200, &format!(r#"{{"data":{{"port":5900,"ticket":"PVEVNC:x"{user}}}}}"#));
            let cr = cred(kv);
            let c = Client::new(&http, &cr, platform_of("proxmox://pve1").unwrap());
            let ct = Ct { vmid: "200".into(), node: "pve".into(), ..Ct::default() };
            let t = pve::ticket(&c, vec![], &lxc(&ct), "termproxy", "").unwrap();
            assert_eq!(t.path, format!("/api2/json/nodes/pve/lxc/200/vncwebsocket?port=5900&vncticket={}", enc("PVEVNC:x")));
            login(&t, &cr)
        };
        assert_eq!(ask(r#","user":"root@pam""#, &[("USER", "u@pve")]), "root@pam:PVEVNC:x\n");
        assert_eq!(ask("", &[("USER", "u@pve"), ("TOKEN_ID", "a@pve!t")]), "u@pve:PVEVNC:x\n");
        assert_eq!(ask("", &[("TOKEN_ID", "a@pve!t")]), "a@pve!t:PVEVNC:x\n");
    }

    #[test]
    fn a_containers_path_and_the_terminals_words() {
        assert_eq!(ct_path("pve/200"), Some(("pve".into(), "200".into())));
        assert_eq!(ct_path("pve/lxc/200"), Some(("pve".into(), "200".into())));
        assert_eq!(ct_path("200"), Some((String::new(), "200".into())));
        assert_eq!(ct_path("ct-alpine"), Some((String::new(), "ct-alpine".into())));
        assert_eq!(ct_path(""), None);
        assert_eq!(ct_path("pve/qemu/100"), None);
        assert_eq!(ct_path("a/b/c/d"), None);
        assert_eq!(keys(b"ls\n"), b"0:3:ls\n");
        assert_eq!(size(120, 40), b"1:120:40:");
        assert_eq!(state_word("stopped", ""), "exited");
        let cr = cred(&[("TOKEN_ID", "a"), ("TOKEN", "b"), ("CA_FILE", "/c/ca.pem")]);
        let http = Recorded::default();
        let c = Client::new(&http, &cr, platform_of("proxmox://pve1").unwrap());
        assert_eq!(endpoint(&c), Ok(Endpoint::Tls { host: "pve1".into(), port: 8006, ca: Some("/c/ca.pem".into()), cert: None, key: None, insecure: false }));
        let lab = cred(&[("URL", "https://127.0.0.1:18006"), ("INSECURE", "true")]);
        assert_eq!(endpoint(&Client::new(&http, &lab, platform_of("proxmox://lab").unwrap())), Ok(Endpoint::Tls { host: "127.0.0.1".into(), port: 18006, ca: None, cert: None, key: None, insecure: true }));
    }
}
