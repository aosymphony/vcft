//! THE CONTAINER TABLE — one table of every container of the estate, as
//! vvft has one of its VMs (`list containers`, the GUI's Containers:
//! Inventory): where it runs, on which engine, its image and digest, its
//! state and uptime, its ports, its limits and what it uses, its pod or
//! workload, its class and owner, its labels. Every engine's row is the
//! same shape; a field an engine does not say is empty, never made up.

use std::collections::BTreeMap;

use serde_json::{json, Value};
use vcft_podman::Engine;

use crate::classes;
use crate::estate;
use crate::out;
use crate::registry::{Entry, Registry};

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// The host of an engine's URI (`kubernetes://kubevirt-lab:16443` → `kubevirt-lab`).
pub fn host_of(uri: &str) -> String {
    let rest = uri.split_once("://").map(|(_, r)| r).unwrap_or("");
    let auth = rest.split(['/', '?']).next().unwrap_or("");
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    if auth.starts_with('[') {
        return auth.split(']').next().unwrap_or("").trim_start_matches('[').to_string();
    }
    auth.split(':').next().unwrap_or("").to_string()
}

/// The short digest of an image (`…@sha256:a10181273b94…` → `a10181273b94`).
pub fn digest_short(image: &str, digest: &str) -> String {
    let d = if digest.is_empty() { image.split_once('@').map(|(_, d)| d).unwrap_or("") } else { digest };
    d.strip_prefix("sha256:").unwrap_or(d).chars().take(12).collect()
}

/// How long it runs, said short (`5d 3h`, `2h 10m`, `42s`).
pub fn uptime_text(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// What podman says of an engine's containers beyond `ps`: their limits
/// (one `container inspect` of them all) and, where `usage`, what the
/// running ones use (one `stats --no-stream`) — by container id.
pub fn podman_extra(engine: &Engine, ids: &[String], usage: bool) -> BTreeMap<String, Value> {
    let mut by: BTreeMap<String, Value> = BTreeMap::new();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    if let Ok(ds) = engine.inspect_all(&refs) {
        for d in ds {
            let v = by.entry(d.id.clone()).or_insert_with(|| json!({}));
            if d.cpus() > 0.0 {
                v["cpus"] = json!(d.cpus());
            }
            if d.memory_bytes > 0 {
                v["memory_bytes"] = json!(d.memory_bytes);
            }
            if !d.image_digest.is_empty() {
                v["image_digest"] = json!(d.image_digest);
            }
            v["restart_count"] = json!(d.restart_count);
        }
    }
    if usage {
        if let Ok(st) = engine.stats(&[]) {
            for x in st {
                // stats names a container by its short id
                let Some(id) = ids.iter().find(|i| **i == x.id).or_else(|| ids.iter().find(|i| !x.id.is_empty() && i.starts_with(&x.id))) else { continue };
                let v = by.entry(id.clone()).or_insert_with(|| json!({}));
                if let Some(c) = x.cpu() {
                    v["cpu_percent"] = json!(c);
                }
                if let Some(m) = x.mem_bytes() {
                    v["mem_bytes"] = json!(m);
                }
            }
        }
    }
    by
}

/// A ROW GETS THE TABLE'S FIELDS: `node` (where it runs: a node's own
/// Podman's node, an engine's own node field, else this node for an engine
/// of this host, else the engine's host), `reached_by`, `platform`,
/// `platform_name`, `container`, `digest`, `uptime_s`, `class`, `lab`,
/// `lab_owner`, `workload`.
pub fn enrich(reg: &Registry, row: &mut Value) {
    let engine = s(row, "engine");
    let e: Entry = reg.entry(&engine);
    let me = estate::this_node();
    let node_engine = estate::node_engine(&engine);
    let node = match (&node_engine, s(row, "node")) {
        (Some(n), _) => n.node.clone(),
        (None, n) if !n.is_empty() => n,
        (None, _) if engine.contains(":///") => me.clone(),
        (None, _) => host_of(&engine),
    };
    let reached_by = match &node_engine {
        Some(n) => n.node.clone(),
        None if !e.reach.is_empty() => e.reach.clone(),
        None if engine.contains(":///") => me,
        None => "any".into(),
    };
    let labels = classes::labels_of_row(row);
    let name = s(row, "name");
    let image = s(row, "image");
    let (lab, who) = classes::lab_of(&e, &labels);
    let cname = match s(row, "container") {
        c if c.is_empty() => name.clone(),
        c => c,
    };
    let class = classes::class_of(&e, &labels, &cname, &image);
    let started = row.get("started_at").and_then(Value::as_i64).unwrap_or(0);
    let running = matches!(s(row, "state").as_str(), "running" | "Running");
    row["node"] = json!(node);
    row["reached_by"] = json!(reached_by);
    row["platform"] = json!(engine);
    row["platform_name"] = json!(e.name);
    if row.get("container").is_none_or(Value::is_null) {
        row["container"] = json!(name);
    }
    row["digest"] = json!(digest_short(&image, &s(row, "image_digest")));
    row["uptime_s"] = if running && started > 0 { json!((now() - started).max(0)) } else { Value::Null };
    row["lab"] = json!(lab);
    row["lab_owner"] = json!(who);
    // what vcft allows on it (its class's acts: none · restart · all)
    row["acts"] = json!(class.as_deref().map(classes::acts).unwrap_or_else(|| "all".into()));
    row["class"] = json!(class);
    if row.get("workload").is_none_or(Value::is_null) {
        row["workload"] = json!("");
    }
}

/// The filters of `list containers`: each empty = every row.
#[derive(Debug, Default, Clone)]
pub struct Filters {
    pub node: String,
    pub class: String,
    pub engine: String,
    pub state: String,
    pub owner: String,
}

/// The OWNER column: the lab's owner, else the AO family that owns it (ao.owner).
pub fn owner_cell(row: &Value) -> String {
    let lab = s(row, "lab_owner");
    if !lab.is_empty() {
        return lab;
    }
    s(row, "owner")
}

/// Does a row pass the filters? `--class none` / `--owner none` keep the
/// rows without one; `--engine` is an engine's URI or its short name;
/// `--state` is a state (running, exited …) or `stopped` (every state but
/// running and paused).
pub fn hit(f: &Filters, row: &Value) -> bool {
    let eq = |want: &str, have: String| want.trim().is_empty() || (want == "none" && have.is_empty()) || want == have;
    let state = s(row, "state").to_ascii_lowercase();
    let state_ok = match f.state.trim() {
        "" => true,
        "stopped" => !matches!(state.as_str(), "running" | "paused"),
        w => w.eq_ignore_ascii_case(&state),
    };
    let engine_ok = f.engine.trim().is_empty() || f.engine == s(row, "engine") || f.engine == s(row, "platform_name");
    eq(&f.node, s(row, "node")) && eq(&f.class, s(row, "class")) && engine_ok && state_ok && eq(&f.owner, owner_cell(row))
}

/// The values a filter takes, checked: a class is one of the four or `none`.
pub fn check(f: &Filters) -> Result<(), (String, String, String)> {
    if !f.class.is_empty() && f.class != "none" && !classes::CLASSES.contains(&f.class.as_str()) {
        return Err(("class".into(), f.class.clone(), "infra · service · lab · test · none".into()));
    }
    Ok(())
}

fn mem(b: u64) -> String {
    if b == 0 {
        String::new()
    } else {
        out::bytes(b)
    }
}

/// The text table of the rows.
pub fn table(rows: &[Value]) -> String {
    let ports = |v: &Value| v.get("ports").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let cpu = |v: &Value| {
        let lim = v.get("cpus").and_then(Value::as_f64).filter(|c| *c > 0.0).map(|c| format!("{c}")).unwrap_or_default();
        let used = v.get("cpu_percent").and_then(Value::as_f64).map(|c| format!("{c:.1}%")).unwrap_or_default();
        match (used.is_empty(), lim.is_empty()) {
            (true, true) => "-".into(),
            (false, true) => used,
            (true, false) => format!("/{lim}"),
            (false, false) => format!("{used}/{lim}"),
        }
    };
    let memc = |v: &Value| {
        let lim = mem(v.get("memory_bytes").and_then(Value::as_u64).unwrap_or(0));
        let used = mem(v.get("mem_bytes").and_then(Value::as_u64).unwrap_or(0));
        match (used.is_empty(), lim.is_empty()) {
            (true, true) => "-".into(),
            (false, true) => used,
            (true, false) => format!("/{lim}"),
            (false, false) => format!("{used}/{lim}"),
        }
    };
    let dash = |t: String| if t.is_empty() { "-".to_string() } else { t };
    let labels = |v: &Value| {
        let l = classes::labels_of_row(v);
        let t = l.iter().filter(|(k, _)| !k.starts_with("io.") && !k.starts_with("org.") && !k.starts_with("com.") && k.as_str() != "PODMAN_SYSTEMD_UNIT").map(|(k, x)| if x.is_empty() { k.clone() } else { format!("{k}={x}") }).collect::<Vec<_>>().join(",");
        if t.chars().count() > 40 {
            format!("{}…", t.chars().take(39).collect::<String>())
        } else {
            t
        }
    };
    let image = |v: &Value| classes::repository(&s(v, "image")).rsplit('/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/") + &s(v, "image").split('@').next().unwrap_or("").rsplit_once(':').filter(|(_, t)| !t.contains('/')).map(|(_, t)| format!(":{t}")).unwrap_or_default();
    let pw = |v: &Value| {
        let (p, w) = (s(v, "pod"), s(v, "workload"));
        dash(if w.is_empty() { p } else { w })
    };
    out::table(
        &["NODE", "ENGINE", "CONTAINER", "IMAGE", "DIGEST", "STATE", "UPTIME", "PORTS", "CPU", "MEM", "POD/WORKLOAD", "CLASS", "OWNER", "LABELS"],
        &rows
            .iter()
            .map(|r| {
                vec![
                    dash(s(r, "node")),
                    dash(s(r, "platform_name")),
                    s(r, "name"),
                    dash(image(r)),
                    dash(s(r, "digest")),
                    s(r, "state"),
                    dash(uptime_text(r.get("uptime_s").and_then(Value::as_i64).unwrap_or(0))),
                    dash(ports(r)),
                    cpu(r),
                    memc(r),
                    pw(r),
                    dash(s(r, "class")),
                    dash(owner_cell(r)),
                    dash(labels(r)),
                ]
            })
            .collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg() -> Registry {
        Registry {
            engines: vec![
                Entry { uri: "incus://incus-lab:19110".into(), name: "incus-lab".into(), reach: "ao01".into(), labels: [("class".to_string(), "test".to_string()), ("lab".to_string(), "bs29".to_string())].into(), ..Entry::default() },
                Entry { uri: "kubernetes://kubevirt-lab:16443".into(), name: "kubevirt-lab".into(), ..Entry::default() },
            ],
            auto: vec![Entry { uri: "podman+node://ao02/system".into(), name: "ao02-system".into(), auto: true, ..Entry::default() }],
        }
    }

    // tests: list containers
    #[test]
    fn a_row_says_where_it_runs_on_which_engine_its_class_and_whose_it_is() {
        let r = reg();
        let mut v = json!({ "engine": "podman+node://ao02/system", "name": "ceph-eae8-mon-ao02", "image": "quay.io/ceph/ceph@sha256:0123456789abcdef00", "state": "running", "started_at": 1, "labels": {} });
        enrich(&r, &mut v);
        assert_eq!((v["node"].as_str(), v["reached_by"].as_str(), v["platform_name"].as_str(), v["class"].as_str(), v["digest"].as_str()), (Some("ao02"), Some("ao02"), Some("ao02-system"), Some("infra"), Some("0123456789ab")));
        assert!(v["uptime_s"].as_i64().unwrap() > 0);
        // an Incus lab's container: its platform's class and lab owner, reached from ao01
        let mut v = json!({ "engine": "incus://incus-lab:19110", "name": "ct-01", "image": "", "state": "running", "labels": {} });
        enrich(&r, &mut v);
        assert_eq!((v["node"].as_str(), v["reached_by"].as_str(), v["class"].as_str(), v["lab_owner"].as_str(), v["uptime_s"].is_null()), (Some("incus-lab"), Some("ao01"), Some("test"), Some("bs29"), true));
        // a pod's container of a Kubernetes platform: its node is the cluster's
        let mut v = json!({ "engine": "kubernetes://kubevirt-lab:16443", "name": "virt-api-1/virt-api", "container": "virt-api", "node": "kubevirt-lab", "workload": "kubevirt/deployment/virt-api", "state": "running", "labels": {} });
        enrich(&r, &mut v);
        assert_eq!((v["node"].as_str(), v["reached_by"].as_str(), v["container"].as_str()), (Some("kubevirt-lab"), Some("any"), Some("virt-api")));
        assert_eq!(digest_short("docker.io/x@sha256:a10181273b9400a3", ""), "a10181273b94");
        assert_eq!(digest_short("x:1", "sha256:ffeeddccbbaa9988"), "ffeeddccbbaa");
        assert_eq!((uptime_text(42), uptime_text(3 * 3600 + 600), uptime_text(5 * 86_400 + 7200), uptime_text(0)), ("42s".into(), "3h 10m".into(), "5d 2h".into(), String::new()));
        assert_eq!(host_of("kubernetes://kubevirt-lab:16443/ns"), "kubevirt-lab");
    }

    #[test]
    fn the_filters_keep_the_rows_asked_for() {
        let a = json!({ "node": "ao02", "class": "infra", "engine": "podman+node://ao02/system", "platform_name": "ao02-system", "state": "running", "lab_owner": null, "owner": null });
        let b = json!({ "node": "ao01", "class": "", "engine": "podman:///user", "platform_name": "user", "state": "exited", "lab_owner": "anna" });
        let f = |node: &str, class: &str, engine: &str, state: &str, owner: &str| Filters { node: node.into(), class: class.into(), engine: engine.into(), state: state.into(), owner: owner.into() };
        assert!(hit(&Filters::default(), &a) && hit(&Filters::default(), &b));
        assert!(hit(&f("ao02", "", "", "", ""), &a) && !hit(&f("ao02", "", "", "", ""), &b));
        assert!(hit(&f("", "infra", "", "", ""), &a) && hit(&f("", "none", "", "", ""), &b) && !hit(&f("", "none", "", "", ""), &a));
        assert!(hit(&f("", "", "ao02-system", "", ""), &a) && hit(&f("", "", "podman:///user", "", ""), &b));
        assert!(hit(&f("", "", "", "stopped", ""), &b) && !hit(&f("", "", "", "stopped", ""), &a) && hit(&f("", "", "", "running", ""), &a));
        assert!(hit(&f("", "", "", "", "anna"), &b) && hit(&f("", "", "", "", "none"), &a));
        assert!(check(&f("", "nope", "", "", "")).is_err() && check(&f("", "none", "", "", "")).is_ok());
    }

    #[test]
    fn the_table_has_the_columns_of_the_vm_table_and_the_containers_own() {
        let r = reg();
        let mut v = json!({ "engine": "podman+node://ao02/system", "name": "keycloak-pg", "image": "docker.io/library/postgres:18@sha256:aa", "state": "running", "ports": ["127.0.0.1:5432->5432/tcp"], "cpus": 2.0, "memory_bytes": 2147483648u64, "cpu_percent": 1.5, "mem_bytes": 104857600u64, "labels": { "env": "prod" } });
        enrich(&r, &mut v);
        let t = table(&[v]);
        let head = t.lines().next().unwrap();
        for c in ["NODE", "ENGINE", "CONTAINER", "IMAGE", "DIGEST", "STATE", "UPTIME", "PORTS", "CPU", "MEM", "POD/WORKLOAD", "CLASS", "OWNER", "LABELS"] {
            assert!(head.contains(c), "{c}");
        }
        assert!(t.contains("library/postgres:18") && t.contains("1.5%/2") && t.contains("env=prod") && t.contains("infra"), "{t}");
    }
}
