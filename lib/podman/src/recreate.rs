//! A CONTAINER MADE AGAIN from another image (or with other settings),
//! everything else as it is. Podman keeps the command a container was made
//! with (`Config.CreateCommand`) — the only complete record: `inspect` names
//! no device, no sysctl, no secret variable and no fixed address, and
//! `podman container clone` carries the old image's environment along. The
//! command is read ([`read`]), changed and written again ([`next`]).
//!
//! What the command does not hold is taken from the container as it is now:
//! its limits and restart policy (a `podman update` changes them later), its
//! unnamed volumes (their data goes along), the variables that came from a
//! file or from the caller's environment.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// podman's create/run options that take no value.
const SWITCHES: &[&str] = &[
    "detach", "disable-content-trust", "env-host", "help", "http-proxy", "init", "interactive", "no-healthcheck", "no-hostname", "no-hosts", "oom-kill-disable", "passwd", "privileged", "publish-all", "quiet",
    "read-only", "read-only-tmpfs", "replace", "rm", "rmi", "rootfs", "sig-proxy", "tls-verify", "tty", "unsetenv-all",
];

fn long(short: char) -> Option<&'static str> {
    Some(match short {
        'a' => "attach",
        'c' => "cpu-shares",
        'd' => "detach",
        'e' => "env",
        'h' => "hostname",
        'i' => "interactive",
        'l' => "label",
        'm' => "memory",
        'P' => "publish-all",
        'p' => "publish",
        'q' => "quiet",
        't' => "tty",
        'u' => "user",
        'v' => "volume",
        'w' => "workdir",
        _ => return None,
    })
}

/// How a container was made: the options in order, the image, its command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Made {
    pub opts: Vec<(String, Option<String>)>,
    pub image: String,
    pub command: Vec<String>,
}

/// Read podman's record (`podman [--remote …] run|create|container run …`).
pub fn read(words: &[String]) -> Result<Made, String> {
    let at = words.iter().position(|w| w == "run" || w == "create").ok_or("podman holds no record of how it was made")?;
    let mut it = words[at + 1..].iter().peekable();
    let mut m = Made::default();
    while let Some(w) = it.next() {
        let mut value = |now: Option<&str>| match now {
            Some(v) => Ok(v.to_string()),
            None => it.next().cloned().ok_or_else(|| format!("podman's record ends at {w}")),
        };
        if w == "--" {
            m.image = it.next().cloned().unwrap_or_default();
            break;
        } else if let Some(l) = w.strip_prefix("--") {
            let (name, v) = l.split_once('=').map(|(n, v)| (n, Some(v))).unwrap_or((l, None));
            let name = if name == "net" { "network" } else { name };
            let v = if SWITCHES.contains(&name) { v.map(str::to_string) } else { Some(value(v)?) };
            m.opts.push((name.to_string(), v));
        } else if let Some(cluster) = w.strip_prefix('-').filter(|c| !c.is_empty()) {
            for (i, c) in cluster.char_indices() {
                let name = long(c).ok_or_else(|| format!("podman's record has an option vcft does not know: -{c}"))?;
                if SWITCHES.contains(&name) {
                    m.opts.push((name.into(), None));
                    continue;
                }
                let rest = cluster[i + c.len_utf8()..].trim_start_matches('=');
                m.opts.push((name.into(), Some(value(Some(rest).filter(|r| !r.is_empty()))?)));
                break;
            }
        } else {
            m.image = w.clone();
            break;
        }
    }
    if m.image.is_empty() || m.on("rootfs") {
        return Err("it was made from a directory, not from an image".into());
    }
    m.command = it.cloned().collect();
    Ok(m)
}

impl Made {
    /// is the switch on?
    pub fn on(&self, name: &str) -> bool {
        self.opts.iter().rev().find(|(n, _)| n == name).is_some_and(|(_, v)| v.as_deref() != Some("false"))
    }
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.opts.iter().filter(|(n, _)| n == name).filter_map(|(_, v)| v.as_deref()).collect()
    }
    fn drop(&mut self, names: &[&str]) {
        self.opts.retain(|(n, _)| !names.contains(&n.as_str()));
    }
    fn give(&mut self, name: &str, value: impl Into<String>) {
        self.opts.push((name.into(), Some(value.into())));
    }
}

/// What changes; `None` and empty = as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub image: String,
    pub cpus: String,
    pub memory: String,
    /// these instead of the ones it has
    pub publish: Option<Vec<String>>,
    pub volumes: Option<Vec<String>>,
    pub networks: Option<Vec<String>>,
    pub secrets: Option<Vec<String>>,
    /// `K=V` set, `K-` taken out
    pub env: Vec<String>,
    pub labels: Vec<String>,
    /// podman's own options (restart, health-cmd …), each replaced
    pub options: Vec<(String, String)>,
}

impl Change {
    /// Does it need a new container (a limit and the restart policy change in place)?
    pub fn anew(&self) -> bool {
        let Change { image, publish, volumes, networks, secrets, env, labels, options, .. } = self;
        !image.is_empty() || publish.is_some() || volumes.is_some() || networks.is_some() || secrets.is_some() || !env.is_empty() || !labels.is_empty() || options.iter().any(|(k, _)| k != "restart")
    }
}

/// The next container: podman's words, and the variables that go in a file
/// (they were never typed on a command line and are not put on one now).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Next {
    pub args: Vec<String>,
    pub env_file: Vec<String>,
}

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

fn pairs(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(|e| e.as_str()?.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// The path inside of `--volume` and `--mount` (`a:/b:ro`, `/b`, `type=volume,dst=/b`), and whether its source has a name.
fn inside(opt: &str, value: &str) -> (String, bool) {
    if opt == "volume" {
        let mut p = value.split(':');
        let a = p.next().unwrap_or("");
        return match p.next() {
            Some(b) => (b.into(), true),
            None => (a.into(), false),
        };
    }
    let part = |keys: &[&str]| value.split(',').filter_map(|x| x.split_once('=')).find(|(k, _)| keys.contains(k)).map(|(_, v)| v.to_string());
    (part(&["destination", "dst", "target"]).unwrap_or_default(), part(&["source", "src"]).is_some() || part(&["type"]).as_deref() != Some("volume"))
}

/// What belongs to the one container, not to how it is made.
const OWN: &[&str] = &["name", "replace", "detach", "detach-keys", "attach", "cidfile", "pidfile", "conmon-pidfile", "quiet", "sig-proxy", "pull", "preserve-fd", "preserve-fds"];

/// The words of the container after `made`, named `name`: `now` is its
/// `podman container inspect`, `old_image` the `podman image inspect` of the
/// image it runs.
pub fn next(made: &Made, now: &Value, old_image: &Value, change: &Change, name: &str) -> Next {
    let mut m = made.clone();
    let mut out = Next::default();
    m.drop(OWN);
    // the limits and the restart policy as they are now
    let hc = |k: &str| now.pointer(&format!("/HostConfig/{k}")).and_then(Value::as_i64).unwrap_or(0);
    m.drop(&["cpus", "cpu-quota", "cpu-period", "memory", "memory-swap", "restart"]);
    if !change.cpus.is_empty() {
        m.give("cpus", &change.cpus);
    } else if hc("CpuQuota") > 0 {
        m.give("cpu-period", hc("CpuPeriod").to_string());
        m.give("cpu-quota", hc("CpuQuota").to_string());
    }
    if !change.memory.is_empty() {
        m.give("memory", &change.memory);
    } else if hc("Memory") > 0 {
        m.give("memory", format!("{}b", hc("Memory")));
        if hc("MemorySwap") > 0 {
            m.give("memory-swap", format!("{}b", hc("MemorySwap")));
        }
    }
    let policy = restart_policy(now);
    if !policy.is_empty() && policy != "no" {
        m.give("restart", policy);
    }
    // its pod by name
    if !m.all("pod").is_empty() || !m.all("pod-id-file").is_empty() {
        m.drop(&["pod", "pod-id-file"]);
        m.give("pod", s(now, "/Pod"));
    }
    // the variables: the typed ones as typed, the others by a file
    let env = pairs(now.pointer("/Config/Env"));
    let image_env = pairs(old_image.pointer("/Config/Env"));
    let typed: BTreeSet<String> = m.all("env").iter().filter_map(|e| e.split_once('=')).map(|(k, _)| k.to_string()).collect();
    let untyped = ["env-file", "env-host"].iter().any(|k| m.opts.iter().any(|(n, _)| n == k)) || m.all("env").iter().any(|e| !e.contains('='));
    let gone: BTreeSet<&str> = change.env.iter().map(|e| e.split_once('=').map(|(k, _)| k).unwrap_or_else(|| e.trim_end_matches('-'))).collect();
    m.opts.retain(|(n, v)| n != "env-file" && n != "env-host" && (n != "env" || v.as_deref().and_then(|v| v.split_once('=')).is_some_and(|(k, _)| !gone.contains(k))));
    if untyped {
        for (k, v) in env.iter().filter(|(k, v)| !typed.contains(*k) && !gone.contains(k.as_str()) && image_env.get(*k) != Some(v) && !["HOSTNAME", "container", "HOME", "TERM", "PATH"].contains(&k.as_str())) {
            // a file holds one variable a line
            match v.contains('\n') {
                true => m.give("env", format!("{k}={v}")),
                false => out.env_file.push(format!("{k}={v}")),
            }
        }
    }
    for e in change.env.iter().filter(|e| e.contains('=')) {
        m.give("env", e);
    }
    // the labels
    for l in &change.labels {
        let k = l.split_once('=').map(|(k, _)| k).unwrap_or_else(|| l.trim_end_matches('-'));
        m.opts.retain(|(n, v)| n != "label" || v.as_deref().is_none_or(|v| v.split('=').next() != Some(k)));
        if l.contains('=') {
            m.give("label", l);
        }
    }
    // the volumes: an unnamed one keeps its data, a path typed from a
    // directory of the moment is the path it was
    let mounts: BTreeMap<&str, &Value> = now.get("Mounts").and_then(Value::as_array).into_iter().flatten().map(|x| (s(x, "/Destination"), x)).collect();
    if let Some(v) = &change.volumes {
        m.drop(&["volume", "mount"]);
        for x in v {
            m.give("volume", x);
        }
    }
    let mut covered = BTreeSet::new();
    m.opts.retain_mut(|(n, v)| {
        let (true, Some(x)) = (n == "volume" || n == "mount", v.as_mut()) else { return true };
        let (dst, named) = inside(n, x);
        if !named {
            return false;
        }
        if let (true, Some(mount)) = (n == "volume" && x.starts_with('.'), mounts.get(dst.as_str())) {
            *x = format!("{}{}", s(mount, "/Source"), &x[x.find(':').unwrap_or(0)..]);
        }
        covered.insert(dst);
        true
    });
    for (dst, x) in mounts.iter().filter(|(d, x)| s(x, "/Type") == "volume" && !covered.contains(**d)) {
        let unnamed = s(x, "/Name").len() == 64 && s(x, "/Name").bytes().all(|b| b.is_ascii_hexdigit());
        if unnamed || change.volumes.is_none() {
            m.give("volume", format!("{}:{dst}{}", s(x, "/Name"), if x.get("RW").and_then(Value::as_bool) == Some(false) { ":ro" } else { "" }));
        }
    }
    for (opt, given) in [("publish", &change.publish), ("network", &change.networks), ("secret", &change.secrets)] {
        if let Some(l) = given {
            m.drop(&[opt]);
            for x in l {
                m.give(opt, x);
            }
        }
    }
    for (k, v) in &change.options {
        m.drop(&[k, if k.starts_with("health-") { "no-healthcheck" } else { k }]);
        m.give(k, v);
    }
    out.args = vec!["create".into(), "--name".into(), name.into()];
    for (n, v) in m.opts {
        out.args.push(match v {
            Some(v) => format!("--{n}={v}"),
            None => format!("--{n}"),
        });
    }
    out.args.push(if change.image.is_empty() { m.image } else { change.image.clone() });
    out.args.extend(m.command);
    out
}

/// `no`, `always`, `unless-stopped`, `on-failure:3`
pub fn restart_policy(now: &Value) -> String {
    let n = now.pointer("/HostConfig/RestartPolicy/MaximumRetryCount").and_then(Value::as_u64).unwrap_or(0);
    let p = s(now, "/HostConfig/RestartPolicy/Name");
    if n > 0 {
        format!("{p}:{n}")
    } else {
        p.to_string()
    }
}

/// WHAT THE NEW ONE LOST: every host setting, network and mount the old one
/// has and the new one has not — but for what the change asked for.
pub fn lost(old: &Value, new: &Value, change: &Change) -> Vec<String> {
    // (the ulimits are read from the running process: none before the first start)
    let mut asked: Vec<&str> = vec!["ContainerIDFile", "LogConfig", "Binds", "Annotations", "RestartPolicy", "Cgroup", "CgroupParent", "Ulimits"];
    if !change.cpus.is_empty() {
        asked.extend(["NanoCpus", "CpuQuota", "CpuPeriod"]);
    }
    if !change.memory.is_empty() {
        asked.extend(["Memory", "MemorySwap", "MemoryReservation"]);
    }
    if change.publish.is_some() {
        asked.push("PortBindings");
    }
    if change.networks.is_some() {
        asked.push("NetworkMode");
    }
    if change.volumes.is_some() {
        asked.push("Tmpfs");
    }
    let obj = |v: &Value, p: &str| v.pointer(p).and_then(Value::as_object).cloned().unwrap_or_default();
    let (a, b) = (obj(old, "/HostConfig"), obj(new, "/HostConfig"));
    let mut out: Vec<String> = a.iter().filter(|(k, v)| !asked.contains(&k.as_str()) && b.get(*k) != Some(v)).map(|(k, v)| format!("{k} was {v}, would be {}", b.get(k).unwrap_or(&Value::Null))).collect();
    if change.networks.is_none() {
        let b = obj(new, "/NetworkSettings/Networks");
        out.extend(obj(old, "/NetworkSettings/Networks").keys().filter(|k| !b.contains_key(*k)).map(|k| format!("the network {k}")));
    }
    if change.volumes.is_none() {
        let at = |v: &Value| -> BTreeSet<String> { v.get("Mounts").and_then(Value::as_array).into_iter().flatten().map(|m| format!("{} at {}", if s(m, "/Name").is_empty() { s(m, "/Source") } else { s(m, "/Name") }, s(m, "/Destination"))).collect() };
        let b = at(new);
        out.extend(at(old).into_iter().filter(|m| !b.contains(m)).map(|m| format!("the mount {m}")));
    }
    out
}

/// The words for a person to read: a variable's value is not shown.
pub fn shown(args: &[String], given: &[String]) -> Vec<String> {
    args.iter()
        .map(|a| match a.strip_prefix("--env=").and_then(|e| e.split_once('=').map(|(k, _)| (e, k))) {
            Some((e, k)) if !given.iter().any(|g| g == e) => format!("--env={k}=…"),
            _ => a.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn now() -> Value {
        json!({
            "Pod": "", "Config": { "Env": ["A=1", "FILE=x", "PATH=/bin", "V=1", "HOSTNAME=h"] },
            "HostConfig": { "Memory": 67108864, "CpuQuota": 50000, "CpuPeriod": 100000, "RestartPolicy": { "Name": "on-failure", "MaximumRetryCount": 3 } },
            "Mounts": [
                { "Type": "volume", "Name": "data", "Destination": "/data", "RW": true },
                { "Type": "volume", "Name": "a".repeat(64), "Destination": "/cache", "RW": true },
                { "Type": "bind", "Source": "/srv/app/conf", "Destination": "/conf", "RW": false }
            ]
        })
    }
    fn image() -> Value {
        json!({ "Config": { "Env": ["PATH=/bin", "V=1"] } })
    }

    // tests: update container
    #[test]
    fn podmans_record_is_read_with_every_way_to_type_an_option() {
        let m = read(&v(&["podman", "--remote", "run", "-dit", "-p80:80", "-e", "A=1", "--net", "n1", "--read-only=true", "--rm", "--volume=/x:/y", "alpine", "sleep", "-x"])).unwrap();
        assert_eq!((m.image.as_str(), m.command.clone()), ("alpine", v(&["sleep", "-x"])));
        assert!(m.on("detach") && m.on("interactive") && m.on("tty") && m.on("rm") && m.on("read-only") && !m.on("init"));
        assert_eq!((m.all("publish"), m.all("env"), m.all("network"), m.all("volume")), (vec!["80:80"], vec!["A=1"], vec!["n1"], vec!["/x:/y"]));
        assert!(read(&v(&["podman", "kube", "play", "x"])).is_err() && read(&[]).is_err() && read(&v(&["podman", "run", "--rootfs", "/r"])).is_err());
    }

    // tests: update container, update pod
    #[test]
    fn the_next_container_is_the_same_but_for_what_changes() {
        let m = read(&v(&["podman", "run", "-d", "--name", "web", "-e", "A=1", "--env-file", "/gone", "-v", "data:/data", "-v", "/cache", "-v", "./conf:/conf:ro", "--memory", "1g", "--sysctl", "a=1", "nginx:1", "run"])).unwrap();
        let n = next(&m, &now(), &image(), &Change { image: "nginx:2".into(), env: v(&["B=2"]), ..Change::default() }, "web-next");
        assert_eq!(n.env_file, v(&["FILE=x"]), "the variable of the file; the image's own are the new image's");
        assert_eq!(
            n.args,
            v(&["create", "--name", "web-next", "--env=A=1", "--volume=data:/data", "--volume=/srv/app/conf:/conf:ro", "--sysctl=a=1", "--cpu-period=100000", "--cpu-quota=50000", "--memory=67108864b", "--restart=on-failure:3", "--env=B=2", &format!("--volume={}:/cache", "a".repeat(64)), "nginx:2", "run"])
        );
        assert_eq!(shown(&n.args, &v(&["B=2"]))[3], "--env=A=…", "a value that was there is not shown");
        assert!(shown(&n.args, &v(&["B=2"])).contains(&"--env=B=2".to_string()));
        let c = Change { env: v(&["A-"]), volumes: Some(vec![]), publish: Some(v(&["81:80"])), memory: "2g".into(), ..Change::default() };
        let n = next(&m, &now(), &image(), &c, "web-next");
        assert!(!n.args.iter().any(|a| a.contains("A=1") || a.contains("/data")) && n.args.contains(&"--memory=2g".to_string()) && n.args.contains(&"nginx:1".to_string()));
        assert!(n.args.iter().any(|a| a.ends_with(":/cache")), "the image's own volume keeps its data");
        assert!(c.anew() && !Change { cpus: "1".into(), options: vec![("restart".into(), "no".into())], ..Change::default() }.anew());
    }

    // tests: update container
    #[test]
    fn what_the_new_one_lost_is_named() {
        let (a, mut b) = (now(), now());
        assert!(lost(&a, &b, &Change::default()).is_empty());
        b["HostConfig"]["Memory"] = json!(1);
        b["Mounts"] = json!([]);
        assert_eq!(lost(&a, &b, &Change::default()).len(), 4);
        assert!(lost(&a, &b, &Change { memory: "1g".into(), volumes: Some(vec![]), ..Change::default() }).is_empty());
    }
}
