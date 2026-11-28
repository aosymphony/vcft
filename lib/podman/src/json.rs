//! What podman answers, read: `ps`, `container inspect`, `images`, `image
//! inspect`, `volume ls|inspect`, `network ls|inspect`, `pod ps|inspect`,
//! `stats`, `top`, `info`, `version` — each `--format json`. Read from the
//! JSON as values, so a field a version of podman leaves out is empty, never
//! a failure.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|t| t.parse().ok()))).unwrap_or(0)
}

fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|t| t.parse().ok()))).unwrap_or(0)
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        Some(Value::String(x)) if !x.is_empty() => vec![x.clone()],
        _ => Vec::new(),
    }
}

fn map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string()))).collect())
        .unwrap_or_default()
}

fn array(text: &str) -> Result<Vec<Value>, String> {
    let t = text.trim();
    if t.is_empty() || t == "null" {
        return Ok(Vec::new());
    }
    match serde_json::from_str::<Value>(t).map_err(|e| format!("podman's answer is not JSON: {e}"))? {
        Value::Array(a) => Ok(a),
        Value::Null => Ok(Vec::new()),
        other => Ok(vec![other]),
    }
}

fn first(text: &str) -> Result<Value, String> {
    array(text)?.into_iter().next().ok_or_else(|| "podman's answer was empty".to_string())
}

/// RFC 3339 of seconds since the epoch, in UTC; empty for podman's
/// "never" (a negative time).
pub fn time_of(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    fndn_prim::time::rfc3339(secs)
}

/// A port as typed: `0.0.0.0:8080->80/tcp`.
fn ports_of(v: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(a)) = v else { return Vec::new() };
    a.iter()
        .map(|p| {
            let host_ip = s(p, "host_ip");
            let hp = u(p, "host_port");
            let cp = u(p, "container_port");
            let range = u(p, "range").max(1);
            let proto = s(p, "protocol");
            let span = |x: u64| if range > 1 { format!("{x}-{}", x + range - 1) } else { x.to_string() };
            let ip = if host_ip.is_empty() { "0.0.0.0".to_string() } else { host_ip };
            format!("{ip}:{}->{}/{}", span(hp), span(cp), if proto.is_empty() { "tcp".into() } else { proto })
        })
        .collect()
}

// ── containers ─────────────────────────────────────────────────────────

/// One row of `podman ps -a`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    /// created · running · paused · exited · stopped · …
    pub state: String,
    pub status: String,
    pub created: String,
    pub started: String,
    /// seconds since the epoch it started (0 = never)
    pub started_at: i64,
    pub exit_code: i64,
    pub command: String,
    pub ports: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub pod: String,
    pub pod_name: String,
    pub networks: Vec<String>,
    pub mounts: Vec<String>,
    /// a pod's infra container (podman's own)
    pub infra: bool,
}

pub fn containers(text: &str) -> Result<Vec<Container>, String> {
    Ok(array(text)?
        .iter()
        .map(|c| Container {
            id: s(c, "Id"),
            name: strings(c.get("Names")).into_iter().next().unwrap_or_default(),
            image: s(c, "Image"),
            image_id: s(c, "ImageID"),
            state: s(c, "State"),
            status: s(c, "Status"),
            created: time_of(i(c, "Created")),
            started: time_of(i(c, "StartedAt")),
            started_at: i(c, "StartedAt").max(0),
            exit_code: i(c, "ExitCode"),
            command: strings(c.get("Command")).join(" "),
            ports: ports_of(c.get("Ports")),
            labels: map(c.get("Labels")),
            pod: s(c, "Pod"),
            pod_name: s(c, "PodName"),
            networks: strings(c.get("Networks")),
            mounts: strings(c.get("Mounts")),
            infra: b(c, "IsInfra"),
        })
        .collect())
}

/// One container as `podman container inspect` has it.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Detail {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub image_digest: String,
    pub state: String,
    pub running: bool,
    pub paused: bool,
    pub exit_code: i64,
    pub error: String,
    pub oom_killed: bool,
    pub started: String,
    pub finished: String,
    pub created: String,
    pub health: String,
    pub command: Vec<String>,
    pub entrypoint: Vec<String>,
    pub tty: bool,
    pub env_names: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub memory_bytes: u64,
    pub nano_cpus: u64,
    pub cpu_quota: i64,
    pub cpu_period: u64,
    pub ports: Vec<String>,
    pub mounts: Vec<Value>,
    pub networks: Vec<String>,
    pub ip_addresses: Vec<String>,
    pub pod: String,
    pub restart_count: i64,
    pub runtime: String,
    pub hostname: String,
    pub checkpointed: String,
}

/// The time podman writes for "never".
fn when(t: &str) -> String {
    if t.starts_with("0001-01-01") {
        String::new()
    } else {
        t.to_string()
    }
}

pub fn detail(text: &str) -> Result<Detail, String> {
    Ok(detail_of(&first(text)?))
}

/// Every container of one `podman container inspect <id>…` (the list's
/// limits are read so: one call for an engine's containers).
pub fn details(text: &str) -> Result<Vec<Detail>, String> {
    Ok(array(text)?.iter().map(detail_of).collect())
}

fn detail_of(c: &Value) -> Detail {
    let c = c.clone();
    let st = c.get("State").cloned().unwrap_or(Value::Null);
    let cfg = c.get("Config").cloned().unwrap_or(Value::Null);
    let hc = c.get("HostConfig").cloned().unwrap_or(Value::Null);
    let ns = c.get("NetworkSettings").cloned().unwrap_or(Value::Null);
    let mut ports = Vec::new();
    if let Some(Value::Object(pb)) = hc.get("PortBindings") {
        for (k, binds) in pb {
            for bnd in binds.as_array().cloned().unwrap_or_default() {
                let ip = s(&bnd, "HostIp");
                ports.push(format!("{}:{}->{k}", if ip.is_empty() { "0.0.0.0".into() } else { ip }, s(&bnd, "HostPort")));
            }
        }
    }
    let networks: Vec<String> = ns.get("Networks").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let mut ips: Vec<String> = ns.get("Networks").and_then(Value::as_object).map(|o| o.values().map(|n| s(n, "IPAddress")).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let own = s(&ns, "IPAddress");
    if !own.is_empty() && !ips.contains(&own) {
        ips.push(own);
    }
    let health = st.get("Health").map(|h| s(h, "Status")).filter(|x| !x.is_empty()).unwrap_or_default();
    Detail {
        id: s(&c, "Id"),
        name: s(&c, "Name"),
        image: s(&c, "ImageName"),
        image_id: s(&c, "Image"),
        image_digest: s(&c, "ImageDigest"),
        state: s(&st, "Status"),
        running: b(&st, "Running"),
        paused: b(&st, "Paused"),
        exit_code: i(&st, "ExitCode"),
        error: s(&st, "Error"),
        oom_killed: b(&st, "OOMKilled"),
        started: when(&s(&st, "StartedAt")),
        finished: when(&s(&st, "FinishedAt")),
        created: s(&c, "Created"),
        health,
        command: strings(cfg.get("Cmd")),
        entrypoint: strings(cfg.get("Entrypoint")),
        tty: b(&cfg, "Tty"),
        // names only: a value may be a secret
        env_names: strings(cfg.get("Env")).iter().map(|e| e.split('=').next().unwrap_or("").to_string()).collect(),
        labels: map(cfg.get("Labels")),
        memory_bytes: u(&hc, "Memory"),
        nano_cpus: u(&hc, "NanoCpus"),
        cpu_quota: i(&hc, "CpuQuota"),
        cpu_period: u(&hc, "CpuPeriod"),
        ports,
        mounts: c.get("Mounts").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|m| serde_json::json!({ "type": s(m, "Type"), "name": s(m, "Name"), "source": s(m, "Source"), "destination": s(m, "Destination"), "rw": b(m, "RW") })).collect(),
        networks,
        ip_addresses: ips,
        pod: s(&c, "Pod"),
        restart_count: i(&c, "RestartCount"),
        runtime: s(&c, "OCIRuntime"),
        hostname: s(&cfg, "Hostname"),
        checkpointed: when(&s(&st, "CheckpointedAt")),
    }
}

impl Detail {
    /// The CPU limit as a number of CPUs (0 = none).
    pub fn cpus(&self) -> f64 {
        if self.nano_cpus > 0 {
            self.nano_cpus as f64 / 1e9
        } else if self.cpu_quota > 0 && self.cpu_period > 0 {
            self.cpu_quota as f64 / self.cpu_period as f64
        } else {
            0.0
        }
    }
}

// ── images ─────────────────────────────────────────────────────────────

/// One row of `podman images`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Image {
    pub id: String,
    pub names: Vec<String>,
    pub digest: String,
    pub repo_digests: Vec<String>,
    pub size: u64,
    pub created: String,
    pub containers: u64,
    pub labels: BTreeMap<String, String>,
    pub dangling: bool,
}

pub fn images(text: &str) -> Result<Vec<Image>, String> {
    // podman lists an image once per name it has: one row per image here
    let mut seen = std::collections::BTreeSet::new();
    Ok(array(text)?
        .iter()
        .filter(|m| seen.insert(s(m, "Id")))
        .map(|m| {
            let mut names = strings(m.get("Names"));
            if names.is_empty() {
                names = strings(m.get("RepoTags"));
            }
            Image {
                id: s(m, "Id"),
                dangling: names.is_empty() || b(m, "Dangling"),
                names,
                digest: s(m, "Digest"),
                repo_digests: strings(m.get("RepoDigests")),
                size: u(m, "Size"),
                created: time_of(i(m, "Created")),
                containers: u(m, "Containers"),
                labels: map(m.get("Labels")),
            }
        })
        .collect())
}

/// One image as `podman image inspect` has it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct ImageDetail {
    pub id: String,
    pub digest: String,
    pub repo_tags: Vec<String>,
    pub repo_digests: Vec<String>,
    pub created: String,
    pub architecture: String,
    pub os: String,
    pub size: u64,
    pub layers: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub command: Vec<String>,
    pub entrypoint: Vec<String>,
    pub history: Vec<String>,
}

pub fn image_detail(text: &str) -> Result<ImageDetail, String> {
    let m = first(text)?;
    let cfg = m.get("Config").cloned().unwrap_or(Value::Null);
    Ok(ImageDetail {
        id: s(&m, "Id"),
        digest: s(&m, "Digest"),
        repo_tags: strings(m.get("RepoTags")),
        repo_digests: strings(m.get("RepoDigests")),
        created: s(&m, "Created"),
        architecture: s(&m, "Architecture"),
        os: s(&m, "Os"),
        size: u(&m, "Size"),
        layers: m.get("RootFS").map(|r| strings(r.get("Layers"))).unwrap_or_default(),
        labels: map(m.get("Labels")),
        command: strings(cfg.get("Cmd")),
        entrypoint: strings(cfg.get("Entrypoint")),
        history: m.get("History").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|h| s(h, "created_by")).filter(|x| !x.is_empty()).collect(),
    })
}

/// The digest of this platform's manifest in a registry's index (`podman
/// manifest inspect`): `None` when the answer is one manifest, not an index.
pub fn platform_digest(text: &str, os: &str, arch: &str) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("the registry's index is not JSON: {e}"))?;
    let Some(list) = v.get("manifests").and_then(Value::as_array) else {
        return Ok(None);
    };
    let hit = list.iter().find(|m| m.get("platform").is_some_and(|p| s(p, "os") == os && s(p, "architecture") == arch && (arch != "arm" || s(p, "variant") == "v7")));
    match hit {
        Some(m) => Ok(Some(s(m, "digest"))),
        None => Err(format!("the index names no image for {os}/{arch}")),
    }
}

// ── volumes, networks, pods ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub created: String,
    pub labels: BTreeMap<String, String>,
    pub mount_count: u64,
}

pub fn volumes(text: &str) -> Result<Vec<Volume>, String> {
    Ok(array(text)?
        .iter()
        .map(|v| Volume { name: s(v, "Name"), driver: s(v, "Driver"), mountpoint: s(v, "Mountpoint"), created: s(v, "CreatedAt"), labels: map(v.get("Labels")), mount_count: u(v, "MountCount") })
        .collect())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Network {
    pub name: String,
    pub id: String,
    pub driver: String,
    pub interface: String,
    pub subnets: Vec<String>,
    pub internal: bool,
    pub dns: bool,
    pub labels: BTreeMap<String, String>,
    pub created: String,
    /// the containers on it (inspect only): name → address
    pub containers: BTreeMap<String, String>,
}

pub fn networks(text: &str) -> Result<Vec<Network>, String> {
    Ok(array(text)?
        .iter()
        .map(|n| Network {
            name: s(n, "name"),
            id: s(n, "id"),
            driver: s(n, "driver"),
            interface: s(n, "network_interface"),
            subnets: n.get("subnets").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|x| s(x, "subnet")).collect(),
            internal: b(n, "internal"),
            dns: b(n, "dns_enabled"),
            labels: map(n.get("labels")),
            created: s(n, "created"),
            containers: n
                .get("containers")
                .and_then(Value::as_object)
                .map(|o| {
                    o.values()
                        .map(|c| {
                            let ip = c.get("interfaces").and_then(Value::as_object).and_then(|i| i.values().next()).and_then(|i| i.get("subnets")).and_then(Value::as_array).and_then(|a| a.first()).map(|x| s(x, "ipnet")).unwrap_or_default();
                            (s(c, "name"), ip)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Pod {
    pub id: String,
    pub name: String,
    pub status: String,
    pub created: String,
    pub infra_id: String,
    pub labels: BTreeMap<String, String>,
    pub networks: Vec<String>,
    /// its containers: (name, status), the infra container left out
    pub containers: Vec<(String, String)>,
}

pub fn pods(text: &str) -> Result<Vec<Pod>, String> {
    Ok(array(text)?
        .iter()
        .map(|p| {
            let infra = s(p, "InfraId");
            Pod {
                id: s(p, "Id"),
                name: s(p, "Name"),
                status: s(p, "Status"),
                created: s(p, "Created"),
                labels: map(p.get("Labels")),
                networks: strings(p.get("Networks")),
                containers: p
                    .get("Containers")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter(|c| s(c, "Id") != infra)
                    .map(|c| (s(c, "Names"), s(c, "Status")))
                    .collect(),
                infra_id: infra,
            }
        })
        .collect())
}

/// `podman pod inspect` (one pod, or a list of one).
pub fn pod_detail(text: &str) -> Result<Pod, String> {
    let p = first(text)?;
    let infra = s(&p, "InfraContainerID");
    Ok(Pod {
        id: s(&p, "Id"),
        name: s(&p, "Name"),
        status: s(&p, "State"),
        created: s(&p, "Created"),
        labels: map(p.get("Labels")),
        networks: p.get("InfraConfig").map(|c| strings(c.get("Networks"))).unwrap_or_default(),
        containers: p.get("Containers").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter(|c| s(c, "Id") != infra).map(|c| (s(c, "Name"), s(c, "State"))).collect(),
        infra_id: infra,
    })
}

// ── statistics, processes, the engine ──────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Stats {
    pub id: String,
    pub name: String,
    pub cpu_percent: String,
    pub mem_usage: String,
    pub mem_percent: String,
    pub net_io: String,
    pub block_io: String,
    pub pids: String,
}

impl Stats {
    /// The CPU use in percent of one CPU (`0.15%` → 0.15; none = `None`).
    pub fn cpu(&self) -> Option<f64> {
        self.cpu_percent.trim().trim_end_matches('%').trim().parse().ok()
    }
    /// The memory in use, in bytes (`1.065GB / 269.5GB` → 1 065 000 000).
    pub fn mem_bytes(&self) -> Option<u64> {
        size_bytes(self.mem_usage.split('/').next()?.trim())
    }
}

/// A size as podman writes it (`496.6MB`, `1.065GB`, `12kB`, `0B`, `3GiB`) in bytes.
pub fn size_bytes(t: &str) -> Option<u64> {
    let t = t.trim();
    let at = t.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (n, unit) = t.split_at(at);
    let n: f64 = n.parse().ok()?;
    let m: f64 = match unit.trim() {
        "B" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * m).round() as u64)
}

pub fn stats(text: &str) -> Result<Vec<Stats>, String> {
    Ok(array(text)?
        .iter()
        .map(|x| Stats {
            id: s(x, "id"),
            name: s(x, "name"),
            cpu_percent: s(x, "cpu_percent"),
            mem_usage: s(x, "mem_usage"),
            mem_percent: s(x, "mem_percent"),
            net_io: s(x, "net_io"),
            block_io: s(x, "block_io"),
            pids: s(x, "pids"),
        })
        .collect())
}

/// `podman top`: its heads and rows (columns split on runs of spaces, the
/// last one — the command — kept whole).
pub fn top(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(head) = lines.next() else { return (Vec::new(), Vec::new()) };
    let heads: Vec<String> = head.split_whitespace().map(str::to_string).collect();
    let n = heads.len().max(1);
    let rows = lines
        .map(|l| {
            let mut cells: Vec<String> = Vec::new();
            let mut rest = l.trim();
            while cells.len() + 1 < n {
                let (c, r) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                cells.push(c.to_string());
                rest = r.trim_start();
            }
            cells.push(rest.trim_end().to_string());
            cells
        })
        .collect();
    (heads, rows)
}

/// What `podman info` says of the engine.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct Info {
    pub version: String,
    pub api_version: String,
    pub rootless: bool,
    pub os: String,
    pub arch: String,
    pub hostname: String,
    pub kernel: String,
    pub cgroup_version: String,
    pub cgroup_controllers: Vec<String>,
    pub runtime: String,
    pub graph_root: String,
    pub run_root: String,
    pub graph_driver: String,
    pub containers: u64,
    pub running: u64,
    pub paused: u64,
    pub stopped: u64,
    pub images: u64,
    pub cpus: u64,
    pub memory_total: u64,
    pub memory_free: u64,
    /// CRIU is there for a checkpoint
    pub criu: bool,
}

pub fn info(text: &str) -> Result<Info, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("podman's answer is not JSON: {e}"))?;
    let h = v.get("host").cloned().unwrap_or(Value::Null);
    let st = v.get("store").cloned().unwrap_or(Value::Null);
    let ver = v.get("version").cloned().unwrap_or(Value::Null);
    let cs = st.get("containerStore").cloned().unwrap_or(Value::Null);
    let rt = h.get("ociRuntime").cloned().unwrap_or(Value::Null);
    Ok(Info {
        version: s(&ver, "Version"),
        api_version: s(&ver, "APIVersion"),
        rootless: h.get("security").map(|x| b(x, "rootless")).unwrap_or(false),
        os: s(&h, "os"),
        arch: s(&h, "arch"),
        hostname: s(&h, "hostname"),
        kernel: s(&h, "kernel"),
        cgroup_version: s(&h, "cgroupVersion"),
        cgroup_controllers: strings(h.get("cgroupControllers")),
        runtime: s(&rt, "name"),
        graph_root: s(&st, "graphRoot"),
        run_root: s(&st, "runRoot"),
        graph_driver: s(&st, "graphDriverName"),
        containers: u(&cs, "number"),
        running: u(&cs, "running"),
        paused: u(&cs, "paused"),
        stopped: u(&cs, "stopped"),
        images: st.get("imageStore").map(|x| u(x, "number")).unwrap_or(0),
        cpus: u(&h, "cpus"),
        memory_total: u(&h, "memTotal"),
        memory_free: u(&h, "memFree"),
        criu: s(&rt, "version").contains("+CRIU"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");

    fn fx(n: &str) -> String {
        std::fs::read_to_string(format!("{F}{n}")).unwrap()
    }

    // tests: list containers
    #[test]
    fn ps_rows_are_read() {
        let cs = containers(&fx("ps.json")).unwrap();
        let web = cs.iter().find(|c| c.name == "csfx-web").unwrap();
        assert_eq!((web.state.as_str(), web.image.as_str()), ("running", "docker.io/library/alpine:latest"));
        assert_eq!(web.ports, vec!["0.0.0.0:18081->80/tcp".to_string()]);
        assert_eq!(web.mounts, vec!["/data".to_string()]);
        assert_eq!(web.labels.get("env").map(String::as_str), Some("test"));
        assert!(web.started.starts_with("2026-"));
        assert!(cs.iter().any(|c| c.infra), "a pod's infra container is marked");
        let inpod = cs.iter().find(|c| c.name == "csfx-inpod").unwrap();
        assert_eq!((inpod.state.as_str(), inpod.started.as_str()), ("created", ""), "never started");
        let paused = containers(&fx("ps-paused.json")).unwrap();
        assert_eq!(paused.iter().find(|c| c.name == "csfx-web").unwrap().state, "paused");
        let ex = containers(&fx("ps-exited.json")).unwrap();
        assert_eq!((ex[0].state.as_str(), ex[0].exit_code), ("exited", 137));
        assert_eq!(containers("").unwrap(), vec![]);
        assert!(containers("not json").is_err());
    }

    // tests: show container, status container
    #[test]
    fn a_stopped_container_in_detail_is_not_running() {
        let mut v: Value = serde_json::from_str(&fx("inspect-container.json")).unwrap();
        let c = if v.is_array() { &mut v[0] } else { &mut v };
        c["State"]["Running"] = Value::Bool(false);
        c["State"]["Status"] = Value::String("exited".into());
        c["State"]["ExitCode"] = Value::from(137);
        let d = detail(&v.to_string()).unwrap();
        assert!(!d.running, "an exited container is not running");
        assert_eq!((d.state.as_str(), d.exit_code), ("exited", 137));
        // no State at all (an engine that sends none): not running, never assumed
        c_without_state(&mut v);
        let d = detail(&v.to_string()).unwrap();
        assert!(!d.running && !d.paused, "no state: not running");
        assert_eq!(d.state, "");
    }

    fn c_without_state(v: &mut Value) {
        let c = if v.is_array() { &mut v[0] } else { v };
        c.as_object_mut().unwrap().remove("State");
    }

    #[test]
    fn a_container_in_detail() {
        let d = detail(&fx("inspect-container.json")).unwrap();
        assert_eq!((d.name.as_str(), d.state.as_str(), d.running, d.tty), ("csfx-web", "running", true, true));
        assert_eq!(d.memory_bytes, 1_073_741_824);
        assert_eq!(d.cpus(), 0.0);
        assert_eq!(d.ports, vec!["0.0.0.0:18081->80/tcp".to_string()]);
        assert!(d.env_names.contains(&"FOO".to_string()), "names only");
        assert!(d.env_names.iter().all(|e| !e.contains('=')));
        assert_eq!(d.mounts[0]["name"], "csfx-vol");
        assert_eq!(d.finished, "", "podman's never is empty");
        assert_eq!(d.command, vec!["sh".to_string()]);
    }

    // tests: list images, show image, list volumes, show volume, list networks, show network, list pods, show pod
    #[test]
    fn images_volumes_networks_pods() {
        let im = images(&fx("images.json")).unwrap();
        assert_eq!(im[0].names, vec!["docker.io/library/alpine:latest".to_string()]);
        assert_eq!(im[0].repo_digests.len(), 2);
        let d = image_detail(&fx("inspect-image.json")).unwrap();
        assert_eq!((d.architecture.as_str(), d.os.as_str()), ("amd64", "linux"));
        assert!(d.repo_digests.iter().any(|r| r.ends_with(&d.digest)));
        let v = volumes(&fx("volumes.json")).unwrap();
        assert_eq!((v[0].name.as_str(), v[0].driver.as_str()), ("csfx-vol", "local"));
        let n = networks(&fx("inspect-network.json")).unwrap();
        assert_eq!((n[0].name.as_str(), n[0].subnets[0].as_str()), ("csfx-net", "10.89.2.0/24"));
        assert!(n[0].containers.contains_key("csfx-b"));
        let p = pods(&fx("pods.json")).unwrap();
        assert_eq!(p[0].name, "csfx-pod");
        assert_eq!(p[0].containers, vec![("csfx-inpod".to_string(), "created".to_string())], "the infra container left out");
        let pd = pod_detail(&fx("inspect-pod.json")).unwrap();
        assert_eq!((pd.name.as_str(), pd.containers.len()), ("csfx-pod", 1));
    }

    // tests: stats container, stats engine, top container, show engine, probe engine, verify engine
    #[test]
    fn stats_top_info() {
        let st = stats(&fx("stats.json")).unwrap();
        assert_eq!((st[0].name.as_str(), st[0].pids.as_str()), ("csfx-web", "1"));
        let (h, rows) = top(&fx("top.txt"));
        assert_eq!(h.last().map(String::as_str), Some("COMMAND"));
        assert_eq!(rows[0][0], "root");
        assert_eq!(rows[0].len(), h.len());
        let i = info(&fx("info.json")).unwrap();
        assert!(i.rootless);
        assert_eq!(i.cgroup_controllers, vec!["memory".to_string(), "pids".to_string()]);
        assert_eq!(i.version, "5.8.2");
        assert!(i.criu);
    }

    #[test]
    fn this_platforms_digest_in_an_index() {
        let idx = r#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[
            {"digest":"sha256:aaa","platform":{"architecture":"arm64","os":"linux","variant":"v8"}},
            {"digest":"sha256:bbb","platform":{"architecture":"amd64","os":"linux"}},
            {"digest":"sha256:ccc","platform":{"architecture":"unknown","os":"unknown"}}]}"#;
        assert_eq!(platform_digest(idx, "linux", "amd64").unwrap(), Some("sha256:bbb".into()));
        assert!(platform_digest(idx, "linux", "s390x").is_err());
        assert_eq!(platform_digest(r#"{"schemaVersion":2,"config":{}}"#, "linux", "amd64").unwrap(), None, "one manifest, no index");
        assert_eq!(time_of(-62135596800), "");
        assert_eq!(time_of(1_794_946_262), "2026-11-17T20:11:02Z");
    }
}

/// `time_of` before `fndn_prim::time` (the old copy) against the primitive over
/// the shared corpus: the answers differ only by the expected divergences.
#[cfg(test)]
mod civil_differential_time_of {
    #[allow(unused_imports)]
    use super::*;

    fn legacy_time_of(secs: i64) -> String {
        if secs <= 0 {
            return String::new();
        }
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
    }

    #[test]
    fn same_as_before() {
        fndn_prim::fixtures::assert_divergences("civil", "op/vcft lib/podman json.rs time_of", &fndn_prim::fixtures::unix_seconds(true), |s| legacy_time_of(s.parse().unwrap()), |s| super::time_of(s.parse().unwrap()), &[]);
    }
}
