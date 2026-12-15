//! vcft's endpoint URIs of these engines and of the containers on them.
//!
//! | URI | the engine |
//! |---|---|
//! | `<scheme>:///user` | the caller's own (rootless containerd, the caller's LXC containers, Apptainer instances, Enroot root filesystems, Charliecloud's and Sarus's images, podman-hpc's containers, Wasm modules) |
//! | `<scheme>:///system` | the host's, through its socket or its tools |
//! | `<scheme>://<host>` | another host's: Incus and LXD over HTTPS (`<host>[:8443]`), every other one over ssh |
//!
//! Options follow a `?`: `socket=<path>`, `namespace=<containerd namespace>`,
//! `project=<Incus/LXD project>`, `remote=<the incus/lxc client's remote>`.
//! A container is `<engine-uri>/<name>`; an engine URI with options is
//! registered (`add engine`) so that its containers are found by its prefix.

use std::collections::BTreeMap;

/// The schemes this crate has a client for, or a declared answer.
pub const SCHEMES: &[&str] = &["containerd", "containerd+cri", "crio", "incus", "lxd", "lxc", "nspawn", "apptainer", "sif", "wasm", "enroot", "podman-hpc", "charliecloud", "sarus", "openvz"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    User,
    System,
    Remote,
}

/// An engine's URI, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conn {
    pub uri: String,
    pub scheme: String,
    pub mode: Mode,
    /// the host (empty for this one)
    pub host: String,
    pub options: BTreeMap<String, String>,
}

impl Conn {
    pub fn option(&self, k: &str) -> Option<&str> {
        self.options.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
}

/// An engine URI read (`None`: not one of this crate's).
pub fn engine(uri: &str) -> Option<Conn> {
    let uri = uri.trim().trim_end_matches('/');
    let (scheme, rest) = uri.split_once("://")?;
    if !SCHEMES.contains(&scheme) {
        return None;
    }
    let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
    let options: BTreeMap<String, String> = query.split('&').filter(|kv| !kv.is_empty()).map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    // an option's value becomes an argument of the engine's client: never one that reads as its option
    if options.values().any(|v| v.starts_with('-') || v.chars().any(char::is_control)) {
        return None;
    }
    let (mode, host) = match place {
        "/user" => (Mode::User, String::new()),
        "/system" => (Mode::System, String::new()),
        h if is_host(h) => (Mode::Remote, h.to_string()),
        _ => return None,
    };
    Some(Conn { uri: uri.to_string(), scheme: scheme.to_string(), mode, host, options })
}

/// A container's URI split structurally into its engine's URI and the name
/// after it (`nspawn:///system/web` → (`nspawn:///system`, `web`));
/// `incus://h1/<project>/<name>` keeps `<project>/<name>` as the name. A URI
/// with options is found by its registered prefix instead.
pub fn split(target: &str) -> Option<(String, String)> {
    let t = target.trim().trim_end_matches('/');
    let (scheme, rest) = t.split_once("://")?;
    if !SCHEMES.contains(&scheme) || rest.contains('?') {
        return None;
    }
    if let Some(local) = rest.strip_prefix('/') {
        let (seg, path) = local.split_once('/').unwrap_or((local, ""));
        return (seg == "user" || seg == "system").then(|| (format!("{scheme}:///{seg}"), path.to_string()));
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    (!host.is_empty()).then(|| (format!("{scheme}://{host}"), path.to_string()))
}

/// A host as ssh and an HTTPS URL take it (`[user@]host[:port]`): never an
/// option of ssh, never more than a host.
pub fn is_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && !h.starts_with(['-', '.', '@', ':']) && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@' | ':' | '[' | ']'))
}

/// A name an engine may be asked about as one argument (never an option,
/// never a path): letters, digits, `_ . - : @ /` inside, not starting with `-`.
pub fn is_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 253 && !n.starts_with(['-', '/', '.']) && !n.contains("..") && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':' | '@' | '/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_uris_are_read() {
        let c = engine("containerd:///user?namespace=k8s.io").unwrap();
        assert_eq!((c.mode, c.option("namespace")), (Mode::User, Some("k8s.io")));
        let c = engine("incus://h2:8443?project=lab").unwrap();
        assert_eq!((c.mode, c.host.as_str(), c.option("project")), (Mode::Remote, "h2:8443", Some("lab")));
        assert!(engine("nspawn:///system/").is_some());
        assert!(engine("nspawn:///elsewhere").is_none());
        assert!(engine("podman:///user").is_none(), "Podman's are its own crate's");
        assert!(engine("lxc://").is_none());
        assert!(engine("lxc://-oProxyCommand=id").is_none(), "a host is never ssh's option");
        assert!(engine("lxc://h1;id").is_none() && engine("lxc://op@h1").is_some() && engine("incus://[fd42::1]:8443").is_some());
        assert!(engine("incus://h2?remote=--help").is_none(), "an option's value is never the client's option");
    }

    #[test]
    fn a_container_lies_on_its_engine() {
        assert_eq!(split("nspawn:///system/web"), Some(("nspawn:///system".into(), "web".into())));
        assert_eq!(split("incus://h2/default/db1"), Some(("incus://h2".into(), "default/db1".into())));
        assert_eq!(split("wasm:///user"), Some(("wasm:///user".into(), String::new())));
        assert_eq!(split("crio:///nowhere/x"), None);
        assert_eq!(split("containerd:///user?namespace=a/web"), None, "options: by the registered prefix");
        assert!(is_name("default/db1") && is_name("kube-system.coredns") && !is_name("-rf") && !is_name("../x") && !is_name("a b"));
    }
}
