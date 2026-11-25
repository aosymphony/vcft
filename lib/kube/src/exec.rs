//! THE EXEC TERMINAL — a command run inside a container over the API's
//! websocket (`GET …/pods/<pod>/exec`, upgraded), in the subprotocol
//! `v5.channel.k8s.io` (else `v4.channel.k8s.io`, `channel.k8s.io`): every
//! binary message starts with its channel —
//!
//! | channel | direction | what |
//! |---|---|---|
//! | 0 | to the container | standard input (the keys typed) |
//! | 1 | from it | standard output (with a terminal: all it writes) |
//! | 2 | from it | standard error |
//! | 3 | from it | how it ended: a `Status` (`Success`, or the exit code among its causes) |
//! | 4 | to it | the terminal's size, `{"Width":cols,"Height":rows}` |
//! | 255 | to it (v5) | a channel closed: the channel's number follows (0 = no more input) |
//!
//! The stream under the websocket is TLS by `openssl s_client` (the
//! cluster's CA, a client certificate where the credentials are one) —
//! the token goes in the upgrade's headers over that stream, never on a
//! command line — or plain TCP for an `http://` base (`kubectl proxy`, a
//! test's stand-in).

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::api::Client;
use crate::cred::Tls;
use crate::{enc, failed, ErrorKind, Result};

pub const PROTOCOLS: &[&str] = &["v5.channel.k8s.io", "v4.channel.k8s.io", "channel.k8s.io"];

/// The path (with its query) of a container's exec.
pub fn exec_path(ns: &str, pod: &str, container: &str, command: &[String], tty: bool, stdin: bool) -> String {
    let mut p = format!("/api/v1/namespaces/{}/pods/{}/exec?container={}", enc(ns), enc(pod), enc(container));
    for w in command {
        p.push_str(&format!("&command={}", enc(w)));
    }
    // with a terminal the container's error output comes with its output
    p.push_str(&format!("&stdin={stdin}&stdout=true&stderr={}&tty={tty}", !tty));
    p
}

/// Where a base URL listens: (tls, host, port, path prefix).
pub fn endpoint(base: &str) -> std::result::Result<(bool, String, u16, String), String> {
    let (tls, rest) = match (base.strip_prefix("https://"), base.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        (_, Some(r)) => (false, r),
        _ => return Err(format!("`{base}` is no http(s) URL")),
    };
    let (auth, prefix) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{}", p.trim_end_matches('/'))),
        None => (rest, String::new()),
    };
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || p.parse::<u16>().is_ok() => match p.parse::<u16>() {
            Ok(n) => (h.to_string(), n),
            Err(_) => (auth.to_string(), if tls { 443 } else { 80 }),
        },
        _ => (auth.to_string(), if tls { 443 } else { 80 }),
    };
    if host.is_empty() {
        return Err(format!("`{base}` names no host"));
    }
    Ok((tls, host, port, if prefix == "/" { String::new() } else { prefix }))
}

/// The arguments of `openssl s_client` for a TLS stream (no secret is among them).
pub fn openssl_args(host: &str, port: u16, tls: &Tls) -> Vec<String> {
    let bare = host.trim_matches(|c| c == '[' || c == ']');
    let is_ip = bare.parse::<std::net::IpAddr>().is_ok();
    let mut a: Vec<String> = vec!["s_client".into(), "-quiet".into(), "-connect".into(), format!("{host}:{port}")];
    if !is_ip {
        a.extend(["-servername".to_string(), bare.to_string()]);
    }
    if !tls.insecure {
        a.push("-verify_return_error".into());
        a.extend([if is_ip { "-verify_ip" } else { "-verify_hostname" }.to_string(), bare.to_string()]);
    }
    if let Some(ca) = &tls.ca {
        a.extend(["-CAfile".to_string(), ca.display().to_string()]);
    }
    if let (Some(c), Some(k)) = (&tls.cert, &tls.key) {
        a.extend(["-cert".to_string(), c.display().to_string(), "-key".to_string(), k.display().to_string()]);
    }
    a
}

enum Under {
    Tcp(std::net::TcpStream),
    Child(Child),
}

/// Ends the stream: the socket shut down, the tool ended.
struct Closer(Option<Under>);

impl Closer {
    fn close(&mut self) {
        match self.0.take() {
            Some(Under::Tcp(s)) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            Some(Under::Child(mut c)) => {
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

type Said = Arc<Mutex<String>>;

fn dial(tls_on: bool, host: &str, port: u16, tls: &Tls) -> Result<(Box<dyn Read + Send>, Box<dyn Write + Send>, Closer, Said)> {
    let said: Said = Arc::default();
    if !tls_on {
        use std::net::ToSocketAddrs;
        let unreached = |e: String| failed(ErrorKind::Unreachable, format!("{host}:{port}: {e}"));
        let addr = (host.trim_matches(|c| c == '[' || c == ']'), port).to_socket_addrs().map_err(|e| unreached(e.to_string()))?.next().ok_or_else(|| unreached("no address".into()))?;
        let s = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(10)).map_err(|e| unreached(e.to_string()))?;
        let _ = s.set_nodelay(true);
        let (r, w) = (s.try_clone().map_err(|e| unreached(e.to_string()))?, s.try_clone().map_err(|e| unreached(e.to_string()))?);
        return Ok((Box::new(r), Box::new(w), Closer(Some(Under::Tcp(s))), said));
    }
    let mut ch = Command::new("openssl")
        .args(openssl_args(host, port, tls))
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(ErrorKind::Unreachable, format!("openssl (the TLS stream of the terminal): {e}")))?;
    let (i, o, mut e) = (ch.stdin.take().expect("piped"), ch.stdout.take().expect("piped"), ch.stderr.take().expect("piped"));
    let keep = said.clone();
    // what openssl says is kept for the reason of a failure
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok(n) = e.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut k) = keep.lock() {
                if k.len() < 8192 {
                    k.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
            }
        }
    });
    Ok((Box::new(o), Box::new(i), Closer(Some(Under::Child(ch))), said))
}

fn tool_said(said: &Said) -> String {
    std::thread::sleep(std::time::Duration::from_millis(80));
    let t = said.lock().map(|k| k.clone()).unwrap_or_default();
    let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("depth=") && !l.starts_with("verify return:") && !l.starts_with("Connecting to")).collect();
    lines.join("; ").chars().take(300).collect()
}

fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        for v in b.iter_mut() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *v = x as u8;
        }
    }
    b
}

/// One websocket frame from a client: final, masked.
pub fn frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 14);
    f.push(0x80 | (opcode & 0x0f));
    match payload.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n <= 0xffff => {
            f.push(0x80 | 126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    f.extend(mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

/// Read one frame: (final, opcode, payload — unmasked).
pub fn read_frame(r: &mut dyn Read) -> std::io::Result<(bool, u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    r.read_exact(&mut h)?;
    let (fin, opcode, masked) = (h[0] & 0x80 != 0, h[0] & 0x0f, h[1] & 0x80 != 0);
    let len = match h[1] & 0x7f {
        126 => {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            u16::from_be_bytes(b) as u64
        }
        127 => {
            let mut b = [0u8; 8];
            r.read_exact(&mut b)?;
            u64::from_be_bytes(b)
        }
        n => n as u64,
    };
    if len > 64 << 20 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a frame over 64 MiB"));
    }
    let mut mask = [0u8; 4];
    if masked {
        r.read_exact(&mut mask)?;
    }
    let mut p = vec![0u8; len as usize];
    r.read_exact(&mut p)?;
    if masked {
        for (i, b) in p.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok((fin, opcode, p))
}

struct Out {
    w: Box<dyn Write + Send>,
    closer: Closer,
    v5: bool,
    closed: bool,
}

/// The session's way in: the keys, the terminal's size, its end. Clones
/// write to the same session.
#[derive(Clone)]
pub struct Writer(Arc<Mutex<Out>>);

impl Writer {
    fn send(&self, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
        let mut o = self.0.lock().map_err(|_| std::io::Error::other("the session's writer"))?;
        if o.closed {
            return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the session is closed"));
        }
        let m = random(4);
        o.w.write_all(&frame(opcode, payload, [m[0], m[1], m[2], m[3]]))?;
        o.w.flush()
    }
    fn channel(&self, ch: u8, data: &[u8]) -> std::io::Result<()> {
        let mut p = Vec::with_capacity(data.len() + 1);
        p.push(ch);
        p.extend_from_slice(data);
        self.send(2, &p)
    }
    /// What is typed.
    pub fn stdin(&self, data: &[u8]) -> std::io::Result<()> {
        self.channel(0, data)
    }
    /// The terminal's size.
    pub fn resize(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        self.channel(4, format!("{{\"Width\":{cols},\"Height\":{rows}}}").as_bytes())
    }
    /// No more input (v5: the input channel closed; before v5 the protocol has no word for it).
    pub fn close_stdin(&self) -> std::io::Result<()> {
        if self.0.lock().map(|o| o.v5).unwrap_or(false) {
            return self.channel(255, &[0]);
        }
        Ok(())
    }
    /// End the session: the websocket closed, the stream under it ended
    /// (a reader blocked on it returns).
    pub fn close(&self) {
        let _ = self.send(8, &1000u16.to_be_bytes());
        if let Ok(mut o) = self.0.lock() {
            o.closed = true;
            o.closer.close();
        }
    }
}

/// How the command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub code: i32,
    pub message: String,
}

/// The exit a `Status` on channel 3 names.
pub fn exit_of(payload: &[u8]) -> Exit {
    let v: Value = serde_json::from_slice(payload).unwrap_or(Value::Null);
    if v["status"] == "Success" {
        return Exit { code: 0, message: String::new() };
    }
    let code = v["details"]["causes"].as_array().and_then(|a| a.iter().find(|c| c["reason"] == "ExitCode")).and_then(|c| c["message"].as_str()).and_then(|m| m.parse::<i32>().ok());
    let message = v["message"].as_str().map(str::to_string).unwrap_or_else(|| String::from_utf8_lossy(payload).trim().to_string());
    Exit { code: code.unwrap_or(1), message }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Out(Vec<u8>),
    Err(Vec<u8>),
    Exit(Exit),
    /// the websocket ended
    Closed,
}

pub struct Session {
    r: BufReader<Box<dyn Read + Send>>,
    w: Writer,
    /// the subprotocol the API chose
    pub protocol: String,
}

impl Session {
    /// Open the exec of `command` in a container.
    pub fn open(c: &Client, ns: &str, pod: &str, container: &str, command: &[String], tty: bool, stdin: bool) -> Result<Session> {
        let (tls_on, host, port, prefix) = endpoint(&c.access.base).map_err(|e| failed(ErrorKind::Config, e))?;
        let path = format!("{prefix}{}", exec_path(ns, pod, container, command, tty, stdin));
        let shown = format!("GET {}", crate::http::strip_query(&path));
        let (r, mut w, closer, said) = dial(tls_on, &host, port, &c.access.tls)?;
        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: {}\r\nUser-Agent: aoex-vcft\r\n",
            crate::b64_encode(&random(16)),
            PROTOCOLS.join(", ")
        );
        for (k, v) in c.access.headers()? {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        let unreached = |said: &Said, e: String| {
            let t = tool_said(said);
            failed(ErrorKind::Unreachable, format!("{shown}: {}", if t.is_empty() { e } else { t }))
        };
        w.write_all(req.as_bytes()).and_then(|_| w.flush()).map_err(|e| unreached(&said, e.to_string()))?;
        let mut r = BufReader::new(r);
        let mut status_line = String::new();
        r.read_line(&mut status_line).map_err(|e| unreached(&said, e.to_string()))?;
        if !status_line.starts_with("HTTP/") {
            return Err(unreached(&said, "no HTTP answer".into()));
        }
        let status: u16 = status_line.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
        let (mut protocol, mut length) = (String::new(), 0usize);
        loop {
            let mut l = String::new();
            if r.read_line(&mut l).map_err(|e| unreached(&said, e.to_string()))? == 0 || l.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                match k.trim().to_ascii_lowercase().as_str() {
                    "sec-websocket-protocol" => protocol = v.trim().to_string(),
                    "content-length" => length = v.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        if status != 101 {
            let mut body = vec![0u8; length.min(65536)];
            let _ = r.read_exact(&mut body);
            return Err(crate::api::refusal("GET", crate::http::strip_query(&path), status, &String::from_utf8_lossy(&body)));
        }
        let v5 = protocol.starts_with("v5.");
        Ok(Session { r, w: Writer(Arc::new(Mutex::new(Out { w, closer, v5, closed: false }))), protocol })
    }

    pub fn writer(&self) -> Writer {
        self.w.clone()
    }

    /// The next thing the container said (blocks until there is one).
    pub fn next(&mut self) -> Event {
        let mut whole: Vec<u8> = Vec::new();
        loop {
            let (fin, opcode, payload) = match read_frame(&mut self.r) {
                Ok(f) => f,
                Err(_) => return Event::Closed,
            };
            match opcode {
                8 => return Event::Closed,
                9 => {
                    let _ = self.w.send(10, &payload);
                    continue;
                }
                10 => continue,
                _ => whole.extend(payload),
            }
            if !fin {
                continue;
            }
            let Some((ch, data)) = whole.split_first() else {
                continue;
            };
            match ch {
                1 if !data.is_empty() => return Event::Out(data.to_vec()),
                2 if !data.is_empty() => return Event::Err(data.to_vec()),
                3 if !data.is_empty() => return Event::Exit(exit_of(data)),
                // an empty message opens a channel; another channel's is not ours
                _ => whole.clear(),
            }
        }
    }
}

/// Run a command to its end, no terminal: (exit, stdout, stderr).
pub fn run(c: &Client, ns: &str, pod: &str, container: &str, command: &[String]) -> Result<(Exit, Vec<u8>, Vec<u8>)> {
    let mut s = Session::open(c, ns, pod, container, command, false, false)?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut exit = None;
    loop {
        match s.next() {
            Event::Out(d) => out.extend(d),
            Event::Err(d) => err.extend(d),
            Event::Exit(e) => {
                exit = Some(e);
                break;
            }
            Event::Closed => break,
        }
    }
    s.writer().close();
    Ok((exit.unwrap_or(Exit { code: 1, message: "the session ended without saying how the command ended".into() }), out, err))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cred::Access;
    use crate::http::Recorded;

    #[test]
    fn the_exec_path_names_the_command_word_by_word() {
        let p = exec_path("shop", "web-1", "nginx", &["sh".into(), "-c".into(), "echo a b".into()], true, true);
        assert_eq!(p, "/api/v1/namespaces/shop/pods/web-1/exec?container=nginx&command=sh&command=-c&command=echo%20a%20b&stdin=true&stdout=true&stderr=false&tty=true");
        assert!(exec_path("a", "b", "c", &["id".into()], false, false).ends_with("&command=id&stdin=false&stdout=true&stderr=true&tty=false"));
    }

    #[test]
    fn a_base_url_names_where_the_api_listens() {
        assert_eq!(endpoint("https://api.k8s:6443").unwrap(), (true, "api.k8s".into(), 6443, String::new()));
        assert_eq!(endpoint("https://rancher.x/k8s/clusters/c-1").unwrap(), (true, "rancher.x".into(), 443, "/k8s/clusters/c-1".into()));
        assert_eq!(endpoint("http://127.0.0.1:8001").unwrap(), (false, "127.0.0.1".into(), 8001, String::new()));
        assert!(endpoint("ftp://x").is_err());
    }

    #[test]
    fn openssl_checks_the_certificate_and_takes_no_secret() {
        let tls = Tls { ca: Some("/ca.pem".into()), cert: Some("/c.pem".into()), key: Some("/k.pem".into()), insecure: false };
        assert_eq!(openssl_args("api.k8s", 6443, &tls).join(" "), "s_client -quiet -connect api.k8s:6443 -servername api.k8s -verify_return_error -verify_hostname api.k8s -CAfile /ca.pem -cert /c.pem -key /k.pem");
        assert_eq!(openssl_args("127.0.0.1", 16443, &Tls { ca: Some("/ca.pem".into()), ..Tls::default() }).join(" "), "s_client -quiet -connect 127.0.0.1:16443 -verify_return_error -verify_ip 127.0.0.1 -CAfile /ca.pem");
        assert_eq!(openssl_args("h", 1, &Tls { insecure: true, ..Tls::default() }).join(" "), "s_client -quiet -connect h:1 -servername h");
    }

    #[test]
    fn frames_read_back_as_written_in_every_length() {
        for n in [0usize, 1, 125, 126, 65535, 65536, 70000] {
            let data: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
            let f = frame(2, &data, [1, 2, 3, 4]);
            let (fin, op, back) = read_frame(&mut &f[..]).unwrap();
            assert!(fin && op == 2 && back == data, "{n} bytes");
        }
        assert!(read_frame(&mut &[0x82u8, 5, 1][..]).is_err(), "a cut frame");
    }

    #[test]
    fn a_status_names_the_exit_code() {
        assert_eq!(exit_of(br#"{"metadata":{},"status":"Success"}"#), Exit { code: 0, message: String::new() });
        let e = exit_of(br#"{"metadata":{},"status":"Failure","message":"command terminated with non-zero exit code: error executing command [sh -c exit 3], exit code 3","reason":"NonZeroExitCode","details":{"causes":[{"reason":"ExitCode","message":"3"}]}}"#);
        assert_eq!(e.code, 3);
        assert!(e.message.contains("exit code 3"));
        assert_eq!(exit_of(b"gone").code, 1);
    }

    /// A stand-in API on a local socket: it upgrades, greets on channel 1,
    /// echoes what channel 0 brings, answers a resize on channel 2, and
    /// ends with a Status when the input channel is closed.
    fn stand_in(want_auth: &'static str) -> (u16, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut w = s;
            let mut head = String::new();
            loop {
                let mut l = String::new();
                r.read_line(&mut l).unwrap();
                if l.trim().is_empty() {
                    break;
                }
                head.push_str(&l);
            }
            if !head.contains(want_auth) {
                let body = r#"{"kind":"Status","status":"Failure","message":"pods \"web-1\" is forbidden: User \"system:serviceaccount:shop:reader\" cannot get resource \"pods/exec\" in API group \"\" in the namespace \"shop\"","reason":"Forbidden","code":403}"#;
                write!(w, "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
                return head;
            }
            write!(w, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Protocol: v5.channel.k8s.io\r\n\r\n").unwrap();
            // a server's frames are not masked
            let mut send = |ch: u8, data: &[u8]| {
                let mut p = vec![0x82u8, (data.len() + 1) as u8, ch];
                p.extend_from_slice(data);
                w.write_all(&p).unwrap();
            };
            send(1, b"");
            send(1, b"hello\r\n");
            loop {
                let (_, op, p) = read_frame(&mut r).unwrap();
                if op == 8 {
                    break;
                }
                match p.split_first() {
                    Some((0, d)) => send(1, d),
                    Some((4, d)) => send(2, d),
                    Some((255, [0])) => {
                        send(3, br#"{"metadata":{},"status":"Failure","details":{"causes":[{"reason":"ExitCode","message":"7"}]}}"#);
                    }
                    _ => {}
                }
            }
            head
        });
        (port, h)
    }

    fn client(port: u16, token: &str) -> Client {
        let base = format!("http://127.0.0.1:{port}");
        Client::new(crate::platform_of("kubernetes://127.0.0.1").unwrap(), Access::open(&base).with_token(token), Box::new(Recorded::new(&base)))
    }

    #[test]
    fn a_session_speaks_the_channel_protocol_over_the_websocket() {
        let (port, server) = stand_in("Authorization: Bearer good");
        let c = client(port, "good");
        let mut s = Session::open(&c, "shop", "web-1", "nginx", &["sh".into()], true, true).unwrap();
        assert_eq!(s.protocol, "v5.channel.k8s.io");
        let w = s.writer();
        assert_eq!(s.next(), Event::Out(b"hello\r\n".to_vec()), "the empty message that opens a channel is passed over");
        w.stdin(b"ls -l\r").unwrap();
        assert_eq!(s.next(), Event::Out(b"ls -l\r".to_vec()));
        w.resize(120, 40).unwrap();
        assert_eq!(s.next(), Event::Err(br#"{"Width":120,"Height":40}"#.to_vec()));
        w.close_stdin().unwrap();
        assert_eq!(s.next(), Event::Exit(Exit { code: 7, message: r#"{"metadata":{},"status":"Failure","details":{"causes":[{"reason":"ExitCode","message":"7"}]}}"#.into() }));
        w.close();
        assert_eq!(s.next(), Event::Closed);
        assert!(w.stdin(b"x").is_err(), "a closed session takes no more input");
        let head = server.join().unwrap();
        assert!(head.starts_with("GET /api/v1/namespaces/shop/pods/web-1/exec?container=nginx&command=sh&stdin=true&stdout=true&stderr=false&tty=true HTTP/1.1"), "{head}");
        assert!(head.contains("Sec-WebSocket-Protocol: v5.channel.k8s.io, v4.channel.k8s.io, channel.k8s.io"));
    }

    #[test]
    fn a_refused_upgrade_is_the_apis_refusal_in_its_words() {
        let (port, server) = stand_in("Authorization: Bearer good");
        let c = client(port, "reader");
        let e = Session::open(&c, "shop", "web-1", "nginx", &["sh".into()], true, true).err().unwrap();
        assert_eq!(e.kind, ErrorKind::Forbidden);
        assert!(e.message.contains("cannot get resource \\\"pods/exec\\\"") || e.message.contains("cannot get resource \"pods/exec\""), "{e}");
        assert!(!e.message.contains("command=sh"), "the query is not said: {e}");
        server.join().unwrap();
        // nothing listens: not reached
        let e = Session::open(&client(1, "x"), "a", "b", "c", &[], false, false).err().unwrap();
        assert_eq!(e.kind, ErrorKind::Unreachable);
    }
}
