//! A CONTAINER MOVED BETWEEN TWO DOCKER ENGINES (`migrate container` of a
//! `docker://` container): the order of moving.rs, over the two engines'
//! APIs. It is made there from what its engine says of it (`inspect`), not
//! started, and compared with the one here; stopped here; the content of its
//! volumes copied through the API into the new one (`--copy-storage`);
//! started there, running and healthy within `--timeout`; removed here, its
//! volumes stay. What fails before that takes back what was made there and
//! starts it here again. Its restart policy is set there only when it runs,
//! and taken off here before it stops: neither host's boot brings up a
//! second one.
//!
//! What the API does not tell refuses the move: whether a directory of the
//! host is a shared one, a device, a Swarm's or a compose project's part.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use vcft_docker::{enc, Act, Docker};

use crate::moving::{own_changes, taken, Files, Given};
use crate::ops::{self, bad, refuse, registry, Ctx, Done};
use crate::platform::{self, Api};
use crate::registry::Registry;
use crate::{events, update};

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(v: &'a Value, p: &str) -> &'a [Value] {
    v.pointer(p).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn set(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false)) && v.as_str() != Some("") && v.as_i64() != Some(0) && v.as_array().is_none_or(|a| !a.is_empty()) && v.as_object().is_none_or(|o| !o.is_empty())
}

/// The engine it goes to: a URI as given; `host:<name>` = the one
/// registered Docker engine of that name or host.
fn engine_on(reg: &Registry, host: &str) -> Result<String, String> {
    let h = host.trim().trim_end_matches('/');
    if h.contains("://") {
        return if h.starts_with("docker") { Ok(h.into()) } else { Err("a Docker engine's container moves to a Docker engine: docker://<host>, docker+ssh://<user>@<host>".into()) };
    }
    let h = h.strip_prefix("host:").unwrap_or(h);
    if h.is_empty() {
        return Err("--host names the host it goes to: host:<name>, or the engine's URI there".into());
    }
    let found: Vec<&str> = reg.engines.iter().filter(|e| e.uri.starts_with("docker") && (e.name == h || crate::moving::host_of(&e.uri) == h)).map(|e| e.uri.as_str()).collect();
    match found.as_slice() {
        [one] => Ok(one.to_string()),
        [] => Err(format!("no Docker engine of host:{h} is registered (`aoex vcft list platforms`)")),
        many => Err(format!("host:{h} has {} engines: name the one — {}", many.len(), many.join(", "))),
    }
}

/// WHAT IT TAKES to make the container again, read from what its engine
/// says of it.
#[derive(Debug, Default, PartialEq)]
struct Made {
    /// what speaks against a move
    against: Vec<String>,
    /// the call that makes it: configuration, host configuration, its first network
    body: Value,
    /// its other networks, each with what it is there: joined one by one
    joins: Vec<(String, Value)>,
    /// every named network it is in, the engine's own ones left out
    networks: Vec<String>,
    /// the volumes with their data on this host's disk: (its name, where it is mounted)
    data: Vec<(String, String)>,
    /// the volumes it names, whatever they are; one its image declares and nobody named is made with it
    volumes: Vec<String>,
}

fn read(c: &Value) -> Made {
    let mut m = Made::default();
    let id = s(c, "/Id");
    let short = id.get(..12).unwrap_or(id);
    let label = |k: &str| c.pointer("/Config/Labels").and_then(|l| l.get(k)).and_then(Value::as_str).filter(|v| !v.is_empty());
    let mut no = |why: String| m.against.push(why);
    if let Some(p) = label("com.docker.compose.project") {
        no(format!("it is of the compose project {p}: bring the project up on the other host"));
    }
    if label("com.docker.swarm.service.name").is_some() {
        no("it is a task of a Swarm service: the Swarm places it".into());
    }
    if s(c, "/State/Status") == "paused" {
        no("it is paused: resume it first".into());
    }
    let h = &c["HostConfig"];
    if h["AutoRemove"] == true {
        no("it was started with --rm: its engine removes it when it stops".into());
    }
    for (k, what) in [("Devices", "a device of this host"), ("DeviceRequests", "a device of this host"), ("Links", "a link to another container"), ("VolumesFrom", "the volumes of another container")] {
        if set(&h[k]) {
            no(format!("it has {what} (HostConfig.{k})"));
        }
    }
    for k in ["NetworkMode", "IpcMode", "PidMode"] {
        if h[k].as_str().is_some_and(|v| v.starts_with("container:")) {
            no(format!("it shares a namespace of another container (HostConfig.{k})"));
        }
    }
    for x in list(c, "/Mounts") {
        match s(x, "/Type") {
            "volume" => {
                let n = s(x, "/Name");
                let named = list(h, "/Binds").iter().any(|b| b.as_str().and_then(|b| b.split(':').next()) == Some(n)) || list(h, "/Mounts").iter().any(|m| s(m, "/Source") == n);
                if named {
                    m.volumes.push(n.into());
                } else {
                    m.data.push((n.into(), s(x, "/Destination").into()));
                }
            }
            "tmpfs" => {}
            _ => m.against.push(format!("it uses {} of this host: whether that is a shared directory is not known through the API", s(x, "/Source"))),
        }
    }
    let mut config = c["Config"].as_object().cloned().unwrap_or_default();
    // a name the engine gave from the container's own id is given anew
    if config.get("Hostname").and_then(Value::as_str).is_some_and(|n| !n.is_empty() && id.starts_with(n)) {
        config.remove("Hostname");
    }
    let mut host = h.as_object().cloned().unwrap_or_default();
    host.insert("RestartPolicy".into(), json!({ "Name": "no" }));
    host.remove("ContainerIDFile");
    let mode = h["NetworkMode"].as_str().unwrap_or("").to_string();
    let mut ends: Vec<(String, Value)> = Vec::new();
    for (n, e) in c.pointer("/NetworkSettings/Networks").and_then(Value::as_object).into_iter().flatten() {
        if matches!(n.as_str(), "bridge" | "host" | "none") {
            continue;
        }
        m.networks.push(n.clone());
        let mut keep = Map::new();
        for k in ["IPAMConfig", "DriverOpts", "GwPriority"] {
            if set(&e[k]) {
                keep.insert(k.into(), e[k].clone());
            }
        }
        let aliases: Vec<Value> = list(e, "/Aliases").iter().filter(|a| a.as_str() != Some(short)).cloned().collect();
        if !aliases.is_empty() {
            keep.insert("Aliases".into(), aliases.into());
        }
        ends.push((n.clone(), Value::Object(keep)));
    }
    // the network its host configuration names comes with it, the others after
    let first = ends.iter().position(|(n, _)| *n == mode).map(|i| ends.remove(i));
    m.joins = ends;
    config.insert("HostConfig".into(), Value::Object(host));
    if let Some((n, e)) = first {
        config.insert("NetworkingConfig".into(), json!({ "EndpointsConfig": { n: e } }));
    }
    m.body = Value::Object(config);
    m
}

/// Its volumes whose data are on this host's disk: a volume of the engine's
/// own driver that mounts nothing from the network.
fn on_this_disk(v: &Value) -> bool {
    s(v, "/Driver") == "local" && !matches!(s(v, "/Options/type"), "nfs" | "nfs4" | "cifs" | "smb3" | "ceph" | "glusterfs")
}

/// What the new one does not have as the old one had it: every setting of
/// the old one's configuration that is set.
fn lost(old: &Value, new: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for part in ["Config", "HostConfig"] {
        for (k, v) in old[part].as_object().into_iter().flatten() {
            if matches!(k.as_str(), "Hostname" | "Image" | "RestartPolicy" | "ContainerIDFile") || !set(v) || new[part][k] == *v {
                continue;
            }
            // the image's own labels and variables may stand in another order
            let sorted = |v: &Value| v.as_array().map(|a| { let mut a: Vec<String> = a.iter().map(Value::to_string).collect(); a.sort(); a });
            if sorted(v).is_some() && sorted(v) == sorted(&new[part][k]) {
                continue;
            }
            out.push(format!("{part}.{k}"));
        }
    }
    out
}

/// It runs, and is healthy where it has a check, within the time.
fn well(d: &Docker, name: &str, limit: Duration) -> Result<String, String> {
    let until = Instant::now() + limit;
    loop {
        let c = d.inspect(name).map_err(|e| e.message)?;
        let (state, health) = (s(&c, "/State/Status").to_string(), s(&c, "/State/Health/Status").to_string());
        match (state.as_str(), health.as_str()) {
            ("running", "" | "none") => return Ok(state),
            ("running", "healthy") => return Ok("running, healthy".into()),
            ("running", "unhealthy") => return Err("it is unhealthy there".into()),
            ("running" | "created" | "restarting", _) => {}
            _ => return Err(format!("it is {state} there, exit code {}{}", c["State"]["ExitCode"], Some(s(&c, "/State/Error")).filter(|e| !e.is_empty()).map(|e| format!(": {e}")).unwrap_or_default())),
        }
        if Instant::now() >= until {
            return Err(format!("it is {state}{} there after {} s", if health.is_empty() { String::new() } else { format!(", {health},") }, limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// What was made there, taken back from the last to the first.
fn take_back(d: &Docker, undo: &[String]) -> Result<(), String> {
    let left: Vec<String> = undo.iter().rev().filter_map(|p| d.ask("DELETE", p, None).err().filter(|e| e.kind != vcft_docker::ErrorKind::NotFound).map(|e| e.message)).collect();
    if left.is_empty() { Ok(()) } else { Err(left.join("; ")) }
}

/// MADE THERE, not started, and the same as here.
fn make(from: &Docker, to: &Docker, dir: &Path, name: &str, c: &Value, m: &Made, undo: &mut Vec<String>) -> Result<(), String> {
    let e = |x: vcft_docker::Error| x.message;
    let (image, id) = (s(c, "/Config/Image"), s(c, "/Image"));
    let at = format!("/images/{}/json", enc(image));
    if to.there(&at).map_err(e)?.is_none() {
        let f = dir.join("image.tar");
        from.image_save(image, &f).map_err(e)?;
        to.image_load(&f).map_err(e)?;
        let _ = std::fs::remove_file(&f);
    }
    let there = to.there(&at).map_err(e)?.map(|i| s(&i, "/Id").to_string()).unwrap_or_default();
    if there != id {
        return Err(format!("{image} is another image there ({} here, {there} there)", id));
    }
    for v in &m.volumes {
        let path = format!("/volumes/{}", enc(v));
        if to.there(&path).map_err(e)?.is_none() {
            let old = from.ask("GET", &path, None).map_err(e)?;
            to.ask("POST", "/volumes/create", Some(&json!({ "Name": v, "Driver": old["Driver"], "DriverOpts": old["Options"], "Labels": old["Labels"] }))).map_err(e)?;
            undo.push(path);
        }
    }
    for n in &m.networks {
        let path = format!("/networks/{}", enc(n));
        if to.there(&path).map_err(e)?.is_none() {
            let old = from.ask("GET", &path, None).map_err(e)?;
            let keep: Map<String, Value> = ["Driver", "IPAM", "Options", "Labels", "Internal", "Attachable", "EnableIPv6"].iter().filter(|k| set(&old[**k])).map(|k| (k.to_string(), old[*k].clone())).chain([("Name".to_string(), json!(n))]).collect();
            to.ask("POST", "/networks/create", Some(&Value::Object(keep))).map_err(e)?;
            undo.push(path);
        }
    }
    let made = to.ask("POST", &format!("/containers/create?name={}", enc(name)), Some(&m.body)).map_err(e)?;
    // by its id: what is taken back is this one, never another of the name
    let new = Some(s(&made, "/Id")).filter(|i| !i.is_empty()).ok_or("the engine named no container")?.to_string();
    undo.push(format!("/containers/{new}?force=true&v=true"));
    for (n, end) in &m.joins {
        to.ask("POST", &format!("/networks/{}/connect", enc(n)), Some(&json!({ "Container": new, "EndpointConfig": end }))).map_err(e)?;
    }
    let gone = lost(c, &to.inspect(&new).map_err(e)?);
    if gone.is_empty() { Ok(()) } else { Err(format!("it would not be the same there: {}", gone.join(", "))) }
}

pub fn migrate(ctx: &Ctx, target: &str, g: &Given) -> Done {
    let reg = registry()?;
    let (uri, engine, api, name) = platform::on_api(target)?;
    let Api::Docker(from) = api else { return Err(platform::not_offered(target, &ctx.command)) };
    let no = |why: String| refuse(ctx, &uri, &why);
    let limit = update::limit(g.timeout)?;
    let host = g.host.cloned().unwrap_or_default();
    let to_uri = engine_on(&reg, &host).map_err(|w| bad("host", &host, &w))?;
    let Api::Docker(to) = platform::client(&to_uri).map_err(|w| no(format!("{to_uri} is not reached: {w}")))? else { return Err(bad("host", &host, "a Docker engine")) };
    let read_failed = |x: vcft_docker::Error| no(x.message);
    let c = from.inspect(&name).map_err(read_failed)?;
    let labels = c.pointer("/Config/Labels").and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default();
    ops::not_owned(ctx, &uri, &labels)?;
    // one engine under two addresses is one host
    let who = |d: &Docker| d.ask("GET", "/info", None);
    let (a, b) = (who(&from).map_err(read_failed)?, who(&to).map_err(|x| no(format!("{to_uri}: {}", x.message)))?);
    if !s(&a, "/ID").is_empty() && s(&a, "/ID") == s(&b, "/ID") {
        return Err(no(format!("{to_uri} is the engine it is on already")));
    }
    let mut m = read(&c);
    let mut against = std::mem::take(&mut m.against);
    if s(&a, "/Architecture") != s(&b, "/Architecture") {
        against.push(format!("the image is for {}, the host is {}", s(&a, "/Architecture"), s(&b, "/Architecture")));
    }
    // its volumes: the data that lie on this host's disk
    for v in &m.volumes {
        let x = from.ask("GET", &format!("/volumes/{}", enc(v)), None).map_err(read_failed)?;
        if on_this_disk(&x) {
            let at = list(&c, "/Mounts").iter().filter(|x| s(x, "/Name") == v).map(|x| s(x, "/Destination").to_string());
            m.data.extend(at.map(|p| (v.clone(), p)).take(1));
        }
    }
    let data: Vec<String> = m.data.iter().map(|(v, _)| v.clone()).collect();
    if !data.is_empty() && !g.copy {
        against.push(format!("its volumes are on this host's disk: {} — --copy-storage true copies them", data.join(", ")));
    }
    let all = from.ask("GET", "/containers/json", None).map_err(read_failed)?;
    for o in all.as_array().into_iter().flatten().filter(|o| s(o, "/Id") != s(&c, "/Id")) {
        for x in list(o, "/Mounts").iter().filter(|x| data.iter().any(|v| s(x, "/Name") == v)) {
            against.push(format!("the volume {} is written to by {} too: a copy made meanwhile is not whole — stop it first", s(x, "/Name"), s(o, "/Names/0").trim_start_matches('/')));
        }
    }
    if !g.discard {
        let mounts: Vec<String> = list(&c, "/Mounts").iter().map(|x| s(x, "/Destination").to_string()).collect();
        let d = from.ask("GET", &format!("/containers/{}/changes", enc(&name)), None).map_err(read_failed)?;
        let of = |kind: i64| d.as_array().into_iter().flatten().filter(|x| x["Kind"] == kind).map(|x| x["Path"].clone()).collect::<Vec<_>>();
        let own = own_changes(&json!({ "changed": of(0), "added": of(1), "deleted": of(2) }).to_string(), &mounts);
        if !own.is_empty() {
            against.push(format!("it wrote into its own layer, which does not move: {}{} — keep it in a volume, or --discard-changes true says it may go", own.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if own.len() > 5 { format!(" and {} more", own.len() - 5) } else { String::new() }));
        }
    }
    // asked there, changing nothing
    let rows = to.containers().map_err(|x| no(format!("{to_uri}: {}", x.message)))?;
    if rows.iter().any(|r| r.name == name) {
        against.push(format!("a container {name} is there already"));
    }
    for v in &data {
        if to.there(&format!("/volumes/{}", enc(v))).map_err(|x| no(x.message))?.is_some() {
            against.push(format!("a volume {v} is there already: it is not written over"));
        }
    }
    for (inner, l) in c.pointer("/HostConfig/PortBindings").and_then(Value::as_object).into_iter().flatten() {
        let proto = inner.split_once('/').map(|(_, p)| p).unwrap_or("tcp");
        for p in l.as_array().into_iter().flatten().filter_map(|b| s(b, "/HostPort").parse::<u32>().ok()).filter(|p| *p > 0) {
            if let Some(r) = rows.iter().find(|r| r.state == "running" && r.ports.iter().any(|t| taken(t, p, proto))) {
                against.push(format!("the port {p}/{proto} is taken there by {}", r.name));
            }
        }
    }
    // the suite's placement rules
    let node = crate::moving::host_of(&to_uri);
    let me = vvft_failover::rules::Placed { id: uri.clone(), name: name.clone(), labels, node: String::new() };
    if let Some(r) = crate::placement::known().check(&me, &node) {
        if r["ok"] == true {
            ops::say(crate::msgs::SUMMARY, &[("target", &uri), ("summary", s(&r, "/detail"))]);
        } else {
            against.push(s(&r, "/detail").into());
        }
    }
    if !against.is_empty() {
        return Err(no(against.join("; ")));
    }
    let running = c["State"]["Running"] == true;
    let before = s(&c, "/State/Status").to_string();
    let secs = c.pointer("/Config/StopTimeout").and_then(Value::as_u64).unwrap_or(10);
    let moved_to = format!("{to_uri}/{name}");
    let copied = if data.is_empty() { String::new() } else { format!("; {} volume(s) copied ({})", data.len(), data.join(", ")) };
    if ctx.dry {
        let call = |d: &Docker, m: &str, p: &str| format!("{m} {}{p}", d.endpoint.address());
        let mut calls = vec![call(&to, "POST", &format!("/containers/create?name={}", enc(&name)))];
        if running {
            calls.push(call(&from, "POST", &Docker::act_path(&name, Act::Stop, Some(secs), None)));
        }
        calls.extend(m.data.iter().map(|(_, p)| call(&to, "PUT", &format!("/containers/{}/archive ({p})", enc(&name)))));
        if running {
            calls.push(call(&to, "POST", &Docker::act_path(&name, Act::Start, None, None)));
        }
        calls.push(call(&from, "DELETE", &format!("/containers/{}", enc(&name))));
        return platform::preview(ctx, &uri, &calls, &before, &format!("it would be made on {to_uri} from what its engine says of it{}{copied}", if running { ", stopped here and started there" } else { "" }));
    }
    let dir = ops::data_dir("", "vcft").join("moves").join(format!("docker-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())));
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| no(format!("{}: {e}", dir.display())))?;
    }
    let _files = Files(dir.clone(), false);
    // MADE THERE while it still runs here
    let mut undo = Vec::new();
    if let Err(why) = make(&from, &to, &dir, &name, &c, &m, &mut undo) {
        let left = take_back(&to, &undo).err().map(|l| format!("; not taken back there: {l}")).unwrap_or_default();
        return Err(update::failed(ctx, &uri, &format!("it stays here: {why}{left}")));
    }
    // STOPPED HERE, STARTED THERE
    let policy = c.pointer("/HostConfig/RestartPolicy").cloned().filter(|p| !matches!(s(p, "/Name"), "" | "no"));
    let began = Instant::now();
    let ran = (|| -> Result<String, String> {
        let e = |x: vcft_docker::Error| x.message;
        if policy.is_some() {
            from.restart_policy(&name, &json!({ "Name": "no" })).map_err(|x| format!("its restart policy is not taken off here: {}", x.message))?;
        }
        if running {
            from.power(&name, Act::Stop, Some(secs), None).map_err(|x| format!("it is not stopped: {}", x.message))?;
        }
        for (i, (v, at)) in m.data.iter().enumerate() {
            let f = dir.join(format!("volume-{i}.tar"));
            from.copy_out(&name, at, &f).and_then(|()| to.copy_in(&name, at, &f)).map_err(|x| format!("the volume {v}: {}", x.message))?;
            let _ = std::fs::remove_file(&f);
        }
        let mut state = "created".to_string();
        if running {
            to.power(&name, Act::Start, None, None).map_err(e)?;
            state = well(&to, &name, limit)?;
        }
        if let Some(p) = &policy {
            to.restart_policy(&name, p).map_err(|x| format!("its restart policy is not set there: {}", x.message))?;
        }
        Ok(state)
    })();
    let state = match ran {
        Ok(s) => s,
        Err(mut why) => {
            if let Err(left) = take_back(&to, &undo) {
                // two copies must not run: it is started here only when the other one is gone
                return Err(update::failed(ctx, &uri, &format!("{why}; what was made on {to_uri} is not taken back ({left}) — delete it there before it is started here")));
            }
            if let Some(p) = &policy {
                if let Err(x) = from.restart_policy(&name, p) {
                    why.push_str(&format!("; its restart policy {} is not set again: {}", s(p, "/Name"), x.message));
                }
            }
            if running {
                why.push_str(&match from.power(&name, Act::Start, None, None) {
                    Ok(_) => "; it runs here again".to_string(),
                    Err(x) => format!("; AND IT DOES NOT START HERE: {}", x.message),
                });
            }
            return Err(update::failed(ctx, &uri, &why));
        }
    };
    let away = (began.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let mut notes = Vec::new();
    // TAKEN OFF HERE: the one that was read, by its id; its volumes stay
    if let Err(x) = from.ask("DELETE", &format!("/containers/{}", enc(s(&c, "/Id"))), None) {
        notes.push(format!("it is stopped here but not removed: {}", x.message));
    }
    if !data.is_empty() {
        notes.push(format!("its volumes stay here too: {}", data.join(", ")));
    }
    events::record(&ctx.command, &moved_to, "ok", &format!("moved from {engine}"));
    let detail = [vec![format!("moved to {moved_to}{copied}")], if running { vec![format!("down for {away} s")] } else { vec![] }, notes.clone()].concat().join("; ");
    ops::done(ctx, &uri, &before, &state, &detail, json!({ "moved_to": moved_to, "down_seconds": if running { json!(away) } else { Value::Null }, "copied_volumes": data, "copied_images": [], "notes": notes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web() -> Value {
        json!({
            "Id": "0123456789abcdef", "Name": "/web", "Image": "sha256:aa",
            "State": { "Status": "running", "Running": true },
            "Config": { "Hostname": "0123456789ab", "Image": "nginx:1.27", "Env": ["A=1", "B=2"], "Labels": { "tier": "web" }, "Tty": false },
            "HostConfig": { "NetworkMode": "front", "RestartPolicy": { "Name": "always", "MaximumRetryCount": 0 }, "Memory": 1024, "Binds": ["data:/data"], "Devices": [] },
            "NetworkSettings": { "Networks": { "front": { "Aliases": ["www", "0123456789ab"], "IPAddress": "172.20.0.2" }, "back": { "IPAMConfig": { "IPv4Address": "10.9.0.5" } } } },
            "Mounts": [{ "Type": "volume", "Name": "data", "Destination": "/data" }]
        })
    }

    // tests: migrate container
    #[test]
    fn a_container_is_made_again_from_what_its_engine_says_of_it() {
        let m = read(&web());
        assert!(m.against.is_empty(), "{:?}", m.against);
        assert!(m.body.get("Hostname").is_none(), "a name made from its id is not carried");
        assert_eq!(m.body["HostConfig"]["RestartPolicy"]["Name"], "no", "no boot starts it there before it is known to run");
        assert_eq!(m.body["NetworkingConfig"]["EndpointsConfig"], json!({ "front": { "Aliases": ["www"] } }));
        assert_eq!(m.joins, [("back".to_string(), json!({ "IPAMConfig": { "IPv4Address": "10.9.0.5" } }))]);
        assert_eq!((m.volumes.len(), m.networks.len()), (1, 2));
    }

    // tests: migrate container
    #[test]
    fn what_cannot_go_along_is_named() {
        let mut c = web();
        c["Config"]["Labels"]["com.docker.compose.project"] = json!("shop");
        c["HostConfig"]["AutoRemove"] = json!(true);
        c["HostConfig"]["Devices"] = json!([{ "PathOnHost": "/dev/kvm" }]);
        c["HostConfig"]["PidMode"] = json!("container:db");
        c["Mounts"] = json!([{ "Type": "bind", "Source": "/srv/www", "Destination": "/www" }]);
        let a = read(&c).against.join("; ");
        for w in ["project shop", "--rm", "a device", "HostConfig.PidMode", "/srv/www"] {
            assert!(a.contains(w), "{w}: {a}");
        }
        assert!(on_this_disk(&json!({ "Driver": "local", "Options": null })) && !on_this_disk(&json!({ "Driver": "local", "Options": { "type": "nfs" } })) && !on_this_disk(&json!({ "Driver": "rbd" })));
    }

    // tests: migrate container
    #[test]
    fn a_setting_the_new_one_lost_is_named_and_what_differs_by_nature_is_not() {
        let old = web();
        let mut new = web();
        new["Config"]["Hostname"] = json!("ffff");
        new["Config"]["Env"] = json!(["B=2", "A=1"]);
        new["HostConfig"]["RestartPolicy"] = json!({ "Name": "no" });
        assert!(lost(&old, &new).is_empty(), "{:?}", lost(&old, &new));
        new["HostConfig"]["Memory"] = json!(0);
        assert_eq!(lost(&old, &new), ["HostConfig.Memory"]);
    }
}
