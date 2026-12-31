//! REGISTRIES AS CONNECTIONS — `add registry`, `update registry`, `remove
//! registry`, `list registries`, `show registry`, `list repositories`,
//! `list tags`, and `copy image` between two of them.
//!
//! A registry is `oci://<host>[:<port>]`; a repository of it
//! `oci://<host>[:<port>]/<repository>`; an image `…/<repository>:<tag>` or
//! `…@sha256:<digest>`. The registries vcft knows are rows of
//! `registries.yaml` in vcft's directory (the estate store's `vcft/`, else
//! `$AO_HOME/config/vcft`): the address, a short name and — never a secret —
//! where its login is: a `safe://` reference to `<user>:<password>`, or
//! nothing, which is the engine's own login (`podman login`: the engine's
//! auth file) and, where that has none, no login at all.
//!
//! A registry need not be registered to be asked: `list repositories`,
//! `list tags` and `copy image` take any `oci://` address, with the
//! engine's own login.
//!
//! The registry is asked over its API (distribution spec v2, `vcft-images`):
//! `/v2/`, `/v2/_catalog`, `/v2/<repository>/tags/list`, page by page. A
//! registry on this host may speak plain HTTP, every other one HTTPS.
//!
//! `copy image` hands the copy to skopeo (`skopeo copy --all`: every
//! platform of a multi-platform image, layer by layer from registry to
//! registry, nothing kept on this host) and then asks both registries for
//! the digest: the copy is done when the target names the source's digest.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_images::registry::Client;
use vcft_lib_core::{self as core, surface::FAMILY};

use crate::ops::{bad, need, refuse, say, Ctx, Done};
use crate::{events, msgs, out};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Entry {
    /// `oci://quay.io`
    pub uri: String,
    #[serde(default)]
    pub name: String,
    /// where its login is: a `safe://` reference; empty = the engine's own
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub credentials: String,
    #[serde(default)]
    pub added: String,
    #[serde(default)]
    pub by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct File {
    #[serde(default)]
    registries: Vec<Entry>,
}

pub fn path() -> PathBuf {
    crate::estate::vcft_dir().join("registries.yaml")
}

fn load() -> Result<Vec<Entry>, String> {
    load_from(&path())
}

fn load_from(p: &std::path::Path) -> Result<Vec<Entry>, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => serde_yaml::from_str::<File>(&t).map(|f| f.registries).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// THE LIST CHANGED: read, changed and written under its lock. What a command read before it asked a registry may be
/// old by then.
fn change(p: &std::path::Path, with: impl FnOnce(&mut Vec<Entry>)) -> Result<(), String> {
    let _lock = fndn_prim::durable::StoreLock::exclusive(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut all = load_from(p)?;
    with(&mut all);
    save(p, all)
}

fn save(p: &std::path::Path, registries: Vec<Entry>) -> Result<(), String> {
    let no = |e: std::io::Error| format!("{}: {e}", p.display());
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(no)?;
    }
    let text = serde_yaml::to_string(&File { registries }).map_err(|e| e.to_string())?;
    fndn_prim::durable::atomic_write(p, text.as_ref(), 0o666).map_err(no)
}

/// What an `oci://` address names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// `quay.io`, `localhost:5000`
    pub registry: String,
    /// `team/web`; empty = the registry itself
    pub repository: String,
    /// `1.2`, or `sha256:…` after an `@`; empty = none named
    pub reference: String,
}

impl Address {
    pub fn registry_uri(&self) -> String {
        format!("oci://{}", self.registry)
    }
    /// `quay.io/team/web`
    pub fn name(&self) -> String {
        format!("{}/{}", self.registry, self.repository)
    }
    /// as a container tool names it: `quay.io/team/web:1.2`, `quay.io/team/web@sha256:…`
    pub fn image(&self) -> String {
        match self.reference.as_str() {
            "" => self.name(),
            r if r.starts_with("sha256:") => format!("{}@{r}", self.name()),
            r => format!("{}:{r}", self.name()),
        }
    }
}

/// `oci://quay.io/team/web:1.2` in its parts, or why it is none.
pub fn address(uri: &str) -> Result<Address, String> {
    let rest = uri.trim().strip_prefix("oci://").ok_or("an address of a registry starts with oci:// (oci://quay.io, oci://quay.io/team/web:1.2)")?.trim_end_matches('/');
    let (registry, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host_ok = !registry.is_empty() && registry.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !host_ok {
        return Err(format!("`{registry}` is no registry's host (quay.io, localhost:5000)"));
    }
    let (repository, reference) = match path.split_once('@') {
        Some((r, d)) => (r, d),
        None => match path.rsplit_once(':') {
            Some((r, t)) if !t.contains('/') => (r, t),
            _ => (path, ""),
        },
    };
    let name_ok = |s: &str| s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-' | '/')) && !s.starts_with('/') && !s.ends_with('/') && !s.contains("//");
    if !name_ok(repository) {
        return Err(format!("`{repository}` is no repository's name (lower-case letters, digits, . _ - and /)"));
    }
    if path.contains('@') && !(reference.starts_with("sha256:") && reference.len() == 71) {
        return Err(format!("`{reference}` is no digest (sha256:<64 hex digits>)"));
    }
    if !reference.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':')) {
        return Err(format!("`{reference}` is no tag"));
    }
    Ok(Address { registry: registry.to_string(), repository: repository.to_string(), reference: reference.to_string() })
}

fn registry_only(ctx: &Ctx, target: Option<&String>) -> Result<Address, u8> {
    let t = need(target, "the registry", "oci://<registry> (oci://quay.io, oci://localhost:5000)")?;
    let a = address(t).map_err(|e| bad("target", t, &e))?;
    if !a.repository.is_empty() {
        return Err(refuse(ctx, t, &format!("a registry is its host alone: oci://{}", a.registry)));
    }
    Ok(a)
}

/// A login: the user and the password.
type Login = Option<(String, String)>;

/// The login of a registry: its entry's reference resolved, else the
/// engine's own, else none — and the word for where it came from.
fn login(entry: Option<&Entry>, name: &str) -> Result<(Login, &'static str), String> {
    if let Some(r) = entry.map(|e| e.credentials.as_str()).filter(|r| !r.is_empty()) {
        let v = command_spec::safe_ref::resolve(r, "vcft", &format!("the login of the registry {name}"))?;
        let text = v.text().ok_or_else(|| format!("{r}: the login is no text"))?.trim().to_string();
        let (u, p) = text.split_once(':').ok_or_else(|| format!("{r}: the login is not <user>:<password>"))?;
        return Ok((Some((u.to_string(), p.to_string())), "safe"));
    }
    Ok(match Client::engine_login(name) {
        Some(l) => (Some(l), "engine"),
        None => (None, "none"),
    })
}

/// The short name a registry gets when none is given: the first word of
/// its host (`quay.io` → `quay`); an address or `localhost` whole, with its port.
pub fn default_name(registry: &str) -> String {
    let host = registry.split(':').next().unwrap_or(registry);
    if host == "localhost" || host.starts_with('[') || host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return registry.replace([':', '[', ']'], "-").trim_matches('-').to_string();
    }
    host.split('.').next().unwrap_or(host).to_string()
}

fn find<'a>(all: &'a [Entry], a: &Address) -> Option<&'a Entry> {
    all.iter().find(|e| e.uri == a.registry_uri())
}

fn store_failed(e: &str) -> u8 {
    say(msgs::REGISTRY, &[("file", &path().display().to_string()), ("reason", e)]);
    1
}

fn failed(ctx: &Ctx, target: &str, reason: &str) -> u8 {
    say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", reason)]);
    if !ctx.dry {
        events::record(&ctx.command, target, "failed", reason);
    }
    1
}

fn credentials_word(e: &Entry) -> String {
    if e.credentials.is_empty() { "the engine's login".into() } else { e.credentials.clone() }
}

fn row(e: &Entry) -> Value {
    json!({ "uri": e.uri, "name": e.name, "credentials": if e.credentials.is_empty() { Value::Null } else { json!(e.credentials) }, "added": e.added, "by": e.by })
}

fn checked_ref(r: Option<&String>) -> Result<Option<String>, u8> {
    match r.map(|r| r.trim().to_string()) {
        None => Ok(None),
        Some(r) if r.is_empty() || command_spec::safe_ref::is_ref(&r) => Ok(Some(r)),
        Some(r) => Err(bad("credentials", &"*".repeat(r.len().min(8)), "a reference, never the login itself: safe://<path> of a secret that holds <user>:<password>; empty = the engine's own login")),
    }
}

/// The rows `list registries` shows: name, address, where the login is, when and by whom added.
fn listed(all: &[Entry]) -> Vec<Vec<String>> {
    all.iter().map(|e| vec![e.name.clone(), e.uri.clone(), credentials_word(e), e.added.clone(), e.by.clone()]).collect()
}

fn known(n: usize) -> String {
    format!("{n} registr{} known", if n == 1 { "y" } else { "ies" })
}

pub fn list(ctx: &Ctx) -> Done {
    let all = load().map_err(|e| store_failed(&e))?;
    let text = out::table(&["NAME", "REGISTRY", "CREDENTIALS", "ADDED", "BY"], &listed(&all));
    say(msgs::SUMMARY, &[("target", &path().display().to_string()), ("summary", &known(all.len()))]);
    ctx.report(&json!({ "file": path().display().to_string(), "registries": all.iter().map(row).collect::<Vec<_>>() }), &text);
    Ok(())
}

/// What the registry says of itself now.
fn asked(http: &fndn_http::Http, entry: Option<&Entry>, a: &Address) -> Result<Value, String> {
    let (login, from) = login(entry, &a.registry)?;
    let p = Client::of_registry(http, &a.registry, login).ping()?;
    Ok(json!({ "reached": true, "url": p.base, "api": p.api, "kind": p.kind, "auth": p.auth, "login": from, "signed_in": p.signed_in, "tls": p.base.starts_with("https://") }))
}

/// The entry `add registry` / `update registry` keeps, where it stands in
/// the list (`None` = a new one) and the word for what happens — or why not.
fn entry_of(all: &[Entry], a: &Address, name: Option<&String>, reference: Option<String>, update: bool) -> Result<(Entry, Option<usize>, &'static str), String> {
    let uri = a.registry_uri();
    let at = all.iter().position(|e| e.uri == uri);
    if update && at.is_none() {
        return Err("no such registry is known — `aoex vcft list registries` lists them, `add registry` adds one".into());
    }
    if update && name.is_none() && reference.is_none() {
        return Err("nothing to change: --name, --credentials".into());
    }
    let mut e = at.map(|i| all[i].clone()).unwrap_or_else(|| Entry { uri: uri.clone(), ..Entry::default() });
    if let Some(n) = name.map(|n| n.trim()).filter(|n| !n.is_empty()) {
        e.name = n.to_string();
    }
    if e.name.is_empty() {
        e.name = default_name(&a.registry);
    }
    if let Some(other) = all.iter().find(|x| x.name == e.name && x.uri != uri) {
        return Err(format!("the name {} is {}'s", e.name, other.uri));
    }
    // --credentials given replaces the reference; a registry added again without it keeps none
    if let Some(r) = reference {
        e.credentials = r;
    } else if !update {
        e.credentials.clear();
    }
    let word = if update { "changed" } else if at.is_some() { "replaced" } else { "added" };
    Ok((e, at, word))
}

pub fn add(ctx: &Ctx, target: Option<&String>, name: Option<&String>, credentials: Option<&String>, update: bool) -> Done {
    let a = registry_only(ctx, target)?;
    let uri = a.registry_uri();
    let reference = checked_ref(credentials)?;
    let all = load().map_err(|e| store_failed(&e))?;
    let (mut e, _, word) = entry_of(&all, &a, name, reference, update).map_err(|why| refuse(ctx, &uri, &why))?;
    let summary = format!("registry {} {word}: its name {}, its login {}", uri, e.name, credentials_word(&e));
    if ctx.dry {
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &summary.replace(word, &format!("would be {word}")))]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": uri, "registry": row(&e), "changed": false }), &format!("DRY RUN — {}; nothing was changed", summary.replace(word, &format!("would be {word}"))));
        return Ok(());
    }
    // it is asked before it is kept: an address no registry answers at is not kept
    let said = asked(fndn_http::Http::blocking(), Some(&e), &a).map_err(|err| failed(ctx, &uri, &err))?;
    e.added = events::now();
    e.by = events::caller();
    change(&path(), |all| match all.iter().position(|x| x.uri == e.uri) {
        Some(i) => all[i] = e.clone(),
        None => all.push(e.clone()),
    })
    .map_err(|err| store_failed(&err))?;
    say(msgs::SUMMARY, &[("target", &uri), ("summary", &format!("{word}: its name {}, its login {} — it answers ({}, {})", e.name, credentials_word(&e), said["kind"].as_str().unwrap_or(""), if said["signed_in"] == true { "the login taken" } else { "the login NOT taken" }))]);
    events::record(&ctx.command, &uri, "ok", &summary);
    ctx.report(&json!({ "ok": true, "command": ctx.command, "target": uri, "registry": row(&e), "now": said, "changed": true }), &summary);
    Ok(())
}

/// Where the registry `remove registry` drops stands in the list, or why none.
fn removed_at(all: &[Entry], a: &Address) -> Result<usize, String> {
    let uri = a.registry_uri();
    all.iter().position(|e| e.uri == uri).ok_or_else(|| "no such registry is known — `aoex vcft list registries` lists them".to_string())
}

pub fn remove(ctx: &Ctx, target: Option<&String>) -> Done {
    let a = registry_only(ctx, target)?;
    let uri = a.registry_uri();
    let all = load().map_err(|e| store_failed(&e))?;
    let i = removed_at(&all, &a).map_err(|why| refuse(ctx, &uri, &why))?;
    let summary = format!("registry {uri} ({}) removed from vcft's registries — the registry and its images are untouched", all[i].name);
    if ctx.dry {
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &summary.replace("removed", "would be removed"))]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "target": uri, "changed": false }), &format!("DRY RUN — {}; nothing was changed", summary.replace("removed", "would be removed")));
        return Ok(());
    }
    change(&path(), |all| all.retain(|e| e.uri != uri)).map_err(|e| store_failed(&e))?;
    say(msgs::SUMMARY, &[("target", &uri), ("summary", "removed from vcft's registries — the registry and its images are untouched")]);
    events::record(&ctx.command, &uri, "ok", &summary);
    ctx.report(&json!({ "ok": true, "command": ctx.command, "target": uri, "changed": true }), &summary);
    Ok(())
}

pub fn show(ctx: &Ctx, target: Option<&String>) -> Done {
    let a = registry_only(ctx, target)?;
    let uri = a.registry_uri();
    let all = load().map_err(|e| store_failed(&e))?;
    let entry = find(&all, &a);
    let now = match asked(fndn_http::Http::blocking(), entry, &a) {
        Ok(v) => v,
        Err(e) => json!({ "reached": false, "reason": e }),
    };
    let j = json!({ "uri": uri, "registered": entry.is_some(), "name": entry.map(|e| e.name.clone()), "credentials": entry.filter(|e| !e.credentials.is_empty()).map(|e| e.credentials.clone()), "added": entry.map(|e| e.added.clone()), "by": entry.map(|e| e.by.clone()), "now": now });
    ctx.report(&j, &serde_yaml::to_string(&j).unwrap_or_default());
    if now["reached"] == false {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &uri), ("reason", now["reason"].as_str().unwrap_or(""))]);
        return Err(1);
    }
    Ok(())
}

fn limit_of(limit: Option<&String>) -> Result<usize, u8> {
    match limit.map(|l| l.trim()).filter(|l| !l.is_empty()) {
        Some(l) => l.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| bad("limit", l, "a number above 0")),
        None => Ok(1000),
    }
}

pub fn repositories(ctx: &Ctx, target: Option<&String>, limit: Option<&String>) -> Done {
    let a = registry_only(ctx, target)?;
    let uri = a.registry_uri();
    let limit = limit_of(limit)?;
    let all = load().map_err(|e| store_failed(&e))?;
    let (login, _) = login(find(&all, &a), &a.registry).map_err(|e| failed(ctx, &uri, &e))?;
    let http = fndn_http::Http::blocking();
    let (names, more) = Client::of_registry(&http, &a.registry, login).catalog(limit).map_err(|e| {
        // the large public registries give no catalogue: that is theirs to decide
        failed(ctx, &uri, &format!("{e} — a registry may keep its catalogue to itself (Docker Hub, Quay, GHCR do): name the repository (`list tags --repository {uri}/<repository>`)"))
    })?;
    let text = out::table(&["REPOSITORY", "URI"], &names.iter().map(|n| vec![n.clone(), format!("{uri}/{n}")]).collect::<Vec<_>>());
    say(msgs::SUMMARY, &[("target", &uri), ("summary", &format!("{} repositor{}{}", names.len(), if names.len() == 1 { "y" } else { "ies" }, if more { format!(" — more are there (--limit {limit})") } else { String::new() }))]);
    ctx.report(&json!({ "registry": uri, "repositories": names.iter().map(|n| json!({ "name": n, "uri": format!("{uri}/{n}") })).collect::<Vec<_>>(), "more": more }), &text);
    Ok(())
}

pub fn tags(ctx: &Ctx, target: Option<&String>, limit: Option<&String>) -> Done {
    let t = need(target, "the repository", "oci://<registry>/<repository> (oci://quay.io/team/web)")?;
    let a = address(t).map_err(|e| bad("target", t, &e))?;
    if a.repository.is_empty() || !a.reference.is_empty() {
        return Err(refuse(ctx, t, "the tags are a repository's: oci://<registry>/<repository>, without a tag"));
    }
    let limit = limit_of(limit)?;
    let all = load().map_err(|e| store_failed(&e))?;
    let uri = format!("oci://{}", a.name());
    let (login, _) = login(find(&all, &a), &a.name()).map_err(|e| failed(ctx, &uri, &e))?;
    let http = fndn_http::Http::blocking();
    let (names, more) = Client::with(&http, &a.name(), login).tags(limit).map_err(|e| failed(ctx, &uri, &e))?;
    let text = out::table(&["TAG", "IMAGE"], &names.iter().map(|n| vec![n.clone(), format!("{uri}:{n}")]).collect::<Vec<_>>());
    say(msgs::SUMMARY, &[("target", &uri), ("summary", &format!("{} tag(s){}", names.len(), if more { format!(" — more are there (--limit {limit})") } else { String::new() }))]);
    ctx.report(&json!({ "repository": uri, "tags": names.iter().map(|n| json!({ "tag": n, "image": format!("{uri}:{n}") })).collect::<Vec<_>>(), "more": more }), &text);
    Ok(())
}

/// The skopeo program: the setting vcft.images.skopeo.
fn skopeo() -> String {
    core::setting(&FAMILY, "vcft.images.skopeo").filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "skopeo".into())
}

/// `skopeo copy` of one image to another; `plain_*`: that side speaks plain
/// HTTP (a registry on this host); `authfile`: the logins it reads.
pub fn copy_call(from: &Address, to: &Address, plain_from: bool, plain_to: bool, authfile: Option<&str>) -> Vec<String> {
    let mut a = vec!["copy".to_string(), "--all".to_string(), "--quiet".to_string()];
    if let Some(f) = authfile {
        a.extend(["--authfile".to_string(), f.to_string()]);
    }
    if plain_from {
        a.push("--src-tls-verify=false".into());
    }
    if plain_to {
        a.push("--dest-tls-verify=false".into());
    }
    a.extend([format!("docker://{}", from.image()), format!("docker://{}", to.image())]);
    a
}

/// The logins a copy needs as an auth file of their own (mode 0600, in a
/// directory only its owner enters); gone when this is dropped.
struct AuthFile(PathBuf);

impl AuthFile {
    fn new(logins: &[(&str, &(String, String))]) -> Result<AuthFile, String> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let base = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let d = base.join(format!("vcft-copy-{}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        let made = AuthFile(d);
        let text = vcft_images::registry::auth_document(&logins.iter().map(|(r, (u, p))| (*r, u.as_str(), p.as_str())).collect::<Vec<_>>());
        let mut f = std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(made.file()).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut f, text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(made)
    }
    fn file(&self) -> PathBuf {
        self.0.join("auth.json")
    }
}

impl Drop for AuthFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn copy(ctx: &Ctx, source: Option<&String>, target: Option<&String>) -> Done {
    let s = need(source, "the image copied", "--source oci://<registry>/<repository>:<tag>")?;
    let t = need(target, "where it is copied to", "--target oci://<registry>/<repository>[:<tag>]")?;
    let from = address(s).map_err(|e| bad("source", s, &e))?;
    let mut to = address(t).map_err(|e| bad("target", t, &e))?;
    if from.repository.is_empty() || from.reference.is_empty() {
        return Err(bad("source", s, "an image: its repository and its tag or digest (oci://quay.io/team/web:1.2)"));
    }
    // a registry alone: the same repository there; no tag: the source's
    if to.repository.is_empty() {
        to.repository = from.repository.clone();
    }
    if to.reference.is_empty() {
        if from.reference.starts_with("sha256:") {
            return Err(bad("target", t, "a copy by digest needs the tag it gets there (oci://<registry>/<repository>:<tag>)"));
        }
        to.reference = from.reference.clone();
    }
    if to.reference.starts_with("sha256:") {
        return Err(bad("target", t, "the copy is named by a tag: its digest is the source's"));
    }
    let (from_uri, to_uri) = (format!("oci://{}", from.image()), format!("oci://{}", to.image()));
    if from.image() == to.image() {
        return Err(refuse(ctx, &to_uri, "the source and the target are the same image"));
    }
    let all = load().map_err(|e| store_failed(&e))?;
    let http = fndn_http::Http::blocking();
    let side = |a: &Address| -> Result<(Client<'_>, Login, &'static str), String> {
        let (l, word) = login(find(&all, a), &a.name())?;
        Ok((Client::with(&http, &a.name(), l.clone()), l, word))
    };
    let (src, src_login, src_word) = side(&from).map_err(|e| failed(ctx, &from_uri, &e))?;
    let (dst, dst_login, dst_word) = side(&to).map_err(|e| failed(ctx, &to_uri, &e))?;
    let (plain_from, plain_to) = (src.plain(), dst.plain());
    // the source is read first: an image that is not there is refused before anything is written
    let digest = src.digest(&from.reference).map_err(|e| failed(ctx, &from_uri, &e))?.ok_or_else(|| refuse(ctx, &from_uri, "no such image in its registry"))?;
    // the logins safe holds are handed to skopeo in a file of their own; the engine's own it reads itself
    let safe: Vec<(&str, &(String, String))> = [(src_word, from.registry.as_str(), &src_login), (dst_word, to.registry.as_str(), &dst_login)].into_iter().filter(|(w, _, _)| *w == "safe").filter_map(|(_, r, l)| l.as_ref().map(|l| (r, l))).collect();
    let shown = copy_call(&from, &to, plain_from, plain_to, if safe.is_empty() { None } else { Some("<the logins from safe>") });
    let line = command_spec::dry_run::quoted(&std::iter::once(skopeo()).chain(shown).collect::<Vec<_>>());
    if ctx.dry {
        say(8121, &[("what", &line)]);
        let summary = format!("{from_uri} ({digest}) would be copied to {to_uri}");
        say(8120, &[("command", &format!("aoex vcft {}", ctx.command)), ("summary", &summary)]);
        ctx.report(&json!({ "dry_run": true, "command": ctx.command, "source": from_uri, "target": to_uri, "digest": digest, "would_run": [line], "changed": false }), &format!("DRY RUN — aoex vcft {}\n  would run: {line}\n  {summary}; nothing was changed", ctx.command));
        return Ok(());
    }
    let dir = if safe.is_empty() { None } else { Some(AuthFile::new(&safe).map_err(|e: String| failed(ctx, &to_uri, &e))?) };
    let authfile = dir.as_ref().map(|d| d.file().display().to_string());
    let call = copy_call(&from, &to, plain_from, plain_to, authfile.as_deref());
    let started = std::time::Instant::now();
    let done = std::process::Command::new(skopeo()).args(&call).stdin(std::process::Stdio::null()).output();
    drop(dir);
    let done = done.map_err(|e| failed(ctx, &to_uri, &format!("{}: {e} — the copy between registries is skopeo's: install it on this host, or name it (the setting vcft.images.skopeo)", skopeo())))?;
    if !done.status.success() {
        let why = String::from_utf8_lossy(&done.stderr).lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("no reason given").to_string();
        return Err(failed(ctx, &to_uri, &format!("skopeo: {why}")));
    }
    // done when the target names the source's digest
    let there = dst.digest(&to.reference).map_err(|e| failed(ctx, &to_uri, &e))?;
    if there.as_deref() != Some(digest.as_str()) {
        return Err(failed(ctx, &to_uri, &format!("after the copy the target names {} — the source is {digest}", there.as_deref().unwrap_or("nothing"))));
    }
    let seconds = started.elapsed().as_secs();
    let summary = format!("{from_uri} copied to {to_uri} in {seconds} s — both name {digest}");
    say(msgs::SUMMARY, &[("target", &to_uri), ("summary", &format!("copied from {from_uri} in {seconds} s — both name {digest}"))]);
    events::record_with(&ctx.command, &to_uri, "ok", &summary, json!({ "source": from_uri, "digest": digest }));
    ctx.report(&json!({ "ok": true, "command": ctx.command, "source": from_uri, "target": to_uri, "digest": digest, "seconds": seconds, "changed": true }), &summary);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_calls_at_once_lose_no_registry() {
        let d = std::env::temp_dir().join(format!("ao-vcft-reg-many-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::thread::scope(|s| {
            for i in 0..8u64 {
                let d = &d;
                s.spawn(move || {
                    for k in 0..10u64 {
                        change(&d.join("r.yaml"), |all| all.push(Entry { uri: format!("oci://h{i}-{k}"), ..Entry::default() })).unwrap();
                    }
                });
            }
        });
        assert_eq!(load_from(&d.join("r.yaml")).unwrap().len(), 80);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn a(registry: &str, repository: &str, reference: &str) -> Address {
        Address { registry: registry.into(), repository: repository.into(), reference: reference.into() }
    }

    // tests: add registry, list tags, copy image
    #[test]
    fn an_address_is_its_registry_its_repository_and_its_tag_or_digest() {
        assert_eq!(address("oci://quay.io"), Ok(a("quay.io", "", "")));
        assert_eq!(address("oci://quay.io/"), Ok(a("quay.io", "", "")));
        assert_eq!(address("oci://localhost:5000/team/web"), Ok(a("localhost:5000", "team/web", "")), "a registry's port is no tag");
        assert_eq!(address("oci://quay.io/team/web:1.2"), Ok(a("quay.io", "team/web", "1.2")));
        let d = format!("sha256:{}", "a".repeat(64));
        assert_eq!(address(&format!("oci://quay.io/team/web@{d}")), Ok(a("quay.io", "team/web", &d)));
        assert_eq!(a("quay.io", "team/web", &d).image(), format!("quay.io/team/web@{d}"));
        assert_eq!(a("quay.io", "team/web", "1.2").image(), "quay.io/team/web:1.2");
        assert_eq!(a("quay.io", "team/web", "1.2").registry_uri(), "oci://quay.io");
        for bad in ["quay.io/team/web", "docker://quay.io/web", "oci://", "oci://quay.io/Team/Web", "oci://quay.io/web@sha256:short", "oci://quay.io//web", "oci://qu ay.io/web", "oci://quay.io/web:a b"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    // tests: copy image
    #[test]
    fn a_copy_is_skopeos_with_every_platform_and_plain_http_only_where_the_registry_speaks_it() {
        let (from, to) = (a("quay.io", "team/web", "1.2"), a("localhost:5000", "mirror/web", "1.2"));
        assert_eq!(copy_call(&from, &to, false, true, None), ["copy", "--all", "--quiet", "--dest-tls-verify=false", "docker://quay.io/team/web:1.2", "docker://localhost:5000/mirror/web:1.2"]);
        assert_eq!(copy_call(&to, &from, true, false, Some("/run/x/auth.json")), ["copy", "--all", "--quiet", "--authfile", "/run/x/auth.json", "--src-tls-verify=false", "docker://localhost:5000/mirror/web:1.2", "docker://quay.io/team/web:1.2"]);
    }

    // tests: copy image
    #[test]
    fn the_logins_of_a_copy_are_a_file_of_their_own_only_its_owner_reads() {
        use std::os::unix::fs::PermissionsExt;
        let l = ("u".to_string(), "p".to_string());
        let d = AuthFile::new(&[("quay.io", &l)]).unwrap();
        let f = d.file();
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["auths"]["quay.io"]["auth"], "dTpw");
        let kept = d.0.clone();
        drop(d);
        assert!(!kept.exists(), "the file is gone with the copy");
    }

    // tests: add registry
    #[test]
    fn a_registry_without_a_name_is_named_after_its_host() {
        assert_eq!(default_name("quay.io"), "quay");
        assert_eq!(default_name("registry.example.net:5000"), "registry");
        assert_eq!(default_name("localhost:5000"), "localhost-5000");
        assert_eq!(default_name("127.0.0.1:5000"), "127.0.0.1-5000");
        assert_eq!(default_name("10.0.0.7"), "10.0.0.7");
    }

    // tests: add registry
    #[test]
    fn a_login_is_named_by_reference_never_given() {
        assert_eq!(checked_ref(None), Ok(None));
        assert_eq!(checked_ref(Some(&String::new())), Ok(Some(String::new())));
        assert_eq!(checked_ref(Some(&"safe://vcft/registries/quay".to_string())), Ok(Some("safe://vcft/registries/quay".into())));
        assert!(checked_ref(Some(&"bs29:secret".to_string())).is_err());
    }

    fn kept(uri: &str, name: &str, credentials: &str) -> Entry {
        Entry { uri: uri.into(), name: name.into(), credentials: credentials.into(), added: "2026-12-13T10:00:00Z".into(), by: "bs29".into() }
    }

    // tests: list registries
    #[test]
    fn the_list_of_registries_names_each_with_where_its_login_is() {
        let all = [kept("oci://quay.io", "quay", "safe://vcft/registries/quay"), kept("oci://localhost:5000", "localhost-5000", "")];
        let rows = listed(&all);
        assert_eq!(rows[0], ["quay", "oci://quay.io", "safe://vcft/registries/quay", "2026-12-13T10:00:00Z", "bs29"]);
        assert_eq!(rows[1][2], "the engine's login", "no reference = the engine's own login, never a secret");
        assert_eq!(row(&all[1])["credentials"], Value::Null);
        assert_eq!(known(0), "0 registries known");
        assert_eq!(known(1), "1 registry known");
        assert_eq!(known(2), "2 registries known");
        assert!(listed(&[]).is_empty());
        // the file as it is kept round-trips, a login reference and all
        let text = serde_yaml::to_string(&File { registries: all.to_vec() }).unwrap();
        assert_eq!(serde_yaml::from_str::<File>(&text).unwrap().registries, all.to_vec());
        assert!(!text.contains("credentials: ''"), "an empty reference is not written");
    }

    // tests: remove registry
    #[test]
    fn only_a_known_registry_is_removed() {
        let all = [kept("oci://quay.io", "quay", ""), kept("oci://localhost:5000", "localhost-5000", "")];
        assert_eq!(removed_at(&all, &a("localhost:5000", "", "")), Ok(1));
        assert_eq!(removed_at(&all, &a("quay.io", "", "")), Ok(0));
        assert!(removed_at(&all, &a("ghcr.io", "", "")).unwrap_err().contains("no such registry"));
        assert!(removed_at(&[], &a("quay.io", "", "")).is_err());
    }

    // tests: update registry, add registry
    #[test]
    fn an_update_changes_only_what_it_names_of_a_known_registry() {
        let all = [kept("oci://quay.io", "quay", "safe://vcft/registries/quay"), kept("oci://localhost:5000", "mirror", "")];
        let quay = a("quay.io", "", "");
        let n = |s: &str| s.to_string();
        // a new name keeps the login reference
        let (e, at, word) = entry_of(&all, &quay, Some(&n("q")), None, true).unwrap();
        assert_eq!((e.name.as_str(), e.credentials.as_str(), at, word), ("q", "safe://vcft/registries/quay", Some(0), "changed"));
        // a new reference keeps the name; an empty one goes back to the engine's login
        let (e, _, _) = entry_of(&all, &quay, None, Some(n("safe://vcft/registries/q2")), true).unwrap();
        assert_eq!((e.name.as_str(), e.credentials.as_str()), ("quay", "safe://vcft/registries/q2"));
        let (e, _, _) = entry_of(&all, &quay, None, Some(String::new()), true).unwrap();
        assert_eq!(e.credentials, "");
        // nothing to change, an unknown registry, a name another registry has: refused
        assert!(entry_of(&all, &quay, None, None, true).unwrap_err().contains("nothing to change"));
        assert!(entry_of(&all, &a("ghcr.io", "", ""), Some(&n("g")), None, true).unwrap_err().contains("no such registry"));
        assert!(entry_of(&all, &quay, Some(&n("mirror")), None, true).unwrap_err().contains("oci://localhost:5000"));
        // add: a new one is added under its host's name; added again without --credentials it keeps none
        let (e, at, word) = entry_of(&all, &a("ghcr.io", "", ""), None, None, false).unwrap();
        assert_eq!((e.name.as_str(), at, word), ("ghcr", None, "added"));
        let (e, at, word) = entry_of(&all, &quay, None, None, false).unwrap();
        assert_eq!((e.credentials.as_str(), at, word), ("", Some(0), "replaced"));
    }
}
