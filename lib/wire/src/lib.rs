//! # vcft-wire — the wire to an engine's API
//!
//! A container engine that is no local command is reached over a byte
//! stream: its unix socket, TCP, TLS (with a client certificate where the
//! engine asks one) or ssh. This crate opens that stream ([`Endpoint`],
//! [`Stream`]), speaks HTTP/1.1 over it ([`http`]: one request a
//! connection, the body read whole or streamed, and the upgrade that turns
//! the connection into a container's terminal) and a websocket ([`ws`]:
//! Proxmox's terminal).
//!
//! TLS and ssh are the system's own tools — `openssl s_client` and `ssh`,
//! each a child whose standard input and output are the stream: the
//! service account's keys, agents and known hosts apply, no secret is on a
//! command line (a key is named by its file), and vcft links no TLS
//! library of its own.

#![forbid(unsafe_code)]

pub mod http;
pub mod ws;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where an engine's API listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// a unix socket on this node
    Unix(PathBuf),
    /// plain TCP (a lab's 2375; never a production estate)
    Tcp { host: String, port: u16 },
    /// TLS; `cert` and `key` are the client's (mutual TLS), `ca` the engine's
    Tls { host: String, port: u16, ca: Option<PathBuf>, cert: Option<PathBuf>, key: Option<PathBuf>, insecure: bool },
    /// ssh to `dest` (`user@host`), where `dial` joins standard input and
    /// output to the engine's socket (`docker system dial-stdio`)
    Ssh { dest: String, port: Option<u16>, dial: String },
}

impl Endpoint {
    /// unix · tcp · tls · ssh
    pub fn transport(&self) -> &'static str {
        match self {
            Endpoint::Unix(_) => "unix",
            Endpoint::Tcp { .. } => "tcp",
            Endpoint::Tls { .. } => "tls",
            Endpoint::Ssh { .. } => "ssh",
        }
    }
    /// The endpoint as a person reads it (no secret is in it).
    pub fn address(&self) -> String {
        match self {
            Endpoint::Unix(p) => format!("unix://{}", p.display()),
            Endpoint::Tcp { host, port } => format!("tcp://{host}:{port}"),
            Endpoint::Tls { host, port, .. } => format!("https://{host}:{port}"),
            Endpoint::Ssh { dest, port, .. } => match port {
                Some(p) => format!("ssh://{dest}:{p}"),
                None => format!("ssh://{dest}"),
            },
        }
    }
    /// The `Host` header's value.
    pub fn host(&self) -> String {
        match self {
            Endpoint::Unix(_) | Endpoint::Ssh { .. } => "localhost".into(),
            Endpoint::Tcp { host, port } | Endpoint::Tls { host, port, .. } => format!("{host}:{port}"),
        }
    }

    /// Open a stream to the endpoint; `timeout` bounds the connect and,
    /// on a socket, every read until [`Stream::no_timeout`].
    pub fn dial(&self, timeout: Duration) -> Result<Stream, String> {
        match self {
            Endpoint::Unix(p) => {
                let s = std::os::unix::net::UnixStream::connect(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let _ = s.set_read_timeout(Some(timeout));
                let w = s.try_clone().map_err(|e| e.to_string())?;
                let k = s.try_clone().map_err(|e| e.to_string())?;
                Ok(Stream { r: Box::new(s), w: Box::new(w), kind: Closer(Some(Kind::Unix(k))), err: Arc::default() })
            }
            Endpoint::Tcp { host, port } => {
                use std::net::ToSocketAddrs;
                let addr = (host.as_str(), *port).to_socket_addrs().map_err(|e| format!("{host}:{port}: {e}"))?.next().ok_or_else(|| format!("{host}: no address"))?;
                let s = std::net::TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("{host}:{port}: {e}"))?;
                let _ = s.set_read_timeout(Some(timeout));
                let _ = s.set_nodelay(true);
                let w = s.try_clone().map_err(|e| e.to_string())?;
                let k = s.try_clone().map_err(|e| e.to_string())?;
                Ok(Stream { r: Box::new(s), w: Box::new(w), kind: Closer(Some(Kind::Tcp(k))), err: Arc::default() })
            }
            Endpoint::Tls { host, port, ca, cert, key, insecure } => {
                let mut c = Command::new("openssl");
                c.args(["s_client", "-quiet", "-connect", &format!("{host}:{port}")]);
                if host.parse::<std::net::IpAddr>().is_err() {
                    c.args(["-servername", host]);
                }
                if !insecure {
                    // the certificate must name the host — its address, where an address is given
                    let by = if host.parse::<std::net::IpAddr>().is_ok() { "-verify_ip" } else { "-verify_hostname" };
                    c.args(["-verify_return_error", by, host]);
                }
                if let Some(ca) = ca {
                    c.arg("-CAfile").arg(ca);
                }
                if let (Some(cert), Some(key)) = (cert, key) {
                    c.arg("-cert").arg(cert).arg("-key").arg(key);
                }
                child(c, "openssl")
            }
            Endpoint::Ssh { dest, port, dial } => {
                let mut c = Command::new("ssh");
                c.args(["-T", "-o", "BatchMode=yes", "-o", &format!("ConnectTimeout={}", timeout.as_secs().clamp(1, 60))]);
                if let Some(p) = port {
                    c.args(["-p", &p.to_string()]);
                }
                c.arg("--").arg(dest).arg(dial);
                child(c, "ssh")
            }
        }
    }
}

fn child(mut c: Command, what: &str) -> Result<Stream, String> {
    let mut ch = c.env("LC_ALL", "C").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{what}: {e}"))?;
    let (i, o, e) = (ch.stdin.take().ok_or("no stdin")?, ch.stdout.take().ok_or("no stdout")?, ch.stderr.take().ok_or("no stderr")?);
    // what the tool says is kept for the reason of a failure (its last lines)
    let err: Arc<Mutex<String>> = Arc::default();
    let keep = err.clone();
    std::thread::spawn(move || {
        let mut e = e;
        let mut buf = [0u8; 2048];
        while let Ok(n) = e.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut k) = keep.lock() {
                k.push_str(&String::from_utf8_lossy(&buf[..n]));
                if k.len() > 8192 {
                    let cut = k.len() - 4096;
                    let cut = (cut..k.len()).find(|i| k.is_char_boundary(*i)).unwrap_or(0);
                    k.drain(..cut);
                }
            }
        }
    });
    Ok(Stream { r: Box::new(o), w: Box::new(i), kind: Closer(Some(Kind::Child(ch))), err })
}

enum Kind {
    Unix(std::os::unix::net::UnixStream),
    Tcp(std::net::TcpStream),
    Child(Child),
}

/// An open stream to an engine.
pub struct Stream {
    pub r: Box<dyn Read + Send>,
    pub w: Box<dyn Write + Send>,
    kind: Closer,
    err: Arc<Mutex<String>>,
}

impl Stream {
    /// A terminal session reads for as long as it lasts.
    pub fn no_timeout(&self) {
        match &self.kind.0 {
            Some(Kind::Unix(s)) => {
                let _ = s.set_read_timeout(None);
            }
            Some(Kind::Tcp(s)) => {
                let _ = s.set_read_timeout(None);
            }
            _ => {}
        }
    }
    /// What the transport's tool said (ssh's or openssl's reason) joins a
    /// failure's reason: `with(e)` is the tool's own words where it said
    /// any, else `e`.
    pub fn reason(&self) -> impl Fn(String) -> String {
        let err = self.err.clone();
        move |e: String| {
            // the tool ends a moment after its stream: its last words follow
            std::thread::sleep(Duration::from_millis(80));
            let t = err.lock().map(|k| k.clone()).unwrap_or_default();
            let t: String = t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("depth=") && !l.starts_with("verify return:") && !l.starts_with("Can't use SSL_get_servername")).collect::<Vec<_>>().join("; ").chars().take(400).collect();
            if t.is_empty() {
                e
            } else {
                format!("{e} — {t}")
            }
        }
    }
    /// The reader, the writer and what ends the stream when dropped.
    pub fn split(self) -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Closer) {
        (self.r, self.w, self.kind)
    }
}

/// Ends the stream when dropped: the socket shut down, the tool ended.
pub struct Closer(Option<Kind>);

impl Closer {
    /// End the stream now (a reader blocked on it returns).
    pub fn close(&mut self) {
        match self.0.take() {
            Some(Kind::Unix(s)) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            Some(Kind::Tcp(s)) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            Some(Kind::Child(mut c)) => {
                let _ = c.kill();
                let _ = c.wait();
            }
            None => {}
        }
    }
}

impl Drop for Closer {
    fn drop(&mut self) {
        self.close();
    }
}
