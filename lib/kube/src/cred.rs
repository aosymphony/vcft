//! THE CREDENTIALS of a cluster — a file of the platform's own in vcft's
//! platform store (`aoex vcft add platform --credentials`:
//! `$AO_HOME/config/vcft/credentials/<the URI, word characters>.env`),
//! mode 0600, `KEY=value` lines:
//!
//! | key | what |
//! |---|---|
//! | `TOKEN` | a bearer token (a service account's) |
//! | `TOKEN_FILE` | the file that holds the token (read at every call: a rotated token is followed) |
//! | `KUBECONFIG` | a kubeconfig: its server, CA, token or client certificate |
//! | `CONTEXT` | the kubeconfig's context (empty = its current one) |
//! | `CA_FILE` | the cluster's CA (PEM) |
//! | `CERT_FILE`, `KEY_FILE` | a client certificate and its key (PEM) |
//! | `URL` | the API's base URL when it is not `https://<host>:<port>` of the URI |
//! | `NAMESPACE` | the one namespace the credentials are for (a namespaced role); empty = the cluster |
//! | `INSECURE` | `true` = the certificate unchecked (a lab; never a production estate) |
//!
//! A value set directly wins over the kubeconfig's. Inline data of a
//! kubeconfig (`certificate-authority-data`, `client-certificate-data`,
//! `client-key-data`) is written to files of the call's own (a directory
//! 0700, files 0600, removed when the call ends): curl and openssl take
//! files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::{failed, ErrorKind, Platform, Result};

/// A platform's credentials (never printed: `Debug` names the keys only).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Cred {
    pub values: BTreeMap<String, String>,
    /// where they were read from
    pub file: PathBuf,
}

impl std::fmt::Debug for Cred {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cred({:?} from {})", self.values.keys().collect::<Vec<_>>(), self.file.display())
    }
}

/// The keys a credentials file may hold.
pub const KEYS: &[&str] = &["URL", "TOKEN", "TOKEN_FILE", "KUBECONFIG", "CONTEXT", "CA_FILE", "CERT_FILE", "KEY_FILE", "NAMESPACE", "INSECURE"];

impl Cred {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    /// A path value, relative to the credentials file's directory.
    fn path(&self, k: &str) -> Option<PathBuf> {
        let p = PathBuf::from(self.get(k)?);
        Some(if p.is_absolute() { p } else { self.file.parent().unwrap_or(Path::new(".")).join(p) })
    }
}

/// The file of a platform's credentials under a configuration directory:
/// `<host>_<port>.env` where it is there, else `<host>.env`.
pub fn cred_file(dir: &Path, p: &Platform) -> PathBuf {
    let port = p.authority.rsplit_once(':').map(|(_, x)| x).unwrap_or("");
    let with_port = dir.join(format!("{}_{port}.env", p.host));
    if with_port.exists() {
        return with_port;
    }
    dir.join(format!("{}.env", p.host))
}

/// `KEY=value` lines (`#` comments, blank lines, `export ` and quotes allowed).
pub fn parse_env(text: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for l in text.lines() {
        let l = l.trim();
        let l = l.strip_prefix("export ").unwrap_or(l);
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let v = v.trim();
            let v = if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) { &v[1..v.len() - 1] } else { v };
            m.insert(k.trim().to_string(), v.to_string());
        }
    }
    m
}

fn private(file: &Path, what: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(file).map_err(|e| failed(ErrorKind::Config, format!("{what} {}: {e}", file.display())))?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(failed(ErrorKind::Config, format!("{what} {} may be read by others (mode {:o}) — chmod 600 it", file.display(), meta.permissions().mode() & 0o777)));
    }
    Ok(())
}

/// Read a platform's credentials. A file others may read is refused.
pub fn read_cred(file: &Path) -> Result<Cred> {
    if !file.exists() {
        return Err(failed(ErrorKind::Config, format!("the platform has no credentials: {} is not there — `aoex vcft add platform --target <uri> --credentials <file>` stores them (TOKEN, TOKEN_FILE or KUBECONFIG, and CA_FILE; mode 0600)", file.display())));
    }
    private(file, "the platform's credentials")?;
    let text = std::fs::read_to_string(file).map_err(|e| failed(ErrorKind::Config, format!("{}: {e}", file.display())))?;
    Ok(Cred { values: parse_env(&text), file: file.to_path_buf() })
}

/// How TLS is done for a platform.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tls {
    pub ca: Option<PathBuf>,
    pub cert: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub insecure: bool,
}

/// A directory of the call's own, removed with it.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch> {
        use std::os::unix::fs::DirBuilderExt;
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let d = std::env::temp_dir().join(format!("vcft-kube-{}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&d).map_err(|e| failed(ErrorKind::Config, format!("{}: {e}", d.display())))?;
        Ok(Scratch(d))
    }
    fn put(&self, name: &str, data: &[u8]) -> Result<PathBuf> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let p = self.0.join(name);
        let mut f = std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&p).map_err(|e| failed(ErrorKind::Config, format!("{}: {e}", p.display())))?;
        f.write_all(data).map_err(|e| failed(ErrorKind::Config, format!("{}: {e}", p.display())))?;
        Ok(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How a platform is reached: its base URL, its token, its TLS.
pub struct Access {
    /// `https://host:port` (no trailing slash)
    pub base: String,
    token: Option<String>,
    token_file: Option<PathBuf>,
    pub tls: Tls,
    /// the one namespace the credentials are for
    pub namespace: Option<String>,
    /// token · token file · kubeconfig token · client certificate · none
    pub auth: &'static str,
    _scratch: Option<Scratch>,
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Access({} by {})", self.base, self.auth)
    }
}

impl Access {
    /// Without credentials (a test's stand-in, `kubectl proxy`).
    pub fn open(base: &str) -> Access {
        Access { base: base.trim_end_matches('/').to_string(), token: None, token_file: None, tls: Tls::default(), namespace: None, auth: "none", _scratch: None }
    }
    pub fn with_token(mut self, t: &str) -> Access {
        self.token = Some(t.to_string());
        self.auth = "token";
        self
    }
    pub fn in_namespace(mut self, ns: &str) -> Access {
        self.namespace = Some(ns.to_string());
        self
    }
    /// The bearer token now (a token file is read again at every call).
    pub fn token(&self) -> Result<Option<String>> {
        if let Some(f) = &self.token_file {
            let t = std::fs::read_to_string(f).map_err(|e| failed(ErrorKind::Config, format!("the token file {}: {e}", f.display())))?;
            return Ok(Some(t.trim().to_string()).filter(|t| !t.is_empty()));
        }
        Ok(self.token.clone())
    }
    /// The headers of a call (the token is in them).
    pub fn headers(&self) -> Result<Vec<(String, String)>> {
        Ok(self.token()?.map(|t| vec![("Authorization".to_string(), format!("Bearer {t}"))]).unwrap_or_default())
    }
}

fn yaml_str<'a>(v: &'a serde_yaml::Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty())
}

fn named<'a>(doc: &'a serde_yaml::Value, list: &str, name: &str, inner: &str) -> Option<&'a serde_yaml::Value> {
    doc.get(list)?.as_sequence()?.iter().find(|e| yaml_str(e, "name") == Some(name))?.get(inner)
}

/// What a kubeconfig says for one context.
#[derive(Default)]
struct FromKubeconfig {
    server: Option<String>,
    token: Option<String>,
    token_file: Option<PathBuf>,
    tls: Tls,
    scratch: Option<Scratch>,
}

fn kubeconfig(file: &Path, context: Option<&str>) -> Result<FromKubeconfig> {
    private(file, "the kubeconfig")?;
    let bad = |m: String| failed(ErrorKind::Config, format!("the kubeconfig {}: {m}", file.display()));
    let text = std::fs::read_to_string(file).map_err(|e| bad(e.to_string()))?;
    let doc: serde_yaml::Value = serde_yaml::from_str(&text).map_err(|e| bad(format!("does not parse: {e}")))?;
    let ctx_name = context.or_else(|| yaml_str(&doc, "current-context")).ok_or_else(|| bad("names no current-context (set CONTEXT)".into()))?;
    let ctx = named(&doc, "contexts", ctx_name, "context").ok_or_else(|| bad(format!("has no context `{ctx_name}`")))?;
    let cluster_name = yaml_str(ctx, "cluster").ok_or_else(|| bad(format!("context `{ctx_name}` names no cluster")))?;
    let cluster = named(&doc, "clusters", cluster_name, "cluster").ok_or_else(|| bad(format!("has no cluster `{cluster_name}`")))?;
    let user = yaml_str(ctx, "user").and_then(|u| named(&doc, "users", u, "user"));
    let dir = file.parent().unwrap_or(Path::new("."));
    let rel = |p: &str| if Path::new(p).is_absolute() { PathBuf::from(p) } else { dir.join(p) };
    let mut out = FromKubeconfig { server: yaml_str(cluster, "server").map(|s| s.trim_end_matches('/').to_string()), ..FromKubeconfig::default() };
    out.tls.insecure = cluster.get("insecure-skip-tls-verify").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut scratch: Option<Scratch> = None;
    let mut inline = |name: &str, data: &str| -> Result<PathBuf> {
        let bytes = crate::b64_decode(data).map_err(|e| bad(format!("{name}: {e}")))?;
        if scratch.is_none() {
            scratch = Some(Scratch::new()?);
        }
        scratch.as_ref().expect("made above").put(name, &bytes)
    };
    out.tls.ca = match (yaml_str(cluster, "certificate-authority"), yaml_str(cluster, "certificate-authority-data")) {
        (Some(f), _) => Some(rel(f)),
        (None, Some(d)) => Some(inline("ca.pem", d)?),
        _ => None,
    };
    if let Some(u) = user {
        out.token = yaml_str(u, "token").map(str::to_string);
        out.token_file = yaml_str(u, "tokenFile").map(rel);
        out.tls.cert = match (yaml_str(u, "client-certificate"), yaml_str(u, "client-certificate-data")) {
            (Some(f), _) => Some(rel(f)),
            (None, Some(d)) => Some(inline("cert.pem", d)?),
            _ => None,
        };
        out.tls.key = match (yaml_str(u, "client-key"), yaml_str(u, "client-key-data")) {
            (Some(f), _) => Some(rel(f)),
            (None, Some(d)) => Some(inline("key.pem", d)?),
            _ => None,
        };
        if u.get("exec").is_some() && out.token.is_none() && out.token_file.is_none() && out.tls.cert.is_none() {
            return Err(bad("its user logs in through an exec plugin — vcft runs none; give a service account's TOKEN".into()));
        }
    }
    out.scratch = scratch;
    Ok(out)
}

/// How a platform is reached with its credentials.
pub fn access(p: &Platform, c: &Cred) -> Result<Access> {
    let k = match c.path("KUBECONFIG") {
        Some(f) => kubeconfig(&f, c.get("CONTEXT"))?,
        None => FromKubeconfig::default(),
    };
    let base = c.get("URL").map(|u| u.trim_end_matches('/').to_string()).or(k.server).unwrap_or_else(|| format!("https://{}", p.authority));
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        return Err(failed(ErrorKind::Config, format!("{}: URL `{base}` is no http(s) URL", c.file.display())));
    }
    let tls = Tls {
        ca: c.path("CA_FILE").or(k.tls.ca),
        cert: c.path("CERT_FILE").or(k.tls.cert),
        key: c.path("KEY_FILE").or(k.tls.key),
        insecure: matches!(c.get("INSECURE"), Some("true" | "yes" | "1")) || (c.get("INSECURE").is_none() && k.tls.insecure),
    };
    for (what, f) in [("CA", &tls.ca), ("client certificate", &tls.cert), ("client key", &tls.key)] {
        if let Some(f) = f {
            if !f.is_file() {
                return Err(failed(ErrorKind::Config, format!("{}: the {what} file {} is not there", c.file.display(), f.display())));
            }
        }
    }
    let (token, token_file, auth) = match (c.get("TOKEN"), c.path("TOKEN_FILE")) {
        (Some(t), _) => (Some(t.to_string()), None, "token"),
        (None, Some(f)) => (None, Some(f), "token file"),
        (None, None) if k.token.is_some() || k.token_file.is_some() => (k.token, k.token_file, "kubeconfig token"),
        (None, None) if tls.cert.is_some() && tls.key.is_some() => (None, None, "client certificate"),
        (None, None) => return Err(failed(ErrorKind::Config, format!("{} names no credentials — TOKEN, TOKEN_FILE, or a KUBECONFIG with a token or a client certificate", c.file.display()))),
    };
    if let Some(f) = &token_file {
        private(f, "the token file")?;
    }
    Ok(Access { base, token, token_file, tls, namespace: c.get("NAMESPACE").map(str::to_string), auth, _scratch: k.scratch })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn write(p: &Path, text: &str, mode: u32) {
        std::fs::write(p, text).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn plat() -> Platform {
        crate::platform_of("kubernetes://api.k8s").unwrap()
    }

    #[test]
    fn a_token_and_a_ca_reach_the_platform_of_the_uri() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ca.pem"), "PEM", 0o600);
        let f = d.path().join("api.k8s.env");
        write(&f, "# the cluster\nTOKEN=\"abc.def\"\nCA_FILE=ca.pem\nNAMESPACE=shop\n", 0o600);
        assert_eq!(cred_file(d.path(), &plat()), f);
        let c = read_cred(&f).unwrap();
        assert!(!format!("{c:?}").contains("abc.def"), "a token is never printed");
        let a = access(&plat(), &c).unwrap();
        assert_eq!((a.base.as_str(), a.auth, a.namespace.as_deref()), ("https://api.k8s:6443", "token", Some("shop")));
        assert_eq!(a.tls.ca.as_deref(), Some(d.path().join("ca.pem").as_path()), "a relative file lies beside the credentials");
        assert_eq!(a.headers().unwrap(), vec![("Authorization".to_string(), "Bearer abc.def".to_string())]);
        assert!(!format!("{a:?}").contains("abc.def"));
        // the file with the port wins where it is there
        write(&d.path().join("api.k8s_6443.env"), "TOKEN=x\n", 0o600);
        assert_eq!(cred_file(d.path(), &plat()), d.path().join("api.k8s_6443.env"));
    }

    #[test]
    fn credentials_others_may_read_are_refused_and_absent_ones_say_what_to_write() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("api.k8s.env");
        let e = read_cred(&f).unwrap_err();
        assert!(e.kind == ErrorKind::Config && e.message.contains("TOKEN") && e.message.contains("0600"), "{e}");
        write(&f, "TOKEN=x\n", 0o644);
        assert!(read_cred(&f).unwrap_err().message.contains("chmod 600"));
        write(&f, "CA_FILE=/nonexistent/ca.pem\nTOKEN=x\n", 0o600);
        assert!(access(&plat(), &read_cred(&f).unwrap()).unwrap_err().message.contains("is not there"));
        write(&f, "URL=https://k\n", 0o600);
        assert!(access(&plat(), &read_cred(&f).unwrap()).unwrap_err().message.contains("names no credentials"));
    }

    #[test]
    fn a_token_file_is_read_at_every_call() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("token"), "one\n", 0o600);
        let f = d.path().join("api.k8s.env");
        write(&f, "TOKEN_FILE=token\nINSECURE=true\nURL=https://127.0.0.1:16443/\n", 0o600);
        let a = access(&plat(), &read_cred(&f).unwrap()).unwrap();
        assert_eq!((a.base.as_str(), a.auth, a.tls.insecure), ("https://127.0.0.1:16443", "token file", true));
        assert_eq!(a.token().unwrap().as_deref(), Some("one"));
        write(&d.path().join("token"), "two\n", 0o600);
        assert_eq!(a.token().unwrap().as_deref(), Some("two"), "a rotated token is followed");
    }

    #[test]
    fn a_kubeconfig_gives_the_server_the_ca_and_the_client_certificate() {
        let d = tempfile::tempdir().unwrap();
        let kc = d.path().join("kubeconfig");
        let b = |s: &str| crate::b64_encode(s.as_bytes());
        write(
            &kc,
            &format!(
                "apiVersion: v1\nkind: Config\ncurrent-context: kind-a\nclusters:\n- name: kind-a\n  cluster:\n    server: https://127.0.0.1:41839\n    certificate-authority-data: {}\n- name: b\n  cluster:\n    server: https://b:6443\n    insecure-skip-tls-verify: true\ncontexts:\n- name: kind-a\n  context: {{cluster: kind-a, user: admin}}\n- name: b\n  context: {{cluster: b, user: sa}}\nusers:\n- name: admin\n  user:\n    client-certificate-data: {}\n    client-key-data: {}\n- name: sa\n  user:\n    token: tok-b\n",
                b("CA PEM"),
                b("CERT PEM"),
                b("KEY PEM")
            ),
            0o600,
        );
        let f = d.path().join("api.k8s.env");
        write(&f, "KUBECONFIG=kubeconfig\n", 0o600);
        let a = access(&plat(), &read_cred(&f).unwrap()).unwrap();
        assert_eq!((a.base.as_str(), a.auth), ("https://127.0.0.1:41839", "client certificate"));
        let (ca, cert, key) = (a.tls.ca.clone().unwrap(), a.tls.cert.clone().unwrap(), a.tls.key.clone().unwrap());
        assert_eq!((std::fs::read_to_string(&ca).unwrap().as_str(), std::fs::read_to_string(&cert).unwrap().as_str(), std::fs::read_to_string(&key).unwrap().as_str()), ("CA PEM", "CERT PEM", "KEY PEM"));
        assert_eq!(std::fs::metadata(&key).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(a.headers().unwrap().is_empty());
        drop(a);
        assert!(!key.exists(), "the inline data's files go with the call");
        // another context: its token, its unchecked certificate
        write(&f, "KUBECONFIG=kubeconfig\nCONTEXT=b\n", 0o600);
        let a = access(&plat(), &read_cred(&f).unwrap()).unwrap();
        assert_eq!((a.base.as_str(), a.auth, a.tls.insecure, a.token().unwrap().as_deref()), ("https://b:6443", "kubeconfig token", true, Some("tok-b")));
        // a kubeconfig others may read is refused; an unknown context says so
        write(&f, "KUBECONFIG=kubeconfig\nCONTEXT=zzz\n", 0o600);
        assert!(access(&plat(), &read_cred(&f).unwrap()).unwrap_err().message.contains("no context `zzz`"));
        std::fs::set_permissions(&kc, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(access(&plat(), &read_cred(&f).unwrap()).unwrap_err().message.contains("chmod 600"));
    }
}
