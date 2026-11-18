//! csmg's endpoint URIs of Podman engines and of the objects on them.
//!
//! | URI | the engine |
//! |---|---|
//! | `podman:///user` | the caller's own Podman (rootless for a person's account) |
//! | `podman:///system` | the host's rootful Podman, through its socket |
//! | `podman://<host>` | a remote host's rootful Podman over ssh |
//! | `podman://<host>?url=<connection-url>` | a remote Podman by its connection URL |
//! | `podman+ssh://<user>@<host>/<socket path>` | the same, the socket in the URI |
//!
//! An object is `<engine-uri>/<name>` (a container), `<engine-uri>/pod/<name>`,
//! `<engine-uri>/volume/<name>`, `<engine-uri>/network/<name>`,
//! `<engine-uri>/image/<reference>`, `<engine-uri>/stack/<name>`; a bare
//! name is the object on the default engine.

/// How an engine is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// the caller's own Podman
    User,
    /// the host's rootful Podman through its socket
    System,
    /// another host's Podman over ssh
    Remote,
}

/// An engine's URI and podman's connection arguments for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineUri {
    pub uri: String,
    pub mode: Mode,
    /// the arguments before podman's command (`--remote --url …`; none for
    /// the caller's own)
    pub conn: Vec<String>,
    /// the host (empty for this one)
    pub host: String,
}

/// The rootful socket's URL.
pub const SYSTEM_SOCKET: &str = "unix:///run/podman/podman.sock";

/// Is the calling process root?
pub fn is_root() -> bool {
    std::env::var("USER").map(|u| u == "root").unwrap_or(false) || std::fs::read_to_string("/proc/self/status").map(|s| s.lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some("0"))).unwrap_or(false)
}

fn remote(url: String) -> Vec<String> {
    vec!["--remote".into(), "--url".into(), url]
}

/// An engine URI read (`None`: not a Podman engine's URI).
pub fn engine(uri: &str) -> Option<EngineUri> {
    let uri = uri.trim().trim_end_matches('/');
    if let Some(rest) = uri.strip_prefix("podman+ssh://") {
        let (auth, path) = rest.split_once('/')?;
        if auth.is_empty() || path.is_empty() {
            return None;
        }
        let host = auth.rsplit('@').next().unwrap_or(auth).to_string();
        return Some(EngineUri { uri: uri.to_string(), mode: Mode::Remote, conn: remote(format!("ssh://{auth}/{path}")), host });
    }
    let rest = uri.strip_prefix("podman://")?;
    match rest {
        "/user" => Some(EngineUri { uri: uri.to_string(), mode: Mode::User, conn: vec![], host: String::new() }),
        "/system" => Some(EngineUri { uri: uri.to_string(), mode: Mode::System, conn: if is_root() { vec![] } else { remote(SYSTEM_SOCKET.into()) }, host: String::new() }),
        _ if rest.starts_with('/') || rest.is_empty() => None,
        _ => {
            let (host, query) = rest.split_once('?').unwrap_or((rest, ""));
            if host.is_empty() || host.contains('/') {
                return None;
            }
            let url = query.split('&').find_map(|kv| kv.strip_prefix("url=")).map(str::to_string);
            let url = url.unwrap_or_else(|| format!("ssh://{host}/run/podman/podman.sock"));
            Some(EngineUri { uri: uri.to_string(), mode: Mode::Remote, conn: remote(url), host: host.rsplit('@').next().unwrap_or(host).to_string() })
        }
    }
}

/// An object's URI split structurally into its engine's URI and the path
/// after it (`podman:///user/pod/web` → (`podman:///user`, `pod/web`)).
/// A remote engine with `?url=` is found by its registered URI instead
/// (the caller's registry knows the prefix).
pub fn split(target: &str) -> Option<(String, String)> {
    let t = target.trim();
    if let Some(rest) = t.strip_prefix("podman:///") {
        let (seg, path) = rest.split_once('/').unwrap_or((rest, ""));
        if seg == "user" || seg == "system" {
            return Some((format!("podman:///{seg}"), path.trim_matches('/').to_string()));
        }
        return None;
    }
    if let Some(rest) = t.strip_prefix("podman://") {
        if rest.contains('?') {
            return None;
        }
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        if host.is_empty() {
            return None;
        }
        return Some((format!("podman://{host}"), path.trim_matches('/').to_string()));
    }
    None
}

/// The kind of object a path after the engine names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obj {
    Container(String),
    Pod(String),
    Volume(String),
    Network(String),
    Image(String),
    Stack(String),
    /// the engine itself (an empty path)
    Engine,
}

impl Obj {
    pub fn kind(&self) -> &'static str {
        match self {
            Obj::Container(_) => "container",
            Obj::Pod(_) => "pod",
            Obj::Volume(_) => "volume",
            Obj::Network(_) => "network",
            Obj::Image(_) => "image",
            Obj::Stack(_) => "stack",
            Obj::Engine => "engine",
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Obj::Container(n) | Obj::Pod(n) | Obj::Volume(n) | Obj::Network(n) | Obj::Image(n) | Obj::Stack(n) => n,
            Obj::Engine => "",
        }
    }
}

/// The object a path names.
pub fn object(path: &str) -> Obj {
    let p = path.trim_matches('/');
    if p.is_empty() {
        return Obj::Engine;
    }
    match p.split_once('/') {
        Some(("pod", n)) => Obj::Pod(n.to_string()),
        Some(("volume", n)) => Obj::Volume(n.to_string()),
        Some(("network", n)) => Obj::Network(n.to_string()),
        Some(("image", n)) => Obj::Image(n.to_string()),
        Some(("stack", n)) => Obj::Stack(n.to_string()),
        _ => Obj::Container(p.to_string()),
    }
}

/// The URI of an object of `kind` named `name` on `engine`.
pub fn object_uri(engine: &str, kind: &str, name: &str) -> String {
    match kind {
        "container" => format!("{engine}/{name}"),
        _ => format!("{engine}/{kind}/{name}"),
    }
}

/// A container, pod, volume or network name Podman takes:
/// `[a-zA-Z0-9][a-zA-Z0-9_.-]*`.
pub fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphanumeric()) && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.' || x == '-')
}

/// An image reference Podman takes (registry/repository:tag@digest, an
/// id): no space, no shell metacharacter, not a flag.
pub fn is_reference(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:@+".contains(c))
}

/// A reference read: (repository with its registry, tag, digest).
/// `ubuntu` → (`docker.io/library/ubuntu`, `latest`, ""), `oci://` and
/// `docker://` taken off.
pub fn reference(s: &str) -> (String, String, String) {
    let s = s.trim().trim_start_matches("oci://").trim_start_matches("docker://");
    let (name, digest) = s.split_once('@').unwrap_or((s, ""));
    // a tag is after the last ':' that is after the last '/'
    let slash = name.rfind('/').map(|i| i + 1).unwrap_or(0);
    let (repo, tag) = match name[slash..].rfind(':') {
        Some(i) => (&name[..slash + i], &name[slash + i + 1..]),
        None => (name, ""),
    };
    let first = repo.split('/').next().unwrap_or("");
    let has_registry = repo.contains('/') && (first.contains('.') || first.contains(':') || first == "localhost");
    let repo = if has_registry {
        repo.to_string()
    } else if repo.contains('/') {
        format!("docker.io/{repo}")
    } else {
        format!("docker.io/library/{repo}")
    };
    let tag = if tag.is_empty() && digest.is_empty() { "latest".to_string() } else { tag.to_string() };
    (repo, tag, digest.to_string())
}

/// The full reference (`docker.io/library/ubuntu:24.04`, with `@digest` when given).
pub fn full_reference(s: &str) -> String {
    let (repo, tag, digest) = reference(s);
    let mut out = repo;
    if !tag.is_empty() {
        out.push(':');
        out.push_str(&tag);
    }
    if !digest.is_empty() {
        out.push('@');
        out.push_str(&digest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_by_their_uri() {
        let u = engine("podman:///user").unwrap();
        assert_eq!((u.mode, u.conn.len()), (Mode::User, 0));
        let s = engine("podman:///system").unwrap();
        assert_eq!(s.mode, Mode::System);
        let r = engine("podman://h1").unwrap();
        assert_eq!((r.mode, r.conn.clone(), r.host.as_str()), (Mode::Remote, vec!["--remote".to_string(), "--url".into(), "ssh://h1/run/podman/podman.sock".into()], "h1"));
        let q = engine("podman://h1?url=ssh://app@h1/run/user/1001/podman/podman.sock").unwrap();
        assert_eq!(q.conn[2], "ssh://app@h1/run/user/1001/podman/podman.sock");
        let x = engine("podman+ssh://app@h2/run/user/1001/podman/podman.sock").unwrap();
        assert_eq!((x.conn[2].as_str(), x.host.as_str()), ("ssh://app@h2/run/user/1001/podman/podman.sock", "h2"));
        assert!(engine("podman:///other").is_none());
        assert!(engine("docker://h1").is_none());
        assert!(engine("podman://").is_none());
    }

    #[test]
    fn objects_lie_on_their_engine() {
        assert_eq!(split("podman:///user/web"), Some(("podman:///user".into(), "web".into())));
        assert_eq!(split("podman:///user/pod/p1"), Some(("podman:///user".into(), "pod/p1".into())));
        assert_eq!(split("podman://h1/volume/data"), Some(("podman://h1".into(), "volume/data".into())));
        assert_eq!(split("podman:///user"), Some(("podman:///user".into(), "".into())));
        assert_eq!(split("podman://h1?url=ssh://x/y/web"), None, "a connection URL is found by its registered prefix");
        assert_eq!(object("web"), Obj::Container("web".into()));
        assert_eq!(object("pod/p1"), Obj::Pod("p1".into()));
        assert_eq!(object("image/docker.io/library/ubuntu:24.04"), Obj::Image("docker.io/library/ubuntu:24.04".into()));
        assert_eq!(object(""), Obj::Engine);
        assert_eq!(object_uri("podman:///user", "volume", "data"), "podman:///user/volume/data");
        assert_eq!(object_uri("podman:///user", "container", "web"), "podman:///user/web");
    }

    #[test]
    fn names_and_references() {
        assert!(is_name("ao-example-ctr") && is_name("web.1") && !is_name("-x") && !is_name("a b") && !is_name(""));
        assert!(is_reference("docker.io/library/ubuntu:24.04") && is_reference("sha256:abc") && !is_reference("a;b") && !is_reference("--rm"));
        assert_eq!(reference("ubuntu"), ("docker.io/library/ubuntu".into(), "latest".into(), "".into()));
        assert_eq!(reference("ubuntu:24.04"), ("docker.io/library/ubuntu".into(), "24.04".into(), "".into()));
        assert_eq!(reference("oci://quay.io/rockylinux/rockylinux:9"), ("quay.io/rockylinux/rockylinux".into(), "9".into(), "".into()));
        assert_eq!(reference("localhost:5000/team/web@sha256:ab"), ("localhost:5000/team/web".into(), "".into(), "sha256:ab".into()));
        assert_eq!(reference("bitnami/redis:7"), ("docker.io/bitnami/redis".into(), "7".into(), "".into()));
        assert_eq!(full_reference("ubuntu:24.04"), "docker.io/library/ubuntu:24.04");
        assert_eq!(full_reference("alpine@sha256:ab"), "docker.io/library/alpine@sha256:ab");
    }
}
