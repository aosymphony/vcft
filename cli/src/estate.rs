//! THE ESTATE — vcft is independent of a node, as vvft is (vvft
//! docs/md/estate.md): every node of an estate sees the same platforms and
//! the same containers, whichever node a command runs on and whichever node
//! serves the GUI (docs/md/estate.md).
//!
//! THE ESTATE STORE is the estate inventory's (family estm): a directory on
//! the estate's shared plane (on ao01–ao03 CephFS, `$AO_DATA/cephfs/estate`)
//! — the setting estm.estate.store, else `AO_ESTATE_STORE` (the old names
//! vcft.estate.store and vvft.estate.store are read one release), else the
//! store this node was written into (`$AO_DATA/estm/estate-store`), else
//! `$AO_DATA/cephfs/estate` where that directory is there, else none: a
//! single node's inventory is `$AO_DATA/estm`. vcft never makes the store's
//! directory and never writes a node: THE NODES, THEIR ADDRESSES AND THE
//! NODE KEY are written by `aoex vvft add node` (the node records are
//! estm's), read here. In the store:
//!
//! | file | what |
//! |---|---|
//! | `estm/platforms.yaml` | THE platform registry, one for the estate — estm's; vcft's platforms are its rows of kind container, written through estm's library (registry.rs) |
//! | `vcft/credentials/…` (0600) | the API platforms' credentials |
//!
//! EVERY NODE'S OWN PODMAN IS A PLATFORM, automatically: the rootful one
//! (`podman+node://<node>/system` — AO's infrastructure: the Ceph daemons of
//! cephadm, the login cluster's keycloak-node, keycloak-pg, keycloak-pooler) and the daemons'
//! account's own rootless one (`podman+node://<node>/user?account=<account>`
//! — the providers AO delivers as quadlets). On the node itself they are
//! `podman:///system` and `podman:///user`; from any other node a command
//! about them is HANDED TO THE OWNING NODE through the node API vvft's GUI
//! daemon serves (`POST /api/v1/node/vcft/run`, signed with the estate's
//! node key) — no second node API, no new port.
//!
//! A REGISTERED PLATFORM MAY NAME THE NODE THAT REACHES IT (`reach: <node>`,
//! `add platform --reach`): a lab listening on one node's address.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use serde_json::{json, Value};
use vcft_lib_core::{self as core, surface::FAMILY};

use crate::registry::{Entry, Registry};

/// Set (to the calling node) in the environment of a command a peer handed
/// over: it is run here and never handed on.
pub const FORWARDED_ENV: &str = "AO_VCFT_FORWARDED";
/// The account that asked on the calling node (recorded in the events).
pub const BY_ENV: &str = "AO_VCFT_BY";
/// The scheme of a node's own Podman.
pub const NODE_SCHEME: &str = "podman+node";
/// The node API's route for vcft (vvft's GUI daemon serves it).
pub const RUN_PATH: &str = "/api/v1/node/vcft/run";

/// This node's name in the estate: AO_NODE, else the short host name.
pub fn this_node() -> String {
    if let Some(n) = std::env::var("AO_NODE").ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        return n;
    }
    let h = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let h = h.trim().split('.').next().unwrap_or("").to_string();
    if h.is_empty() {
        "localhost".into()
    } else {
        h
    }
}

/// THE ESTATE IS estm's (family estm, the estate inventory): the store, the
/// nodes and the platform registry are read and written through estm's
/// library; vcft keeps no registry of its own.
pub fn estm_roots() -> estm_lib::Roots {
    estm_lib::Roots::new(core::ao_home_dir(), command_spec::access_token::ao_data_here(), &this_node())
}

/// estm's settings in force (the store, the classes, the rootful Podman);
/// an old vcft name of one still read is said once (VCFT1093W, one release).
pub fn estm_settings() -> estm_lib::settings::Settings {
    static SAID: std::sync::Once = std::sync::Once::new();
    let s = estm_lib::settings::Settings::load(&core::ao_home_dir());
    SAID.call_once(|| {
        for l in s.deprecation_lines().iter().filter(|l| l.contains("setting vcft.")) {
            crate::ops::say(crate::msgs::DEPRECATED, &[("line", l)]);
        }
    });
    s
}

/// The estate store, when the estate has one: estm's (the setting
/// estm.estate.store, AO_ESTATE_STORE, the old names vvft.estate.store and
/// vcft.estate.store one release, this node's note, `$AO_DATA/cephfs/estate`).
pub fn store() -> Option<PathBuf> {
    estm_lib::store::estate_store(&estm_roots(), &estm_settings())
}

/// The inventory's store (the estate's `estm/`, else this node's
/// `$AO_DATA/estm`) — where the platform registry is.
pub fn estm_store() -> Result<estm_lib::store::Store, String> {
    estm_lib::store::Store::resolve(&estm_roots(), &estm_settings())
}

/// The store, there — or why not (its directory is the operator's to make).
pub fn store_there() -> Result<Option<PathBuf>, String> {
    match store() {
        None => Ok(None),
        Some(s) if s.is_dir() => Ok(Some(s)),
        Some(s) => Err(format!("the estate store {} is not there — is the estate's shared filesystem mounted on this node? (an operator makes the directory once; vcft never does)", s.display())),
    }
}

/// vcft's directory (its platforms' credentials): the store's `vcft`, else
/// `$AO_HOME/config/vcft`.
pub fn vcft_dir() -> PathBuf {
    match store() {
        Some(s) => s.join("vcft"),
        None => core::ao_home_dir().join("config/vcft"),
    }
}

/// A node of the estate, as it is written in the store (estm's record;
/// vvft's `add node` writes it).
pub type Node = estm_lib::estate::EstateNode;

pub fn name_ok(n: &str) -> bool {
    estm_lib::estate::name_ok(n)
}

/// The nodes written in the store, by name (none without a store).
pub fn nodes() -> Vec<Node> {
    let Ok(Some(s)) = store_there() else { return Vec::new() };
    estm_lib::estate::nodes(&s)
}

pub fn node(name: &str) -> Option<Node> {
    nodes().into_iter().find(|n| n.node == name)
}

/// The estate's node key, read (vvft's `add node` makes it): a key others
/// may read is refused.
pub fn key() -> Result<Vec<u8>, String> {
    let s = store_there()?.ok_or("this estate has no store")?;
    let p = s.join("node.key");
    if !p.exists() {
        return Err(format!("the estate's node key {} is not there — `aoex vvft add node` makes it", p.display()));
    }
    let k = fndn_prim::secret::secret_text(&p).map_err(|e| format!("the estate's node key {e}"))?.trim().to_string();
    if k.len() < 32 {
        return Err(format!("the estate's node key {} is too short", p.display()));
    }
    Ok(k.into_bytes())
}

/// What a node signs of a call to a peer — the estate node API's one
/// signature (`fndn_http::nodeapi`, the same vvft and the GUI daemon sign
/// and verify): who calls, when, a nonce, the method, the path and the
/// body's SHA-256 — hex of the HMAC under the node key.
pub use fndn_http::nodeapi::sign;

/// What a peer answered to a command handed over.
pub struct Answer {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// HAND A COMMAND TO ITS OWNING NODE: that node's GUI daemon (the node API
/// vvft's daemon serves) runs `aoex vcft <argv>` there and answers its exit
/// code and what it said.
pub fn forward(to: &str, argv: &[String]) -> Result<Answer, String> {
    let n = node(to).ok_or_else(|| format!("the node {to} is not in the estate store — `aoex vvft add node` on {to} writes it"))?;
    if n.api.is_empty() {
        return Err(format!("the node {to} names no address its peers reach it at — `aoex vvft add node --api <url>` on {to}"));
    }
    let key = key()?;
    let by = crate::events::caller();
    let body = json!({ "argv": argv, "by": by, "relay": false }).to_string();
    let url = format!("{}{RUN_PATH}", n.api.trim_end_matches('/'));
    let wait = core::setting(&FAMILY, "vcft.estate.timeout").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(120).clamp(5, 3600);
    // the node API is plain http on the node network: its integrity is the signature
    let req = fndn_http::Request::post(&url)
        .map_err(|e| e.to_string())?
        .json_text(body)
        .timeout(std::time::Duration::from_secs(wait))
        .schemes(fndn_http::Schemes::Any)
        .auth(fndn_http::Auth::node_api(key, this_node()));
    let a = fndn_http::Http::blocking().send(req).map_err(|e| format!("the node {to} ({}) does not answer: {e}", n.api))?;
    let (body, status) = (a.text(), a.status.to_string());
    let body = body.as_str();
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if status != "200" {
        let why = v.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.trim().chars().take(300).collect());
        return Err(format!("the node {to} ({}) refused the call (HTTP {status}): {why}", n.api));
    }
    Ok(Answer {
        code: v.get("code").and_then(Value::as_i64).unwrap_or(1) as i32,
        stdout: v.get("stdout").and_then(Value::as_str).unwrap_or("").to_string(),
        stderr: v.get("stderr").and_then(Value::as_str).unwrap_or("").to_string(),
    })
}

// ── a node's own Podman ─────────────────────────────────────────────────

/// A node's Podman, read from its URI: (node, `system` | `user`, the account of `user`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeEngine {
    pub node: String,
    pub part: String,
    pub account: String,
    /// the engine's URI (`podman+node://ao02/user?account=aoadm`)
    pub uri: String,
    /// the object path after it (`web`, `pod/p1`)
    pub path: String,
}

/// `podman+node://<node>/system[/<obj>]`, `podman+node://<node>/user?account=<a>[/<obj>]`.
pub fn node_engine(uri: &str) -> Option<NodeEngine> {
    let rest = uri.trim().strip_prefix(NODE_SCHEME)?.strip_prefix("://")?;
    let (node, rest) = rest.split_once('/')?;
    if !name_ok(node) {
        return None;
    }
    let (part, after) = match rest.split_once(['/', '?']) {
        Some((p, _)) => (p, &rest[p.len()..]),
        None => (rest, ""),
    };
    match part {
        "system" => {
            if after.starts_with('?') {
                return None;
            }
            Some(NodeEngine { node: node.into(), part: "system".into(), account: String::new(), uri: format!("{NODE_SCHEME}://{node}/system"), path: after.trim_matches('/').to_string() })
        }
        "user" => {
            let q = after.strip_prefix('?')?;
            let (q, path) = q.split_once('/').unwrap_or((q, ""));
            let account = q.split('&').find_map(|kv| kv.strip_prefix("account="))?.to_string();
            if !name_ok(&account) {
                return None;
            }
            Some(NodeEngine { node: node.into(), part: "user".into(), uri: format!("{NODE_SCHEME}://{node}/user?account={account}"), account, path: path.trim_matches('/').to_string() })
        }
        _ => None,
    }
}

/// The account whose rootless Podman is each node's platform: the setting
/// vcft.estate.account, else the account this command runs as (on the
/// nodes the daemons' account; a command handed over runs as it there).
pub fn daemons_account() -> String {
    core::setting(&FAMILY, "vcft.estate.account").map(|v| v.trim().to_string()).filter(|v| !v.is_empty() && v != "self").unwrap_or_else(vcft_podman::session::account)
}

/// The automatic platforms of a node: its rootful Podman and the daemons'
/// account's own rootless one.
pub fn node_entries(n: &Node) -> Vec<Entry> {
    let account = daemons_account();
    vec![
        Entry { uri: format!("{NODE_SCHEME}://{}/system", n.node), name: format!("{}-system", n.node), added: n.seen.clone(), by: "estate".into(), auto: true, ..Entry::default() },
        Entry { uri: format!("{NODE_SCHEME}://{}/user?account={account}", n.node), name: format!("{}-{account}", n.node), added: n.seen.clone(), by: "estate".into(), auto: true, ..Entry::default() },
    ]
}

/// THE NODE A TARGET IS REACHED FROM: the node of a `podman+node://` URI,
/// else its registered platform's `reach`; `None` = any node reaches it.
pub fn owner(reg: &Registry, target: &str) -> Option<String> {
    let t = target.trim();
    if let Some(n) = node_engine(t) {
        return Some(n.node);
    }
    reg.engines
        .iter()
        .filter(|e| !e.reach.is_empty() && (t == e.uri || (t.starts_with(&e.uri) && t.as_bytes().get(e.uri.len()) == Some(&b'/'))))
        .max_by_key(|e| e.uri.len())
        .map(|e| e.reach.clone())
}

/// The node that handed this command over, when one did.
pub fn forwarded() -> Option<String> {
    std::env::var(FORWARDED_ENV).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Is this target another node's (a command about it is handed over)?
pub fn elsewhere(reg: &Registry, target: &str) -> Option<String> {
    if forwarded().is_some() {
        return None;
    }
    owner(reg, target).filter(|n| *n != this_node())
}

/// THE COMMANDS A NODE RUNS FOR A PEER: the reads and the acts on a
/// container, a pod or a workload that touch no file of the calling node.
/// The GUI daemon's node API holds the same list.
pub fn forwardable(path: &str) -> bool {
    matches!(
        path,
        "list containers" | "list pods" | "list images" | "list volumes" | "list networks" | "list snapshots" | "list workloads" | "show container" | "show pod" | "show image" | "show volume" | "show network"
            | "show engine" | "show snapshot" | "scan image" | "scan images" | "show scan" | "show sbom" | "status container" | "logs container" | "top container" | "list files" | "show stack" | "detect software" | "list software" | "stats container" | "stats engine" | "verify platform" | "verify engine" | "probe engine"
            | "start container" | "stop container" | "restart container" | "kill container" | "pause container" | "resume container" | "delete container" | "update container" | "update pod" | "rollback container" | "rollback pod" | "migrate container" | "migrate pod" | "migrate stack" | "receive container" | "start pod" | "stop pod"
            | "restart pod" | "restart workload" | "scale workload" | "update workload" | "rollback workload" | "delete workload" | "list nodes" | "update node" | "list secrets" | "list configs" | "list stacks" | "update stack" | "rollback stack" | "stop stack" | "delete stack" | "create snapshot" | "revert snapshot" | "delete snapshot"
    )
}

pub fn last_line(s: &str) -> String {
    s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it said nothing").trim().to_string()
}

/// THE ROWS OF THE OTHER NODES' PLATFORMS for a list: each such platform's
/// list is asked of its node (`<list> --platform <platform> --output json`),
/// at once; (rows of `key`, the platforms not reached).
pub fn gather(entries: &[Entry], reg: &Registry, list: &[&str], key: &str) -> (Vec<Value>, Vec<Value>) {
    let me = this_node();
    let theirs: Vec<(String, String)> = entries.iter().filter_map(|e| owner(reg, &e.uri).filter(|n| *n != me).map(|n| (e.uri.clone(), n))).collect();
    let answers = crate::ops::each(&theirs, |(uri, n)| {
        let mut argv: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        argv.extend([crate::ops::object_flag(&list.join(" ")), uri.clone(), "--output".to_string(), "json".to_string()]);
        match forward(n, &argv) {
            Ok(a) if a.code == 0 => serde_json::from_str::<Value>(a.stdout.trim()).map_err(|e| format!("the node {n} answered no JSON: {e}")),
            Ok(a) => Err(format!("on {n}: {}", last_line(&a.stderr))),
            Err(e) => Err(e),
        }
    });
    let (mut rows, mut unreached) = (Vec::new(), Vec::new());
    for ((uri, n), a) in theirs.iter().zip(answers) {
        match a {
            Ok(v) => {
                rows.extend(v.get(key).and_then(Value::as_array).cloned().unwrap_or_default());
                unreached.extend(v.get("unreached").and_then(Value::as_array).cloned().unwrap_or_default());
            }
            Err(r) => unreached.push(json!({ "engine": uri, "node": n, "reason": r })),
        }
    }
    (rows, unreached)
}

/// The entries a list reads here: those no other node owns.
pub fn here_only(reg: &Registry, entries: Vec<Entry>) -> Vec<Entry> {
    if forwarded().is_some() {
        return entries;
    }
    let me = this_node();
    entries.into_iter().filter(|e| owner(reg, &e.uri).is_none_or(|n| n == me)).collect()
}

/// Is a platform's host this node alone (its loopback)?
pub fn loopback_authority(uri: &str) -> bool {
    let host = uri.split_once("://").map(|(_, r)| r).unwrap_or("").split(['/', '?']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    host == "localhost" || host.starts_with("localhost:") || host.starts_with("127.") || host.starts_with("[::1]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_meets_the_node_api_vectors() {
        // fndn-http's corpus, computed apart (vvft and the GUI daemon are held to it too)
        assert_eq!(fndn_http::nodeapi::check_signer(&sign), Ok(30));
    }

    #[test]
    fn a_signature_binds_the_caller_the_time_the_path_and_the_body() {
        let k = b"0123456789abcdef0123456789abcdef";
        let s = sign(k, "ao01", 1000, "n1", "POST", RUN_PATH, b"{}");
        assert_eq!(s.len(), 64);
        for other in [sign(k, "ao02", 1000, "n1", "POST", RUN_PATH, b"{}"), sign(k, "ao01", 1000, "n1", "POST", "/api/v1/node/vvft/run", b"{}"), sign(k, "ao01", 1000, "n1", "POST", RUN_PATH, b"{ }")] {
            assert_ne!(s, other);
        }
    }

    fn reg() -> Registry {
        Registry {
            engines: vec![
                Entry { uri: "incus://incus-lab:19110".into(), name: "incus-lab".into(), reach: "ao01".into(), ..Entry::default() },
                Entry { uri: "kubernetes://kubevirt-lab:16443".into(), name: "kubevirt-lab".into(), ..Entry::default() },
            ],
            ..Registry::default()
        }
    }

    // tests: list containers, list platforms
    #[test]
    fn a_nodes_podman_is_read_from_its_uri() {
        let n = node_engine("podman+node://ao02/system/ceph-x-mon-ao02").unwrap();
        assert_eq!((n.node.as_str(), n.part.as_str(), n.uri.as_str(), n.path.as_str()), ("ao02", "system", "podman+node://ao02/system", "ceph-x-mon-ao02"));
        let n = node_engine("podman+node://ao03/user?account=aoadm/ao-greptime").unwrap();
        assert_eq!((n.part.as_str(), n.account.as_str(), n.uri.as_str(), n.path.as_str()), ("user", "aoadm", "podman+node://ao03/user?account=aoadm", "ao-greptime"));
        let n = node_engine("podman+node://ao03/user?account=aoadm").unwrap();
        assert_eq!(n.path, "");
        assert!(node_engine("podman+node://ao03/user").is_none(), "a user's Podman names its account");
        assert!(node_engine("podman+node://ao03/user?account=a b").is_none());
        assert!(node_engine("podman+node://ao03/session").is_none());
        assert!(node_engine("podman://ao03/system").is_none());
    }

    #[test]
    fn a_target_is_reached_from_its_node_or_from_any() {
        let r = reg();
        assert_eq!(owner(&r, "podman+node://ao02/system/keycloak-pg").as_deref(), Some("ao02"));
        assert_eq!(owner(&r, "incus://incus-lab:19110/default/ct-01").as_deref(), Some("ao01"), "reach: the node the lab is exposed from");
        assert_eq!(owner(&r, "kubernetes://kubevirt-lab:16443/default/web/nginx"), None, "any node reaches it");
        assert_eq!(owner(&r, "incus://incus-lab:191100/x"), None, "a prefix of another authority is not it");
        assert!(loopback_authority("incus://127.0.0.1:19110") && loopback_authority("docker://localhost:2375") && !loopback_authority("incus://incus-lab:19110"));
    }

    #[test]
    fn the_commands_handed_to_a_peer_touch_no_file_of_the_caller() {
        for c in ["list containers", "show container", "start container", "restart container", "logs container", "verify platform", "restart workload"] {
            assert!(forwardable(c), "{c}");
        }
        for c in ["create container", "run container", "exec container", "attach container", "build image", "load image", "save image", "export volume", "import volume", "add platform", "import platforms"] {
            assert!(!forwardable(c), "{c}");
        }
    }
}
