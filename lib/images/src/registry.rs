//! AN OCI REGISTRY, asked over its API (distribution spec v2) for what stands
//! beside an image: its signatures. Nothing of the image itself is pulled
//! here — that is the engine's.
//!
//! * the attachment: the tag `sha256-<hex>.sig` (cosign 1 and 2, podman,
//!   skopeo, Red Hat's images);
//! * the referrers of the digest (cosign 3's sigstore bundles), or the tag
//!   `sha256-<hex>` where a registry does not know them.
//!
//! A registry on this host (localhost, 127.0.0.1) may speak plain HTTP, every
//! other one speaks HTTPS.

use std::path::PathBuf;
use std::sync::Mutex;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use fndn_http::{Auth, Method, Request, Response, Session, Transport};
use serde_json::{json, Value};

use crate::sha256;
use crate::signature::{is_of, of_bundle, Evidence, Signature};

const MANIFESTS: &str = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";
const MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const SIMPLE: &str = "application/vnd.dev.cosign.simplesigning.v1+json";
const MARK: &str = "dev.cosignproject.cosign/signature";
/// a signature is small: an answer larger than this is none
const MAX: u64 = 4 << 20;

/// `quay.io/team/web` → its registry's host, and the repository there.
pub fn split(repository: &str) -> (String, String) {
    let (host, repo) = repository.split_once('/').unwrap_or(("docker.io", repository));
    match host {
        "docker.io" | "index.docker.io" => ("registry-1.docker.io".into(), repo.into()),
        h => (h.into(), repo.into()),
    }
}

/// The files an engine keeps its registries' credentials in, the first wins.
fn auth_files() -> Vec<PathBuf> {
    let v = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut f: Vec<PathBuf> = v("REGISTRY_AUTH_FILE").into_iter().collect();
    f.extend(v("XDG_RUNTIME_DIR").map(|d| d.join("containers/auth.json")));
    f.extend(v("HOME").into_iter().flat_map(|h| [h.join(".config/containers/auth.json"), h.join(".docker/config.json")]));
    f
}

/// The credentials a file of the engine's has for a repository: those of its
/// longest prefix.
pub fn login(text: &str, repository: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(text).ok()?;
    let name = |k: &str| k.trim_start_matches("https://").trim_end_matches("/v1/").trim_end_matches('/').replace("index.docker.io", "docker.io");
    let of = v["auths"].as_object()?.iter().filter(|(k, _)| repository == name(k) || repository.starts_with(&(name(k) + "/")));
    let a = of.max_by_key(|(k, _)| name(k).len())?.1["auth"].as_str()?;
    let t = String::from_utf8(B64.decode(a).ok()?).ok()?;
    t.split_once(':').map(|(u, p)| (u.to_string(), p.to_string()))
}

/// One repository of a registry.
pub struct Client<'t> {
    send: &'t dyn Transport,
    base: String,
    /// as an image's reference names it (`quay.io/team/web`)
    pub repository: String,
    repo: String,
    login: Option<(String, String)>,
    auth: Mutex<Auth>,
}

fn said(r: &Response) -> String {
    let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let m = v.pointer("/errors/0/message").and_then(Value::as_str).unwrap_or("").trim();
    if m.is_empty() { format!("HTTP {}", r.status) } else { format!("HTTP {}: {m}", r.status) }
}

impl<'t> Client<'t> {
    pub fn new(send: &'t dyn Transport, repository: &str) -> Client<'t> {
        let login = auth_files().iter().filter_map(|f| std::fs::read_to_string(f).ok()).find_map(|t| login(&t, repository));
        Client::with(send, repository, login)
    }

    pub fn with(send: &'t dyn Transport, repository: &str, login: Option<(String, String)>) -> Client<'t> {
        let (host, repo) = split(repository);
        let here = fndn_http::Url::parse(&format!("http://{host}")).is_ok_and(|u| fndn_http::is_loopback(&u));
        let mut base = format!("https://{host}");
        if here && Request::get(&format!("http://{host}/v2/")).and_then(|r| send.send(r)).is_ok_and(|r| r.status != 400) {
            base = format!("http://{host}");
        }
        Client { send, base, repository: repository.into(), repo, login, auth: Mutex::new(Auth::None) }
    }

    /// A call, with the token the registry asks for.
    fn call(&self, r: Request) -> Result<Response, String> {
        let r = r.max_response(MAX).timeout(std::time::Duration::from_secs(30));
        let go = |r: &Request| Session::new(self.send).send(r.clone().auth(self.auth.lock().unwrap().clone())).map(|w| w.response).map_err(|e| e.to_string());
        let a = go(&r)?;
        if a.status != 401 {
            return Ok(a);
        }
        let asked = a.header("www-authenticate").unwrap_or("").to_string();
        let Some(new) = self.authorize(&asked, r.method)? else { return Ok(a) };
        *self.auth.lock().unwrap() = new;
        go(&r)
    }

    fn authorize(&self, asked: &str, method: Method) -> Result<Option<Auth>, String> {
        if asked.to_ascii_lowercase().starts_with("basic") {
            return Ok(self.login.as_ref().map(|(u, p)| Auth::basic(u, p.as_bytes().to_vec())));
        }
        let field = |k: &str| asked.split_once(&format!("{k}=\"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.to_string()).unwrap_or_default();
        let Some(realm) = Some(field("realm")).filter(|r| !r.is_empty()) else { return Ok(None) };
        let mut u = fndn_http::Url::parse(&realm).map_err(|e| format!("{realm}: {e}"))?;
        let act = if matches!(method, Method::Get | Method::Head) { "pull" } else { "pull,push" };
        u.query_pairs_mut().append_pair("service", &field("service")).append_pair("scope", &format!("repository:{}:{act}", self.repo));
        let mut r = Request::get(u.as_str()).map_err(|e| e.to_string())?.max_response(MAX);
        if let Some((u, p)) = &self.login {
            r = r.auth(Auth::basic(u, p.as_bytes().to_vec()));
        }
        let a = Session::new(self.send).send(r).map_err(|e| e.to_string())?.response;
        if !a.is_success() {
            return Err(format!("{realm} gives no token for {}: {}", self.repository, said(&a)));
        }
        let v: Value = serde_json::from_slice(&a.body).unwrap_or(Value::Null);
        Ok(v["token"].as_str().or(v["access_token"].as_str()).map(|t| Auth::bearer(t.as_bytes().to_vec())))
    }

    fn url(&self, path: &str) -> String {
        format!("{}/v2/{}/{path}", self.base, self.repo)
    }

    /// What is under a path, `None` when nothing is.
    fn get(&self, path: &str, accept: &str) -> Result<Option<Response>, String> {
        let a = self.call(Request::get(&self.url(path)).map_err(|e| e.to_string())?.header("Accept", accept))?;
        match a.status {
            200..=299 => Ok(Some(a)),
            // a registry that hides what is not there answers 401 or 403 for
            // it: an anonymous one has then nothing to say
            404 => Ok(None),
            _ => Err(format!("{}: {}", self.url(path), said(&a))),
        }
    }

    pub fn manifest(&self, reference: &str) -> Result<Option<String>, String> {
        Ok(self.get(&format!("manifests/{reference}"), MANIFESTS)?.map(|a| a.text()))
    }

    fn blob(&self, digest: &str) -> Result<Vec<u8>, String> {
        let b = self.get(&format!("blobs/{digest}"), "*/*")?.map(|a| a.body).ok_or_else(|| format!("{}: not there", self.url(&format!("blobs/{digest}"))))?;
        if sha256(&b) == digest { Ok(b) } else { Err(format!("{}: the registry answered other content than {digest}", self.repository)) }
    }

    /// The signatures of one digest.
    fn signatures(&self, digest: &str) -> Result<Vec<Signature>, String> {
        let mut out = Vec::new();
        let tag = digest.replace(':', "-");
        let parse = |t: &str| serde_json::from_str::<Value>(t).unwrap_or(Value::Null);
        if let Some(m) = self.manifest(&format!("{tag}.sig"))? {
            for l in parse(&m)["layers"].as_array().into_iter().flatten() {
                if let (Some(d), Some(sig)) = (l["digest"].as_str(), l["annotations"][MARK].as_str().filter(|s| !s.is_empty())) {
                    out.push(Signature { dsse: String::new(), payload: B64.encode(self.blob(d)?), signature: sig.into() });
                }
            }
        }
        // a registry without the referrers' API keeps them under a tag
        let refs = match self.get(&format!("referrers/{digest}"), "application/vnd.oci.image.index.v1+json") {
            Ok(Some(a)) => a.text(),
            _ => self.manifest(&tag)?.unwrap_or_default(),
        };
        for m in parse(&refs)["manifests"].as_array().into_iter().flatten().take(50) {
            let Some(one) = m["digest"].as_str().map(|d| self.manifest(d)).transpose()?.flatten() else { continue };
            // the list's own word of what each is cannot be relied on
            for l in parse(&one)["layers"].as_array().into_iter().flatten().filter(|l| l["mediaType"].as_str().unwrap_or("").contains("sigstore.bundle")) {
                if let Some(d) = l["digest"].as_str() {
                    out.extend(of_bundle(&String::from_utf8_lossy(&self.blob(d)?)));
                }
            }
        }
        Ok(out)
    }

    /// The documents that lead from the image (its digests, its id) to what
    /// the tag names; none when the tag names another image.
    pub fn documents(&self, image: &[String], tag: &str) -> Result<Vec<String>, String> {
        let top = self.manifest(tag)?.unwrap_or_default();
        if image.contains(&sha256(top.as_bytes())) || is_of(&top, image) {
            return Ok(vec![top]);
        }
        let v: Value = serde_json::from_str(&top).unwrap_or(Value::Null);
        for d in v["manifests"].as_array().into_iter().flatten().take(20).filter_map(|m| m["digest"].as_str()) {
            if let Some(m) = self.manifest(d)?.filter(|m| is_of(m, image)) {
                return Ok(vec![m, top]);
            }
        }
        Ok(Vec::new())
    }

    /// WHAT THE REGISTRY KNOWS of who signed the image: the signatures of its
    /// own digests, else of what its tag names, where that is the image.
    pub fn evidence(&self, digests: &[String], tag: &str) -> Result<Evidence, String> {
        let mut e = Evidence::default();
        for d in digests {
            e.signatures.extend(self.signatures(d)?);
        }
        if e.signatures.is_empty() && !tag.is_empty() {
            e.documents = self.documents(digests, tag)?;
            for d in &e.documents {
                e.signatures.extend(self.signatures(&sha256(d.as_bytes()))?);
            }
        }
        Ok(e)
    }

    fn put_blob(&self, b: &[u8]) -> Result<Value, String> {
        let digest = sha256(b);
        let start = self.call(Request::post(&self.url("blobs/uploads/")).map_err(|e| e.to_string())?)?;
        let to = start.header("location").map(str::to_string).filter(|_| start.status == 202).ok_or_else(|| format!("{}: {}", self.repository, said(&start)))?;
        let mut u = fndn_http::Url::parse(&self.base).and_then(|b| b.join(&to)).map_err(|e| format!("{to}: {e}"))?;
        u.query_pairs_mut().append_pair("digest", &digest);
        let a = self.call(Request::put(u.as_str()).map_err(|e| e.to_string())?.header("Content-Type", "application/octet-stream").bytes(b.to_vec()))?;
        if a.status == 201 { Ok(json!({ "digest": digest, "size": b.len() })) } else { Err(format!("{}: {}", self.repository, said(&a))) }
    }

    /// Put a signature beside the image it is of (those there stay).
    pub fn attach(&self, digest: &str, sig: &Signature) -> Result<String, String> {
        let tag = format!("{}.sig", digest.replace(':', "-"));
        let payload = B64.decode(&sig.payload).map_err(|e| e.to_string())?;
        let old: Value = self.manifest(&tag)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let mut layers: Vec<Value> = old["layers"].as_array().cloned().unwrap_or_default();
        let mut l = self.put_blob(&payload)?;
        l["mediaType"] = json!(SIMPLE);
        l["annotations"] = json!({ MARK: sig.signature });
        layers.push(l);
        let diff: Vec<&Value> = layers.iter().map(|l| &l["digest"]).collect();
        let mut config = self.put_blob(json!({ "architecture": "", "os": "", "config": {}, "rootfs": { "type": "layers", "diff_ids": diff } }).to_string().as_bytes())?;
        config["mediaType"] = json!("application/vnd.oci.image.config.v1+json");
        let m = json!({ "schemaVersion": 2, "mediaType": MANIFEST, "config": config, "layers": layers }).to_string();
        let a = self.call(Request::put(&self.url(&format!("manifests/{tag}"))).map_err(|e| e.to_string())?.header("Content-Type", MANIFEST).bytes(m.into_bytes()))?;
        if a.is_success() { Ok(format!("{}:{tag}", self.repository)) } else { Err(format!("{}:{tag}: {}", self.repository, said(&a))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::{check, sign, tests::pair};
    use fndn_http::Mock;

    const D: &str = "sha256:2ad0f98cb13160c4773c945ef93f88b25831c7f27cd3780d72a7e78b210ea72b";

    // tests: verify image
    #[test]
    fn a_registry_is_asked_with_the_token_it_wants() {
        let m = Mock::new();
        let (key, public) = pair();
        let sig = sign("quay.io/team/web", D, &key).unwrap();
        let payload = B64.decode(&sig.payload).unwrap();
        let manifest = json!({ "layers": [{ "digest": sha256(&payload), "annotations": { MARK: sig.signature } }] }).to_string();
        m.answer_with(401, &[("WWW-Authenticate", "Bearer realm=\"https://quay.io/token\",service=\"quay.io\",scope=\"x\"")], "");
        m.answer(200, "{\"token\":\"t1\"}").answer(200, manifest).answer(200, payload).answer(404, "").answer(404, "");
        let c = Client::with(&m, "quay.io/team/web", Some(("u".into(), "p".into())));
        let e = c.evidence(&[D.into()], "1").unwrap();
        assert_eq!(check(&e, &[D.into()], &[public]), Ok(0));
        let seen = m.seen();
        assert!(seen[0].url.ends_with(&format!("/v2/team/web/manifests/{}.sig", D.replace(':', "-"))));
        assert!(seen[1].url.contains("scope=repository%3Ateam%2Fweb%3Apull") && seen[1].header("authorization").unwrap().starts_with("Basic "));
        assert_eq!(seen[2].header("authorization"), Some("Bearer t1"));
    }

    // tests: verify image
    #[test]
    fn content_that_is_not_its_digest_is_refused() {
        let m = Mock::new();
        m.answer(200, json!({ "layers": [{ "digest": D, "annotations": { MARK: "x" } }] }).to_string()).answer(200, "other");
        assert!(Client::with(&m, "quay.io/x", None).evidence(&[D.into()], "").unwrap_err().contains("other content"));
    }

    // tests: sign image, verify image
    #[test]
    fn the_credentials_are_those_of_the_longest_name() {
        let t = format!("{{\"auths\":{{\"quay.io\":{{\"auth\":\"{}\"}},\"quay.io/team\":{{\"auth\":\"{}\"}},\"https://index.docker.io/v1/\":{{\"auth\":\"{}\"}}}}}}", B64.encode("a:1"), B64.encode("b:2:3"), B64.encode("c:4"));
        assert_eq!(login(&t, "quay.io/team/web"), Some(("b".into(), "2:3".into())));
        assert_eq!(login(&t, "quay.io/teamx/web"), Some(("a".into(), "1".into())));
        assert_eq!(login(&t, "docker.io/library/x"), Some(("c".into(), "4".into())));
        assert_eq!(login(&t, "ghcr.io/x"), None);
        assert_eq!(split("docker.io/library/ubuntu"), ("registry-1.docker.io".into(), "library/ubuntu".into()));
        assert_eq!(split("127.0.0.1:5000/a/b"), ("127.0.0.1:5000".into(), "a/b".into()));
    }
}
