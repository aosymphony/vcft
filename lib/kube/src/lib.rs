//! # vcft-kube — the Kubernetes provider of vcft
//!
//! A Kubernetes cluster (also OpenShift / OKD and K3s: the same API) is a
//! container platform as a Podman engine is one: vcft reads its
//! namespaces, its pods and the containers inside them, its Deployments,
//! StatefulSets and DaemonSets, restarts a workload (the rollout restart),
//! scales it, deletes a pod, reads a container's log and opens a terminal
//! in it — all over the cluster's API, with the credentials of the
//! platform (a bearer token, or a kubeconfig; the cluster's CA).
//!
//! THE TRANSPORT ([`http`]) is curl for the API's calls (its whole
//! request — URL, headers with the token, body — is read from its standard
//! input, so no secret is on a command line `ps` shows) and, for the exec
//! terminal ([`exec`]), a websocket this crate speaks itself over a TLS
//! stream of `openssl s_client` — vcft links no TLS library of its own.
//! The tests answer from recorded answers of a real cluster.
//!
//! THE RIGHTS ([`api::RIGHTS`]): `verify` asks the cluster, right by right
//! (a SelfSubjectAccessReview each), what the credentials may do, and names
//! the grant a missing one needs — before an operator finds out by a 403.
//!
//! WHAT IS NEVER DONE: a token printed, recorded or put on a command line.

#![forbid(unsafe_code)]

pub mod api;
pub mod cred;
pub mod exec;
pub mod http;

use std::fmt;

/// The schemes of a Kubernetes platform's URI.
pub const SCHEMES: &[&str] = &["kubernetes", "k8s", "openshift", "okd", "k3s"];

/// Why a call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// the object is not there (404)
    NotFound,
    /// the credentials are not accepted (401)
    Unauthorized,
    /// the credentials lack the right (403)
    Forbidden,
    /// the API was not reached (no route, TLS, time-out, no curl)
    Unreachable,
    /// the credentials file, the kubeconfig or the URI is not usable
    Config,
    /// the API refused the call or failed
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub fn failed(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error { kind, message: message.into() }
}

/// Is this URI a Kubernetes platform's (or an object's on one)?
pub fn is(uri: &str) -> bool {
    uri.split_once("://").is_some_and(|(s, _)| SCHEMES.contains(&s))
}

/// The platform's name as a person reads it.
pub fn title(scheme: &str) -> &'static str {
    match scheme {
        "openshift" => "OpenShift",
        "okd" => "OKD",
        "k3s" => "K3s",
        _ => "Kubernetes",
    }
}

/// A cluster: the scheme and the API server of its URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    pub scheme: String,
    /// the host, without the port
    pub host: String,
    /// host:port (6443 when the URI names none)
    pub authority: String,
    /// the platform's URI as given: scheme://host[:port]
    pub uri: String,
}

pub const PLATFORM_FORM: &str = "kubernetes://<api-server>[:6443] (also k8s://, openshift://, okd://, k3s://)";
pub const CONTAINER_FORM: &str = "<platform-uri>/<namespace>/<pod>[/<container>], e.g. kubernetes://api.k8s:6443/shop/web-5d4f8c7b9-x2x4q/nginx";
pub const POD_FORM: &str = "<platform-uri>/<namespace>/pod/<name>";
pub const WORKLOAD_FORM: &str = "<platform-uri>/<namespace>/deployment/<name> (also statefulset, daemonset)";

/// The platform of a URI and the path after it.
pub fn split(uri: &str) -> std::result::Result<(Platform, String), String> {
    let uri = uri.trim().trim_end_matches('/');
    let (scheme, rest) = uri.split_once("://").ok_or_else(|| format!("`{uri}` is no endpoint URI"))?;
    if !SCHEMES.contains(&scheme) {
        return Err(format!("`{scheme}` is no Kubernetes scheme ({})", SCHEMES.join(", ")));
    }
    let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
    if auth.is_empty() || auth.contains('@') || auth.chars().any(|c| c.is_whitespace() || c.is_control() || c == '?' || c == '#') {
        return Err(format!("`{uri}` names no API server — {PLATFORM_FORM}"));
    }
    let (host, authority) = match auth.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') && !h.is_empty() && p.parse::<u16>().is_ok() => (h.to_string(), auth.to_string()),
        _ => (auth.trim_matches(|c| c == '[' || c == ']').to_string(), format!("{auth}:6443")),
    };
    Ok((Platform { scheme: scheme.to_string(), host, authority, uri: format!("{scheme}://{auth}") }, path.trim_matches('/').to_string()))
}

pub fn platform_of(uri: &str) -> std::result::Result<Platform, String> {
    split(uri).map(|(p, _)| p)
}

/// The kinds of workload vcft restarts and scales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadKind {
    Deployment,
    StatefulSet,
    DaemonSet,
}

impl WorkloadKind {
    pub const ALL: [WorkloadKind; 3] = [WorkloadKind::Deployment, WorkloadKind::StatefulSet, WorkloadKind::DaemonSet];
    /// the word in a URI and in vcft's answers
    pub fn word(self) -> &'static str {
        match self {
            WorkloadKind::Deployment => "deployment",
            WorkloadKind::StatefulSet => "statefulset",
            WorkloadKind::DaemonSet => "daemonset",
        }
    }
    /// the API's resource
    pub fn resource(self) -> &'static str {
        match self {
            WorkloadKind::Deployment => "deployments",
            WorkloadKind::StatefulSet => "statefulsets",
            WorkloadKind::DaemonSet => "daemonsets",
        }
    }
    pub fn of(word: &str) -> Option<WorkloadKind> {
        match word.to_ascii_lowercase().as_str() {
            "deployment" | "deployments" | "deploy" => Some(WorkloadKind::Deployment),
            "statefulset" | "statefulsets" | "sts" => Some(WorkloadKind::StatefulSet),
            "daemonset" | "daemonsets" | "ds" => Some(WorkloadKind::DaemonSet),
            _ => None,
        }
    }
}

/// What the path of a URI names on its platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obj {
    /// the platform itself (no path)
    Platform,
    /// one namespace
    Namespace(String),
    Pod { namespace: String, name: String },
    /// a container of a pod (`container` empty = the pod's first)
    Container { namespace: String, pod: String, container: String },
    Workload { namespace: String, kind: WorkloadKind, name: String },
}

/// A Kubernetes object name (a DNS subdomain: lower case, digits, `-`, `.`).
pub fn is_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 253 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.') && s.as_bytes()[0].is_ascii_alphanumeric() && s.as_bytes()[s.len() - 1].is_ascii_alphanumeric()
}

/// The object a path names: `` · `<ns>` · `<ns>/<pod>` ·
/// `<ns>/<pod>/<container>` · `<ns>/pod/<name>` ·
/// `<ns>/deployment|statefulset|daemonset/<name>` (the kind words are
/// reserved in the second place of three).
pub fn object(path: &str) -> std::result::Result<Obj, String> {
    let segs: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    if let Some(bad) = segs.iter().find(|s| !is_name(s)) {
        return Err(format!("`{bad}` is no Kubernetes name (lower case letters, digits, `-` and `.`)"));
    }
    let s = |i: usize| segs[i].to_string();
    match segs.len() {
        0 => Ok(Obj::Platform),
        1 => Ok(Obj::Namespace(s(0))),
        2 => Ok(Obj::Container { namespace: s(0), pod: s(1), container: String::new() }),
        3 if segs[1] == "pod" => Ok(Obj::Pod { namespace: s(0), name: s(2) }),
        3 => match WorkloadKind::of(segs[1]) {
            Some(kind) => Ok(Obj::Workload { namespace: s(0), kind, name: s(2) }),
            None => Ok(Obj::Container { namespace: s(0), pod: s(1), container: s(2) }),
        },
        _ => Err(format!("`{path}` names no object — {CONTAINER_FORM}, {POD_FORM} or {WORKLOAD_FORM}")),
    }
}

/// Percent-encode a path segment or a query value.
pub fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut o = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(B64[(n >> 18) as usize & 63] as char);
        o.push(B64[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    o
}

pub fn b64_decode(text: &str) -> std::result::Result<Vec<u8>, String> {
    let mut o = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u8);
    for ch in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
        let v = B64.iter().position(|x| *x == ch).ok_or("not base64")? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(o)
}

/// The first characters of an answer that is no JSON, for an error.
pub fn snippet(s: &str) -> String {
    let t: String = s.trim().chars().take(200).collect();
    t.replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_names_its_platform_and_its_object() {
        let (p, path) = split("kubernetes://api.k8s/shop/web-1/nginx").unwrap();
        assert_eq!((p.scheme.as_str(), p.host.as_str(), p.authority.as_str(), p.uri.as_str()), ("kubernetes", "api.k8s", "api.k8s:6443", "kubernetes://api.k8s"));
        assert_eq!(object(&path).unwrap(), Obj::Container { namespace: "shop".into(), pod: "web-1".into(), container: "nginx".into() });
        let (p, path) = split("k3s://127.0.0.1:16443/").unwrap();
        assert_eq!((p.authority.as_str(), p.uri.as_str(), path.as_str()), ("127.0.0.1:16443", "k3s://127.0.0.1:16443", ""));
        assert_eq!(object("").unwrap(), Obj::Platform);
        assert_eq!(object("shop").unwrap(), Obj::Namespace("shop".into()));
        assert_eq!(object("shop/web-1").unwrap(), Obj::Container { namespace: "shop".into(), pod: "web-1".into(), container: String::new() });
        assert_eq!(object("shop/pod/web-1").unwrap(), Obj::Pod { namespace: "shop".into(), name: "web-1".into() });
        assert_eq!(object("shop/deployment/web").unwrap(), Obj::Workload { namespace: "shop".into(), kind: WorkloadKind::Deployment, name: "web".into() });
        assert_eq!(object("shop/sts/db").unwrap(), Obj::Workload { namespace: "shop".into(), kind: WorkloadKind::StatefulSet, name: "db".into() });
        assert_eq!(object("kube-system/daemonset/kindnet").unwrap(), Obj::Workload { namespace: "kube-system".into(), kind: WorkloadKind::DaemonSet, name: "kindnet".into() });
        assert!(object("shop/Web").is_err(), "an upper-case name is none");
        assert!(object("a/b/c/d").is_err());
        assert!(split("podman:///user").is_err());
        assert!(split("kubernetes:///shop").is_err(), "no API server");
        assert!(split("kubernetes://token@h/x").is_err(), "no credentials in a URI");
        for s in SCHEMES {
            assert!(is(&format!("{s}://h")));
        }
        assert!(!is("kubevirt://h") && !is("web"));
        assert_eq!((title("openshift"), title("okd"), title("k3s"), title("k8s")), ("OpenShift", "OKD", "K3s", "Kubernetes"));
    }

    #[test]
    fn base64_reads_back_what_it_wrote() {
        for d in [&b""[..], b"a", b"ab", b"abc", b"\x00\xff\x10 any bytes"] {
            assert_eq!(b64_decode(&b64_encode(d)).unwrap(), d);
        }
        assert_eq!(b64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(b64_decode("aGVs\nbG8=").unwrap(), b"hello");
        assert!(b64_decode("a*b").is_err());
        assert_eq!(enc("a b/c"), "a%20b%2Fc");
    }
}
