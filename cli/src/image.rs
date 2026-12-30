//! THE IMAGES — list, show, the base-image catalogue, pull (verified by its
//! digest), create (from the catalogue, a registry, a Containerfile, a
//! container, an archive), build, tag, push, delete, load, save, prune.
//! docs/md/images.md.
//!
//! A PULL VERIFIED BY ITS DIGEST: the digest is the one the call pins
//! (`@sha256:…`, `--digest`), else the one the registry's index names for
//! this host's platform; the image is pulled by it — Podman refuses content
//! whose digest differs — and the stored image's digests are compared; a
//! difference refuses the pull and removes what was pulled. The tag is then
//! set on the verified image.

use std::path::Path;

use vcft_podman::{self as pm, catalog, plan, uri, Engine};
use serde_json::{json, Value};

use crate::ops::{self, bad, each, engine_failed, engines_of, gather, labels, need, not_owned, preview, refuse, registry, resolve, run_calls, say, unreached_note, Ctx, Done};
use crate::registry::Entry;
use crate::{events, msgs, out};

fn text(o: Option<&String>) -> String {
    o.map(|s| s.trim().to_string()).unwrap_or_default()
}

fn short(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}

// ── list, show, the catalogue ──────────────────────────────────────────

pub fn list_images(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let entries = engines_of(&reg, target)?;
    let (got, unreached) = gather(&entries, |x| x.images())?;
    let mut rows = Vec::new();
    for (e, ims) in &got {
        for m in ims {
            let name = m.names.first().cloned().unwrap_or_else(|| "<none>".into());
            rows.push(json!({
                "uri": uri::object_uri(&e.uri, "image", if m.names.is_empty() { &m.id } else { &name }), "engine": e.uri, "id": m.id, "names": m.names,
                "digest": m.digest, "repo_digests": m.repo_digests, "size": m.size, "created": m.created, "containers": m.containers,
                "labels": m.labels, "dangling": m.dangling, "snapshot_of": crate::snapshot::label(&m.labels, "of"),
            }));
        }
    }
    let mut lines: Vec<Vec<String>> = got.iter().flat_map(|(e, ims)| ims.iter().map(move |m| vec![m.names.first().cloned().unwrap_or_else(|| "<none>".into()), short(&m.id), out::bytes(m.size), m.created.clone(), m.containers.to_string(), e.uri.clone()])).collect();
    // the platforms reached over their API (Docker Engine)
    let (api_rows, api_unreached, api_reached) = crate::platform::image_rows(&entries);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    lines.extend(api_rows.iter().map(|r| vec![r["names"][0].as_str().unwrap_or("<none>").to_string(), short(s(r, "id").trim_start_matches("sha256:")), out::bytes(r["size"].as_u64().unwrap_or(0)), s(r, "created"), r["containers"].to_string(), s(r, "engine")]));
    rows.extend(api_rows);
    let podman_engines = entries.iter().filter(|e| !crate::platform::is_api(&e.uri)).count().min(got.len());
    let mut unreached = unreached;
    unreached.extend(api_unreached);
    say(msgs::IMAGES, &[("count", &rows.len().to_string()), ("reached", &(podman_engines + api_reached).to_string()), ("unreached", &unreached_note(&unreached))]);
    let text = out::table(&["IMAGE", "ID", "SIZE", "CREATED", "CONTAINERS", "ENGINE"], &lines);
    ctx.report(&json!({ "images": rows, "unreached": unreached }), &text);
    Ok(())
}

pub fn show_image(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let d = on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    // containers that are not read are not "none": who deletes the image reads this line
    let (users, unread): (Vec<String>, String) = match on.engine.containers() {
        Ok(cs) => (cs.into_iter().filter(|c| !c.infra && (c.image_id == d.id || d.repo_tags.contains(&c.image))).map(|c| c.name).collect(), String::new()),
        Err(e) => (Vec::new(), e.to_string()),
    };
    let software = crate::software::public("", &d.id);
    let text = format!(
        "{} — {}\nid: {}\ndigest: {}\nnames: {}\n{}/{}, {}, {} layer(s), created {}\ncommand: {}\nlabels: {}\ncontainers: {}\nsoftware: {}",
        on.name,
        on.uri,
        short(&d.id),
        d.digest,
        d.repo_tags.join(", "),
        d.os,
        d.architecture,
        out::bytes(d.size),
        d.layers.len(),
        d.created,
        [d.entrypoint.join(" "), d.command.join(" ")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "),
        ops::fmt_labels(&d.labels),
        if !unread.is_empty() { format!("not read: {unread}") } else if users.is_empty() { "none".into() } else { users.join(", ") },
        crate::software::line(&software)
    );
    ctx.report(&json!({ "uri": on.uri, "engine": on.entry.uri, "image": d, "containers": users, "containers_unread": unread, "software": software }), &text);
    Ok(())
}

pub fn list_base_images(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let (e, x) = ops::engine_of(&reg, target)?;
    let held: Vec<bool> = each(catalog::CATALOG, |b| x.image_exists(&b.reference()));
    let rows: Vec<Value> = catalog::CATALOG
        .iter()
        .zip(&held)
        .map(|(b, h)| json!({ "name": b.name, "source": format!("base:{}", b.name), "title": b.title, "family": b.family, "registry": b.registry, "repository": b.repository, "tag": b.tag, "reference": b.reference(), "held": h }))
        .collect();
    let n = held.iter().filter(|h| **h).count();
    say(msgs::BASE_IMAGES, &[("count", &rows.len().to_string()), ("held", &n.to_string()), ("engine", &e.uri)]);
    let text = out::table(&["NAME", "REFERENCE", "HELD", "WHAT"], &catalog::CATALOG.iter().zip(&held).map(|(b, h)| vec![b.name.to_string(), b.reference(), if *h { "yes".into() } else { "".into() }, b.title.to_string()]).collect::<Vec<_>>());
    ctx.report(&json!({ "engine": e.uri, "base_images": rows }), &text);
    Ok(())
}

// ── the pull verified by its digest ────────────────────────────────────

/// `sha256:` and 64 hex digits.
pub fn is_digest(d: &str) -> bool {
    d.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Does the image carry this digest (its own, or one of its repo digests)?
pub fn carries(d: &pm::json::ImageDetail, digest: &str) -> bool {
    d.digest == digest || d.repo_digests.iter().any(|r| r.ends_with(&format!("@{digest}")))
}

/// The digest to pull by: pinned by the call, else the one the registry's
/// index names for the engine's platform. (digest, how: pinned · index · tag)
pub fn expected(engine: &Engine, reference: &str, pinned: &str) -> Result<(String, &'static str), String> {
    if !pinned.is_empty() {
        return Ok((pinned.to_string(), "pinned"));
    }
    let info = engine.info().map_err(|e| e.message)?;
    let raw = engine.manifest(reference).map_err(|e| e.message)?;
    match pm::json::platform_digest(&raw, &info.os, &info.arch)? {
        Some(d) => Ok((d, "index")),
        // one manifest, no index: the pull's own digest is checked after it
        None => Ok((String::new(), "tag")),
    }
}

/// Pull `source` into `engine`, verified by its digest; the answer's JSON
/// (`Err(0)`: a dry run, its preview said).
pub fn pull_verified(ctx: &Ctx, entry: &Entry, engine: &Engine, source: &str, digest: &str) -> Result<Value, u8> {
    let (repo, tag, ref_digest) = uri::reference(source);
    let full = uri::full_reference(source);
    let pinned = if !digest.is_empty() { digest.to_string() } else { ref_digest.clone() };
    if !pinned.is_empty() && !is_digest(&pinned) {
        return Err(bad("digest", &pinned, "sha256: and 64 hex digits"));
    }
    if !digest.is_empty() && !ref_digest.is_empty() && digest != ref_digest {
        return Err(bad("digest", digest, &format!("the reference pins {ref_digest}")));
    }
    let named = if tag.is_empty() { String::new() } else { format!("{repo}:{tag}") };
    let target = ops_uri(entry, &if named.is_empty() { format!("{repo}@{pinned}") } else { named.clone() });
    // what the engine holds already under the name or the digest
    let before = if named.is_empty() { None } else { engine.image(&named).ok() };
    let (want, how) = expected(engine, &if named.is_empty() { format!("{repo}@{pinned}") } else { named.clone() }, &pinned).map_err(|r| {
        say(msgs::NO_INDEX, &[("source", &full), ("reason", &r)]);
        events::record(&ctx.command, &target, "failed", &format!("the registry's index is not read: {r}"));
        1u8
    })?;
    if let Some(b) = &before {
        if !want.is_empty() && carries(b, &want) {
            say(msgs::HELD, &[("image", &named), ("engine", &entry.uri), ("digest", &want)]);
            return Ok(json!({ "image": named, "engine": entry.uri, "digest": b.digest, "repo_digests": b.repo_digests, "verified": how, "pulled": false, "id": b.id }));
        }
    }
    let by = if want.is_empty() { named.clone() } else { format!("{repo}@{want}") };
    let calls = vec![plan::pull(&by)];
    let calls_tag = if !named.is_empty() && !want.is_empty() { vec![plan::tag(&format!("{repo}@{want}"), &named)] } else { vec![] };
    if ctx.dry {
        // the preview is the answer: Err(0) says so to the caller
        let all: Vec<Vec<String>> = calls.iter().chain(calls_tag.iter()).cloned().collect();
        preview(ctx, engine, &target, &all, if before.is_some() { "held under another digest" } else { "absent" }, &format!("the image would be pulled by its digest {} ({how}) and checked", if want.is_empty() { "(the pull's own)" } else { &want }))?;
        return Err(0);
    }
    let id = run_calls(ctx, engine, &target, &calls)?.trim().to_string();
    let got = engine.image(&by).map_err(|e| engine_failed(&ctx.command, &target, &entry.uri, "image", &by, &e))?;
    let ok = if want.is_empty() { !got.digest.is_empty() } else { carries(&got, &want) };
    if !ok {
        say(msgs::DIGEST_MISMATCH, &[("image", &full), ("got", &got.digest), ("want", &want)]);
        if before.as_ref().is_none_or(|b| b.id != got.id) {
            let _ = engine.call(&plan::rmi(&got.id, true));
        }
        events::record(&ctx.command, &target, "refused", &format!("digest {} is not {want}", got.digest));
        return Err(1);
    }
    run_calls(ctx, engine, &target, &calls_tag)?;
    let shown = if named.is_empty() { by.clone() } else { named.clone() };
    let digest_now = if want.is_empty() { got.digest.clone() } else { want.clone() };
    say(msgs::PULLED, &[("image", &shown), ("engine", &entry.uri), ("digest", &digest_now), ("how", how)]);
    events::record_with(&ctx.command, &target, "ok", &format!("pulled {shown}, {digest_now} (verified: {how})"), json!({ "digest": digest_now, "image_id": got.id }));
    Ok(json!({ "image": shown, "engine": entry.uri, "digest": digest_now, "image_digest": got.digest, "repo_digests": got.repo_digests, "verified": how, "pulled": true, "id": if id.is_empty() { got.id } else { id } }))
}

/// An image's URI on its engine.
fn ops_uri(entry: &Entry, reference: &str) -> String {
    uri::object_uri(&entry.uri, "image", reference)
}

/// The answer of a pull or a create of an image, said once.
fn answer(ctx: &Ctx, v: &Value) {
    let line = format!(
        "{} on {}: {}{}",
        v["image"].as_str().unwrap_or(""),
        v["engine"].as_str().unwrap_or(""),
        v["digest"].as_str().unwrap_or(""),
        match (v["pulled"].as_bool(), v["verified"].as_str()) {
            (Some(false), _) => " — held already, not pulled again".to_string(),
            (_, Some(h)) => format!(" (verified: {h})"),
            _ => String::new(),
        }
    );
    ctx.report(v, &line);
}

pub fn pull_image(ctx: &Ctx, source: Option<&String>, target: Option<&String>, digest: Option<&String>) -> Done {
    let src = need(source, "the image", "a reference — docker.io/library/ubuntu:24.04 (with @sha256:… to pin it)")?.to_string();
    let src = src.trim_start_matches("oci://").trim_start_matches("docker://").to_string();
    if !uri::is_reference(&src) {
        return Err(bad("source", &src, "an image reference (docker.io/library/ubuntu:24.04)"));
    }
    let reg = registry()?;
    let (e, x) = ops::engine_of(&reg, target)?;
    match pull_verified(ctx, &e, &x, &src, &text(digest)) {
        Ok(v) => {
            answer(ctx, &v);
            Ok(())
        }
        Err(0) => Ok(()),
        Err(c) => Err(c),
    }
}

// ── create image: the five sources ─────────────────────────────────────

/// Where `create image` takes its image from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Base(&'static catalog::Base),
    Registry(String),
    Dir(String),
    Container(String),
    Archive(String),
}

pub const SOURCE_FORM: &str = "base:<name> (`aoex vcft list base-images`), a registry reference (docker.io/library/ubuntu:24.04), dir:<path>, container:<container-uri>, archive:<path>";

/// The source a `--source` names.
pub fn source_of(s: &str) -> Result<Source, String> {
    let s = s.trim();
    if let Some(n) = s.strip_prefix("base:") {
        return catalog::find(n).map(Source::Base).ok_or_else(|| format!("no base image {n} in the catalogue — `aoex vcft list base-images` lists them"));
    }
    if let Some(p) = s.strip_prefix("dir:") {
        return Ok(Source::Dir(p.to_string()));
    }
    if let Some(c) = s.strip_prefix("container:") {
        return Ok(Source::Container(c.to_string()));
    }
    if let Some(a) = s.strip_prefix("archive:") {
        return Ok(Source::Archive(a.to_string()));
    }
    if s.starts_with('/') || s.starts_with("./") || s.starts_with("../") {
        let p = Path::new(s);
        if p.is_dir() {
            return Ok(Source::Dir(s.to_string()));
        }
        if p.is_file() {
            return Ok(Source::Archive(s.to_string()));
        }
        return Err(format!("{s}: no such directory or archive here"));
    }
    let r = s.trim_start_matches("oci://").trim_start_matches("docker://");
    if uri::is_reference(r) {
        return Ok(Source::Registry(r.to_string()));
    }
    Err(SOURCE_FORM.to_string())
}

/// The image its object flag names (`<engine-uri>/image/<ref>` or a reference),
/// with its engine; `None` = the default name on the default engine.
fn image_target(target: Option<&String>) -> Result<(Entry, Engine, Option<String>), u8> {
    let reg = registry()?;
    match target.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        None => {
            let (e, x) = ops::engine_of(&reg, None)?;
            Ok((e, x, None))
        }
        Some(t) if t.contains("://") && !t.contains("/image/") => {
            // an engine alone
            let (e, x) = ops::podman(&reg, t.trim_end_matches('/'))?;
            Ok((e, x, None))
        }
        Some(_) => {
            let on = resolve(&reg, target, "image")?;
            Ok((on.entry, on.engine, Some(uri::full_reference(&on.name))))
        }
    }
}

pub fn create_image(ctx: &Ctx, source: Option<&String>, target: Option<&String>, digest: Option<&String>, file: Option<&String>, build_args: &[String], labels_: &[String]) -> Done {
    let s = need(source, "the source", SOURCE_FORM)?.to_string();
    let src = source_of(&s).map_err(|form| {
        say(msgs::NOT_A_SOURCE, &[("source", &s), ("form", &form)]);
        1u8
    })?;
    match src {
        Source::Base(b) => pull_into(ctx, &b.reference(), target, &text(digest), Some(b.name)),
        Source::Registry(r) => pull_into(ctx, &r, target, &text(digest), None),
        Source::Dir(d) => build(ctx, &d, target, file, build_args, labels_),
        Source::Container(c) => {
            let name = image_target(target)?.2;
            crate::container::commit(ctx, Some(&c), name.as_ref())
        }
        Source::Archive(a) => {
            let (e, _, _) = image_target(target)?;
            load(ctx, Some(&a), Some(&e.uri))
        }
    }
}

/// A registry pull for `create image`; `--image` may name the image (the
/// tag it gets) or its engine.
fn pull_into(ctx: &Ctx, reference: &str, target: Option<&String>, digest: &str, base: Option<&str>) -> Done {
    let (e, x, name) = image_target(target)?;
    let v = match pull_verified(ctx, &e, &x, reference, digest) {
        Ok(v) => v,
        Err(0) => return Ok(()),
        Err(c) => return Err(c),
    };
    let mut v = v;
    if let Some(n) = name.filter(|n| *n != uri::full_reference(reference)) {
        let src = v["image"].as_str().unwrap_or(reference).to_string();
        run_calls(ctx, &x, &ops_uri(&e, &n), &[plan::tag(&src, &n)])?;
        say(msgs::TAGGED, &[("image", &src), ("name", &n)]);
        v["image"] = json!(n);
    }
    if let Some(b) = base {
        v["base"] = json!(b);
    }
    answer(ctx, &v);
    Ok(())
}

pub fn build(ctx: &Ctx, dir: &str, target: Option<&String>, file: Option<&String>, build_args: &[String], labels_: &[String]) -> Done {
    let p = Path::new(dir);
    if !p.is_dir() {
        return Err(bad("source", dir, "a directory of this host holding a Containerfile or Dockerfile"));
    }
    let f = text(file);
    let has = if f.is_empty() { ["Containerfile", "Dockerfile"].iter().any(|n| p.join(n).is_file()) } else { p.join(&f).is_file() || Path::new(&f).is_file() };
    if !has {
        return Err(bad("file", if f.is_empty() { "Containerfile" } else { &f }, &format!("not found in {dir}")));
    }
    if let Some(a) = build_args.iter().find(|a| !a.contains('=')) {
        return Err(bad("build-arg", a, "K=V"));
    }
    let lbl = labels(labels_)?;
    let (e, x, name) = image_target(target)?;
    let dir_name = p.canonicalize().ok().and_then(|c| c.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase())).unwrap_or_else(|| "image".into());
    let tag = name.unwrap_or_else(|| format!("localhost/{}:latest", dir_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_' { c } else { '-' }).collect::<String>()));
    let file_arg = if f.is_empty() { String::new() } else if Path::new(&f).is_absolute() { f.clone() } else { p.join(&f).display().to_string() };
    let calls = vec![plan::build(dir, &file_arg, &tag, build_args, &lbl)];
    let t = ops_uri(&e, &tag);
    if ctx.dry {
        return preview(ctx, &x, &t, &calls, "", &format!("the image {tag} would be built from {dir}"));
    }
    let out = run_calls(ctx, &x, &t, &calls)?;
    let id = out.lines().last().unwrap_or("").trim().to_string();
    let digest = x.image(&tag).map(|d| d.digest).unwrap_or_default();
    say(msgs::BUILT, &[("image", &tag), ("engine", &e.uri), ("source", dir), ("id", &short(&id))]);
    events::record_with(&ctx.command, &t, "ok", &format!("built from {dir}"), json!({ "image_id": id, "digest": digest }));
    ctx.report(&json!({ "ok": true, "image": tag, "engine": e.uri, "id": id, "digest": digest, "source": dir }), &format!("{tag} built on {} ({})", e.uri, short(&id)));
    Ok(())
}

pub fn tag(ctx: &Ctx, target: Option<&String>, name: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let n = need(name, "the other name", "a reference (localhost/web:1.2)")?.to_string();
    if !uri::is_reference(&n) {
        return Err(bad("name", &n, "an image reference (localhost/web:1.2)"));
    }
    let n = uri::full_reference(&n);
    on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let calls = vec![plan::tag(&on.name, &n)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "", &format!("the image would also be named {n}"));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::TAGGED, &[("image", &on.name), ("name", &n)]);
    events::record(&ctx.command, &on.uri, "ok", &format!("also named {n}"));
    ctx.report(&json!({ "ok": true, "image": on.name, "name": n }), &format!("{} also named {n}", on.name));
    Ok(())
}

pub fn push(ctx: &Ctx, target: Option<&String>, name: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let to = match text(name) {
        n if n.is_empty() => on.name.clone(),
        n if uri::is_reference(&n) => uri::full_reference(&n),
        n => return Err(bad("name", &n, "an image reference in a registry")),
    };
    on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let calls = vec![plan::push(&on.name, &to)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "", &format!("the image would be pushed to {to} (the engine's credentials)"));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::PUSHED, &[("image", &on.name), ("name", &to)]);
    events::record(&ctx.command, &on.uri, "ok", &format!("pushed to {to}"));
    ctx.report(&json!({ "ok": true, "image": on.name, "pushed_to": to }), &format!("{} pushed to {to}", on.name));
    Ok(())
}

pub fn delete(ctx: &Ctx, target: Option<&String>, force: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let d = on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    not_owned(ctx, &on.uri, &d.labels)?;
    let all = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let bare = |i: &str| i.trim_start_matches("sha256:").to_string();
    let users: Vec<&vcft_podman::json::Container> = all.iter().filter(|c| !c.infra && !c.image_id.is_empty() && bare(&c.image_id) == bare(&d.id)).collect();
    if !users.is_empty() && !force {
        return Err(refuse(ctx, &on.uri, &format!("containers are made from it ({}) — --force true deletes them with it", users.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "))));
    }
    let along = ops::taken_along(ctx, &on.uri, &users)?;
    let with = if along.is_empty() { String::new() } else { format!(", and with it the containers {along}") };
    let calls = vec![plan::rmi(&on.name, force)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "present", &format!("the image would be deleted{with}"));
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    say(msgs::DELETED, &[("kind", "image"), ("target", &on.uri), ("detail", &with)]);
    events::record(&ctx.command, &on.uri, "ok", "deleted");
    ctx.report(&json!({ "ok": true, "target": on.uri, "kind": "image" }), &format!("image {} deleted", on.uri));
    Ok(())
}

pub fn load(ctx: &Ctx, source: Option<&String>, target: Option<&str>) -> Done {
    let src = need(source, "the archive", "an OCI or docker archive (.tar) of this host")?.to_string();
    if !Path::new(&src).is_file() {
        return Err(bad("source", &src, "no such file here"));
    }
    let reg = registry()?;
    let t = target.map(str::to_string);
    let (e, x) = ops::engine_of(&reg, t.as_ref())?;
    let calls = vec![plan::load(&src)];
    if ctx.dry {
        return preview(ctx, &x, &e.uri, &calls, "", &format!("the image(s) in {src} would be loaded"));
    }
    let out = run_calls(ctx, &x, &e.uri, &calls)?;
    let images: Vec<String> = out.lines().filter_map(|l| l.trim().strip_prefix("Loaded image:").or_else(|| l.trim().strip_prefix("Loaded image(s):")).map(|s| s.trim().to_string())).collect();
    say(msgs::LOADED, &[("source", &src), ("engine", &e.uri), ("images", &images.join(", "))]);
    events::record(&ctx.command, &e.uri, "ok", &format!("loaded {} from {src}", images.join(", ")));
    ctx.report(&json!({ "ok": true, "engine": e.uri, "source": src, "images": images }), &format!("loaded into {}: {}", e.uri, images.join(", ")));
    Ok(())
}

pub fn save(ctx: &Ctx, target: Option<&String>, archive: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let a = text(archive);
    let a = if a.is_empty() { ops::default_archive(&on.name) } else { a };
    let calls = vec![plan::save(&on.name, &a)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, "", &format!("the image would be written to {a}"));
    }
    if let Some(d) = Path::new(&a).parent() {
        let _ = std::fs::create_dir_all(d);
    }
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let size = std::fs::metadata(&a).map(|m| m.len()).unwrap_or(0);
    say(msgs::SAVED, &[("kind", "image"), ("target", &on.uri), ("archive", &a), ("size", &out::bytes(size))]);
    events::record(&ctx.command, &on.uri, "ok", &format!("saved to {a}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "archive": a, "bytes": size }), &format!("image {} saved to {a} ({})", on.name, out::bytes(size)));
    Ok(())
}

/// Is the image one that vcft keeps for a way back: the former image of an
/// updated container or stack, or a snapshot's?
fn kept(m: &vcft_podman::json::Image) -> bool {
    crate::snapshot::is_snapshot_labelled(&m.labels) || m.names.iter().any(|n| n.starts_with("localhost/vcft-previous/") || n.starts_with("localhost/vcft-snapshot/"))
}

/// The names `prune images --all` deletes: of every image no container uses,
/// without those a rollback or a revert needs.
fn unused(images: &[vcft_podman::json::Image]) -> Vec<String> {
    images.iter().filter(|m| m.containers == 0 && !m.dangling && !kept(m)).flat_map(|m| if m.names.is_empty() { vec![m.id.clone()] } else { m.names.clone() }).collect()
}

pub fn prune(ctx: &Ctx, target: Option<&String>, all: bool) -> Done {
    let reg = registry()?;
    let (e, x) = ops::engine_of(&reg, target)?;
    let images = if all || ctx.dry { x.images().map_err(|w| engine_failed(&ctx.command, &e.uri, &e.uri, "image", "", &w))? } else { Vec::new() };
    let names = if all { unused(&images) } else { Vec::new() };
    let calls: Vec<Vec<String>> = std::iter::once(plan::prune()).chain(names.iter().map(|n| plan::rmi(n, false))).collect();
    if ctx.dry {
        let n = names.len() + images.iter().filter(|m| m.containers == 0 && m.dangling && !kept(m)).count();
        return preview(ctx, &x, &e.uri, &calls, "", &format!("{n} image(s) no container uses would be deleted"));
    }
    let out = run_calls(ctx, &x, &e.uri, &calls[..1])?;
    let mut gone: Vec<String> = out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut left = Vec::new();
    // one that came into use meanwhile stays: it is not deleted by force
    for (n, c) in names.iter().zip(&calls[1..]) {
        match x.call(c) {
            Ok(_) => gone.push(n.clone()),
            Err(w) => left.push(json!({ "image": n, "reason": w.message })),
        }
    }
    let n = gone.len();
    let stay = if left.is_empty() { String::new() } else { format!("; {} not deleted: {}", left.len(), left.iter().map(|l| format!("{} ({})", l["image"].as_str().unwrap_or(""), l["reason"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")) };
    say(msgs::PRUNED, &[("count", &n.to_string()), ("engine", &e.uri)]);
    events::record(&ctx.command, &e.uri, if left.is_empty() { "ok" } else { "failed" }, &format!("{n} image(s) pruned{stay}"));
    ctx.report(&json!({ "ok": left.is_empty(), "engine": e.uri, "pruned": gone, "not_deleted": left }), &format!("{n} image(s) pruned on {}{stay}", e.uri));
    if left.is_empty() {
        Ok(())
    } else {
        Err(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: prune images, rollback container, rollback stack
    #[test]
    fn what_a_way_back_needs_is_never_pruned() {
        let m = |name: &str, containers: u64| vcft_podman::json::Image { id: format!("id-{name}"), names: vec![name.into()], containers, ..Default::default() };
        let mut two = m("localhost/shop:2", 0);
        two.names.push("localhost/vcft-previous/shop:latest".into());
        let mut snap = m("localhost/x:1", 0);
        snap.labels.insert("ao.vcft.snapshot".into(), "s1".into());
        let images = [m("docker.io/library/nginx:1.26", 0), m("docker.io/library/nginx:1.27", 1), m("localhost/vcft-previous/web:latest", 0), two, snap];
        assert_eq!(unused(&images), ["docker.io/library/nginx:1.26"]);
    }

    // tests: create image, build image, load image
    #[test]
    fn the_five_sources() {
        assert!(matches!(source_of("base:ubuntu-24.04"), Ok(Source::Base(b)) if b.name == "ubuntu-24.04"));
        assert!(source_of("base:nosuch").is_err());
        assert_eq!(source_of("docker.io/library/ubuntu:24.04"), Ok(Source::Registry("docker.io/library/ubuntu:24.04".into())));
        assert_eq!(source_of("oci://quay.io/x/y:1"), Ok(Source::Registry("quay.io/x/y:1".into())));
        assert_eq!(source_of("dir:/srv/build"), Ok(Source::Dir("/srv/build".into())));
        assert_eq!(source_of("container:podman:///user/web"), Ok(Source::Container("podman:///user/web".into())));
        assert_eq!(source_of("archive:/tmp/x.tar"), Ok(Source::Archive("/tmp/x.tar".into())));
        let d = tempfile::tempdir().unwrap();
        assert_eq!(source_of(&d.path().display().to_string()), Ok(Source::Dir(d.path().display().to_string())));
        assert!(source_of("/nonexistent/thing").is_err());
        assert!(source_of("a;b").is_err());
    }

    // tests: pull image, show image
    #[test]
    fn digests_and_what_an_image_carries() {
        assert!(is_digest("sha256:0f49f331d9212aff11b932863be4eb01cdf962969aa86dab7d1ee21ac6f5f52b"));
        assert!(!is_digest("sha256:abc") && !is_digest("md5:x"));
        let d = pm::json::ImageDetail { digest: "sha256:aa".into(), repo_digests: vec!["docker.io/library/alpine@sha256:bb".into()], ..Default::default() };
        assert!(carries(&d, "sha256:aa") && carries(&d, "sha256:bb") && !carries(&d, "sha256:cc"));
    }
}
