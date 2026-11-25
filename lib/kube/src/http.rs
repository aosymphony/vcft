//! THE TRANSPORT of the API's calls: [`Curl`] in production — curl reads
//! its whole request (URL, headers with the token, body) from its standard
//! input, so no secret is on a command line — and [`Recorded`] in the
//! tests: answers recorded from a real cluster, and the calls made kept
//! for the test to read.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::cred::Tls;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Req {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

impl Req {
    pub fn new(method: &str, url: impl Into<String>) -> Req {
        Req { method: method.to_string(), url: url.into(), headers: Vec::new(), body: None }
    }
    pub fn header(mut self, k: &str, v: &str) -> Req {
        self.headers.push((k.to_string(), v.to_string()));
        self
    }
    pub fn headers(mut self, hs: &[(String, String)]) -> Req {
        self.headers.extend(hs.iter().cloned());
        self
    }
    pub fn body(mut self, content_type: &str, b: String) -> Req {
        self.headers.push(("Content-Type".to_string(), content_type.to_string()));
        self.body = Some(b);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resp {
    pub status: u16,
    pub body: String,
}

pub trait Http: Send + Sync {
    /// One call, its answer whole.
    fn call(&self, r: &Req) -> Result<Resp, String>;
    /// One GET whose body is handed on as it comes (a followed log), until
    /// the server ends it or `sink` says stop (false).
    fn stream(&self, r: &Req, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), String>;
}

pub struct Curl {
    pub tls: Tls,
    /// seconds for a whole call
    pub timeout: u32,
    pub binary: String,
}

impl Curl {
    pub fn new(tls: Tls, timeout: u32) -> Curl {
        Curl { tls, timeout: if timeout == 0 { 30 } else { timeout }, binary: "curl".into() }
    }
}

/// A value quoted for curl's configuration.
fn q(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The configuration curl reads for one request.
pub fn curl_config(r: &Req, tls: &Tls, timeout: Option<u32>) -> String {
    let mut cfg = format!("url = {}\nrequest = {}\nsilent\nshow-error\nconnect-timeout = 10\n", q(&r.url), q(&r.method));
    match timeout {
        // a whole answer: its status after the body, on a line of its own
        Some(t) => cfg.push_str(&format!("max-time = {t}\nwrite-out = \"\\n%{{http_code}}\"\n")),
        // a stream: as it comes, an HTTP error is curl's failure
        None => cfg.push_str("no-buffer\nfail\n"),
    }
    for (k, v) in &r.headers {
        cfg.push_str(&format!("header = {}\n", q(&format!("{k}: {v}"))));
    }
    if let Some(b) = &r.body {
        cfg.push_str(&format!("data-binary = {}\n", q(b)));
    }
    if let Some(ca) = &tls.ca {
        cfg.push_str(&format!("cacert = {}\n", q(&ca.display().to_string())));
    }
    if let (Some(c), Some(k)) = (&tls.cert, &tls.key) {
        cfg.push_str(&format!("cert = {}\nkey = {}\n", q(&c.display().to_string()), q(&k.display().to_string())));
    }
    if tls.insecure {
        cfg.push_str("insecure\n");
    }
    cfg
}

/// A URL as it may be said: without its query.
pub fn strip_query(u: &str) -> &str {
    u.split('?').next().unwrap_or(u)
}

fn curl_said(stderr: &[u8]) -> String {
    let t = String::from_utf8_lossy(stderr);
    let t = t.trim();
    t.strip_prefix("curl: ").unwrap_or(t).to_string()
}

impl Http for Curl {
    fn call(&self, r: &Req) -> Result<Resp, String> {
        let mut child = Command::new(&self.binary).args(["--config", "-"]).env("LC_ALL", "C").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("curl: {e}"))?;
        child.stdin.take().ok_or("curl: no stdin")?.write_all(curl_config(r, &self.tls, Some(self.timeout)).as_bytes()).map_err(|e| format!("curl: {e}"))?;
        let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
        if !out.status.success() {
            return Err(format!("{} {}: {}", r.method, strip_query(&r.url), curl_said(&out.stderr)));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let (body, code) = text.rsplit_once('\n').ok_or_else(|| format!("{} {}: no HTTP answer", r.method, strip_query(&r.url)))?;
        let status = code.trim().parse::<u16>().map_err(|_| format!("{} {}: no HTTP status", r.method, strip_query(&r.url)))?;
        Ok(Resp { status, body: body.to_string() })
    }

    fn stream(&self, r: &Req, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), String> {
        let mut child = Command::new(&self.binary).args(["--config", "-"]).env("LC_ALL", "C").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("curl: {e}"))?;
        child.stdin.take().ok_or("curl: no stdin")?.write_all(curl_config(r, &self.tls, None).as_bytes()).map_err(|e| format!("curl: {e}"))?;
        let mut out = child.stdout.take().ok_or("curl: no stdout")?;
        let mut buf = [0u8; 8192];
        let mut stopped = false;
        loop {
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if !sink(&buf[..n]) {
                        stopped = true;
                        let _ = child.kill();
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let res = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
        // curl's 18 is a stream the server ended mid-chunk: the log's end
        if stopped || res.status.success() || res.status.code() == Some(18) {
            return Ok(());
        }
        Err(format!("{} {}: {}", r.method, strip_query(&r.url), curl_said(&res.stderr)))
    }
}

/// Recorded answers by `METHOD path?query` (the URL after the base), and
/// the calls made. A path with no answer is a 404 in the API's own words.
#[derive(Default)]
pub struct Recorded {
    pub base: String,
    answers: Mutex<BTreeMap<String, (u16, String)>>,
    /// answers that depend on the request (its body): the first that answers wins
    rules: Vec<Rule>,
    pub calls: Mutex<Vec<Req>>,
}

type Rule = Box<dyn Fn(&Req) -> Option<(u16, String)> + Send + Sync>;

impl Recorded {
    pub fn new(base: &str) -> Recorded {
        Recorded { base: base.to_string(), ..Recorded::default() }
    }
    pub fn answer(self, method: &str, path: &str, status: u16, body: &str) -> Recorded {
        self.answers.lock().expect("answers").insert(format!("{method} {path}"), (status, body.to_string()));
        self
    }
    /// An answer by the request itself (a review's answer depends on what is asked).
    pub fn rule(mut self, f: impl Fn(&Req) -> Option<(u16, String)> + Send + Sync + 'static) -> Recorded {
        self.rules.push(Box::new(f));
        self
    }
    /// The calls made, as `METHOD path?query`.
    pub fn made(&self) -> Vec<String> {
        self.calls.lock().expect("calls").iter().map(|r| format!("{} {}", r.method, r.url.strip_prefix(&self.base).unwrap_or(&r.url))).collect()
    }
    fn find(&self, r: &Req) -> (u16, String) {
        if let Some(a) = self.rules.iter().find_map(|f| f(r)) {
            return a;
        }
        let path = r.url.strip_prefix(&self.base).unwrap_or(&r.url);
        let a = self.answers.lock().expect("answers");
        a.get(&format!("{} {path}", r.method))
            .or_else(|| a.get(&format!("{} {}", r.method, strip_query(path))))
            .cloned()
            .unwrap_or_else(|| (404, r#"{"kind":"Status","apiVersion":"v1","status":"Failure","message":"the server could not find the requested resource","reason":"NotFound","code":404}"#.to_string()))
    }
}

impl Http for Recorded {
    fn call(&self, r: &Req) -> Result<Resp, String> {
        self.calls.lock().expect("calls").push(r.clone());
        let (status, body) = self.find(r);
        Ok(Resp { status, body })
    }
    fn stream(&self, r: &Req, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), String> {
        self.calls.lock().expect("calls").push(r.clone());
        let (status, body) = self.find(r);
        if status >= 400 {
            return Err(format!("{} {}: HTTP {status}", r.method, strip_query(&r.url)));
        }
        for line in body.split_inclusive('\n') {
            if !sink(line.as_bytes()) {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_reads_its_request_from_its_configuration_never_its_arguments() {
        let r = Req::new("PATCH", "https://k:6443/apis/apps/v1/namespaces/shop/deployments/web").header("Authorization", "Bearer s3cr3t").body("application/merge-patch+json", "{\"a\":\"b \\\" c\"}".into());
        let tls = Tls { ca: Some("/etc/ca.pem".into()), cert: Some("/c.pem".into()), key: Some("/k.pem".into()), insecure: false };
        let cfg = curl_config(&r, &tls, Some(30));
        for want in ["url = \"https://k:6443/apis/apps/v1/namespaces/shop/deployments/web\"", "request = \"PATCH\"", "header = \"Authorization: Bearer s3cr3t\"", "header = \"Content-Type: application/merge-patch+json\"", "data-binary = \"{\\\"a\\\":\\\"b \\\\\\\" c\\\"}\"", "cacert = \"/etc/ca.pem\"", "cert = \"/c.pem\"", "key = \"/k.pem\"", "max-time = 30", "write-out = \"\\n%{http_code}\""] {
            assert!(cfg.contains(want), "{want} not in\n{cfg}");
        }
        assert!(!cfg.contains("insecure"));
        let s = curl_config(&Req::new("GET", "https://k/x"), &Tls { insecure: true, ..Tls::default() }, None);
        assert!(s.contains("no-buffer\nfail\n") && s.contains("insecure\n") && !s.contains("max-time"), "{s}");
        assert_eq!(strip_query("https://k/x?a=b"), "https://k/x");
    }

    #[test]
    fn a_recorded_transport_answers_by_method_and_path_and_keeps_the_calls() {
        let h = Recorded::new("https://k").answer("GET", "/version", 200, "{}").answer("GET", "/api/v1/pods?limit=1", 200, "one");
        assert_eq!(h.call(&Req::new("GET", "https://k/version")).unwrap().status, 200);
        assert_eq!(h.call(&Req::new("GET", "https://k/api/v1/pods?limit=1")).unwrap().body, "one");
        assert_eq!(h.call(&Req::new("GET", "https://k/nope")).unwrap().status, 404);
        assert_eq!(h.made(), ["GET /version", "GET /api/v1/pods?limit=1", "GET /nope"]);
    }
}
