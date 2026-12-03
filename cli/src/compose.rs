//! A COMPOSE FILE, READ — its services as the engine's own create words, its
//! networks, volumes and secrets. vcft reads it itself: no compose program is
//! asked. What vcft does not carry over is refused by its name, so nothing
//! of a definition is lost silently (`x-…` and `version` say nothing to an
//! engine). Variables come from the `.env` beside the file, never from the
//! caller's own environment.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_yaml::Value;
use vcft_podman::{plan, uri};

type R<T> = Result<T, String>;

/// A network, a volume: its name on the engine and how it is made when it is
/// not there (empty = it must be there: external).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Object {
    pub name: String,
    pub create: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub container: String,
    pub image: String,
    /// missing · always · never
    pub pull: String,
    /// `podman create`'s options, without the name and the variables
    pub options: Vec<String>,
    pub command: Vec<String>,
    pub env: Vec<String>,
    /// the services it waits for: (its name, started · healthy · done)
    pub after: Vec<(String, String)>,
    pub restart: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Compose {
    pub networks: Vec<Object>,
    pub volumes: Vec<Object>,
    /// (the engine's secret, the file it is made from)
    pub secrets: Vec<(String, String)>,
    /// in the order they start
    pub services: Vec<Service>,
}

// ── variables ──────────────────────────────────────────────────────────

/// The `K=V` lines of an env file.
pub fn env_file(t: &str) -> Vec<(String, String)> {
    t.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("export ").unwrap_or(l).split_once('='))
        .map(|(k, v)| {
            let v = v.trim();
            let q = v.chars().next().filter(|c| matches!(c, '"' | '\''));
            let v = match q.and_then(|q| v[1..].split_once(q)) {
                Some((inner, _)) => inner,
                None => v.split(" #").next().unwrap_or(v).trim_end(),
            };
            (k.trim().to_string(), v.to_string())
        })
        .collect()
}

/// `$V`, `${V}`, `${V:-d}`, `${V-d}`, `${V:?why}`, `${V:+x}`, `$$`.
fn interpolate(s: &str, vars: &BTreeMap<String, String>) -> R<String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(r) = rest.strip_prefix('$') {
            out.push('$');
            rest = r;
            continue;
        }
        let name_len = |t: &str| t.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(t.len());
        let (name, op, arg);
        if let Some(r) = rest.strip_prefix('{') {
            // the matching brace: a default may hold a variable itself
            let mut depth = 1;
            let end = r.char_indices().find(|(_, c)| { depth += i32::from(*c == '{') - i32::from(*c == '}'); depth == 0 }).map(|(i, _)| i).ok_or_else(|| format!("{s}: a ${{ without its }}"))?;
            let body = &r[..end];
            let n = name_len(body);
            let tail = &body[n..];
            op = [":-", ":?", ":+", "-", "?", "+"].into_iter().find(|o| tail.starts_with(o)).unwrap_or("");
            if op.is_empty() && !tail.is_empty() {
                return Err(format!("{s}: ${{{body}}} is no form of a variable"));
            }
            (name, arg) = (&body[..n], &tail[op.len()..]);
            rest = &r[end + 1..];
        } else {
            let n = name_len(rest);
            (name, op, arg) = (&rest[..n], "", "");
            rest = &rest[n..];
        }
        if name.is_empty() {
            return Err(format!("{s}: a $ without a variable ($$ is a $)"));
        }
        let v = vars.get(name).filter(|v| !op.starts_with(':') || !v.is_empty());
        match (v, op.trim_start_matches(':')) {
            (Some(_), "+") => out.push_str(&interpolate(arg, vars)?),
            (Some(v), _) => out.push_str(v),
            (None, "-") => out.push_str(&interpolate(arg, vars)?),
            (None, "+") => {}
            (None, _) => return Err(format!("the variable {name} is not set{} — set it in the .env beside the file", if arg.is_empty() { String::new() } else { format!(" ({arg})") })),
        }
    }
    out.push_str(rest);
    Ok(out)
}

fn all(v: Value, vars: &BTreeMap<String, String>) -> R<Value> {
    Ok(match v {
        Value::String(s) if s.contains('$') => {
            let t = interpolate(&s, vars)?;
            // a number or a switch given by a variable is one
            match serde_yaml::from_str::<Value>(&t) {
                Ok(n @ (Value::Bool(_) | Value::Number(_))) => n,
                _ => Value::String(t),
            }
        }
        Value::Sequence(l) => Value::Sequence(l.into_iter().map(|x| all(x, vars)).collect::<R<_>>()?),
        Value::Mapping(m) => Value::Mapping(m.into_iter().map(|(k, x)| all(x, vars).map(|x| (k, x))).collect::<R<_>>()?),
        v => v,
    })
}

// ── the values ─────────────────────────────────────────────────────────

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn one(v: &Value, at: &str) -> R<String> {
    text(v).ok_or_else(|| format!("{at} takes one value"))
}

/// The entries of a map; a key that is not carried over is refused.
fn entries<'a>(v: &'a Value, at: &str, known: Option<&[&str]>) -> R<Vec<(String, &'a Value)>> {
    let m = match v {
        Value::Null => return Ok(vec![]),
        Value::Mapping(m) => m,
        _ => return Err(format!("{at} is no map")),
    };
    m.iter()
        .map(|(k, x)| (text(k).unwrap_or_default(), x))
        .filter(|(k, _)| known.is_none() || !k.starts_with("x-"))
        .map(|(k, x)| match known {
            Some(l) if !l.contains(&k.as_str()) => Err(format!("{at}.{k} is not carried over")),
            _ => Ok((k, x)),
        })
        .collect()
}

/// A value or a list of values.
fn list(v: &Value, at: &str) -> R<Vec<String>> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Sequence(l) => l.iter().map(|x| one(x, at)).collect(),
        x => Ok(vec![one(x, at)?]),
    }
}

/// `K=V` pairs, given as a list or as a map.
fn pairs(v: &Value, at: &str) -> R<Vec<(String, Option<String>)>> {
    match v {
        Value::Mapping(_) => Ok(entries(v, at, None)?.into_iter().map(|(k, x)| (k, text(x))).collect()),
        _ => Ok(list(v, at)?.into_iter().map(|e| e.split_once('=').map(|(k, v)| (k.to_string(), Some(v.to_string()))).unwrap_or((e, None))).collect()),
    }
}

/// A command: a list as it is, a string as a shell would split it.
fn words(v: &Value, at: &str) -> R<Vec<String>> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Sequence(_) => list(v, at),
        x => plan::words(&one(x, at)?),
    }
}

fn json(l: &[String]) -> String {
    serde_json::to_string(l).unwrap_or_default()
}

/// A number with its unit as podman takes it (`512M`, `1gb`, `1048576`).
fn size(v: &Value, at: &str) -> R<String> {
    let t = one(v, at)?.to_ascii_lowercase();
    let t = t.trim_end_matches("ib").trim_end_matches('b');
    if t.trim_end_matches(['k', 'm', 'g', 't']).parse::<f64>().is_err() {
        return Err(format!("{at}: {t} is no size"));
    }
    Ok(if t.chars().all(|c| c.is_ascii_digit()) { format!("{t}b") } else { t.to_string() })
}

fn path(dir: &Path, p: &str) -> String {
    if p.starts_with('/') {
        return p.to_string();
    }
    let mut out = dir.to_path_buf();
    for c in Path::new(p).components() {
        match c {
            std::path::Component::ParentDir => { out.pop(); }
            std::path::Component::Normal(n) => out.push(n),
            _ => {}
        }
    }
    out.display().to_string()
}

// ── the file ───────────────────────────────────────────────────────────

struct Ctx<'a> {
    stack: &'a str,
    dir: &'a Path,
    /// its word in the file → its name on the engine
    networks: BTreeMap<String, String>,
    volumes: BTreeMap<String, String>,
    secrets: BTreeMap<String, String>,
}

/// The stack's name a file says itself (`name:`).
pub fn named(t: &str) -> Option<String> {
    serde_yaml::from_str::<Value>(t).ok()?.get("name").and_then(text)
}

pub fn read(t: &str, dotenv: &str, stack: &str, dir: &Path) -> R<Compose> {
    let mut v: Value = serde_yaml::from_str(t).map_err(|e| e.to_string())?;
    v.apply_merge().map_err(|e| e.to_string())?;
    let mut vars: BTreeMap<String, String> = env_file(dotenv).into_iter().collect();
    vars.entry("COMPOSE_PROJECT_NAME".into()).or_insert_with(|| stack.to_string());
    let v = all(v, &vars)?;
    entries(&v, "the file", Some(&["version", "name", "services", "networks", "volumes", "secrets"]))?;
    let mut out = Compose::default();
    let labels = format!("--label=com.docker.compose.project={stack}");
    let mut c = Ctx { stack, dir, networks: BTreeMap::new(), volumes: BTreeMap::new(), secrets: BTreeMap::new() };

    let external = |x: &Value| x.get("external").and_then(Value::as_bool).unwrap_or(false);
    let object = |x: &Value, k: &str| x.get("name").and_then(text).unwrap_or_else(|| if external(x) { k.to_string() } else { format!("{stack}_{k}") });
    let options = |x: &Value, at: &str, create: &mut Vec<String>| -> R<()> {
        for (k, o) in entries(x, at, None)? {
            match k.as_str() {
                "name" | "external" => {}
                "driver" => create.push(format!("--driver={}", one(o, at)?)),
                "driver_opts" => create.extend(pairs(o, at)?.into_iter().map(|(k, v)| format!("--opt={k}={}", v.unwrap_or_default()))),
                "labels" => create.extend(pairs(o, at)?.into_iter().map(|(k, v)| format!("--label={k}={}", v.unwrap_or_default()))),
                "internal" if at.starts_with("networks") => create.extend(o.as_bool().unwrap_or(false).then(|| "--internal".to_string())),
                "enable_ipv6" if at.starts_with("networks") => create.extend(o.as_bool().unwrap_or(false).then(|| "--ipv6".to_string())),
                "ipam" if at.starts_with("networks") => {
                    for (k, o) in entries(o, &format!("{at}.ipam"), Some(&["driver", "config"]))? {
                        if k == "config" {
                            for s in o.as_sequence().into_iter().flatten() {
                                for (k, o) in entries(s, &format!("{at}.ipam.config"), Some(&["subnet", "gateway", "ip_range"]))? {
                                    create.push(format!("--{}={}", k.replace('_', "-"), one(o, at)?));
                                }
                            }
                        }
                    }
                }
                _ => return Err(format!("{at}.{k} is not carried over")),
            }
        }
        Ok(())
    };
    for (k, x) in entries(&v["networks"], "networks", None)? {
        let name = object(x, &k);
        let mut create = vec!["network".into(), "create".into(), labels.clone()];
        options(x, &format!("networks.{k}"), &mut create)?;
        create.push(name.clone());
        out.networks.push(Object { name: name.clone(), create: if external(x) { vec![] } else { create } });
        c.networks.insert(k, name);
    }
    if !c.networks.contains_key("default") {
        let name = format!("{stack}_default");
        out.networks.push(Object { name: name.clone(), create: vec!["network".into(), "create".into(), labels.clone(), name.clone()] });
        c.networks.insert("default".into(), name);
    }
    for (k, x) in entries(&v["volumes"], "volumes", None)? {
        let name = object(x, &k);
        let mut create = vec!["volume".into(), "create".into(), labels.clone()];
        options(x, &format!("volumes.{k}"), &mut create)?;
        create.push(name.clone());
        out.volumes.push(Object { name: name.clone(), create: if external(x) { vec![] } else { create } });
        c.volumes.insert(k, name);
    }
    for (k, x) in entries(&v["secrets"], "secrets", None)? {
        entries(x, &format!("secrets.{k}"), Some(&["file", "external", "name"]))?;
        let name = object(x, &k);
        if let Some(f) = x.get("file").and_then(text) {
            out.secrets.push((name.clone(), path(dir, &f)));
        } else if !external(x) {
            return Err(format!("secrets.{k} names no file and is not external"));
        }
        c.secrets.insert(k, name);
    }

    let mut left = Vec::new();
    for (k, x) in entries(&v["services"], "services", None)? {
        left.push(service(&c, &k, x)?);
    }
    if left.is_empty() {
        return Err("it has no services".into());
    }
    // what a service waits for starts before it
    while !left.is_empty() {
        let names: Vec<String> = left.iter().map(|s| s.name.clone()).collect();
        let Some(i) = left.iter().position(|s| s.after.iter().all(|(a, _)| !names.contains(a))) else {
            return Err(format!("the services {} wait for each other", names.join(", ")));
        };
        let s = left.remove(i);
        if let Some((a, _)) = s.after.iter().find(|(a, _)| !out.services.iter().any(|o| o.name == *a)) {
            return Err(format!("{} waits for {a}, which the file does not have", s.name));
        }
        out.services.push(s);
    }
    // the default network only where a service is on it
    let used = out.services.iter().any(|s| s.options.iter().any(|o| o.starts_with(&format!("--network={}:", c.networks["default"]))));
    out.networks.retain(|n| used || n.name != c.networks["default"]);
    Ok(out)
}

/// A service's mount, from its short or its long form.
fn mount(c: &Ctx, v: &Value, at: &str) -> R<String> {
    let source = |s: &str| -> R<String> {
        if s.starts_with('.') || s.starts_with('/') {
            Ok(path(c.dir, s))
        } else if s.starts_with('~') {
            Err(format!("{at}: {s} is not carried over — name the directory"))
        } else {
            c.volumes.get(s).cloned().ok_or_else(|| format!("{at}: the volume {s} is not in the file's volumes"))
        }
    };
    if let Some(t) = text(v) {
        return Ok(match t.split_once(':') {
            None => format!("--volume={t}"),
            Some((s, rest)) => format!("--volume={}:{rest}", source(s)?),
        });
    }
    let m = entries(v, at, Some(&["type", "source", "target", "read_only", "volume", "bind", "tmpfs"]))?;
    let get = |k: &str| m.iter().find(|(n, _)| n == k).and_then(|(_, x)| text(x)).unwrap_or_default();
    for (k, x) in m.iter().filter(|(_, x)| x.is_mapping()) {
        entries(x, &format!("{at}.{k}"), Some(if k == "bind" { &["create_host_path"] } else { &[] }))?;
    }
    let ro = if get("read_only") == "true" { ":ro" } else { "" };
    match get("type").as_str() {
        "tmpfs" => Ok(format!("--tmpfs={}", get("target"))),
        "volume" | "bind" if get("source").is_empty() => Ok(format!("--volume={}", get("target"))),
        "volume" | "bind" => Ok(format!("--volume={}:{}{ro}", source(&get("source"))?, get("target"))),
        t => Err(format!("{at}: the type {t} is not carried over")),
    }
}

fn port(v: &Value, at: &str) -> R<String> {
    if let Some(t) = text(v) {
        return Ok(format!("--publish={t}"));
    }
    let m = entries(v, at, Some(&["target", "published", "protocol", "host_ip", "mode", "name", "app_protocol"]))?;
    let get = |k: &str| m.iter().find(|(n, _)| n == k).and_then(|(_, x)| text(x)).unwrap_or_default();
    let host = if get("host_ip").is_empty() { String::new() } else { format!("{}:", get("host_ip")) };
    let published = if get("published").is_empty() && host.is_empty() { String::new() } else { format!("{}:", get("published")) };
    let proto = if get("protocol").is_empty() { String::new() } else { format!("/{}", get("protocol")) };
    Ok(format!("--publish={host}{published}{}{proto}", get("target")))
}

fn health(v: &Value, at: &str) -> R<Vec<String>> {
    let mut o = Vec::new();
    for (k, x) in entries(v, at, Some(&["test", "interval", "timeout", "retries", "start_period", "disable"]))? {
        match k.as_str() {
            "disable" => {
                if x.as_bool().unwrap_or(false) {
                    return Ok(vec!["--health-cmd=none".into()]);
                }
            }
            "test" if x.is_sequence() => {
                let l = list(x, at)?;
                match l.first().map(String::as_str) {
                    Some("NONE") => return Ok(vec!["--health-cmd=none".into()]),
                    Some("CMD-SHELL") => o.push(format!("--health-cmd={}", l[1..].join(" "))),
                    Some("CMD") => o.push(format!("--health-cmd={}", json(&l))),
                    _ => return Err(format!("{at}.test starts with CMD, CMD-SHELL or NONE")),
                }
            }
            "test" => o.push(format!("--health-cmd={}", one(x, at)?)),
            k => o.push(format!("--health-{}={}", k.replace('_', "-"), one(x, at)?)),
        }
    }
    Ok(o)
}

fn service(c: &Ctx, name: &str, v: &Value) -> R<Service> {
    let at = |k: &str| format!("services.{name}.{k}");
    let mut s = Service { name: name.into(), container: format!("{}-{name}-1", c.stack), pull: "missing".into(), ..Default::default() };
    let o = &mut s.options;
    o.extend([format!("--label=com.docker.compose.project={}", c.stack), format!("--label=com.docker.compose.service={name}")]);
    let (mut env, mut networks, mut mode) = (BTreeMap::<String, String>::new(), Vec::<String>::new(), String::new());
    // its own variables win over those of its files
    for f in match &v["env_file"] { Value::Sequence(l) => l.iter().collect(), Value::Null => vec![], x => vec![x] } {
        let (p, must) = match f {
            Value::Mapping(_) => {
                entries(f, &at("env_file"), Some(&["path", "required"]))?;
                (f.get("path").and_then(text).unwrap_or_default(), f.get("required").and_then(Value::as_bool).unwrap_or(true))
            }
            f => (one(f, &at("env_file"))?, true),
        };
        let p = path(c.dir, &p);
        match std::fs::read_to_string(&p) {
            Ok(t) => env.extend(env_file(&t)),
            Err(e) if must => return Err(format!("{}: {p}: {e}", at("env_file"))),
            Err(_) => {}
        }
    }
    for (k, x) in entries(v, &format!("services.{name}"), None)? {
        let a = at(&k);
        let mut push = |flag: &str, v: String| o.push(format!("--{flag}={v}"));
        match k.as_str() {
            k if k.starts_with("x-") => {}
            "env_file" => {}
            "image" => s.image = one(x, &a)?,
            "container_name" => s.container = one(x, &a)?,
            "pull_policy" => s.pull = match one(x, &a)?.as_str() { "always" => "always", "never" => "never", "missing" | "if_not_present" => "missing", p => return Err(format!("{a}: {p} is not carried over")) }.into(),
            "command" => s.command = words(x, &a)?,
            "entrypoint" => push("entrypoint", json(&words(x, &a)?)),
            "environment" => {
                for (k, v) in pairs(x, &a)? {
                    env.insert(k.clone(), v.ok_or_else(|| format!("{a}.{k} has no value — the caller's environment is not read"))?);
                }
            }
            "labels" => for (k, v) in pairs(x, &a)? { push("label", format!("{k}={}", v.unwrap_or_default())) },
            "annotations" => for (k, v) in pairs(x, &a)? { push("annotation", format!("{k}={}", v.unwrap_or_default())) },
            "sysctls" => for (k, v) in pairs(x, &a)? { push("sysctl", format!("{k}={}", v.unwrap_or_default())) },
            "ports" => for p in x.as_sequence().into_iter().flatten() { o.push(port(p, &a)?) },
            "expose" => for p in list(x, &a)? { push("expose", p) },
            "volumes" => for m in x.as_sequence().into_iter().flatten() { o.push(mount(c, m, &a)?) },
            "tmpfs" => for m in list(x, &a)? { push("tmpfs", m) },
            "network_mode" => mode = one(x, &a)?,
            "networks" => {
                let l: Vec<(String, &Value)> = if x.is_sequence() { list(x, &a)?.into_iter().map(|n| (n, &Value::Null)).collect() } else { entries(x, &a, None)? };
                for (n, how) in l {
                    let on = c.networks.get(&n).ok_or_else(|| format!("{a}: the network {n} is not in the file's networks"))?;
                    let mut t = format!("{on}:alias={name}");
                    for (k, y) in entries(how, &format!("{a}.{n}"), Some(&["aliases", "ipv4_address", "ipv6_address", "mac_address"]))? {
                        match k.as_str() {
                            "aliases" => for al in list(y, &a)? { t.push_str(&format!(",alias={al}")) },
                            "mac_address" => t.push_str(&format!(",mac={}", one(y, &a)?)),
                            k => t.push_str(&format!(",{}={}", if k == "ipv4_address" { "ip" } else { "ip6" }, one(y, &a)?)),
                        }
                    }
                    networks.push(t);
                }
            }
            "secrets" => {
                for e in x.as_sequence().into_iter().flatten() {
                    let (src, more) = match e {
                        Value::Mapping(_) => {
                            let m = entries(e, &a, Some(&["source", "target", "uid", "gid", "mode"]))?;
                            let src = e.get("source").and_then(text).unwrap_or_default();
                            let target = e.get("target").and_then(text).unwrap_or_else(|| src.clone());
                            let mut t = format!(",target={target}");
                            for (k, y) in m.iter().filter(|(k, _)| !matches!(k.as_str(), "source" | "target")) {
                                let val = if k == "mode" { y.as_u64().map(|n| format!("0{n:o}")).or(text(y)).unwrap_or_default() } else { one(y, &a)? };
                                t.push_str(&format!(",{k}={val}"));
                            }
                            (src, t)
                        }
                        e => { let n = one(e, &a)?; (n.clone(), format!(",target={n}")) }
                    };
                    let on = c.secrets.get(&src).ok_or_else(|| format!("{a}: the secret {src} is not in the file's secrets"))?;
                    push("secret", format!("{on}{more}"));
                }
            }
            "depends_on" => {
                if x.is_sequence() {
                    s.after = list(x, &a)?.into_iter().map(|n| (n, "started".into())).collect();
                } else {
                    for (n, how) in entries(x, &a, None)? {
                        entries(how, &format!("{a}.{n}"), Some(&["condition", "restart", "required"]))?;
                        let cond = match how.get("condition").and_then(text).as_deref() {
                            None | Some("service_started") => "started",
                            Some("service_healthy") => "healthy",
                            Some("service_completed_successfully") => "done",
                            Some(o) => return Err(format!("{a}.{n}: {o} is no condition")),
                        };
                        s.after.push((n, cond.into()));
                    }
                }
            }
            "restart" => s.restart = one(x, &a)?,
            "healthcheck" => o.extend(health(x, &a)?),
            "mem_limit" => push("memory", size(x, &a)?),
            "mem_reservation" => push("memory-reservation", size(x, &a)?),
            "memswap_limit" => push("memory-swap", size(x, &a)?),
            "shm_size" => push("shm-size", size(x, &a)?),
            "deploy" => {
                for (k, y) in entries(x, &a, Some(&["replicas", "resources", "restart_policy"]))? {
                    match k.as_str() {
                        "replicas" if y.as_u64() != Some(1) => return Err(format!("{a}.replicas: one container a service")),
                        "restart_policy" => return Err(format!("{a}.restart_policy is not carried over — `restart` is")),
                        "resources" => {
                            for (k, l) in entries(y, &a, Some(&["limits", "reservations"]))? {
                                for (what, z) in entries(l, &a, Some(if k == "limits" { &["cpus", "memory", "pids"] } else { &["memory"] }))? {
                                    match (k.as_str(), what.as_str()) {
                                        ("reservations", _) => push("memory-reservation", size(z, &a)?),
                                        (_, "memory") => push("memory", size(z, &a)?),
                                        (_, "pids") => push("pids-limit", one(z, &a)?),
                                        _ => push("cpus", one(z, &a)?),
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "ulimits" => {
                for (k, y) in entries(x, &a, None)? {
                    let l = match y {
                        Value::Mapping(_) => {
                            entries(y, &a, Some(&["soft", "hard"]))?;
                            format!("{}:{}", y.get("soft").and_then(text).unwrap_or_default(), y.get("hard").and_then(text).unwrap_or_default())
                        }
                        y => one(y, &a)?,
                    };
                    push("ulimit", format!("{k}={l}"));
                }
            }
            "logging" => {
                for (k, y) in entries(x, &a, Some(&["driver", "options"]))? {
                    if k == "driver" {
                        push("log-driver", one(y, &a)?);
                    } else {
                        for (k, v) in pairs(y, &a)? { push("log-opt", format!("{k}={}", v.unwrap_or_default())) }
                    }
                }
            }
            "extra_hosts" => {
                let l = if x.is_mapping() { pairs(x, &a)?.into_iter().map(|(k, v)| format!("{k}:{}", v.unwrap_or_default())).collect() } else { list(x, &a)? };
                for h in l { push("add-host", h.replacen('=', ":", 1)) }
            }
            // one value, the same word or the engine's
            "user" | "hostname" | "pid" | "ipc" | "cpus" | "platform" | "runtime" | "cpu_shares" | "cpuset" | "pids_limit" | "oom_score_adj" | "stop_signal" | "cgroup_parent" => {
                push(match k.as_str() { "cpuset" => "cpuset-cpus".into(), k => k.replace('_', "-") }.as_str(), one(x, &a)?);
            }
            "working_dir" => push("workdir", one(x, &a)?),
            "userns_mode" => push("userns", one(x, &a)?),
            "stop_grace_period" => {
                let t = one(x, &a)?;
                let n = fndn_prim::value::Duration::parse(&t).map_err(|_| format!("{a}: {t} is no time"))?;
                push("stop-timeout", n.as_secs().to_string());
            }
            "privileged" | "init" | "read_only" => if x.as_bool().unwrap_or(false) { push(&k.replace('_', "-"), "true".into()) },
            "tty" | "stdin_open" => if x.as_bool().unwrap_or(false) { push(if k == "tty" { "tty" } else { "interactive" }, "true".into()) },
            "cap_add" | "cap_drop" | "dns" | "dns_search" | "dns_opt" | "group_add" | "security_opt" => for e in list(x, &a)? { push(&k.replace('_', "-"), e) },
            "devices" => for e in list(x, &a)? { push("device", e) },
            "build" => return Err(format!("{a}: build the image first (`aoex vcft build image`) and name it with image:")),
            _ => return Err(format!("{a} is not carried over")),
        }
    }
    if !uri::is_reference(&s.image) {
        return Err(format!("services.{name} names no image"));
    }
    if !uri::is_name(&s.container) {
        return Err(format!("services.{name}: {} is no container's name", s.container));
    }
    if mode.is_empty() {
        if networks.is_empty() {
            networks.push(format!("{}:alias={name}", c.networks["default"]));
        }
        s.options.extend(networks.into_iter().map(|n| format!("--network={n}")));
    } else if let Some(of) = mode.strip_prefix("service:") {
        s.options.push(format!("--network=container:{}-{of}-1", c.stack));
        if !s.after.iter().any(|(a, _)| a == of) {
            s.after.push((of.to_string(), "started".into()));
        }
    } else {
        s.options.push(format!("--network={mode}"));
    }
    if !s.restart.is_empty() {
        s.options.push(format!("--restart={}", s.restart));
    }
    s.env = env.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(t: &str) -> R<Compose> {
        read(t, "TAG=1.28-alpine\nPORT=\nQUOTED=\"a b\" # c\n", "shop", Path::new("/srv/shop"))
    }

    // tests: apply stack
    #[test]
    fn a_file_is_read_whole() {
        let c = r(r#"
x-all: &all {restart: unless-stopped, labels: {team: web}}
services:
  web:
    <<: *all
    image: docker.io/library/nginx:${TAG}
    ports: ["127.0.0.1:${PORT:-8080}:80", {target: 443, published: 8443, protocol: tcp}]
    volumes: ["./html:/usr/share/nginx/html:ro", "data:/data", "/cache", {type: volume, source: data, target: /d2, read_only: true}]
    environment: {A: "${QUOTED}", B: "$$x"}
    command: nginx -g "daemon off;"
    depends_on: {db: {condition: service_healthy}}
    deploy: {resources: {limits: {memory: 64M, cpus: 0.5}}}
    secrets: [key]
  db:
    image: docker.io/library/postgres:17
    healthcheck: {test: [CMD, pg_isready], interval: 5s}
    networks: {back: {aliases: [pg], ipv4_address: 10.9.0.5}}
networks: {back: {internal: true, ipam: {config: [{subnet: 10.9.0.0/24}]}}}
volumes: {data: {}}
secrets: {key: {file: ./key.txt}}
"#).unwrap();
        assert_eq!(c.services.iter().map(|s| s.container.as_str()).collect::<Vec<_>>(), ["shop-db-1", "shop-web-1"]);
        let w = &c.services[1];
        assert_eq!((w.image.as_str(), w.env.join(",").as_str()), ("docker.io/library/nginx:1.28-alpine", "A=a b,B=$x"));
        assert_eq!(w.command, ["nginx", "-g", "daemon off;"]);
        for o in ["--publish=127.0.0.1:8080:80", "--publish=8443:443/tcp", "--volume=/srv/shop/html:/usr/share/nginx/html:ro", "--volume=shop_data:/data", "--volume=/cache", "--volume=shop_data:/d2:ro", "--memory=64m", "--cpus=0.5", "--secret=shop_key,target=key", "--network=shop_default:alias=web", "--restart=unless-stopped", "--label=team=web"] {
            assert!(w.options.iter().any(|x| x == o), "{o}: {:?}", w.options);
        }
        assert!(c.services[0].options.contains(&"--network=shop_back:alias=db,alias=pg,ip=10.9.0.5".to_string()));
        assert!(c.services[0].options.contains(&r#"--health-cmd=["CMD","pg_isready"]"#.to_string()));
        assert_eq!(c.secrets, [("shop_key".to_string(), "/srv/shop/key.txt".to_string())]);
        assert!(c.networks.iter().any(|n| n.create.contains(&"--subnet=10.9.0.0/24".to_string())));
    }

    #[test]
    fn what_is_not_carried_over_is_refused_by_name() {
        for (t, why) in [
            ("services: {a: {image: x, gpus: all}}", "services.a.gpus is not carried over"),
            ("services: {a: {build: .}}", "build the image first"),
            ("services: {a: {image: 'x:${NONE}'}}", "the variable NONE is not set"),
            ("services: {a: {image: x, environment: [HOME]}}", "has no value"),
            ("services: {a: {image: x, depends_on: [b]}, b: {image: x, depends_on: [a]}}", "wait for each other"),
            ("services: {a: {image: x, depends_on: [b]}}", "waits for b"),
            ("services: {a: {image: x, volumes: ['v:/v']}}", "the volume v is not in the file's volumes"),
            ("configs: {}", "the file.configs is not carried over"),
            ("services: {}", "no services"),
        ] {
            let e = r(t).unwrap_err();
            assert!(e.contains(why), "{t}: {e}");
        }
    }
}
