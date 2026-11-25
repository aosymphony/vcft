//! vcft's endpoint URIs of these engines and of the containers on them.
//!
//! | URI | the engine |
//! |---|---|
//! | `<scheme>:///user` | the caller's own (gVisor sandboxes under rootless Podman, Firecracker sockets of the account, WasmEdge modules, Spin applications) |
//! | `<scheme>:///system` | the host's, through its socket or its tools |
//! | `<scheme>://<host>` | another host's: Windows containers through the Docker Engine API (`<host>[:2375]`), every other one over ssh (`[<user>@]<host>`) |
//!
//! Options follow a `?`: `via=<podman|containerd|docker>` (the engine a
//! runtime runs under), `socket=`, `sockets=`, `namespace=`, `root=`,
//! `as=<sudo|doas|pfexec>`, `gateway=`, `system=`, `isolation=`, `tls=1`.
//! A container is `<engine-uri>/<name>`; an engine URI with options is
//! registered (`add engine`) so that its containers are found by its prefix.

use std::collections::BTreeMap;

/// The schemes this crate has a client for.
pub const SCHEMES: &[&str] = &["gvisor", "kata", "firecracker", "wasmedge", "spin", "shifter", "jail", "zone", "windows"];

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
    let options = query.split('&').filter(|kv| !kv.is_empty()).map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let (mode, host) = match place {
        "/user" => (Mode::User, String::new()),
        "/system" => (Mode::System, String::new()),
        h if !h.is_empty() && !h.contains('/') && !h.starts_with('-') => (Mode::Remote, h.to_string()),
        _ => return None,
    };
    Some(Conn { uri: uri.to_string(), scheme: scheme.to_string(), mode, host, options })
}

/// A container's URI split structurally into its engine's URI and the name
/// after it (`zone://sol1/web` → (`zone://sol1`, `web`)). A URI with options
/// is found by its registered prefix instead.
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
        let c = engine("gvisor:///user?via=podman").unwrap();
        assert_eq!((c.mode, c.option("via")), (Mode::User, Some("podman")));
        let c = engine("windows://win1:2376?tls=1").unwrap();
        assert_eq!((c.mode, c.host.as_str(), c.option("tls")), (Mode::Remote, "win1:2376", Some("1")));
        let c = engine("jail://root@bsd1").unwrap();
        assert_eq!((c.mode, c.host.as_str()), (Mode::Remote, "root@bsd1"));
        assert!(engine("zone:///system/").is_some());
        assert!(engine("zone:///elsewhere").is_none());
        assert!(engine("podman:///user").is_none(), "Podman's are its own crate's");
        assert!(engine("jail://").is_none() && engine("jail://-oProxyCommand=x").is_none());
    }

    #[test]
    fn a_container_lies_on_its_engine() {
        assert_eq!(split("zone://sol1/web"), Some(("zone://sol1".into(), "web".into())));
        assert_eq!(split("gvisor:///user/sb1"), Some(("gvisor:///user".into(), "sb1".into())));
        assert_eq!(split("spin:///user"), Some(("spin:///user".into(), String::new())));
        assert_eq!(split("kata:///nowhere/x"), None);
        assert_eq!(split("firecracker:///user?sockets=/a/vm1"), None, "options: by the registered prefix");
        assert!(is_name("docker:ubuntu:22.04") && is_name("vm-1/run") && !is_name("-rf") && !is_name("../x") && !is_name("a b"));
    }
}
