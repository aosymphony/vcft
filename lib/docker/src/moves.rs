//! What a move between two engines asks of them (`migrate container`): an
//! object as the engine has it, made again on the other one, and the
//! archives — an image, a mount's content — from and into a file.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use vcft_wire::http::{self, Req, Resp};

use crate::{enc, err, Docker, ErrorKind, Result};

/// The longest an engine may be silent while it packs or unpacks an archive.
const ARCHIVE: Duration = Duration::from_secs(3600);

impl Docker {
    fn slow(&self) -> Docker {
        Docker { timeout: self.timeout.max(ARCHIVE), ..self.clone() }
    }

    /// A call answered with JSON (or with nothing: `null`).
    pub fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let mut r = Req::new(method, path);
        if let Some(b) = body {
            r = r.json(b.to_string());
        }
        let a = self.call(&r)?;
        self.answered(&format!("{method} {}", path.split('?').next().unwrap_or(path)), &a)?;
        Ok(serde_json::from_slice(&a.body).unwrap_or(Value::Null))
    }

    /// A status of success, and no error in the body: an engine that has
    /// begun to answer says a later failure there (`{"error": …}`).
    fn answered(&self, what: &str, a: &Resp) -> Result<()> {
        if !a.ok() {
            return Err(self.failed(what, a));
        }
        let text = a.text();
        match text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find_map(|v| v.get("error").and_then(Value::as_str).map(str::to_string)) {
            Some(e) => Err(err(ErrorKind::Failed, format!("{what}: {e}"))),
            None => Ok(()),
        }
    }

    /// Is it there? `path`: `/volumes/<name>`, `/networks/<name>`, `/images/<name>/json`.
    pub fn there(&self, path: &str) -> Result<Option<Value>> {
        match self.ask("GET", path, None) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The container as its engine has it, whole.
    pub fn inspect(&self, name: &str) -> Result<Value> {
        self.ask("GET", &format!("/containers/{}/json", enc(name)), None)
    }

    /// The answer's body into a file.
    fn into_file(&self, path: &str, to: &Path) -> Result<()> {
        let me = self.slow();
        let st = me.endpoint.dial(me.timeout).map_err(|e| me.unreached(e))?;
        let mut o = http::open(st, &me.endpoint.host(), &Req::new("GET", path)).map_err(|e| me.unreached(e))?;
        let what = format!("GET {}", path.split('?').next().unwrap_or(path));
        if !o.head.ok() {
            let mut b = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut o.body, 4096), &mut b);
            return Err(me.failed(&what, &Resp { head: o.head.clone(), body: b }));
        }
        let wrote = File::create(to).and_then(|mut f| std::io::copy(&mut o.body, &mut f).and_then(|_| f.sync_all()));
        wrote.map_err(|e| err(ErrorKind::Failed, format!("{what} into {}: {e}", to.display())))
    }

    fn from_file(&self, method: &str, path: &str, from: &Path) -> Result<()> {
        let me = self.slow();
        let what = format!("{method} {}", path.split('?').next().unwrap_or(path));
        let bad = |e: std::io::Error| err(ErrorKind::Failed, format!("{}: {e}", from.display()));
        let mut f = File::open(from).map_err(bad)?;
        let length = f.metadata().map_err(bad)?.len();
        let st = me.endpoint.dial(me.timeout).map_err(|e| me.unreached(e))?;
        let a = http::send(st, &me.endpoint.host(), &Req::new(method, path).header("Content-Type", "application/x-tar"), &mut f, length, 1 << 20).map_err(|e| me.unreached(e))?;
        me.answered(&what, &a)
    }

    /// An image with its name into a file, and from it.
    pub fn image_save(&self, name: &str, to: &Path) -> Result<()> {
        self.into_file(&format!("/images/{}/get", enc(name)), to)
    }
    pub fn image_load(&self, from: &Path) -> Result<()> {
        self.from_file("POST", "/images/load?quiet=true", from)
    }

    /// A directory of a container — a mount's content — into a file, and
    /// from it at the same place of another container. The container does
    /// not run meanwhile; owners and modes are the archive's.
    pub fn copy_out(&self, name: &str, dir: &str, to: &Path) -> Result<()> {
        self.into_file(&format!("/containers/{}/archive?path={}", enc(name), enc(dir.trim_end_matches('/'))), to)
    }
    pub fn copy_in(&self, name: &str, dir: &str, from: &Path) -> Result<()> {
        let parent = dir.trim_end_matches('/').rsplit_once('/').map(|(p, _)| p).filter(|p| !p.is_empty()).unwrap_or("/");
        self.from_file("PUT", &format!("/containers/{}/archive?path={}", enc(name), enc(parent)), from)
    }

    pub fn restart_policy(&self, name: &str, policy: &Value) -> Result<()> {
        self.ask("POST", &format!("/containers/{}/update", enc(name)), Some(&json!({ "RestartPolicy": policy }))).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixListener;
    use vcft_wire::Endpoint;

    /// An engine that answers each request in turn; what it was asked comes back.
    fn engine(answers: Vec<&'static str>) -> (Docker, std::thread::JoinHandle<Vec<(String, Vec<u8>)>>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s");
        let l = UnixListener::bind(&sock).unwrap();
        let h = std::thread::spawn(move || {
            answers
                .into_iter()
                .map(|a| {
                    let (c, _) = l.accept().unwrap();
                    let mut r = BufReader::new(c);
                    let (mut line, mut n) = (String::new(), 0);
                    r.read_line(&mut line).unwrap();
                    loop {
                        let mut h = String::new();
                        r.read_line(&mut h).unwrap();
                        if h.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                            n = v.trim().parse().unwrap();
                        }
                    }
                    let mut b = vec![0; n];
                    r.read_exact(&mut b).unwrap();
                    r.get_mut().write_all(a.as_bytes()).unwrap();
                    (line.trim().to_string(), b)
                })
                .collect()
        });
        (Docker::new(Endpoint::Unix(sock), Duration::from_secs(5)), h, dir)
    }

    // tests: migrate container
    #[test]
    fn a_mounts_content_goes_through_a_file_to_the_same_place() {
        let (d, h, dir) = engine(vec!["HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\ntar", "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"]);
        let f = dir.path().join("v.tar");
        d.copy_out("web", "/var/lib/db/", &f).unwrap();
        d.copy_in("web", "/var/lib/db", &f).unwrap();
        d.copy_in("web", "/data", &f).unwrap();
        let said = h.join().unwrap();
        assert_eq!(said[0].0, "GET /containers/web/archive?path=%2Fvar%2Flib%2Fdb HTTP/1.1");
        assert_eq!((said[1].0.as_str(), said[1].1.as_slice()), ("PUT /containers/web/archive?path=%2Fvar%2Flib HTTP/1.1", b"tar".as_slice()));
        assert!(said[2].0.starts_with("PUT /containers/web/archive?path=%2F "));
    }

    // tests: migrate container
    #[test]
    fn an_error_inside_a_good_answer_is_an_error() {
        let (d, h, dir) = engine(vec!["HTTP/1.1 200 OK\r\nContent-Length: 40\r\n\r\n{\"stream\":\"x\"}\n{\"error\":\"no space left\"}", "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n{}"]);
        let f = dir.path().join("i.tar");
        std::fs::write(&f, "image").unwrap();
        assert!(d.image_load(&f).unwrap_err().message.contains("no space left"));
        assert_eq!(d.there("/volumes/x").unwrap(), None);
        h.join().unwrap();
    }
}
