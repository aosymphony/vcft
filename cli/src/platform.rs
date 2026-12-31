//! THE PLATFORMS — the container engines under vcft's management, each
//! with its connection: `add platform`, `verify platform`, `remove
//! platform`, `list platforms`. A platform is an entry of the engine
//! registry (engines.yaml) — any engine of the provider table — and, for an
//! engine reached over its API (Docker Engine, Proxmox LXC), its
//! credentials: `$AO_HOME/config/vcft/credentials/<platform>.env` (mode
//! 0600, the directory 0700), written by vcft from the file `add platform
//! --credentials` names, the TLS files it names (the CA, the client's
//! certificate and key) copied beside it (0600). No answer, message or
//! event carries a value of that file — its keys only.
//!
//! AND WHAT vcft DOES ON SUCH A PLATFORM: its containers and images listed
//! (they join `list containers` and `list images`), one container shown,
//! started, stopped, restarted (Docker: also killed, paused, unpaused), its
//! log read (Docker) and a session opened in it — `exec container`, the
//! console: Docker's exec, Proxmox's termproxy. Every other command says
//! that it is not offered there; a provider whose client is not built is
//! listed with its phase and reaches nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use vcft_docker::{self as dk, Docker};
use vcft_lib_core::{self as core, providers, surface::FAMILY};
use vcft_proxmox as lxc;
use vvft_remote as vr;

use crate::ops::{self, bad, say, Ctx, Done};
use crate::registry::{self, Entry, Registry};
use crate::{events, msgs, out, session};

// ── the providers reached over their API ───────────────────────────────

/// Is the URI's engine one reached over its API (a client of this module)?
pub fn is_api(uri: &str) -> bool {
    matches!(uri.split_once("://").map(|(s, _)| s), Some("docker" | "docker+ssh" | "proxmox"))
}

/// The form of a provider's platform URI, as a refusal and the GUI say it.
pub fn form(provider: &str) -> &'static str {
    match provider {
        "podman" => ops::ENGINE_FORM,
        "docker" => dk::uri::FORM,
        "proxmox-lxc" => lxc::FORM,
        "kubernetes" => vcft_kube::PLATFORM_FORM,
        "docker-swarm" => dk::swarm::FORM,
        "nomad" => vcft_nomad::FORM,
        other => crate::types::form(other),
    }
}

/// The credentials keys of a provider (none: it takes no credentials).
pub fn keys(provider: &str) -> &'static [&'static str] {
    match provider {
        "docker" | "docker-swarm" => dk::CRED_KEYS,
        "nomad" => vcft_nomad::CRED_KEYS,
        "proxmox-lxc" => lxc::CRED_KEYS,
        "kubernetes" => vcft_kube::cred::KEYS,
        _ => &[],
    }
}

/// Does the platform keep credentials of its own in vcft's store (an API
/// platform, a Kubernetes cluster)?
pub fn keeps_cred(uri: &str) -> bool {
    is_api(uri) || vcft_kube::is(uri) || dk::swarm::is(uri) || vcft_nomad::is(uri)
}

/// An API platform's URI split from what follows it.
pub fn split(reg: &Registry, uri: &str) -> Option<(String, String)> {
    let uri = uri.trim().trim_end_matches('/');
    if let Some(e) = reg.engines.iter().filter(|e| uri == e.uri || (uri.len() > e.uri.len() && uri.starts_with(&e.uri) && uri.as_bytes()[e.uri.len()] == b'/')).max_by_key(|e| e.uri.len()) {
        return Some((e.uri.clone(), uri[e.uri.len()..].trim_matches('/').to_string()));
    }
    match uri.split_once("://")?.0 {
        "docker" | "docker+ssh" => dk::uri::split(uri),
        "proxmox" => {
            let p = vr::platform_of(uri).ok()?;
            Some((p.uri.clone(), uri[p.uri.len()..].trim_matches('/').to_string()))
        }
        _ => None,
    }
}

// ── the credentials ────────────────────────────────────────────────────

/// The directory of the platforms' credentials: the estate store's
/// `vcft/credentials` (every node reads the same files), else
/// `$AO_HOME/config/vcft/credentials`.
pub fn cred_dir() -> PathBuf {
    crate::estate::vcft_dir().join("credentials")
}

/// A platform's name in that directory: its URI, word characters only.
pub fn slug(engine_uri: &str) -> String {
    let s: String = engine_uri.replace("://", "_").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    s.trim_matches('_').to_string()
}

pub fn cred_file(engine_uri: &str) -> PathBuf {
    cred_dir().join(format!("{}.env", slug(engine_uri)))
}

/// A platform's credentials: `None` where none are stored.
pub fn read_cred(engine_uri: &str) -> Result<Option<vr::Cred>, String> {
    let f = cred_file(engine_uri);
    if !f.exists() {
        return Ok(None);
    }
    vr::read_cred(&f).map(Some)
}

/// The TLS files a credentials file may name, and the suffix of vcft's copy.
const PEMS: &[(&str, &str)] = &[("CA_FILE", "ca.pem"), ("CERT_FILE", "cert.pem"), ("KEY_FILE", "key.pem")];

/// Check the credentials given for a platform. The reason names keys,
/// never a value.
pub fn check_cred(provider: &str, engine_uri: &str, values: &BTreeMap<String, String>) -> Result<(), String> {
    let allowed = keys(provider);
    if allowed.is_empty() {
        return Err("this provider takes no credentials".into());
    }
    for (k, v) in values {
        if !allowed.contains(&k.as_str()) {
            return Err(format!("`{k}` is no credentials key of this provider ({})", allowed.join(", ")));
        }
        if v.contains(['\n', '\r', '\0']) {
            return Err(format!("`{k}` must be one line"));
        }
    }
    if let Some(i) = values.get("INSECURE").filter(|v| !v.is_empty()) {
        if !matches!(i.as_str(), "true" | "false" | "yes" | "no" | "1" | "0") {
            return Err("`INSECURE` is true or false".into());
        }
    }
    for (k, _) in PEMS {
        if let Some(f) = values.get(*k).filter(|v| !v.is_empty()) {
            let t = std::fs::read_to_string(f).map_err(|e| format!("`{k}`: its file is not read ({e})"))?;
            if !t.contains("-----BEGIN ") {
                return Err(format!("`{k}`: its file is no PEM"));
            }
        }
    }
    match provider {
        "kubernetes" => crate::kube::check_cred(values),
        "nomad" => vcft_nomad::endpoint(engine_uri, values).map(|_| ()),
        "docker" | "docker-swarm" => dk::uri::endpoint(&dk::swarm::engine_uri(engine_uri), values, Some("/run/user/0")).map(|_| ()),
        _ => {
            vr::check_cred(vr::Kind::Proxmox, values)?;
            match values.get("URL").filter(|u| !u.is_empty()) {
                Some(u) if !u.starts_with("https://") && !u.starts_with("http://") => Err("`URL` is the API's base URL (https://<host>:8006)".into()),
                _ => Ok(()),
            }
        }
    }
}

/// The credentials file's text: its first line, then one `KEY=value` a
/// line, a value in quotes where the env dialect needs them — the lines of
/// a VM platform's file, so that the one reader gives back what was given.
/// A value no line can say is refused by its key.
fn cred_text(values: &BTreeMap<String, String>) -> Result<String, String> {
    vr::container_cred_text(values)
}

/// Write a platform's credentials: the TLS files copied beside the file
/// (0600), the file itself 0600 in a directory 0700. The keys written.
pub fn write_cred(engine_uri: &str, values: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    // a value the file cannot say is refused before a TLS file is copied
    cred_text(values)?;
    let dir = cred_dir();
    let mut v = values.clone();
    for (k, suffix) in PEMS {
        if let Some(f) = values.get(*k).filter(|x| !x.is_empty()) {
            let copy = dir.join(format!("{}.{suffix}", slug(engine_uri)));
            if Path::new(f) != copy {
                let text = std::fs::read_to_string(f).map_err(|e| format!("`{k}`: {e}"))?;
                vr::write_private(&copy, &text)?;
            }
            v.insert((*k).into(), copy.display().to_string());
        } else {
            // a TLS file the new credentials no longer name is forgotten
            let _ = std::fs::remove_file(dir.join(format!("{}.{suffix}", slug(engine_uri))));
        }
    }
    vr::write_private(&cred_file(engine_uri), &cred_text(&v)?)?;
    Ok(v.iter().filter(|(_, x)| !x.is_empty()).map(|(k, _)| k.clone()).collect())
}

/// Forget a platform's credentials and its TLS files; were there any?
pub fn forget_cred(engine_uri: &str) -> bool {
    let dir = cred_dir();
    let mut any = std::fs::remove_file(cred_file(engine_uri)).is_ok();
    for (_, suffix) in PEMS {
        any |= std::fs::remove_file(dir.join(format!("{}.{suffix}", slug(engine_uri)))).is_ok();
    }
    any
}

// ── the clients ────────────────────────────────────────────────────────

pub fn secs(key: &str, default: u64) -> u64 {
    core::setting(&FAMILY, key).and_then(|v| v.trim().parse().ok()).unwrap_or(default).clamp(1, 3600)
}

/// An API platform as vcft reaches it.
pub enum Api {
    Docker(Docker),
    Lxc(vr::Platform, vr::Cred),
}

impl Api {
    pub fn transport(&self) -> &'static str {
        match self {
            Api::Docker(d) => d.endpoint.transport(),
            Api::Lxc(..) => "https",
        }
    }
}

/// The client of an API platform, or why there is none (no credentials,
/// credentials others may read, a URI that is no engine's).
pub fn client(engine_uri: &str) -> Result<Api, String> {
    let cred = read_cred(engine_uri)?;
    match engine_uri.split_once("://").map(|(s, _)| s) {
        Some("docker" | "docker+ssh") => {
            let values = cred.map(|c| c.values).unwrap_or_default();
            let ep = dk::uri::endpoint(engine_uri, &values, std::env::var("XDG_RUNTIME_DIR").ok().as_deref())?;
            Ok(Api::Docker(Docker::new(ep, Duration::from_secs(secs("vcft.api.timeout", 30)))))
        }
        Some("proxmox") => {
            let p = vr::platform_of(engine_uri)?;
            let cred = cred.ok_or_else(|| format!("no credentials are stored for {engine_uri} — `aoex vcft add platform --platform {engine_uri} --credentials <file>` (TOKEN_ID and TOKEN, or USER and PASSWORD)"))?;
            Ok(Api::Lxc(p, cred))
        }
        _ => Err(format!("{engine_uri}: no engine reached over its API")),
    }
}

/// Run `f` with the Proxmox client of a platform.
fn with_lxc<T>(p: &vr::Platform, cred: &vr::Cred, f: impl FnOnce(&vr::Client) -> Result<T, String>) -> Result<T, String> {
    let http = vr::Curl { timeout: secs("vcft.api.timeout", 30) as u32, ..vr::Curl::for_cred(cred) };
    f(&vr::Client::new(&http, cred, p.clone()))
}

// ── rows ───────────────────────────────────────────────────────────────

fn docker_row(engine_uri: &str, c: &dk::Container) -> Value {
    json!({
        "uri": format!("{engine_uri}/{}", c.name), "engine": engine_uri, "name": c.name, "id": c.id,
        "image": c.image, "state": c.state, "status": c.status, "created": pm_time(c.created), "started": "",
        "exit_code": Value::Null, "ports": c.ports, "labels": c.labels, "owner": ops::owner(&c.labels),
        "pod": "", "networks": c.networks, "command": c.command,
    })
}

fn pm_time(secs: i64) -> String {
    if secs > 0 {
        vcft_podman::json::time_of(secs)
    } else {
        String::new()
    }
}

fn lxc_row(engine_uri: &str, c: &lxc::Ct) -> Value {
    let labels: BTreeMap<String, String> = c.tags.iter().map(|t| (t.clone(), String::new())).collect();
    let status = if c.status == "running" { format!("running, up {}s", c.uptime) } else { c.status.clone() };
    json!({
        "uri": format!("{engine_uri}/{}/{}", c.node, c.vmid), "engine": engine_uri, "name": c.name, "id": c.vmid,
        "image": "", "state": c.state, "status": status, "created": "", "started": "",
        "exit_code": Value::Null, "ports": Vec::<String>::new(), "labels": labels, "owner": Value::Null,
        "pod": "", "networks": Vec::<String>::new(), "command": "",
        "node": c.node, "cpus": c.cpus, "memory_bytes": c.memory_bytes,
    })
}

/// The containers of the API platforms among `entries`: their rows, and
/// the platforms not reached (each warned of, as a list's other engines).
pub fn container_rows(entries: &[Entry], want: &[(String, String)]) -> (Vec<Value>, Vec<Value>, usize) {
    let api: Vec<&Entry> = entries.iter().filter(|e| is_api(&e.uri)).collect();
    let answers = ops::each(&api, |e| match client(&e.uri) {
        Ok(Api::Docker(d)) => d.containers().map(|cs| cs.iter().map(|c| docker_row(&e.uri, c)).collect::<Vec<_>>()).map_err(|x| x.message),
        Ok(Api::Lxc(p, cred)) => with_lxc(&p, &cred, lxc::containers).map(|cs| cs.iter().map(|c| lxc_row(&e.uri, c)).collect()),
        Err(r) => Err(r),
    });
    let (mut rows, mut unreached, mut reached) = (Vec::new(), Vec::new(), 0);
    for (e, a) in api.iter().zip(answers) {
        match a {
            Ok(rs) => {
                reached += 1;
                rows.extend(rs.into_iter().filter(|r| want.iter().all(|(k, v)| r["labels"].get(k).and_then(Value::as_str).is_some_and(|x| v.is_empty() || x == v))));
            }
            Err(reason) => {
                say(msgs::UNREACHED_WARN, &[("engine", &e.uri), ("reason", &reason)]);
                unreached.push(json!({ "engine": e.uri, "reason": reason }));
            }
        }
    }
    (rows, unreached, reached)
}

/// The images of the API platforms among `entries` (a Proxmox platform's
/// container templates are no images of vcft's: none listed).
pub fn image_rows(entries: &[Entry]) -> (Vec<Value>, Vec<Value>, usize) {
    let api: Vec<&Entry> = entries.iter().filter(|e| is_api(&e.uri)).collect();
    let answers = ops::each(&api, |e| match client(&e.uri) {
        Ok(Api::Docker(d)) => d.images().map_err(|x| x.message),
        Ok(Api::Lxc(..)) => Ok(Vec::new()),
        Err(r) => Err(r),
    });
    let (mut rows, mut unreached, mut reached) = (Vec::new(), Vec::new(), 0);
    for (e, a) in api.iter().zip(answers) {
        match a {
            Ok(is) => {
                reached += 1;
                for i in is {
                    let name = i.tags.first().cloned().unwrap_or_default();
                    let short: String = i.id.trim_start_matches("sha256:").chars().take(12).collect();
                    rows.push(json!({
                        "uri": format!("{}/image/{}", e.uri, if name.is_empty() { short.clone() } else { name.clone() }), "engine": e.uri, "id": i.id, "names": i.tags,
                        "digest": i.digests.first().and_then(|d| d.split_once('@')).map(|(_, d)| d.to_string()).unwrap_or_default(),
                        "repo_digests": i.digests, "size": i.size, "created": pm_time(i.created), "containers": i.containers,
                        "labels": BTreeMap::<String, String>::new(), "dangling": i.tags.is_empty(), "snapshot_of": Value::Null,
                    }));
                }
            }
            Err(reason) => {
                say(msgs::UNREACHED_WARN, &[("engine", &e.uri), ("reason", &reason)]);
                unreached.push(json!({ "engine": e.uri, "reason": reason }));
            }
        }
    }
    (rows, unreached, reached)
}

// ── the platforms ──────────────────────────────────────────────────────

/// A platform's row.
pub fn row(e: &Entry) -> Value {
    let p = registry::provider(&e.uri).ok();
    let (id, title, phase) = p.map(|p| (p.id, p.title, p.phase)).unwrap_or(("", "", 0));
    let has = cred_file(&e.uri).exists();
    let (state, transport) = if p.is_none() {
        ("unknown", String::new())
    } else if phase > 0 {
        ("not built", String::new())
    } else if vcft_kube::is(&e.uri) {
        (if has { "configured" } else { "no credentials" }, "https".to_string())
    } else if vcft_nomad::is(&e.uri) {
        match crate::nomad::client(&e.uri) {
            Ok(c) => ("configured", c.endpoint.transport().to_string()),
            Err(_) => ("no credentials", String::new()),
        }
    } else if dk::swarm::is(&e.uri) {
        match crate::swarm::client(&e.uri) {
            Ok(d) => ("configured", d.endpoint.transport().to_string()),
            Err(_) => ("no credentials", String::new()),
        }
    } else if let Some(n) = crate::estate::node_engine(&e.uri) {
        // a node's own Podman: here, or through that node's GUI daemon
        if n.node == crate::estate::this_node() {
            ("local", "local".to_string())
        } else {
            ("on its node", "node api".to_string())
        }
    } else if !is_api(&e.uri) {
        ("local", if e.uri.contains("://") && !e.uri.contains(":///") { "ssh".to_string() } else { "local".to_string() })
    } else {
        match client(&e.uri) {
            Ok(a) => (if has || id == "docker" { "configured" } else { "no credentials" }, a.transport().to_string()),
            Err(_) => ("no credentials", String::new()),
        }
    };
    json!({
        "uri": e.uri, "name": e.name, "provider": id, "title": title, "built": p.is_some() && phase == 0,
        "phase": if phase > 0 { core::phase_name(phase).0 } else { "" }, "state": state, "credentials": has,
        "transport": transport, "labels": e.labels, "added": e.added, "by": e.by, "type": p.map(|p| p.ty.key()).unwrap_or(""),
        "node": crate::estate::node_engine(&e.uri).map(|n| n.node), "reach": crate::estate::node_engine(&e.uri).map(|n| n.node).unwrap_or_else(|| if e.reach.is_empty() { "any".into() } else { e.reach.clone() }),
        "auto": e.auto, "class": crate::classes::class_of(e, &Default::default(), "", ""), "lab_owner": crate::classes::lab_of(e, &Default::default()).1,
    })
}

/// The provider table as a platform list offers it: every engine, the
/// built ones and the ones a later phase builds.
pub fn provider_rows() -> Vec<Value> {
    providers::PROVIDERS
        .iter()
        .map(|p| {
            let (short, long) = core::phase_name(p.phase);
            json!({
                "id": p.id, "title": p.title, "schemes": p.schemes, "built": p.phase == 0,
                "phase": if p.phase > 0 { short } else { "" }, "phase_name": if p.phase > 0 { long } else { "" },
                "form": form(p.id), "keys": keys(p.id), "type": p.ty.key(), "type_title": p.ty.title(),
            })
        })
        .collect()
}

pub fn list(ctx: &Ctx) -> Done {
    let reg = ops::registry()?;
    let rows: Vec<Value> = reg.all().iter().map(row).collect();
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let provs = provider_rows();
    let built: Vec<String> = provs.iter().filter(|p| p["built"] == true).map(|p| s(p, "title")).collect();
    let mut text = if rows.is_empty() {
        "no platform is registered — `aoex vcft add platform --platform <uri>`".to_string()
    } else {
        out::table(
            &["NAME", "PROVIDER", "STATE", "REACHED BY", "CLASS", "URI", "CREDENTIALS"],
            &rows.iter().map(|r| vec![s(r, "name"), s(r, "title"), s(r, "state"), s(r, "reach"), if s(r, "class").is_empty() { "-".into() } else { s(r, "class") }, s(r, "uri"), if r["credentials"] == true { "stored".into() } else { String::new() }]).collect::<Vec<_>>(),
        )
    };
    text.push_str("\n\nproviders:\n");
    text.push_str(&out::table(&["TYPE", "PROVIDER", "CLIENT", "URI"], &provs.iter().map(|p| vec![s(p, "type_title"), s(p, "title"), if p["built"] == true { "built".into() } else { format!("not built (phase {})", s(p, "phase")) }, if s(p, "form").is_empty() { p["schemes"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(|x| format!("{x}://")).collect::<Vec<_>>().join(", ")).unwrap_or_default() } else { s(p, "form") }]).collect::<Vec<_>>()));
    say(msgs::PLATFORMS, &[("count", &rows.len().to_string()), ("built", &built.join(", ")), ("providers", &provs.len().to_string())]);
    ctx.report(&json!({ "file": registry::path().display().to_string(), "store": crate::estate::store(), "node": crate::estate::this_node(), "platforms": rows, "providers": provs, "types": providers::Type::ALL.iter().map(|t| json!({ "key": t.key(), "title": t.title() })).collect::<Vec<_>>(), "count": rows.len() }), &text);
    Ok(())
}

/// `--reach`: a node of the estate (`aoex vvft list nodes`), or empty.
fn reach_of(reach: Option<&String>) -> Result<String, u8> {
    let Some(r) = reach.map(|r| r.trim()).filter(|r| !r.is_empty()) else { return Ok(String::new()) };
    if crate::estate::node(r).is_none() {
        return Err(ops::bad("reach", r, "a node of the estate (`aoex vvft list nodes`)"));
    }
    Ok(r.to_string())
}

fn registry_failed(reason: &str) -> u8 {
    say(msgs::REGISTRY, &[("file", &registry::path().display().to_string()), ("reason", reason)]);
    1
}

fn refused(ctx: &Ctx, target: &str, reason: &str) -> u8 {
    say(msgs::REFUSED, &[("target", target), ("reason", reason)]);
    if !ctx.dry {
        events::record(&ctx.command, target, "refused", reason);
    }
    1
}

pub fn add(ctx: &Ctx, target: Option<&String>, name: Option<&String>, credentials: Option<&String>, labels_: &[String], reach: Option<&String>) -> Done {
    let t = ops::need(target, "the platform", "its endpoint URI — podman:///user, docker://<host>, docker+ssh://<user>@<host>, proxmox://<host> (`aoex vcft list platforms` names every provider's)")?.trim_end_matches('/').to_string();
    let p = registry::provider(&t).map_err(|scheme| {
        say(msgs::NO_SCHEME, &[("target", &t), ("scheme", &scheme), ("schemes", &providers::schemes().join(", "))]);
        1u8
    })?;
    let cred_given = credentials.map(|c| c.trim()).filter(|c| !c.is_empty());
    if !keeps_cred(&t) {
        // Podman (its connection is the caller's own) and a provider not
        // built yet: registered as an engine, no credentials to keep
        if cred_given.is_some() {
            return Err(refused(ctx, &t, &format!("a {} platform takes no credentials{}", p.title, if p.phase > 0 { " (its client is not built yet)" } else { "" })));
        }
        return ops::add_engine(ctx, target, name, labels_, &reach_of(reach)?);
    }
    let reach = reach_of(reach)?;
    let whole = if vcft_kube::is(&t) { matches!(vcft_kube::split(&t), Ok((_, path)) if path.is_empty()) } else if vcft_nomad::is(&t) { matches!(vcft_nomad::split(&t), Some((_, vcft_nomad::Obj::Cluster))) } else if dk::swarm::is(&t) { dk::swarm::split(&t).is_some_and(|(_, path)| path.is_empty()) } else { split(&Registry::default(), &t).filter(|(e, rest)| rest.is_empty() && *e == t).is_some() };
    if !whole {
        say(msgs::NOT_A_URI, &[("target", &t), ("what", &format!("{} platform", p.title)), ("form", form(p.id))]);
        return Err(1);
    }
    let values = match cred_given {
        Some(f) => {
            let c = vr::read_cred(Path::new(f)).map_err(|r| refused(ctx, &t, &r))?;
            check_cred(p.id, &t, &c.values).map_err(|r| refused(ctx, &t, &format!("the credentials {f}: {r}")))?;
            Some(c.values)
        }
        None => None,
    };
    let _held = registry::hold().map_err(|r| registry_failed(&r))?;
    let mut reg = ops::registry()?;
    let known = reg.find(&t).cloned();
    if known.is_some() && values.is_none() {
        say(msgs::REGISTERED, &[("engine", &t), ("name", &known.map(|e| e.name).unwrap_or_default())]);
        return Err(1);
    }
    let lbl: BTreeMap<String, String> = ops::labels(labels_)?.into_iter().filter(|(_, v)| !v.is_empty()).collect();
    let n = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).or_else(|| known.as_ref().map(|e| e.name.clone())).unwrap_or_else(|| registry::default_name(&t));
    let keys_given: Vec<String> = values.as_ref().map(|v| v.iter().filter(|(_, x)| !x.is_empty()).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    let file = cred_file(&t).display().to_string();
    let replaced = known.is_some();
    if ctx.dry {
        let what = match (replaced, values.is_some()) {
            (true, _) => format!("the credentials of {t} would be replaced in {file} (keys {})", keys_given.join(", ")),
            (false, true) => format!("{t} would be registered as {n}, its credentials written to {file} (mode 0600; keys {})", keys_given.join(", ")),
            (false, false) => format!("{t} would be registered as {n}, without credentials"),
        };
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &what)]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": t, "name": n, "credentials_file": file, "keys": keys_given, "changed": false }), &format!("DRY RUN — {what}; nothing was changed"));
        return Ok(());
    }
    let written = match &values {
        Some(v) => write_cred(&t, v).map_err(|r| refused(ctx, &t, &format!("the credentials are not written: {r}")))?,
        None => Vec::new(),
    };
    let entry = match known {
        Some(mut e) => {
            if name.is_some_and(|x| !x.trim().is_empty()) {
                e.name = n.clone();
            }
            if !lbl.is_empty() {
                e.labels = lbl;
            }
            if !reach.is_empty() {
                e.reach = reach.clone();
            }
            if let Some(slot) = reg.engines.iter_mut().find(|x| x.uri == t) {
                *slot = e.clone();
            }
            e
        }
        None => {
            let e = Entry { uri: t.clone(), name: n.clone(), labels: lbl, added: events::now(), by: events::caller(), reach: reach.clone(), ..Entry::default() };
            reg.engines.push(e.clone());
            e
        }
    };
    registry::save(&reg).map_err(|e| registry_failed(&e))?;
    let how = if written.is_empty() { "without credentials".to_string() } else { format!("credentials {} (keys {})", if replaced { "replaced" } else { "stored" }, written.join(", ")) };
    say(if replaced { msgs::PLATFORM_REPLACED } else { msgs::PLATFORM_ADDED }, &[("platform", &t), ("name", &entry.name), ("provider", p.title), ("how", &how)]);
    events::record_with(&ctx.command, &t, "ok", &format!("{} as {} — {how}", if replaced { "credentials replaced" } else { "registered" }, entry.name), json!({ "keys": written }));
    ctx.report(&json!({ "ok": true, "added": !replaced, "replaced": replaced, "platform": row(&entry), "keys": written }), &format!("{t} {} as {} ({}) — {how}", if replaced { "kept" } else { "registered" }, entry.name, p.title));
    Ok(())
}

pub fn remove(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = ops::need(target, "the platform", "its endpoint URI (`aoex vcft list platforms`)")?.trim_end_matches('/').to_string();
    if !keeps_cred(&t) {
        return ops::remove_engine(ctx, target);
    }
    let _held = registry::hold().map_err(|r| registry_failed(&r))?;
    let mut reg = ops::registry()?;
    let Some(i) = reg.engines.iter().position(|e| e.uri == t) else {
        say(msgs::NOT_REGISTERED, &[("engine", &t)]);
        return Err(1);
    };
    let has = cred_file(&t).exists();
    if ctx.dry {
        let what = format!("{t} would be taken off the registry{}", if has { ", its credentials forgotten" } else { "" });
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &what)]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": t, "credentials": has, "changed": false }), &format!("DRY RUN — {what}; nothing was changed"));
        return Ok(());
    }
    reg.engines.remove(i);
    registry::save(&reg).map_err(|e| registry_failed(&e))?;
    let forgotten = forget_cred(&t);
    let how = if forgotten { ", its credentials forgotten" } else { "" };
    say(msgs::PLATFORM_REMOVED, &[("platform", &t), ("how", how)]);
    events::record(&ctx.command, &t, "ok", &format!("taken off the registry{how}"));
    ctx.report(&json!({ "ok": true, "removed": true, "target": t, "credentials_forgotten": forgotten }), &format!("{t} taken off the registry{how} — its containers keep running"));
    Ok(())
}

pub fn verify(ctx: &Ctx, target: Option<&String>) -> Done {
    let t = ops::need(target, "the platform", "its endpoint URI (`aoex vcft list platforms`)")?.trim_end_matches('/').to_string();
    if !is_api(&t) {
        return ops::verify_engine(ctx, target);
    }
    let p = registry::provider(&t).map_err(|_| 1u8)?;
    let read = || -> Result<Value, String> {
        match client(&t)? {
            Api::Docker(d) => {
                let v = d.version().map_err(|e| e.message)?;
                let (cs, is) = (d.containers().map_err(|e| e.message)?, d.images().map_err(|e| e.message)?);
                Ok(json!({ "version": v.version, "api_version": v.api_version, "product": v.product, "os": v.os, "arch": v.arch, "nodes": Value::Null, "containers": cs.len(), "images": is.len(), "transport": d.endpoint.transport(), "address": d.endpoint.address() }))
            }
            Api::Lxc(pf, cred) => {
                let a = with_lxc(&pf, &cred, lxc::about)?;
                Ok(json!({ "version": a.version, "api_version": "", "product": "Proxmox VE", "nodes": a.nodes, "containers": a.containers, "images": Value::Null, "transport": "https", "address": cred.get("URL").map(str::to_string).unwrap_or_else(|| pf.base()) }))
            }
        }
    };
    match read() {
        Ok(mut v) => {
            let what = format!(
                "{} {}{}, {} container(s){}",
                v["product"].as_str().filter(|x| !x.is_empty()).unwrap_or(p.title),
                v["version"].as_str().unwrap_or(""),
                v["nodes"].as_u64().map(|n| format!(", {n} node(s)")).unwrap_or_default(),
                v["containers"],
                v["images"].as_u64().map(|n| format!(", {n} image(s)")).unwrap_or_default()
            );
            say(msgs::PLATFORM_REACHED, &[("platform", &t), ("what", &what), ("address", v["address"].as_str().unwrap_or(""))]);
            if let Some(o) = v.as_object_mut() {
                o.insert("ok".into(), true.into());
                o.insert("reached".into(), true.into());
                o.insert("target".into(), t.clone().into());
                o.insert("provider".into(), p.id.into());
            }
            ctx.report(&v, &format!("{t} reached over {} — {what}", v["address"].as_str().unwrap_or("")));
            Ok(())
        }
        Err(reason) => {
            say(msgs::NOT_REACHED, &[("engine", &t), ("reason", &reason)]);
            ctx.report(&json!({ "ok": false, "reached": false, "target": t, "provider": p.id, "reason": reason }), "");
            Err(1)
        }
    }
}

// ── a container on an API platform ─────────────────────────────────────

/// Said for a command this module does not carry on an API platform: exit 2.
pub fn not_offered(target: &str, command: &str) -> u8 {
    let title = registry::provider(target).map(|p| p.title).unwrap_or("this");
    say(msgs::NOT_OFFERED, &[("command", command), ("target", target), ("provider", title)]);
    2
}

/// The container its object flag names on an API platform.
struct OnApi {
    uri: String,
    engine: String,
    api: Api,
    /// Docker: the container's name; Proxmox: `<node>/<vmid>` as given
    path: String,
}

fn on(target: &str) -> Result<OnApi, u8> {
    let reg = ops::registry()?;
    let t = target.trim().trim_end_matches('/');
    let what = registry::provider(t).map(|p| p.title).unwrap_or("");
    let not_uri = || {
        say(msgs::NOT_A_URI, &[("target", t), ("what", &format!("{what} container")), ("form", if t.starts_with("proxmox") { "proxmox://<host>[:8006]/<node>/<vmid>" } else { "<platform-uri>/<name> — docker:///user/web, docker://<host>/web" })]);
        1u8
    };
    let (engine, path) = split(&reg, t).filter(|(_, p)| !p.is_empty()).ok_or_else(not_uri)?;
    let api = client(&engine).map_err(|r| {
        say(msgs::NOT_REACHED, &[("engine", &engine), ("reason", &r)]);
        1u8
    })?;
    match &api {
        Api::Docker(_) if path.contains('/') => return Err(not_uri()),
        Api::Lxc(..) if lxc::ct_path(&path).is_none() => return Err(not_uri()),
        _ => {}
    }
    Ok(OnApi { uri: t.to_string(), engine, api, path })
}

/// The same for a module of its own: (its URI, its engine's, the engine's API, its path there).
pub fn on_api(target: &str) -> Result<(String, String, Api, String), u8> {
    let o = on(target)?;
    Ok((o.uri, o.engine, o.api, o.path))
}

fn docker_failed(ctx: &Ctx, o: &OnApi, e: &dk::Error) -> u8 {
    match e.kind {
        dk::ErrorKind::NotFound => say(msgs::NO_CONTAINER, &[("name", &o.path), ("engine", &o.engine)]),
        dk::ErrorKind::Unreachable => say(msgs::NOT_REACHED, &[("engine", &o.engine), ("reason", &e.message)]),
        dk::ErrorKind::Failed => say(msgs::FAILED, &[("command", &ctx.command), ("target", &o.uri), ("reason", &e.message)]),
    }
    1
}

fn lxc_failed(ctx: &Ctx, o: &OnApi, reason: &str) -> u8 {
    if reason.starts_with("no container ") {
        say(msgs::NO_CONTAINER, &[("name", &o.path), ("engine", &o.engine)]);
    } else if reason.contains("HTTP ") {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &o.uri), ("reason", reason)]);
    } else {
        say(msgs::NOT_REACHED, &[("engine", &o.engine), ("reason", reason)]);
    }
    1
}

fn find_ct(c: &vr::Client, path: &str) -> Result<lxc::Ct, String> {
    let (node, id) = lxc::ct_path(path).ok_or("no container path")?;
    lxc::current(c, lxc::find(c, &node, &id)?)
}

/// `show container` and `status container`.
pub fn show(ctx: &Ctx, target: &str, status_only: bool) -> Done {
    let o = on(target)?;
    let v = match &o.api {
        Api::Docker(d) => {
            let x = d.container(&o.path).map_err(|e| docker_failed(ctx, &o, &e))?;
            json!({
                "uri": o.uri, "engine": o.engine, "name": x.name, "id": x.id, "image": x.image, "image_id": x.image_id, "state": x.state, "running": x.running,
                "paused": x.paused, "exit_code": x.exit_code, "error": x.error, "created": x.created, "started": x.started, "finished": x.finished,
                "command": x.command, "tty": x.tty, "labels": x.labels, "owner": ops::owner(&x.labels), "hostname": x.hostname, "restart_count": x.restart_count,
            })
        }
        Api::Lxc(p, cred) => {
            let (ct, st) = with_lxc(p, cred, |c| {
                let ct = find_ct(c, &o.path)?;
                let st = lxc::state(c, &ct)?;
                Ok((ct, st))
            })
            .map_err(|r| lxc_failed(ctx, &o, &r))?;
            let mut r = lxc_row(&o.engine, &ct);
            if let Some(m) = r.as_object_mut() {
                m.insert("running".into(), (ct.status == "running").into());
                m.insert("paused".into(), (ct.state == "paused").into());
                m.insert("memory_used_bytes".into(), st["mem"].clone());
                m.insert("uptime".into(), st["uptime"].clone());
                m.insert("ha".into(), st["ha"]["managed"].clone());
            }
            r
        }
    };
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if status_only {
        say(msgs::STATUS, &[("target", &o.uri), ("state", &s("state")), ("detail", "")]);
        ctx.report(&json!({ "uri": o.uri, "state": v["state"], "running": v["running"], "paused": v["paused"], "exit_code": v["exit_code"] }), &format!("{}: {}", o.uri, s("state")));
    } else {
        ctx.report(&v, &format!("{} — {}\nstate: {}\nimage: {}\nid: {}", s("name"), o.uri, s("state"), s("image"), s("id")));
    }
    Ok(())
}

/// The power acts.
pub fn power(ctx: &Ctx, target: &str, op: crate::container::Power, timeout: Option<&String>, signal: Option<&String>) -> Done {
    use crate::container::Power;
    let o = on(target)?;
    let t = match timeout.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
        None => 10,
        Some(x) => fndn_prim::value::Duration::parse(&x).map_err(|_| bad("timeout", &x, "a duration (10s, 1m; a bare number = seconds)"))?.as_secs(),
    };
    let sig = signal.map(|x| x.trim().to_ascii_uppercase()).filter(|x| !x.is_empty()).unwrap_or_else(|| "KILL".into());
    if !sig.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-') {
        return Err(bad("signal", &sig, "a signal's name or number (KILL, TERM, HUP, 9)"));
    }
    match &o.api {
        Api::Docker(d) => {
            let before = d.container(&o.path).map_err(|e| docker_failed(ctx, &o, &e))?;
            ops::not_owned(ctx, &o.uri, &before.labels)?;
            // the same plan as on Podman: what the act does from this state
            let plan = crate::container::power_plan(op, &o.path, &before.state, t, &sig).map_err(|r| refused(ctx, &o.uri, &r))?;
            let act = match op {
                Power::Start => dk::Act::Start,
                Power::Stop => dk::Act::Stop,
                Power::Restart => dk::Act::Restart,
                Power::Kill => dk::Act::Kill,
                Power::Pause => dk::Act::Pause,
                Power::Unpause => dk::Act::Unpause,
            };
            let call = format!("POST {}{}", d.endpoint.address(), Docker::act_path(&o.path, act, Some(t), Some(&sig)));
            if plan.is_none() {
                if ctx.dry {
                    return preview(ctx, &o.uri, &[], &before.state, "nothing to do — the container is already so");
                }
                return ops::done(ctx, &o.uri, &before.state, &before.state, "nothing to do", Value::Null);
            }
            if matches!(op, Power::Start | Power::Restart) {
                crate::checks::before_start(ctx, &o.uri, || {
                    let i = d.images().map_err(|e| e.message)?.into_iter().find(|i| i.id == before.image_id);
                    Ok(crate::checks::Image::new(&before.image, i.map(|i| i.digests.iter().filter_map(|r| r.rsplit_once('@')).map(|(_, g)| g.to_string()).collect()).unwrap_or_default()))
                })?;
            }
            if ctx.dry {
                return preview(ctx, &o.uri, &[call], &before.state, &format!("the container is {}", before.state));
            }
            d.power(&o.path, act, Some(t), Some(&sig)).map_err(|e| {
                events::record(&ctx.command, &o.uri, "failed", &e.message);
                docker_failed(ctx, &o, &e)
            })?;
            let after = d.container(&o.path).map(|x| x.state).unwrap_or_else(|_| "unknown".into());
            ops::done(ctx, &o.uri, &before.state, &after, if op == Power::Kill { &sig } else { "" }, Value::Null)
        }
        Api::Lxc(p, cred) => {
            let ct = with_lxc(p, cred, |c| find_ct(c, &o.path)).map_err(|r| lxc_failed(ctx, &o, &r))?;
            let act = match (op, ct.status.as_str()) {
                (Power::Start, "stopped") => Some(lxc::Act::Start),
                (Power::Start, "running") | (Power::Stop, "stopped") => None,
                (Power::Stop, _) => Some(lxc::Act::Shutdown),
                (Power::Kill, "running") => Some(lxc::Act::Stop),
                (Power::Restart, "running") => Some(lxc::Act::Reboot),
                (Power::Restart, _) => Some(lxc::Act::Start),
                (Power::Pause | Power::Unpause, _) => return Err(refused(ctx, &o.uri, "a Proxmox container is not paused through vcft (start, stop, restart, kill are offered)")),
                (_, s) => return Err(refused(ctx, &o.uri, &format!("the container is {s}"))),
            };
            let Some(act) = act else {
                if ctx.dry {
                    return preview(ctx, &o.uri, &[], &ct.state, "nothing to do — the container is already so");
                }
                return ops::done(ctx, &o.uri, &ct.state, &ct.state, "nothing to do", Value::Null);
            };
            if ctx.dry {
                let (path, form) = lxc::act_call(act, t);
                let call = format!("POST {}{}", vr::proxmox::url(&p.base(), &format!("/nodes/{}/lxc/{}/{path}", ct.node, ct.vmid)), if form.is_empty() { String::new() } else { format!(" ({form})") });
                return preview(ctx, &o.uri, &[call], &ct.state, &format!("the container is {}", ct.state));
            }
            let after = with_lxc(p, cred, |c| {
                lxc::power(c, &ct, act, t)?;
                Ok(find_ct(c, &o.path).map(|x| x.state).unwrap_or_else(|_| "unknown".into()))
            })
            .map_err(|r| {
                events::record(&ctx.command, &o.uri, "failed", &r);
                say(msgs::FAILED, &[("command", &ctx.command), ("target", &o.uri), ("reason", &r)]);
                1u8
            })?;
            ops::done(ctx, &o.uri, &ct.state, &after, &format!("Proxmox {}", act.word()), Value::Null)
        }
    }
}

/// A Proxmox container named by its object flag, for its snapshots.
pub struct LxcAt {
    pub uri: String,
    platform: vr::Platform,
    cred: vr::Cred,
    pub ct: lxc::Ct,
}

impl LxcAt {
    pub fn at(ctx: &Ctx, target: &str) -> Result<LxcAt, u8> {
        let o = on(target)?;
        let Api::Lxc(p, cred) = &o.api else { return Err(not_offered(&o.uri, &ctx.command)) };
        let ct = with_lxc(p, cred, |c| find_ct(c, &o.path)).map_err(|r| lxc_failed(ctx, &o, &r))?;
        Ok(LxcAt { uri: o.uri.clone(), platform: p.clone(), cred: cred.clone(), ct })
    }
    pub fn snapshots(&self) -> Result<Vec<lxc::Snap>, String> {
        with_lxc(&self.platform, &self.cred, |c| lxc::snapshots(c, &self.ct))
    }
    pub fn snapshot_line(&self, name: &str, act: lxc::SnapAct) -> String {
        let (method, path, form) = lxc::snap_call(&self.ct, name, act);
        let form = form.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
        format!("{method} {}{}", vr::proxmox::url(&self.platform.base(), &format!("/nodes/{}/lxc/{}/{path}", self.ct.node, self.ct.vmid)), if form.is_empty() { form } else { format!(" ({form})") })
    }
    pub fn snapshot(&self, name: &str, act: lxc::SnapAct) -> Result<String, String> {
        with_lxc(&self.platform, &self.cred, |c| {
            lxc::snapshot(c, &self.ct, name, act, secs("vcft.api.timeout", 30).max(30) * 20)?;
            Ok(lxc::current(c, self.ct.clone()).map(|x| x.state).unwrap_or_else(|_| "unknown".into()))
        })
    }
}

/// The dry run's report: the API calls it would make, nothing done.
pub fn preview(ctx: &Ctx, target: &str, calls: &[String], state: &str, summary: &str) -> Done {
    for l in calls {
        say(8121, &[("what", l)]);
    }
    say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", summary)]);
    let mut text = format!("DRY RUN — aoex vcft {} {} {target}\n  state now: {state}\n", ctx.command, crate::ops::object_flag(&ctx.command));
    for l in calls {
        text.push_str(&format!("  would call: {l}\n"));
    }
    text.push_str(&format!("  {summary}; nothing was changed"));
    ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": target, "state": state, "would_run": calls, "summary": summary, "changed": false }), &text);
    Ok(())
}

/// `logs container` (Docker; a Proxmox container keeps its log inside).
pub fn logs(ctx: &Ctx, target: &str, follow: bool, tail: Option<&String>) -> Done {
    use std::io::Write;
    let o = on(target)?;
    let n = match tail.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
        None => None,
        Some(x) => Some(x.parse::<u64>().map_err(|_| bad("tail", &x, "a number of lines"))?),
    };
    match &o.api {
        Api::Docker(d) => {
            if ctx.json() && !follow {
                let mut lines = String::new();
                d.logs(&o.path, n, false, &mut |_, b| lines.push_str(&String::from_utf8_lossy(b))).map_err(|e| docker_failed(ctx, &o, &e))?;
                let lines: Vec<&str> = lines.lines().collect();
                ctx.report(&json!({ "uri": o.uri, "lines": lines }), "");
                return Ok(());
            }
            let (mut so, mut se) = (std::io::stdout(), std::io::stderr());
            d.logs(&o.path, n, follow, &mut |s, b| {
                let _ = if s == 2 { se.write_all(b).and_then(|_| se.flush()) } else { so.write_all(b).and_then(|_| so.flush()) };
            })
            .map_err(|e| docker_failed(ctx, &o, &e))
        }
        Api::Lxc(..) => Err(not_offered(&o.uri, &ctx.command)),
    }
}

/// `exec container` — a command, or the session (the console).
pub fn exec(ctx: &Ctx, target: &str, command: Option<&String>, tty: Option<&String>) -> Done {
    let o = on(target)?;
    let cmd = command.map(|c| c.trim().to_string()).unwrap_or_default();
    let interactive = match tty.map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default().as_str() {
        "" => cmd.is_empty() && session::stdin_is_tty(),
        "true" | "yes" | "1" => true,
        "false" | "no" | "0" => false,
        v => return Err(bad("tty", v, "true, false or empty")),
    };
    match &o.api {
        Api::Docker(d) => {
            let x = d.container(&o.path).map_err(|e| docker_failed(ctx, &o, &e))?;
            if x.state != "running" {
                return Err(refused(ctx, &o.uri, &format!("the container is {} — a session needs it running (start container)", x.state)));
            }
            session::docker(ctx, d, &o.uri, &o.path, &cmd, interactive)
        }
        Api::Lxc(p, cred) => {
            if !cmd.is_empty() || !interactive {
                return Err(refused(ctx, &o.uri, "a Proxmox container's console is its terminal: a session (--tty true, no --command), not a command run in it"));
            }
            let http = vr::Curl { timeout: secs("vcft.api.timeout", 30) as u32, ..vr::Curl::for_cred(cred) };
            let c = vr::Client::new(&http, cred, p.clone());
            let ct = find_ct(&c, &o.path).map_err(|r| lxc_failed(ctx, &o, &r))?;
            if ct.status != "running" {
                return Err(refused(ctx, &o.uri, &format!("the container is {} — a session needs it running (start container)", ct.state)));
            }
            session::lxc(ctx, &c, cred, &ct, &o.uri)
        }
    }
}

/// A COMMAND WHOSE its object flag LIES ON AN API PLATFORM: the container commands
/// this module carries there, and the refusal of every other one. `None` =
/// not its call (another engine, a list over every engine, a platform verb).
pub fn route(ctx: &Ctx, path: &str, target: Option<&String>, one: &dyn Fn(&str) -> Option<String>, many: &dyn Fn(&str) -> Vec<String>, follow: bool) -> Option<Done> {
    use crate::container::Power;
    let name = one("name");
    if matches!(path, "list platforms" | "add platform" | "remove platform" | "verify platform") {
        return None;
    }
    let t = target.map(|t| t.trim()).filter(|t| is_api(t))?;
    let (timeout, signal) = (one("timeout"), one("signal"));
    Some(match path {
        "show container" => show(ctx, t, false),
        "status container" => show(ctx, t, true),
        "start container" => power(ctx, t, Power::Start, None, None),
        "stop container" => power(ctx, t, Power::Stop, timeout.as_ref(), None),
        "restart container" => power(ctx, t, Power::Restart, timeout.as_ref(), None),
        "kill container" => power(ctx, t, Power::Kill, None, signal.as_ref()),
        "pause container" => power(ctx, t, Power::Pause, None, None),
        "resume container" => power(ctx, t, Power::Unpause, None, None),
        "logs container" => logs(ctx, t, follow, one("tail").as_ref()),
        "exec container" => exec(ctx, t, one("command").as_ref(), one("tty").as_ref()),
        // the lists gather every engine; a platform's engine verbs are the platform's
        "list containers" | "list images" | "list engines" | "probe engine" | "show engine" | "list events" | "watch events" => return None,
        "verify engine" => verify(ctx, target),
        "add engine" => add(ctx, target, name.as_ref(), None, &many("label"), None),
        "remove engine" => remove(ctx, target),
        other => Err(not_offered(t, other)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    // tests: add platform, verify platform, remove platform, list platforms
    #[test]
    fn a_platform_is_an_api_engine_split_from_its_container() {
        assert!(is_api("docker:///user") && is_api("docker+ssh://app@h1/web") && is_api("proxmox://pve1/pve/200"));
        assert!(!is_api("podman:///user") && !is_api("incus://h2") && !is_api("web"));
        let none = Registry::default();
        assert_eq!(split(&none, "docker:///user/web"), Some(("docker:///user".into(), "web".into())));
        assert_eq!(split(&none, "proxmox://pve1/pve/200"), Some(("proxmox://pve1".into(), "pve/200".into())));
        assert_eq!(split(&none, "proxmox://pve1:8006"), Some(("proxmox://pve1:8006".into(), String::new())));
        let reg = Registry { engines: vec![Entry { uri: "docker://lab".into(), ..Entry::default() }, Entry { uri: "proxmox://127.0.0.1:18006".into(), ..Entry::default() }], ..Registry::default() };
        assert_eq!(split(&reg, "docker://lab/web"), Some(("docker://lab".into(), "web".into())));
        assert_eq!(split(&reg, "proxmox://127.0.0.1:18006/pve/lxc/200"), Some(("proxmox://127.0.0.1:18006".into(), "pve/lxc/200".into())));
        assert_eq!(slug("proxmox://127.0.0.1:18006"), "proxmox_127.0.0.1_18006");
        assert_eq!(slug("docker+ssh://app@h1"), "docker_ssh_app_h1");
        assert_eq!(slug("docker:///user"), "docker__user");
    }

    // tests: add platform
    #[test]
    fn credentials_are_checked_by_their_keys_never_said_by_value() {
        assert_eq!(check_cred("docker", "docker://lab", &map(&[("URL", "unix:///run/user/1000/docker.sock")])), Ok(()));
        assert_eq!(check_cred("docker", "docker://lab", &map(&[("URL", "https://h:2376"), ("INSECURE", "true")])), Ok(()));
        let e = check_cred("docker", "docker://lab", &map(&[("PASSWORD", "s3cret-value")])).unwrap_err();
        assert!(e.contains("PASSWORD") && !e.contains("s3cret-value"), "{e}");
        assert!(check_cred("docker", "docker://lab", &map(&[("INSECURE", "maybe")])).is_err());
        assert!(check_cred("docker", "docker://lab", &map(&[("CA_FILE", "/nonexistent/ca.pem")])).unwrap_err().contains("CA_FILE"));
        assert_eq!(check_cred("proxmox-lxc", "proxmox://pve1", &map(&[("TOKEN_ID", "ao@pve!c"), ("TOKEN", "x")])), Ok(()));
        assert!(check_cred("proxmox-lxc", "proxmox://pve1", &map(&[("TOKEN_ID", "ao@pve!c")])).is_err());
        assert!(check_cred("proxmox-lxc", "proxmox://pve1", &map(&[("USER", "u"), ("PASSWORD", "p"), ("URL", "ftp://x")])).is_err());
        assert!(check_cred("proxmox-lxc", "proxmox://pve1", &map(&[("USER", "u"), ("PASSWORD", "p"), ("CERT_FILE", "/x")])).is_err(), "no client certificate on Proxmox");
        assert!(check_cred("podman", "podman:///user", &map(&[("URL", "x")])).is_err());
    }

    // tests: add platform, verify platform, list containers
    #[test]
    fn credentials_written_are_the_credentials_read() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("proxmox_pve1.env");
        for v in ["plain", "pa ss #word", "it's \"quoted\"", "trail  ", " lead", "a\\b$c", "p$w`\\d #1", "\"q\"", "'q'", "\"pw\" # lab", "'x'y", "p#w", "k=v"] {
            let values = map(&[("PASSWORD", v), ("TOKEN_ID", "ao@pve!c"), ("TOKEN", v), ("URL", "https://pve1:8006"), ("CA_FILE", "")]);
            let text = cred_text(&values).unwrap_or_else(|e| panic!("{v:?}: {e}"));
            assert!(text.starts_with("# a container platform's credentials — written by `aoex vcft add platform` (mode 0600)\n"), "{text}");
            vr::write_private(&f, &text).unwrap();
            let c = vr::read_cred(&f).unwrap_or_else(|e| panic!("{v:?} is refused: {e}"));
            assert_eq!((c.get("PASSWORD"), c.get("TOKEN"), c.get("TOKEN_ID"), c.get("URL"), c.get("CA_FILE")), (Some(v), Some(v), Some("ao@pve!c"), Some("https://pve1:8006"), None), "{v:?}");
            // the Kubernetes reader (the fleet's env dialect) reads the same file to the same values
            assert_eq!(vcft_kube::cred::parse_env(&text).get("TOKEN").map(String::as_str), Some(v), "{v:?}");
        }
        // a value no line of the file can say is refused by its key, never written as another value
        for v in ["a'b\"c #d", "\"a'b\"", "two\nlines"] {
            let e = cred_text(&map(&[("USER", "u@pve"), ("PASSWORD", v)])).unwrap_err();
            assert!(e.contains("`PASSWORD`") && !e.contains("c #d") && !e.contains("a'b") && !e.contains("lines"), "{e}");
        }
    }

    // tests: list platforms
    #[test]
    fn every_provider_is_offered_built_or_with_its_phase() {
        let rows = provider_rows();
        assert_eq!(rows.len(), providers::PROVIDERS.len());
        let of = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap().clone();
        for id in ["podman", "docker", "proxmox-lxc"] {
            assert_eq!((of(id)["built"].as_bool(), of(id)["phase"].as_str()), (Some(true), Some("")), "{id}");
            assert!(!of(id)["form"].as_str().unwrap().is_empty());
        }
        // one whose client a later phase builds: named with it, no form, no keys
        for later in rows.iter().filter(|r| r["built"] == false) {
            assert!(!later["phase"].as_str().unwrap().is_empty() && later["keys"].as_array().unwrap().is_empty());
        }
        assert!(of("docker")["keys"].as_array().unwrap().iter().any(|k| k == "CERT_FILE"));
    }
}
