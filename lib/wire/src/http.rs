//! HTTP/1.1 over a [`Stream`]: one request a connection (`Connection:
//! close`), the answer's body read whole ([`call`]) or handed on as a
//! reader ([`open`]: a followed log), and the upgrade that turns the
//! connection into a raw stream both ways ([`upgrade`]: a container's
//! terminal).

use std::io::{BufRead, BufReader, Read, Write};

use crate::Stream;

/// One request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Req {
    pub method: String,
    /// the path with its query
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

impl Req {
    pub fn new(method: &str, path: impl Into<String>) -> Req {
        Req { method: method.into(), path: path.into(), ..Req::default() }
    }
    pub fn header(mut self, k: &str, v: &str) -> Req {
        self.headers.push((k.into(), v.into()));
        self
    }
    pub fn json(mut self, body: String) -> Req {
        self.headers.push(("Content-Type".into(), "application/json".into()));
        self.body = Some(body.into_bytes());
        self
    }
    /// The request's bytes.
    pub fn bytes(&self, host: &str, upgrade: Option<&str>) -> Vec<u8> {
        let body = self.body.as_deref().unwrap_or(&[]);
        let mut b = self.head(host, upgrade, (self.body.is_some() || self.method == "POST" || self.method == "PUT").then_some(body.len() as u64));
        b.extend_from_slice(body);
        b
    }
    fn head(&self, host: &str, upgrade: Option<&str>, length: Option<u64>) -> Vec<u8> {
        let mut t = format!("{} {} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: aoex-vcft\r\n", self.method, self.path);
        match upgrade {
            Some(u) => t.push_str(&format!("Connection: Upgrade\r\nUpgrade: {u}\r\n")),
            None => t.push_str("Connection: close\r\n"),
        }
        for (k, v) in &self.headers {
            t.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(n) = length {
            t.push_str(&format!("Content-Length: {n}\r\n"));
        }
        t.push_str("\r\n");
        t.into_bytes()
    }
}

/// The head of an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A whole answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resp {
    pub head: Head,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn ok(&self) -> bool {
        self.head.ok()
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Read an answer's head (1xx answers but 101 are passed over).
pub fn read_head(r: &mut impl BufRead) -> Result<Head, String> {
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).map_err(|e| format!("no answer: {e}"))?;
        if n == 0 {
            return Err("the connection closed before an answer".into());
        }
        let l = line.trim_end();
        if !l.starts_with("HTTP/") {
            return Err(format!("no HTTP answer: {}", l.chars().take(120).collect::<String>()));
        }
        let status: u16 = l.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| format!("no status in `{l}`"))?;
        let mut headers = Vec::new();
        loop {
            let mut h = String::new();
            let n = r.read_line(&mut h).map_err(|e| format!("the answer's head: {e}"))?;
            let h = h.trim_end();
            if n == 0 || h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        if (100..200).contains(&status) && status != 101 {
            continue;
        }
        return Ok(Head { status, headers });
    }
}

/// An answer's body as it comes: chunked, of a known length, or until the
/// connection closes.
pub struct Body<R: BufRead> {
    r: R,
    mode: Mode,
}

enum Mode {
    /// bytes left in the current chunk; `None` before the next chunk's size
    Chunked(Option<u64>),
    Length(u64),
    ToEnd,
    Done,
}

impl<R: BufRead> Body<R> {
    pub fn of(head: &Head, method: &str, r: R) -> Body<R> {
        let mode = if method == "HEAD" || head.status == 204 || head.status == 304 {
            Mode::Done
        } else if head.get("Transfer-Encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
            Mode::Chunked(None)
        } else if let Some(n) = head.get("Content-Length").and_then(|v| v.parse().ok()) {
            Mode::Length(n)
        } else {
            Mode::ToEnd
        };
        Body { r, mode }
    }
}

impl<R: BufRead> Read for Body<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            match &mut self.mode {
                Mode::Done => return Ok(0),
                Mode::ToEnd => return self.r.read(buf),
                Mode::Length(0) => self.mode = Mode::Done,
                Mode::Length(left) => {
                    let want = buf.len().min(*left as usize);
                    let n = self.r.read(&mut buf[..want])?;
                    *left -= n as u64;
                    if n == 0 {
                        self.mode = Mode::Done;
                    }
                    return Ok(n);
                }
                Mode::Chunked(None) => {
                    let mut line = String::new();
                    if self.r.read_line(&mut line)? == 0 {
                        self.mode = Mode::Done;
                        continue;
                    }
                    let l = line.trim();
                    if l.is_empty() {
                        continue; // the CRLF after a chunk
                    }
                    let size = u64::from_str_radix(l.split(';').next().unwrap_or("").trim(), 16).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "a chunk without its size"))?;
                    self.mode = if size == 0 { Mode::Done } else { Mode::Chunked(Some(size)) };
                }
                Mode::Chunked(Some(left)) => {
                    let want = buf.len().min(*left as usize);
                    let n = self.r.read(&mut buf[..want])?;
                    *left -= n as u64;
                    if n == 0 {
                        self.mode = Mode::Done;
                    } else if *left == 0 {
                        self.mode = Mode::Chunked(None);
                    }
                    return Ok(n);
                }
            }
        }
    }
}

/// An answer whose body is still to read (the connection lives as long
/// as this does).
pub struct Opened {
    pub head: Head,
    pub body: Body<BufReader<Box<dyn Read + Send>>>,
    // an ssh or TLS tool whose input closed would end before its answer was read
    _w: Box<dyn Write + Send>,
    /// what ends it from elsewhere: a reader blocked on the body returns
    pub closer: crate::Closer,
}

/// Send the request; the answer's head, and its body as a reader.
pub fn open(s: Stream, host: &str, req: &Req) -> Result<Opened, String> {
    let with = s.reason();
    let (r, mut w, closer) = s.split();
    w.write_all(&req.bytes(host, None)).and_then(|_| w.flush()).map_err(|e| with(format!("the request: {e}")))?;
    let mut r = BufReader::new(r);
    let head = read_head(&mut r).map_err(&with)?;
    let body = Body::of(&head, &req.method, r);
    Ok(Opened { head, body, _w: w, closer })
}

/// Send the request and read the whole answer (at most `limit` bytes).
pub fn call(s: Stream, host: &str, req: &Req, limit: usize) -> Result<Resp, String> {
    let mut o = open(s, host, req)?;
    let mut b = Vec::new();
    (&mut o.body).take(limit as u64).read_to_end(&mut b).map_err(|e| format!("the answer's body: {e}"))?;
    Ok(Resp { head: o.head.clone(), body: b })
}

/// Send the request with `length` bytes of `body` (a file: an archive is
/// never held in memory) and read the answer, at most `limit` bytes of it.
pub fn send(s: Stream, host: &str, req: &Req, body: &mut dyn Read, length: u64, limit: usize) -> Result<Resp, String> {
    let with = s.reason();
    let (r, mut w, _closer) = s.split();
    let sent = w.write_all(&req.head(host, None, Some(length))).and_then(|_| std::io::copy(&mut body.take(length), &mut w)).and_then(|n| w.flush().map(|_| n));
    let mut r = BufReader::new(r);
    // an engine that refuses the archive answers before it has read it all
    let head = match (read_head(&mut r), &sent) {
        (Ok(h), _) => h,
        (Err(_), Err(e)) => return Err(with(format!("the request: {e}"))),
        (Err(e), Ok(_)) => return Err(with(e)),
    };
    let mut b = Vec::new();
    Body::of(&head, &req.method, r).take(limit as u64).read_to_end(&mut b).map_err(|e| format!("the answer's body: {e}"))?;
    match sent {
        Ok(n) if n < length && head.ok() => Err(format!("the request: {n} of {length} bytes were sent")),
        _ => Ok(Resp { head, body: b }),
    }
}

/// What an upgrade leaves: the raw stream both ways.
pub struct Raw {
    pub head: Head,
    pub r: BufReader<Box<dyn Read + Send>>,
    pub w: Box<dyn Write + Send>,
    pub closer: crate::Closer,
}

/// Send the request asking the connection to become `proto` (`tcp`: a
/// container's terminal; `websocket`). An answer that is no upgrade (and no
/// 200 with the raw stream, as an older engine gives) is an error with its
/// body's start.
pub fn upgrade(s: Stream, host: &str, req: &Req, proto: &str) -> Result<Raw, String> {
    s.no_timeout();
    let with = s.reason();
    let (r, mut w, closer) = s.split();
    w.write_all(&req.bytes(host, Some(proto))).and_then(|_| w.flush()).map_err(|e| with(format!("the request: {e}")))?;
    let mut r = BufReader::new(r);
    let head = read_head(&mut r).map_err(&with)?;
    if head.status == 101 || (head.status == 200 && proto != "websocket") {
        return Ok(Raw { head, r, w, closer });
    }
    let mut b = Vec::new();
    let _ = Body::of(&head, &req.method, &mut r).take(2048).read_to_end(&mut b);
    Err(format!("HTTP {} — {}", head.status, String::from_utf8_lossy(&b).trim().chars().take(240).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_request_is_written_with_its_length_and_one_connection() {
        let b = Req::new("POST", "/v1.41/containers/web/start").bytes("localhost", None);
        let t = String::from_utf8(b).unwrap();
        assert!(t.starts_with("POST /v1.41/containers/web/start HTTP/1.1\r\nHost: localhost\r\n"));
        assert!(t.contains("Connection: close\r\n") && t.contains("Content-Length: 0\r\n") && t.ends_with("\r\n\r\n"));
        let t = String::from_utf8(Req::new("POST", "/exec/1/start").json("{\"Tty\":true}".into()).bytes("h:2376", Some("tcp"))).unwrap();
        assert!(t.contains("Connection: Upgrade\r\nUpgrade: tcp\r\n") && t.contains("Content-Length: 12\r\n") && t.ends_with("{\"Tty\":true}"));
    }

    fn read(raw: &str, method: &str) -> (Head, String) {
        let mut r = Cursor::new(raw.as_bytes().to_vec());
        let h = read_head(&mut r).unwrap();
        let mut s = String::new();
        Body::of(&h, method, r).read_to_string(&mut s).unwrap();
        (h, s)
    }

    #[test]
    fn a_body_is_read_chunked_by_length_or_to_the_end() {
        let (h, b) = read("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nApi-Version: 1.41\r\n\r\nhellotrailing", "GET");
        assert_eq!((h.status, h.get("api-version"), b.as_str()), (200, Some("1.41"), "hello"));
        let (_, b) = read("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n6;x=y\r\npedia \r\n0\r\n\r\n", "GET");
        assert_eq!(b, "Wikipedia ");
        let (_, b) = read("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 404 Not Found\r\n\r\n{\"message\":\"no such container\"}", "GET");
        assert_eq!(b, "{\"message\":\"no such container\"}");
        let (h, b) = read("HTTP/1.1 204 No Content\r\n\r\n", "POST");
        assert_eq!((h.status, b.as_str()), (204, ""));
        assert!(read_head(&mut Cursor::new(b"SSH-2.0-OpenSSH\r\n".to_vec())).is_err());
    }
}
