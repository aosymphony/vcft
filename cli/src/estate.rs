//! THE ESTATE — vcft is independent of a node, as vvft is (vvft
//! docs/md/estate.md): every node of an estate sees the same platforms and
//! the same containers, whichever node a command runs on and whichever node
//! serves the GUI (docs/md/estate.md).
//!
//! THE ESTATE STORE is the estate inventory's (family invt): a directory on
//! the estate's shared plane (on ao01–ao03 CephFS, `$AO_DATA/cephfs/estate`)
//! — the setting invt.estate.store, else `AO_ESTATE_STORE` (the old names
//! vcft.estate.store and vvft.estate.store are read one release), else the
//! store this node was written into (`$AO_DATA/invt/estate-store`), else
//! `$AO_DATA/cephfs/estate` where that directory is there, else none: a
//! single node's inventory is `$AO_DATA/invt`. vcft never makes the store's
//! directory and never writes a node: THE NODES, THEIR ADDRESSES AND THE
//! NODE KEY are written by `aoex vvft add node` (the node records are
//! invt's), read here. In the store:
//!
//! | file | what |
//! |---|---|
//! | `invt/platforms.yaml` | THE platform registry, one for the estate — invt's; vcft's platforms are its rows of kind container, written through invt's library (registry.rs) |
//! | `vcft/credentials/…` (0600) | the API platforms' credentials |
//!
//! EVERY NODE'S OWN PODMAN IS A PLATFORM, automatically: the rootful one
//! (`podman+node://<node>/system` — AO's infrastructure: the Ceph daemons of
//! cephadm, the login cluster's kc-node, kc-pg, kc-pooler) and the daemons'
//! account's own rootless one (`podman+node://<node>/user?account=<account>`
//! — the providers AO delivers as quadlets). On the node itself they are
//! `podman:///system` and `podman:///user`; from any other node a command
//! about them is HANDED TO THE OWNING NODE through the node API vvft's GUI
//! daemon serves (`POST /api/v1/node/vcft/run`, signed with the estate's
//! node key) — no second node API, no new port.
//!
//! A REGISTERED PLATFORM MAY NAME THE NODE THAT REACHES IT (`reach: <node>`,
//! `add platform --reach`): a lab listening on one node's address.

use std::io::{Read, Write};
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

/// THE ESTATE IS invt's (family invt, the estate inventory): the store, the
/// nodes and the platform registry are read and written through invt's
/// library; vcft keeps no registry of its own.
pub fn invt_roots() -> invt_lib::Roots {
    invt_lib::Roots::new(core::ao_home_dir(), command_spec::access_token::ao_data_here(), &this_node())
}

/// invt's settings in force (the store, the classes, the rootful Podman);
/// an old vcft name of one still read is said once (VCFT1093W, one release).
pub fn invt_settings() -> invt_lib::settings::Settings {
    static SAID: std::sync::Once = std::sync::Once::new();
    let s = invt_lib::settings::Settings::load(&core::ao_home_dir());
    SAID.call_once(|| {
        for l in s.deprecation_lines().iter().filter(|l| l.contains("setting vcft.")) {
            crate::ops::say(crate::msgs::DEPRECATED, &[("line", l)]);
        }
    });
    s
}

/// The estate store, when the estate has one: invt's (the setting
/// invt.estate.store, AO_ESTATE_STORE, the old names vvft.estate.store and
/// vcft.estate.store one release, this node's note, `$AO_DATA/cephfs/estate`).
pub fn store() -> Option<PathBuf> {
    invt_lib::store::estate_store(&invt_roots(), &invt_settings())
}

/// The inventory's store (the estate's `invt/`, else this node's
/// `$AO_DATA/invt`) — where the platform registry is.
pub fn invt_store() -> Result<invt_lib::store::Store, String> {
    invt_lib::store::Store::resolve(&invt_roots(), &invt_settings())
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

/// A node of the estate, as it is written in the store (invt's record;
/// vvft's `add node` writes it).
pub type Node = invt_lib::estate::EstateNode;

pub fn name_ok(n: &str) -> bool {
    invt_lib::estate::name_ok(n)
}

/// The nodes written in the store, by name (none without a store).
pub fn nodes() -> Vec<Node> {
    let Ok(Some(s)) = store_there() else { return Vec::new() };
    invt_lib::estate::nodes(&s)
}

pub fn node(name: &str) -> Option<Node> {
    nodes().into_iter().find(|n| n.node == name)
}

/// The estate's node key, read (vvft's `add node` makes it): a key others
/// may read is refused.
pub fn key() -> Result<Vec<u8>, String> {
    let s = store_there()?.ok_or("this estate has no store")?;
    let p = s.join("node.key");
    let meta = std::fs::metadata(&p).map_err(|e| format!("the estate's node key {}: {e} — `aoex vvft add node` makes it", p.display()))?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(format!("the estate's node key {} may be read by others (mode {:o}) — chmod 600 it", p.display(), meta.permissions().mode() & 0o777));
    }
    let k = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?.trim().to_string();
    if k.len() < 32 {
        return Err(format!("the estate's node key {} is too short", p.display()));
    }
    Ok(k.into_bytes())
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// SHA-256 (FIPS 180-4) — the node call's body hash and the HMAC's; vcft
// links no hash crate for these few lines.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6,
        0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb,
        0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee,
        0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_be_bytes());
    for chunk in m.chunks(64) {
        let mut w = [0u32; 64];
        for (i, wi) in w.iter_mut().take(16).enumerate() {
            *wi = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = k.map(|b| b ^ 0x36).to_vec();
    inner.extend_from_slice(msg);
    let mut outer = k.map(|b| b ^ 0x5c).to_vec();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer)
}

/// What a node signs of a call to a peer (the same text vvft and the GUI
/// daemon's node API sign): who calls, when, a nonce, the method, the path
/// and the body's SHA-256 — hex of the HMAC.
pub fn sign(key: &[u8], from: &str, time: u64, nonce: &str, method: &str, path: &str, body: &[u8]) -> String {
    let text = format!("v1\n{from}\n{time}\n{nonce}\n{method}\n{path}\n{}", hex(&sha256(body)));
    hex(&hmac_sha256(key, text.as_bytes()))
}

fn nonce() -> String {
    let mut b = [0u8; 12];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut r| r.read_exact(&mut b));
    hex(&b)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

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
    let body = json!({ "argv": argv, "by": by }).to_string();
    let url = format!("{}{RUN_PATH}", n.api.trim_end_matches('/'));
    let wait = core::setting(&FAMILY, "vcft.estate.timeout").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(120).clamp(5, 3600);
    let mut c = std::process::Command::new("curl");
    c.args(["-sS", "--max-time", &wait.to_string(), "-X", "POST", "-H", "Content-Type: application/json", "--data-binary", "@-", "-w", "\n%{http_code}"]);
    let (from, time, nonce) = (this_node(), now_secs(), nonce());
    let sig = sign(&key, &from, time, &nonce, "POST", RUN_PATH, body.as_bytes());
    for (k, v) in [("X-AO-Node", from), ("X-AO-Node-Time", time.to_string()), ("X-AO-Node-Nonce", nonce), ("X-AO-Node-Sig", sig)] {
        c.args(["-H", &format!("{k}: {v}")]);
    }
    c.arg(&url).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("curl: {e}"))?;
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(body.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("the node {to} ({}) does not answer: {}", n.api, String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, status) = text.rsplit_once('\n').unwrap_or((text.as_str(), ""));
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if status.trim() != "200" {
        let why = v.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.trim().chars().take(300).collect());
        return Err(format!("the node {to} ({}) refused the call (HTTP {}): {why}", n.api, status.trim()));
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
            | "show engine" | "show snapshot" | "status container" | "logs container" | "top container" | "stats container" | "stats engine" | "verify platform" | "verify engine" | "probe engine"
            | "start container" | "stop container" | "restart container" | "kill container" | "pause container" | "unpause container" | "delete container" | "update container" | "start pod" | "stop pod"
            | "restart pod" | "restart workload" | "scale workload" | "create snapshot" | "revert snapshot" | "delete snapshot"
    )
}

pub fn last_line(s: &str) -> String {
    s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it said nothing").trim().to_string()
}

/// THE ROWS OF THE OTHER NODES' PLATFORMS for a list: each such platform's
/// list is asked of its node (`<list> --target <platform> --output json`),
/// at once; (rows of `key`, the platforms not reached).
pub fn gather(entries: &[Entry], reg: &Registry, list: &[&str], key: &str) -> (Vec<Value>, Vec<Value>) {
    let me = this_node();
    let theirs: Vec<(String, String)> = entries.iter().filter_map(|e| owner(reg, &e.uri).filter(|n| *n != me).map(|n| (e.uri.clone(), n))).collect();
    let answers = crate::ops::each(&theirs, |(uri, n)| {
        let mut argv: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        argv.extend(["--target".to_string(), uri.clone(), "--output".to_string(), "json".to_string()]);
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
    fn the_hmac_is_rfc_4231s_and_the_hash_fips_180s() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(&[b'a'; 1000])), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
        assert_eq!(hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_eq!(hex(&hmac_sha256(&[0x0b; 20], b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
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
        assert_eq!(owner(&r, "podman+node://ao02/system/kc-pg").as_deref(), Some("ao02"));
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
