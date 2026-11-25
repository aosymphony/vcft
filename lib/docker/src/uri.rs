//! The URIs of Docker engines and their containers, and the endpoint an
//! engine is reached at.

use std::collections::BTreeMap;
use std::path::PathBuf;

use vcft_wire::Endpoint;

pub const FORM: &str = "docker:///system, docker:///user, docker://<host>[:2376], docker+ssh://[<user>@]<host>[:<port>]";

/// An engine URI split from what follows it: (`docker:///user`, `web`).
pub fn split(uri: &str) -> Option<(String, String)> {
    let (scheme, rest) = uri.trim().split_once("://")?;
    if scheme != "docker" && scheme != "docker+ssh" {
        return None;
    }
    let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
    if auth.is_empty() {
        // docker:///<mode>[/<object>]
        let (mode, obj) = path.split_once('/').unwrap_or((path, ""));
        if scheme != "docker" || !matches!(mode, "user" | "system") {
            return None;
        }
        return Some((format!("docker:///{mode}"), obj.trim_matches('/').to_string()));
    }
    if auth.chars().any(|c| c.is_whitespace() || c.is_control() || c == '?' || c == '#') {
        return None;
    }
    Some((format!("{scheme}://{auth}"), path.trim_matches('/').to_string()))
}

/// Is this an engine's URI (nothing after the engine)?
pub fn is_engine(uri: &str) -> bool {
    split(uri).is_some_and(|(_, p)| p.is_empty())
}

fn host_port(auth: &str, default: u16) -> Result<(String, u16), String> {
    match auth.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') && !h.is_empty() => p.parse::<u16>().map(|p| (h.to_string(), p)).map_err(|_| format!("`{p}` is no port")),
        _ => Ok((auth.to_string(), default)),
    }
}

/// The endpoint of an engine: the one its credentials' `URL` names, else
/// the one its URI implies. `runtime_dir` is the caller's
/// `$XDG_RUNTIME_DIR` (a rootless engine's socket).
pub fn endpoint(engine_uri: &str, cred: &BTreeMap<String, String>, runtime_dir: Option<&str>) -> Result<Endpoint, String> {
    let get = |k: &str| cred.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
    let file = |k: &str| get(k).map(PathBuf::from);
    let insecure = matches!(get("INSECURE"), Some("true" | "yes" | "1"));
    let dial = get("SSH_DIAL").unwrap_or("docker system dial-stdio").to_string();
    let tls = |host: String, port: u16| -> Result<Endpoint, String> {
        let (cert, key) = (file("CERT_FILE"), file("KEY_FILE"));
        if cert.is_some() != key.is_some() {
            return Err("`CERT_FILE` and `KEY_FILE` go together (the client's certificate and its key)".into());
        }
        Ok(Endpoint::Tls { host, port, ca: file("CA_FILE"), cert, key, insecure })
    };
    let ssh = |auth: &str| -> Result<Endpoint, String> {
        let (dest, port) = match auth.rsplit_once(':') {
            Some((d, p)) => (d.to_string(), Some(p.parse::<u16>().map_err(|_| format!("`{p}` is no port"))?)),
            None => (auth.to_string(), None),
        };
        if dest.is_empty() || dest.starts_with('-') {
            return Err("ssh needs a host".into());
        }
        Ok(Endpoint::Ssh { dest, port, dial: dial.clone() })
    };
    if let Some(url) = get("URL") {
        let (scheme, rest) = url.split_once("://").ok_or_else(|| format!("`URL` {url} is no URL (unix:///path, tcp://host:2375, https://host:2376, ssh://user@host)"))?;
        let rest = rest.trim_end_matches('/');
        return match scheme {
            "unix" if rest.starts_with('/') => Ok(Endpoint::Unix(PathBuf::from(rest))),
            "unix" => Err("`URL` unix:// names an absolute socket path".into()),
            "tcp" | "http" => host_port(rest, 2375).map(|(host, port)| Endpoint::Tcp { host, port }),
            "https" | "tcp+tls" => host_port(rest, 2376).and_then(|(h, p)| tls(h, p)),
            "ssh" => ssh(rest),
            o => Err(format!("`URL` scheme {o} is none of unix, tcp, https, ssh")),
        };
    }
    let (engine, _) = split(engine_uri).ok_or_else(|| format!("`{engine_uri}` is no Docker engine ({FORM})"))?;
    let (scheme, auth) = engine.split_once("://").unwrap_or(("", ""));
    match (scheme, auth) {
        ("docker", "/system") => Ok(Endpoint::Unix("/var/run/docker.sock".into())),
        ("docker", "/user") => runtime_dir.filter(|d| !d.is_empty()).map(|d| Endpoint::Unix(PathBuf::from(d).join("docker.sock"))).ok_or_else(|| "no XDG_RUNTIME_DIR: a rootless engine's socket is named by the credentials' URL (unix:///run/user/<uid>/docker.sock)".into()),
        ("docker+ssh", a) => ssh(a),
        (_, a) => host_port(a.rsplit('@').next().unwrap_or(a), 2376).and_then(|(h, p)| tls(h, p)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn an_engine_and_its_container_are_told_apart() {
        assert_eq!(split("docker:///user/web"), Some(("docker:///user".into(), "web".into())));
        assert_eq!(split("docker:///system"), Some(("docker:///system".into(), String::new())));
        assert_eq!(split("docker://h1:2376/web"), Some(("docker://h1:2376".into(), "web".into())));
        assert_eq!(split("docker+ssh://app@h1/image/nginx:1"), Some(("docker+ssh://app@h1".into(), "image/nginx:1".into())));
        assert_eq!(split("docker:///nosuchmode/web"), None);
        assert_eq!(split("podman:///user/web"), None);
        assert!(is_engine("docker://h1") && !is_engine("docker://h1/web"));
    }

    #[test]
    fn the_endpoint_is_the_credentials_url_else_the_uris() {
        let none = BTreeMap::new();
        assert_eq!(endpoint("docker:///system", &none, None), Ok(Endpoint::Unix("/var/run/docker.sock".into())));
        assert_eq!(endpoint("docker:///user", &none, Some("/run/user/1000")), Ok(Endpoint::Unix("/run/user/1000/docker.sock".into())));
        assert!(endpoint("docker:///user", &none, None).is_err());
        assert_eq!(endpoint("docker://h1", &none, None), Ok(Endpoint::Tls { host: "h1".into(), port: 2376, ca: None, cert: None, key: None, insecure: false }));
        assert_eq!(endpoint("docker+ssh://app@h1:2222", &none, None), Ok(Endpoint::Ssh { dest: "app@h1".into(), port: Some(2222), dial: "docker system dial-stdio".into() }));
        // the credentials' URL goes first; the TLS files are the client's
        let c = cred(&[("URL", "https://10.0.0.5:2376"), ("CA_FILE", "/c/ca.pem"), ("CERT_FILE", "/c/cert.pem"), ("KEY_FILE", "/c/key.pem")]);
        assert_eq!(endpoint("docker://lab", &c, None), Ok(Endpoint::Tls { host: "10.0.0.5".into(), port: 2376, ca: Some("/c/ca.pem".into()), cert: Some("/c/cert.pem".into()), key: Some("/c/key.pem".into()), insecure: false }));
        assert_eq!(endpoint("docker://lab", &cred(&[("URL", "unix:///run/x.sock")]), None), Ok(Endpoint::Unix("/run/x.sock".into())));
        assert_eq!(endpoint("docker://lab", &cred(&[("URL", "tcp://127.0.0.1:2375")]), None), Ok(Endpoint::Tcp { host: "127.0.0.1".into(), port: 2375 }));
        assert_eq!(endpoint("docker://lab", &cred(&[("URL", "ssh://app@h2"), ("SSH_DIAL", "podman system dial-stdio")]), None), Ok(Endpoint::Ssh { dest: "app@h2".into(), port: None, dial: "podman system dial-stdio".into() }));
        assert!(endpoint("docker://lab", &cred(&[("URL", "https://h"), ("CERT_FILE", "/c/cert.pem")]), None).unwrap_err().contains("KEY_FILE"));
        assert!(endpoint("docker://lab", &cred(&[("URL", "ftp://h")]), None).is_err());
        assert!(endpoint("docker://lab", &cred(&[("URL", "ssh://-oProxyCommand=x")]), None).is_err());
    }
}
