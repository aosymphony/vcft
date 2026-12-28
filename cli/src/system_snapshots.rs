//! THE SNAPSHOTS OF A SYSTEM CONTAINER — kept by its own engine, not by
//! vcft: Incus and LXD (`/1.0/instances/<name>/snapshots`), Proxmox VE's LXC
//! (`…/lxc/<vmid>/snapshot`). The same commands as on a Podman container —
//! list, show, create, revert, delete — each a call the engine carries out;
//! what the engine's storage cannot do (a directory on Proxmox VE, a revert
//! past a newer snapshot on ZFS) is refused in its words.

use serde_json::{json, Value};
use vcft_engines as en;
use vcft_proxmox as lxc;

use crate::ops::{bad, not_owned, refuse, say, Ctx, Done};
use crate::snapshot::{retention_ok, snapshot_name, table};
use crate::{engines, events, msgs, ops, platform};

/// The kind the answers say: the engine's own.
const KIND: &str = "engine";

/// Whose snapshot it is and how long it is kept, in Proxmox VE's description
/// — the one field it has.
fn description(by: &str, retention: &str) -> String {
    format!("vcft by={by}{}", if retention.is_empty() { String::new() } else { format!(" retention={retention}") })
}

fn said<'a>(description: &'a str, key: &str) -> &'a str {
    description.strip_prefix("vcft ").and_then(|d| d.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('='))).unwrap_or("")
}

/// The container, where its engine keeps snapshots.
enum Of {
    Engine(Box<engines::At>, Box<en::Instance>),
    Proxmox(Box<platform::LxcAt>),
}

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Create,
    Revert,
    Delete,
}

impl Of {
    fn uri(&self) -> &str {
        match self {
            Of::Engine(a, _) => &a.uri,
            Of::Proxmox(l) => &l.uri,
        }
    }
    fn state(&self) -> &str {
        match self {
            Of::Engine(_, i) => &i.state,
            Of::Proxmox(l) => &l.ct.state,
        }
    }

    fn list(&self, ctx: &Ctx) -> Result<Vec<Value>, u8> {
        let mut l: Vec<Value> = match self {
            Of::Engine(a, i) => match a.client.snapshots(i) {
                Some(r) => r
                    .map_err(|e| engines::failed(ctx, a, &e))?
                    .into_iter()
                    .map(|s| json!({ "name": s.name, "kind": KIND, "of": a.uri, "at": s.created, "by": "", "retention": if s.expires.is_empty() { String::new() } else { format!("until {}", s.expires) }, "stateful": s.stateful, "bytes": s.bytes }))
                    .collect(),
                None => return Err(refuse(ctx, &a.uri, NONE)),
            },
            Of::Proxmox(l) => l
                .snapshots()
                .map_err(|r| {
                    say(msgs::FAILED, &[("command", &ctx.command), ("target", &l.uri), ("reason", &r)]);
                    1u8
                })?
                .into_iter()
                .map(|s| json!({ "name": s.name, "kind": KIND, "of": l.uri, "at": fndn_prim::time::rfc3339(s.at), "by": said(&s.description, "by"), "retention": said(&s.description, "retention"), "stateful": false, "bytes": 0 }))
                .collect(),
        };
        l.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
        Ok(l)
    }

    /// The act's calls as they are shown, or carried out: the state after it.
    fn act(&self, ctx: &Ctx, name: &str, verb: Verb, retention: &str) -> Result<Result<String, Vec<String>>, u8> {
        match self {
            Of::Engine(a, i) => {
                let until = if retention.is_empty() { String::new() } else { fndn_prim::time::rfc3339(fndn_prim::time::now_unix() + secs(retention)) };
                let act = match verb {
                    Verb::Create => en::SnapAct::Create(&until),
                    Verb::Revert => en::SnapAct::Restore,
                    Verb::Delete => en::SnapAct::Delete,
                };
                let calls = a.client.plan_snapshot(i, name, act).map_err(|e| engines::failed(ctx, a, &e))?;
                if ctx.dry {
                    return Ok(Err(calls.iter().map(|c| command_spec::dry_run::quoted(c)).collect()));
                }
                a.client.run(&calls).map_err(|e| {
                    events::record(&ctx.command, &a.uri, "failed", &e.message);
                    engines::failed(ctx, a, &e)
                })?;
                Ok(Ok(a.client.find(&a.name).map(|i| i.state).unwrap_or_else(|_| "unknown".into())))
            }
            Of::Proxmox(l) => {
                let words = description(&events::caller(), retention);
                let act = match verb {
                    Verb::Create => lxc::SnapAct::Create(&words),
                    Verb::Revert => lxc::SnapAct::Rollback,
                    Verb::Delete => lxc::SnapAct::Delete,
                };
                if ctx.dry {
                    return Ok(Err(vec![l.snapshot_line(name, act)]));
                }
                l.snapshot(name, act).map(Ok).map_err(|r| {
                    events::record(&ctx.command, &l.uri, "failed", &r);
                    say(msgs::FAILED, &[("command", &ctx.command), ("target", &l.uri), ("reason", &r)]);
                    1u8
                })
            }
        }
    }
}

/// Said of an engine that keeps no snapshots of its containers.
const NONE: &str = "snapshots are taken of a container on Podman (an image, or a checkpoint), on Incus and LXD, and on Proxmox VE";

/// `7d`, `12h`, `2w` in seconds.
fn secs(r: &str) -> i64 {
    let n: i64 = r.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().unwrap_or(0);
    n * match r.chars().last() {
        Some('w') => 604_800,
        Some('d') => 86_400,
        Some('h') => 3600,
        Some('m') => 60,
        _ => 1,
    }
}

/// The snapshot commands whose `--container` lies on such an engine; `None`
/// = another's (Podman's flow goes on, or the list over every engine).
pub fn route(ctx: &Ctx, path: &str, target: Option<&String>, one: &dyn Fn(&str) -> Option<String>) -> Option<Done> {
    let verb = match path {
        "list snapshots" | "show snapshot" => None,
        "create snapshot" => Some(Verb::Create),
        "revert snapshot" => Some(Verb::Revert),
        "delete snapshot" => Some(Verb::Delete),
        _ => return None,
    };
    let t = target.map(|t| t.trim()).filter(|t| !t.is_empty())?;
    let of = if t.starts_with("proxmox://") {
        match platform::LxcAt::at(ctx, t) {
            Ok(l) => Of::Proxmox(Box::new(l)),
            Err(c) => return Some(Err(c)),
        }
    } else {
        let reg = ops::registry().ok()?;
        match engines::at(ctx, &reg, target)? {
            Ok(a) => match engines::find(ctx, &a) {
                Ok(i) => Of::Engine(Box::new(a), Box::new(i)),
                Err(c) => return Some(Err(c)),
            },
            Err(c) => return Some(Err(c)),
        }
    };
    Some(match verb {
        None if path == "list snapshots" => list(ctx, &of),
        None => show(ctx, &of, one("name").as_ref()),
        Some(v) => act(ctx, &of, one("name").as_ref(), v, one("snapshot-kind"), one("retention")),
    })
}

fn list(ctx: &Ctx, of: &Of) -> Done {
    let rows = of.list(ctx)?;
    say(msgs::SNAPSHOTS, &[("count", &rows.len().to_string()), ("of", &format!(" of {}", of.uri()))]);
    ctx.report(&json!({ "snapshots": rows }), &if rows.is_empty() { "no snapshot".to_string() } else { table(&rows) });
    Ok(())
}

fn named(ctx: &Ctx, of: &Of, n: &str) -> Result<Option<Value>, u8> {
    Ok(of.list(ctx)?.into_iter().find(|s| s["name"] == n))
}

fn none(of: &Of, n: &str) -> u8 {
    say(msgs::NO_SNAPSHOT, &[("name", n), ("target", of.uri())]);
    1
}

fn show(ctx: &Ctx, of: &Of, name: Option<&String>) -> Done {
    let n = snapshot_name(name)?;
    let s = named(ctx, of, &n)?.ok_or_else(|| none(of, &n))?;
    let text = format!("{n} of {} — kept by its engine\ntaken {}{}\nretention: {}", of.uri(), s["at"].as_str().unwrap_or(""), s["by"].as_str().filter(|b| !b.is_empty()).map(|b| format!(" by {b}")).unwrap_or_default(), s["retention"].as_str().filter(|r| !r.is_empty()).unwrap_or("until deleted"));
    ctx.report(&s, &text);
    Ok(())
}

fn act(ctx: &Ctx, of: &Of, name: Option<&String>, verb: Verb, kind: Option<String>, retention: Option<String>) -> Done {
    let n = snapshot_name(name)?;
    let retention = retention.map(|r| r.trim().to_string()).unwrap_or_default();
    if verb == Verb::Create {
        if kind.is_some_and(|k| k.trim().eq_ignore_ascii_case("checkpoint")) {
            return Err(refuse(ctx, of.uri(), "a checkpoint is taken of a container on a rootful Podman engine; this engine's snapshot holds the file system"));
        }
        if !retention_ok(&retention) {
            return Err(bad("retention", &retention, "a time with its unit (7d, 12h, 2w); empty = until deleted"));
        }
        // Proxmox VE's names: a letter first, then letters, digits, _ and -
        if matches!(of, Of::Proxmox(_)) && (n.len() < 2 || n.contains('.') || !n.starts_with(|c: char| c.is_ascii_lowercase())) {
            return Err(bad("name", &n, "Proxmox VE takes a letter, then letters, digits, '_' and '-' (before-patch)"));
        }
    }
    if let Of::Engine(a, i) = of {
        not_owned(ctx, &a.uri, &i.labels)?;
    }
    let there = named(ctx, of, &n)?;
    match (verb, &there) {
        (Verb::Create, Some(_)) => return Err(refuse(ctx, of.uri(), &format!("a snapshot {n} exists already"))),
        (Verb::Revert | Verb::Delete, None) => return Err(none(of, &n)),
        _ => {}
    }
    let before = of.state().to_string();
    let after = match of.act(ctx, &n, verb, &retention)? {
        Ok(s) => s,
        Err(calls) => {
            let summary = match verb {
                Verb::Create => format!("the engine would keep the container's file system as {n}"),
                Verb::Revert => format!("the container would be as it was at {n}; what changed since is lost{}", if before == "running" { ", and it is stopped and started for it" } else { "" }),
                Verb::Delete => format!("the snapshot {n} would be deleted"),
            };
            return platform::preview(ctx, of.uri(), &calls, &before, &summary);
        }
    };
    let (done, what) = match verb {
        Verb::Create => ("taken (kept by its engine)".to_string(), format!("snapshot {n} taken")),
        Verb::Revert => (format!("brought back: {before} → {after}"), format!("reverted to snapshot {n}; {before} → {after}")),
        Verb::Delete => ("deleted".to_string(), format!("snapshot {n} deleted")),
    };
    say(msgs::SNAPSHOT_DONE, &[("name", &n), ("target", of.uri()), ("done", &done)]);
    events::record_with(&ctx.command, of.uri(), "ok", &what, json!({ "snapshot": n, "kind": KIND }));
    ctx.report(&json!({ "ok": true, "target": of.uri(), "name": n, "kind": KIND, "retention": retention, "state_before": before, "state": after }), &format!("{}: {what}", of.uri()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: create snapshot, list snapshots, show snapshot
    #[test]
    fn proxmoxs_description_says_whose_it_is_and_how_long() {
        let d = description("bs29", "7d");
        assert_eq!((said(&d, "by"), said(&d, "retention")), ("bs29", "7d"));
        assert_eq!((said(&description("bs29", ""), "retention"), said("made by hand", "by")), ("", ""));
        assert_eq!((secs("7d"), secs("12h"), secs("2w")), (604_800, 43_200, 1_209_600));
    }

    // tests: create snapshot, revert snapshot, delete snapshot
    #[test]
    fn proxmoxs_calls_of_a_snapshot() {
        let ct = lxc::Ct { status: "running".into(), ..Default::default() };
        assert_eq!(lxc::snap_call(&ct, "s1", lxc::SnapAct::Rollback), ("POST", "snapshot/s1/rollback".into(), vec![("start", "1".into())]));
        assert_eq!(lxc::snap_call(&lxc::Ct::default(), "s1", lxc::SnapAct::Rollback).2, vec![]);
        assert_eq!(lxc::snap_call(&ct, "s1", lxc::SnapAct::Delete).0, "DELETE");
        let l = lxc::snaps_of(&json!([{ "name": "s1", "snaptime": 1000, "description": "vcft by=bs29\n" }, { "name": "current", "digest": "x" }]));
        assert_eq!((l.len(), l[0].at, said(&l[0].description, "by")), (1, 1000, "bs29"));
    }
}
