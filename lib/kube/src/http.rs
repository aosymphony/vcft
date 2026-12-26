//! THE TRANSPORT of the API's calls: [`Client`] in production — the
//! fleet's one HTTP leg (fndn-http: in-process, the token never on a
//! command line or in a file; https or loopback; the credentials' CA,
//! client certificate or `insecure`) — and [`Recorded`] in the tests:
//! answers recorded from a real cluster, and the calls made kept for the
//! test to read.

use std::collections::BTreeMap;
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

pub struct Client {
    pub tls: Tls,
    /// seconds for a whole call
    pub timeout: u32,
}

impl Client {
    pub fn new(tls: Tls, timeout: u32) -> Client {
        Client { tls, timeout: if timeout == 0 { 30 } else { timeout } }
    }
}

/// The fndn-http request of a call (`timeout` None: a stream, no total timeout).
pub fn request(r: &Req, tls: &Tls, timeout: Option<u32>) -> Result<fndn_http::Request, String> {
    let method = fndn_http::Method::parse(&r.method).ok_or_else(|| format!("{} {}: no HTTP method", r.method, strip_query(&r.url)))?;
    let mut q = fndn_http::Request::new(method, &r.url).map_err(|e| e.to_string())?.connect_timeout(std::time::Duration::from_secs(10));
    if let Some(t) = timeout {
        q = q.timeout(std::time::Duration::from_secs(t as u64));
    }
    for (k, v) in &r.headers {
        q = q.header(k.as_str(), v.as_str());
    }
    if let Some(b) = &r.body {
        q = q.bytes(b.as_bytes().to_vec());
    }
    Ok(q.tls(fndn_http::TlsOpts { ca_file: tls.ca.clone(), cert_file: tls.cert.clone().filter(|_| tls.key.is_some()), key_file: tls.key.clone().filter(|_| tls.cert.is_some()), insecure: tls.insecure, ..Default::default() }))
}

/// A URL as it may be said: without its query.
pub fn strip_query(u: &str) -> &str {
    u.split('?').next().unwrap_or(u)
}

impl Http for Client {
    fn call(&self, r: &Req) -> Result<Resp, String> {
        let a = fndn_http::Http::blocking().send(request(r, &self.tls, Some(self.timeout))?).map_err(|e| e.to_string())?;
        Ok(Resp { status: a.status, body: a.text() })
    }

    fn stream(&self, r: &Req, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), String> {
        let a = fndn_http::Http::blocking().stream(request(r, &self.tls, None)?, sink).map_err(|e| e.to_string())?;
        // as it comes, an HTTP error is the stream's failure
        if !a.is_success() {
            return Err(format!("{} {}: the server answered HTTP {}: {}", r.method, strip_query(&r.url), a.status, a.text().trim().chars().take(300).collect::<String>()));
        }
        Ok(())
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
    fn a_call_is_one_in_process_request_with_the_credentials_tls() {
        let r = Req::new("PATCH", "https://k:6443/apis/apps/v1/namespaces/shop/deployments/web").header("Authorization", "Bearer s3cr3t").body("application/merge-patch+json", "{\"a\":\"b\"}".into());
        let tls = Tls { ca: Some("/etc/ca.pem".into()), cert: Some("/c.pem".into()), key: Some("/k.pem".into()), insecure: false };
        let q = request(&r, &tls, Some(30)).unwrap();
        assert_eq!(q.method, fndn_http::Method::Patch);
        assert_eq!(q.url.as_str(), "https://k:6443/apis/apps/v1/namespaces/shop/deployments/web");
        assert!(q.headers.contains(&("Authorization".into(), "Bearer s3cr3t".into())));
        assert!(q.headers.contains(&("Content-Type".into(), "application/merge-patch+json".into())));
        assert_eq!(q.timeout, std::time::Duration::from_secs(30));
        assert_eq!(q.tls.ca_file.as_deref(), Some(std::path::Path::new("/etc/ca.pem")));
        assert_eq!(q.tls.cert_file.as_deref(), Some(std::path::Path::new("/c.pem")));
        assert!(!q.tls.insecure);
        let s = request(&Req::new("GET", "https://k/x"), &Tls { insecure: true, ..Tls::default() }, None).unwrap();
        assert!(s.tls.insecure && s.tls.cert_file.is_none());
        assert!(request(&Req::new("BREW", "https://k/x"), &Tls::default(), None).is_err());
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
