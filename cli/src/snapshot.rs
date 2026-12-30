//! A CONTAINER'S SNAPSHOTS — list, show, create, revert, delete; two
//! kinds (docs/md/snapshots.md):
//!
//! - commit: the container's own filesystem as the image
//!   `localhost/vcft-snapshot/<container>:<name>`, labelled with what it is
//!   a snapshot of, who took it, when, its retention — any engine, rootless
//!   too; its volumes are not part of it;
//! - checkpoint: the running state through CRIU, an archive under
//!   `$AO_DATA/vcft/checkpoints/<engine>/<container>/<name>.tar.gz` with its
//!   record beside it (`<name>.json`) — a rootful engine only: Podman refuses
//!   it rootless, and vcft says so before it asks.

use std::path::PathBuf;

use vcft_podman::{plan, Engine};
use serde_json::{json, Value};

use crate::ops::{self, bad, engine_failed, need, not_owned, preview, refuse, registry, resolve, run_calls, say, Ctx, Done, On};
use crate::{container, events, msgs, out};

const LABEL: &str = "ao.vcft.snapshot";
const OF: &str = "ao.vcft.snapshot.of";
const PREFIX: &str = "localhost/vcft-snapshot/";
/// SNAPSHOTS TAKEN BEFORE THE FAMILY'S RENAME carry the old family code in
/// their labels and names: they are read (listed, reverted, deleted, never
/// pruned) as they are; a new snapshot is written with the new ones only.
const OLD_LABEL: &str = "ao.csmg.snapshot";
const OLD_PREFIX: &str = "localhost/csmg-snapshot/";

/// A snapshot label of an image (`""` = the snapshot's name, `of`, `at`,
/// `by`, …): its new key, else its key before the rename.
pub fn label<'a>(labels: &'a std::collections::BTreeMap<String, String>, key: &str) -> Option<&'a String> {
    let k = |base: &str| if key.is_empty() { base.to_string() } else { format!("{base}.{key}") };
    labels.get(&k(LABEL)).or_else(|| labels.get(&k(OLD_LABEL)))
}

/// Does an image carry a snapshot's label (new or old)?
pub fn is_snapshot_labelled(labels: &std::collections::BTreeMap<String, String>) -> bool {
    label(labels, "").is_some()
}

/// A snapshot's name: a tag Podman takes (`[a-z0-9][a-z0-9_.-]*`, at most 128).
pub fn name_ok(n: &str) -> bool {
    let mut c = n.chars();
    n.len() <= 128 && c.next().is_some_and(|f| f.is_ascii_lowercase() || f.is_ascii_digit()) && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_' || x == '.' || x == '-')
}

/// `7d`, `12h`, `30m`, or empty.
pub fn retention_ok(r: &str) -> bool {
    r.is_empty() || (r.len() > 1 && r[..r.len() - 1].chars().all(|c| c.is_ascii_digit()) && matches!(r.chars().last(), Some('d' | 'h' | 'm' | 'w')))
}

/// Is the image a commit snapshot (named so, labelled so)? An image made
/// from a container that was reverted carries the labels of its snapshot,
/// not its name.
pub fn is_snapshot_image(m: &vcft_podman::json::Image) -> bool {
    label(&m.labels, "of").is_some() && m.names.iter().any(|n| n.starts_with(PREFIX) || n.starts_with(OLD_PREFIX))
}

/// The image of a commit snapshot.
pub fn image_of(container: &str, name: &str) -> String {
    format!("{PREFIX}{container}:{name}")
}

/// Where a checkpoint's archive and record are kept.
pub fn checkpoint_dir(on: &On) -> PathBuf {
    ops::data_dir("vcft.checkpoints.dir", "vcft/checkpoints").join(&on.entry.name).join(&on.name)
}

/// The snapshots of a container (`uri`) on its engine: commits from the
/// images, checkpoints from their records; newest first.
/// (An engine whose images are not read is an error: "no snapshot" would let
/// a second one of the same name take the first one's image name away.)
pub fn of(engine: &Engine, uri_: &str, dir: Option<&PathBuf>) -> vcft_podman::Result<Vec<Value>> {
    let mut out: Vec<Value> = engine
        .images()?
        .into_iter()
        .filter(|m| label(&m.labels, "of").map(String::as_str) == Some(uri_) && is_snapshot_image(m))
        .map(|m| {
            let l = |k: &str| label(&m.labels, k).cloned().unwrap_or_default();
            json!({
                "name": label(&m.labels, "").cloned().unwrap_or_default(), "kind": "commit", "of": uri_, "at": l("at"), "by": l("by"),
                "retention": l("retention"), "image": m.names.first().cloned().unwrap_or_default(), "image_id": m.id, "bytes": m.size,
            })
        })
        .collect();
    if let Some(d) = dir {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")) {
                if let Some(mut v) = std::fs::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    let archive = v["archive"].as_str().unwrap_or("").to_string();
                    v["bytes"] = json!(std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0));
                    out.push(v);
                }
            }
        }
    }
    out.sort_by(|a, b| b["at"].as_str().unwrap_or("").cmp(a["at"].as_str().unwrap_or("")));
    Ok(out)
}

pub fn table(rows: &[Value]) -> String {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    out::table(
        &["NAME", "KIND", "AT", "BY", "RETENTION", "SIZE", "OF"],
        &rows.iter().map(|r| vec![s(r, "name"), s(r, "kind"), s(r, "at"), s(r, "by"), s(r, "retention"), out::bytes(r["bytes"].as_u64().unwrap_or(0)), s(r, "of")]).collect::<Vec<_>>(),
    )
}

pub fn list(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let mut unreached: Vec<Value> = Vec::new();
    let rows: Vec<Value> = match target.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        Some(_) => {
            let on = resolve(&reg, target, "container")?;
            let dir = checkpoint_dir(&on);
            of(&on.engine, &on.uri, Some(&dir)).map_err(|e| ops::engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?
        }
        None => {
            // every container's: the commits by their label, the checkpoints by their records
            let mut all = Vec::new();
            for e in reg.listed() {
                if let Ok((en, x)) = ops::podman(&reg, &e.uri) {
                    let images = x.images().unwrap_or_else(|f| {
                        unreached.push(json!({ "engine": en.uri, "reason": f.to_string() }));
                        Vec::new()
                    });
                    for m in images.into_iter().filter(is_snapshot_image) {
                        let uri_ = label(&m.labels, "of").cloned().unwrap_or_default();
                        let l = |k: &str| label(&m.labels, k).cloned().unwrap_or_default();
                        all.push(json!({ "name": label(&m.labels, "").cloned().unwrap_or_default(), "kind": "commit", "of": uri_, "at": l("at"), "by": l("by"), "retention": l("retention"), "image": m.names.first().cloned().unwrap_or_default(), "bytes": m.size }));
                    }
                    let root = ops::data_dir("vcft.checkpoints.dir", "vcft/checkpoints").join(&en.name);
                    for c in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                        for f in std::fs::read_dir(c.path()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "json")) {
                            if let Some(v) = std::fs::read_to_string(f.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                                all.push(v);
                            }
                        }
                    }
                }
            }
            all.sort_by(|a, b| b["at"].as_str().unwrap_or("").cmp(a["at"].as_str().unwrap_or("")));
            all
        }
    };
    let of_txt = format!("{}{}", target.map(|t| format!(" of {}", t.trim())).unwrap_or_default(), ops::unreached_note(&unreached));
    say(msgs::SNAPSHOTS, &[("count", &rows.len().to_string()), ("of", &of_txt)]);
    ctx.report(&json!({ "snapshots": rows, "unreached": unreached }), &if rows.is_empty() { "no snapshot".to_string() } else { table(&rows) });
    Ok(())
}

pub fn snapshot_name(name: Option<&String>) -> Result<String, u8> {
    let n = need(name, "the snapshot", "its name (before-patch)")?;
    if !name_ok(n) {
        return Err(bad("name", n, "lower-case letters, digits, '.', '_', '-' (a tag Podman takes)"));
    }
    Ok(n.to_string())
}

/// The snapshot of that name, if the container has one.
fn lookup(ctx: &Ctx, on: &On, name: &str) -> Result<Option<Value>, u8> {
    let dir = checkpoint_dir(on);
    Ok(of(&on.engine, &on.uri, Some(&dir)).map_err(|e| ops::engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e))?.into_iter().find(|s| s["name"] == name))
}

/// The snapshot of that name, or exit 1 saying there is none.
fn find(ctx: &Ctx, on: &On, name: &str) -> Result<Value, u8> {
    lookup(ctx, on, name)?.ok_or_else(|| {
        say(msgs::NO_SNAPSHOT, &[("name", name), ("target", &on.uri)]);
        1
    })
}

pub fn show(ctx: &Ctx, target: Option<&String>, name: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let n = snapshot_name(name)?;
    let s = find(ctx, &on, &n)?;
    let text = format!(
        "{} of {} — {}\ntaken {} by {}\nretention: {}\n{}: {} ({})",
        n,
        on.uri,
        s["kind"].as_str().unwrap_or(""),
        s["at"].as_str().unwrap_or(""),
        s["by"].as_str().unwrap_or(""),
        s["retention"].as_str().filter(|r| !r.is_empty()).unwrap_or("until deleted"),
        if s["kind"] == "commit" { "image" } else { "archive" },
        s["image"].as_str().or(s["archive"].as_str()).unwrap_or(""),
        out::bytes(s["bytes"].as_u64().unwrap_or(0))
    );
    ctx.report(&s, &text);
    Ok(())
}

/// A checkpoint needs a rootful engine: refused before the engine is asked.
fn rootful(ctx: &Ctx, on: &On) -> Result<(), u8> {
    match on.engine.info() {
        Ok(i) if i.rootless => {
            say(msgs::ROOTLESS_CHECKPOINT, &[("target", &on.uri), ("engine", &on.entry.uri)]);
            if !ctx.dry {
                events::record(&ctx.command, &on.uri, "refused", "a checkpoint needs a rootful engine");
            }
            Err(1)
        }
        Ok(_) => Ok(()),
        Err(e) => Err(engine_failed(&ctx.command, &on.uri, &on.entry.uri, "container", &on.name, &e)),
    }
}

pub fn create(ctx: &Ctx, target: Option<&String>, name: Option<&String>, kind: Option<&String>, leave_running: Option<&String>, retention: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let n = snapshot_name(name)?;
    let k = kind.map(|k| k.trim().to_ascii_lowercase()).filter(|k| !k.is_empty()).unwrap_or_else(|| "commit".into());
    if k != "commit" && k != "checkpoint" {
        return Err(bad("snapshot-kind", &k, "commit or checkpoint"));
    }
    let lr = match leave_running.map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default().as_str() {
        "" | "true" | "yes" | "1" => true,
        "false" | "no" | "0" => false,
        v => return Err(bad("leave-running", v, "true or false")),
    };
    let r = retention.map(|r| r.trim().to_string()).unwrap_or_default();
    if !retention_ok(&r) {
        return Err(bad("retention", &r, "a time with its unit (7d, 12h, 2w); empty = until deleted"));
    }
    let d = container::read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    if lookup(ctx, &on, &n)?.is_some() {
        return Err(refuse(ctx, &on.uri, &format!("a snapshot {n} exists already")));
    }
    let by = events::caller();
    let at = events::now();
    if k == "commit" {
        let image = image_of(&on.name, &n);
        let labels = vec![
            (LABEL.to_string(), n.clone()),
            (OF.to_string(), on.uri.clone()),
            (format!("{LABEL}.kind"), "commit".to_string()),
            (format!("{LABEL}.by"), by.clone()),
            (format!("{LABEL}.at"), at.clone()),
            (format!("{LABEL}.retention"), r.clone()),
        ];
        let calls = vec![plan::commit(&on.name, &image, &labels)];
        if ctx.dry {
            return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("the container's filesystem would be kept as {image} (its volumes are not)"));
        }
        let id = run_calls(ctx, &on.engine, &on.uri, &calls)?.trim().to_string();
        say(msgs::SNAPSHOT_DONE, &[("name", &n), ("target", &on.uri), ("done", &format!("taken (commit, {image})"))]);
        events::record_with(&ctx.command, &on.uri, "ok", &format!("snapshot {n} taken (commit)"), json!({ "snapshot": n, "kind": "commit", "image": image }));
        ctx.report(&json!({ "ok": true, "target": on.uri, "name": n, "kind": "commit", "image": image, "image_id": id, "by": by, "at": at, "retention": r }), &format!("{}: snapshot {n} taken (commit → {image})", on.uri));
        return Ok(());
    }
    // checkpoint (CRIU)
    if d.state != "running" {
        return Err(refuse(ctx, &on.uri, &format!("the container is {} — a checkpoint takes a running one", d.state)));
    }
    rootful(ctx, &on)?;
    let dir = checkpoint_dir(&on);
    let archive = dir.join(format!("{n}.tar.gz")).display().to_string();
    let calls = vec![plan::checkpoint(&on.name, &archive, lr)];
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("the container's running state would be kept in {archive}"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| bad("name", &n, &format!("{}: {e}", dir.display())))?;
    run_calls(ctx, &on.engine, &on.uri, &calls)?;
    let rec = json!({ "name": n, "kind": "checkpoint", "of": on.uri, "at": at, "by": by, "retention": r, "archive": archive, "leave_running": lr, "image": d.image });
    // without its record nothing lists the archive
    fndn_prim::durable::atomic_write(&dir.join(format!("{n}.json")), serde_json::to_string_pretty(&rec).unwrap_or_default().as_bytes(), 0o600).map_err(|e| {
        let why = format!("{archive} is taken, its record is not written: {e}");
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &on.uri), ("reason", &why)]);
        events::record(&ctx.command, &on.uri, "failed", &why);
        1u8
    })?;
    say(msgs::SNAPSHOT_DONE, &[("name", &n), ("target", &on.uri), ("done", &format!("taken (checkpoint, {archive})"))]);
    events::record_with(&ctx.command, &on.uri, "ok", &format!("snapshot {n} taken (checkpoint)"), json!({ "snapshot": n, "kind": "checkpoint", "archive": archive }));
    ctx.report(&rec, &format!("{}: snapshot {n} taken (checkpoint → {archive})", on.uri));
    Ok(())
}

/// Revert (`true`) or delete (`false`) a snapshot.
pub fn act(ctx: &Ctx, target: Option<&String>, name: Option<&String>, revert: bool) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "container")?;
    let n = snapshot_name(name)?;
    let s = find(ctx, &on, &n)?;
    let kind = s["kind"].as_str().unwrap_or("commit").to_string();
    if !revert {
        if kind == "commit" {
            let image = s["image"].as_str().unwrap_or("").to_string();
            let calls = vec![plan::rmi(&image, false)];
            if ctx.dry {
                return preview(ctx, &on.engine, &on.uri, &calls, "", &format!("the snapshot's image {image} would be deleted"));
            }
            run_calls(ctx, &on.engine, &on.uri, &calls)?;
        } else {
            let archive = s["archive"].as_str().unwrap_or("").to_string();
            if ctx.dry {
                return preview(ctx, &on.engine, &on.uri, &[], "", &format!("the checkpoint archive {archive} would be deleted"));
            }
            let _ = std::fs::remove_file(&archive);
            let _ = std::fs::remove_file(checkpoint_dir(&on).join(format!("{n}.json")));
        }
        say(msgs::SNAPSHOT_DONE, &[("name", &n), ("target", &on.uri), ("done", "deleted")]);
        events::record_with(&ctx.command, &on.uri, "ok", &format!("snapshot {n} deleted"), json!({ "snapshot": n }));
        ctx.report(&json!({ "ok": true, "target": on.uri, "name": n, "kind": kind, "deleted": true }), &format!("{}: snapshot {n} deleted", on.uri));
        return Ok(());
    }
    // revert
    let d = container::read(ctx, &on)?;
    not_owned(ctx, &on.uri, &d.labels)?;
    let was_running = d.state == "running" || d.state == "paused";
    // the container as it is stands aside until the snapshot's is there
    let aside = format!("{}-vcft-aside", on.name);
    if on.engine.container_exists(&aside) {
        return Err(refuse(ctx, &on.uri, &format!("a container {aside} is there, left by a revert that was broken off: look at it, then delete it")));
    }
    let mut calls: Vec<Vec<String>> = Vec::new();
    let from: usize;
    if kind == "commit" {
        // the container is made from a name of its own on the snapshot's
        // image, so the snapshot can still be deleted (its name goes, the
        // image stays while the container uses it)
        let image = s["image"].as_str().unwrap_or("").to_string();
        let base = format!("localhost/vcft/{}:reverted-{n}", on.name);
        let tmp = format!("{}-vcft-revert", on.name);
        calls.extend([plan::tag(&image, &base), plan::clone(&on.name, &tmp, &base)]);
        from = calls.len();
        if was_running {
            calls.push(plan::stop(&on.name, 10));
        }
        calls.extend([plan::rename(&on.name, &aside), plan::rename(&tmp, &on.name)]);
        if was_running {
            calls.push(plan::start(&on.name));
        }
    } else {
        rootful(ctx, &on)?;
        let archive = s["archive"].as_str().unwrap_or("");
        if !std::fs::metadata(archive).is_ok_and(|m| m.is_file() && m.len() > 0) {
            return Err(refuse(ctx, &on.uri, &format!("the checkpoint archive {archive} is not there: the container is left as it is")));
        }
        from = 0;
        if was_running {
            calls.push(plan::stop(&on.name, 10));
        }
        calls.extend([plan::rename(&on.name, &aside), plan::restore(&on.name, archive)]);
    }
    calls.push(plan::rm(&aside, true));
    if ctx.dry {
        return preview(ctx, &on.engine, &on.uri, &calls, &d.state, &format!("the container would be made again from snapshot {n} ({kind}); its volumes stay as they are"));
    }
    for (i, c) in calls.iter().enumerate() {
        let Err(e) = on.engine.call(c) else { continue };
        let last = i + 1 == calls.len();
        let mut tail = String::new();
        if last {
            tail = format!("; the snapshot is back, the former container stays as {aside}");
        } else if i >= from {
            // back as it was: what is in its place goes, it gets its name again
            let mut back: Vec<Vec<String>> = Vec::new();
            if on.engine.container_exists(&aside) {
                if on.engine.container_exists(&on.name) {
                    back.push(plan::rm(&on.name, true));
                }
                back.push(plan::rename(&aside, &on.name));
            }
            if was_running {
                back.push(plan::start(&on.name));
            }
            tail = match back.iter().try_for_each(|c| on.engine.call(c).map(|_| ())) {
                Ok(()) => "; the container is as it was".into(),
                Err(x) => format!("; the container is NOT as it was: {} (it is {aside} or {})", x.message, on.name),
            };
        }
        if kind == "commit" && !last {
            let tmp = format!("{}-vcft-revert", on.name);
            if on.engine.container_exists(&tmp) {
                let _ = on.engine.call(&plan::rm(&tmp, true));
            }
        }
        let why = format!("{}{tail}", e.message);
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &on.uri), ("reason", &why)]);
        events::record(&ctx.command, &on.uri, "failed", &why);
        return Err(1);
    }
    let after = on.engine.container(&on.name).map(|x| x.state).unwrap_or_else(|_| "unknown".into());
    say(msgs::SNAPSHOT_DONE, &[("name", &n), ("target", &on.uri), ("done", &format!("brought back ({kind}): {} → {after}", d.state))]);
    events::record_with(&ctx.command, &on.uri, "ok", &format!("reverted to snapshot {n} ({kind}); {} → {after}", d.state), json!({ "snapshot": n, "kind": kind }));
    ctx.report(&json!({ "ok": true, "target": on.uri, "name": n, "kind": kind, "state_before": d.state, "state": after }), &format!("{}: reverted to snapshot {n} ({kind}) — {} → {after}", on.uri, d.state));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: create snapshot, show snapshot, delete snapshot, list snapshots
    #[test]
    fn names_and_retentions() {
        assert!(name_ok("before-patch") && name_ok("s1") && name_ok("2026.11.18"));
        assert!(!name_ok("Before") && !name_ok("-x") && !name_ok("a b") && !name_ok(""));
        assert!(retention_ok("") && retention_ok("7d") && retention_ok("12h") && retention_ok("2w"));
        assert!(!retention_ok("7") && !retention_ok("d") && !retention_ok("7x"));
        assert_eq!(image_of("web", "s1"), "localhost/vcft-snapshot/web:s1");
    }

    /// A SNAPSHOT TAKEN BEFORE THE RENAME (old label, old name) is still a
    /// snapshot: recognised, its labels read, never pruned; a new one is
    /// written under the new names only.
    #[test]
    fn a_snapshot_of_the_old_name_is_still_one() {
        let mut m = vcft_podman::json::Image::default();
        m.names = vec!["localhost/csmg-snapshot/web:s0".into()];
        for (k, v) in [("ao.csmg.snapshot", "s0"), ("ao.csmg.snapshot.of", "podman:///user/web"), ("ao.csmg.snapshot.at", "2026-11-01T10:00:00Z")] {
            m.labels.insert(k.into(), v.into());
        }
        assert!(is_snapshot_image(&m) && is_snapshot_labelled(&m.labels));
        assert_eq!(label(&m.labels, "").map(String::as_str), Some("s0"));
        assert_eq!(label(&m.labels, "of").map(String::as_str), Some("podman:///user/web"));
        assert_eq!(label(&m.labels, "at").map(String::as_str), Some("2026-11-01T10:00:00Z"));
        assert!(vcft_podman::plan::prune().windows(2).any(|w| w == ["--filter", "label!=ao.csmg.snapshot"]), "never pruned");
        assert!(image_of("web", "s1").starts_with("localhost/vcft-snapshot/"), "written under the new name");
        let plain = vcft_podman::json::Image { names: vec!["localhost/csmg-snapshot/web:x".into()], ..Default::default() };
        assert!(!is_snapshot_image(&plain), "a name alone is no snapshot");
    }
}
