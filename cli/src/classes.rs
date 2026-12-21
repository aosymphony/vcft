//! THE CLASSES OF CONTAINERS — what a container is for, in the vocabulary
//! of vvft's VM classes, with AO's own infrastructure beside them
//! (docs/md/estate.md § the classes):
//!
//! | class | what | its acts (default of estm.class.<class>.acts — the estate's classes, family estm) |
//! |---|---|---|
//! | `infra` | AO's infrastructure: the Ceph daemons of cephadm, the login cluster (Keycloak, its PostgreSQL, its pooler and monitor), Pomerium, RustFS | `none`: read only from vcft |
//! | `service` | a provider AO delivers as a container (the quadlets of sdlc/prvd, `ao-*`) | `all` |
//! | `lab` | a user's lab container | `all` |
//! | `test` | a provider test lab (a kind or k3s node, a gate's scratch database) | `all` |
//!
//! A container's class is its label `class=<class>`, else its platform's,
//! else `lab` for a lab container (`lab=<owner>`, `env=lab`), else the class
//! its name or image is recognised as (estm.class.<class>.match), else none.
//! `class=none` on a container says it has none.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::ops::{say, Ctx};
use crate::registry::Entry;
use crate::{events, msgs};

pub const CLASSES: &[&str] = &["infra", "service", "lab", "test"];

/// The names and images a class is recognised by, unless a label says
/// otherwise: a pattern with `/` is matched against the image's repository
/// (without its tag or digest), one without against the container's name;
/// `*` stands for any run of characters.
pub fn default_match(class: &str) -> &'static str {
    match class {
        "infra" => "ceph-*,kc-*,keycloak*,pomerium*,rustfs*,pgaf*,*/ceph/ceph*,*/keycloak*,*/pomerium*,*/rustfs*",
        "service" => "ao-*",
        "test" => "*-control-plane,*-worker,*-worker[0-9]*,aodb-*",
        _ => "",
    }
}

/// What vcft allows on a class: `none` · `restart` (start and restart) · `all`.
pub fn default_acts(class: &str) -> &'static str {
    if class == "infra" {
        "none"
    } else {
        "all"
    }
}

/// A class's rule: the estate's classes are estm's (estm.class.<class>.<rule>
/// — one set for VMs and containers; the old names vcft.class.<class>.* are
/// read one release, through estm's settings).
fn setting(class: &str, rule: &str) -> Option<String> {
    Some(crate::estate::estm_settings().get(&format!("estm.class.{class}.{rule}")).trim().to_string()).filter(|v| !v.is_empty())
}

/// The acts a class allows (its setting, else its default).
pub fn acts(class: &str) -> String {
    setting(class, "acts").filter(|v| matches!(v.as_str(), "none" | "restart" | "all")).unwrap_or_else(|| default_acts(class).to_string())
}

/// The patterns a class is recognised by.
pub fn patterns(class: &str) -> Vec<String> {
    setting(class, "match").unwrap_or_else(|| default_match(class).to_string()).split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// The nodes a class may run on: `all` (or empty) = every node; `ao01,ao03` = only
/// these; `!ao02` = all but that one.
pub fn nodes_rule(class: &str) -> String {
    setting(class, "nodes").unwrap_or_default()
}

/// Does `name` match a pattern of `*` runs (and `[0-9]`, one digit)?
pub fn glob(pat: &str, name: &str) -> bool {
    fn m(p: &[u8], n: &[u8]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some(b'*') => (0..=n.len()).any(|i| m(&p[1..], &n[i..])),
            Some(b'[') if p.len() >= 5 && &p[1..5] == b"0-9]" => n.first().is_some_and(u8::is_ascii_digit) && m(&p[5..], &n[1..]),
            Some(c) => n.first() == Some(c) && m(&p[1..], &n[1..]),
        }
    }
    m(pat.as_bytes(), name.as_bytes())
}

/// The image's repository: its reference without the tag or the digest.
pub fn repository(image: &str) -> String {
    let i = image.split('@').next().unwrap_or("");
    match i.rsplit_once(':') {
        Some((r, tag)) if !tag.contains('/') => r.to_string(),
        _ => i.to_string(),
    }
}

/// The class a container's name or image is recognised as.
pub fn recognised(name: &str, image: &str) -> Option<String> {
    let repo = repository(image);
    let name = name.rsplit('/').next().unwrap_or(name);
    // test before service: the kind node of ao01's rootful cluster is `ao-control-plane`
    ["infra", "test", "service"].into_iter().find(|c| patterns(c).iter().any(|p| if p.contains('/') { glob(p, &repo) } else { glob(p, name) })).map(str::to_string)
}

fn label<'a>(m: &'a BTreeMap<String, String>, k: &str) -> Option<&'a str> {
    m.get(k).map(|v| v.trim()).filter(|v| !v.is_empty())
}

/// IS IT A LAB CONTAINER, AND WHOSE — the label `lab=<owner>` on the
/// container or on its platform (the container's wins), or `env=lab` with
/// `owner=<account>`; `lab=false` takes it out of its platform's lab.
pub fn lab_of(platform: &Entry, labels: &BTreeMap<String, String>) -> (bool, Option<String>) {
    for m in [labels, &platform.labels] {
        let flag = |v: &str| matches!(v, "true" | "yes" | "1");
        if let Some(l) = label(m, "lab") {
            if matches!(l, "false" | "no" | "0") {
                return (false, None);
            }
            let who = if flag(l) { label(m, "owner").or_else(|| label(&platform.labels, "owner")).map(str::to_string) } else { Some(l.to_string()) };
            return (true, who);
        }
        if label(m, "env") == Some("lab") {
            return (true, label(m, "owner").or_else(|| label(&platform.labels, "owner")).map(str::to_string));
        }
    }
    (false, None)
}

/// A CONTAINER'S CLASS (see the module's head).
pub fn class_of(platform: &Entry, labels: &BTreeMap<String, String>, name: &str, image: &str) -> Option<String> {
    let valid = |c: &str| CLASSES.contains(&c);
    if let Some(c) = label(labels, "class") {
        return valid(c).then(|| c.to_string());
    }
    if let Some(c) = label(&platform.labels, "class").filter(|c| valid(c)) {
        return Some(c.to_string());
    }
    if lab_of(platform, labels).0 {
        return Some("lab".into());
    }
    recognised(name, image)
}

/// The labels of a row (its `labels` object).
pub fn labels_of_row(row: &Value) -> BTreeMap<String, String> {
    row.get("labels").and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect()).unwrap_or_default()
}

/// Is a command allowed by a class's acts? `restart` allows the start and
/// the restart of a container or a pod (a stopped service of the estate
/// brought back), nothing else.
pub fn allowed(rule: &str, command: &str) -> bool {
    match rule {
        "all" => true,
        "restart" => matches!(command, "start container" | "restart container" | "start pod" | "restart pod" | "restart workload"),
        _ => false,
    }
}

/// THE CLASS'S GATE before an act: refused (exit 3, VCFT1082E, recorded in
/// vcft's events) when the class's acts do not allow the command.
pub fn gate(ctx: &Ctx, target: &str, class: Option<&str>, command: &str) -> Result<(), u8> {
    let Some(c) = class else { return Ok(()) };
    let rule = acts(c);
    if allowed(&rule, command) {
        return Ok(());
    }
    say(msgs::CLASS_REFUSED, &[("target", target), ("class", c), ("command", command), ("rule", &rule)]);
    if !ctx.dry {
        events::record(&ctx.command, target, "refused", &format!("class {c}: estm.class.{c}.acts = {rule}"));
    }
    if ctx.json() {
        ctx.report(&json!({ "ok": false, "command": command, "target": target, "class": c, "acts": rule, "refused": true }), "");
    }
    Err(3)
}

/// The acts the class gate holds (a container's, a pod's, a workload's).
pub fn is_act(path: &str) -> bool {
    matches!(
        path,
        "start container" | "stop container" | "restart container" | "kill container" | "pause container" | "resume container" | "delete container" | "update container" | "update pod" | "rollback container" | "rollback pod" | "migrate container" | "migrate pod" | "commit container"
            | "exec container" | "attach container" | "start pod" | "stop pod" | "restart pod" | "delete pod" | "restart workload" | "scale workload" | "update workload" | "rollback workload" | "delete workload" | "create snapshot" | "revert snapshot" | "delete snapshot"
    )
}

/// The classes of the rows a target names: the container itself, the
/// containers of a pod or a workload (`<engine>/pod/<name>`, a Kubernetes
/// pod or workload).
pub fn classes_of_target(rows: &[Value], target: &str) -> Vec<String> {
    let t = target.trim().trim_end_matches('/');
    let pod = t.rsplit_once("/pod/").map(|(e, p)| (e.to_string(), p.to_string()));
    let workload = t.split('/').rev().nth(1).filter(|k| matches!(*k, "deployment" | "statefulset" | "daemonset")).map(|_| t.to_string());
    rows.iter()
        .filter(|r| {
            let uri = r["uri"].as_str().unwrap_or("");
            let engine = r["engine"].as_str().unwrap_or("");
            uri == t
                || uri.starts_with(&format!("{t}/"))
                || pod.as_ref().is_some_and(|(e, p)| e == engine && r["pod"].as_str() == Some(p.as_str()))
                || (t.contains("/job/") && r["workload"].as_str().zip(r["namespace"].as_str()).is_some_and(|(w, ns)| format!("{engine}/{ns}/{w}/").starts_with(&format!("{t}/"))))
                || (t.contains("/service/") && r["workload"].as_str().is_some_and(|w| t == format!("{engine}/{w}")))
                || workload.as_ref().is_some_and(|w| r["workload"].as_str().is_some_and(|x| !x.is_empty() && *w == format!("{engine}/{}/{x}", r["namespace"].as_str().unwrap_or(""))))
        })
        .filter_map(|r| r["class"].as_str().map(str::to_string))
        .collect()
}

/// THE GATE OF AN ACT on a target: its containers' classes read from its
/// engine; the first class whose acts do not allow the command refuses it.
/// A target vcft does not read passes (the act itself says why).
pub fn gate_target(ctx: &Ctx, path: &str, target: Option<&String>) -> Option<Result<(), u8>> {
    if !is_act(path) {
        return None;
    }
    let t = target.map(|t| t.trim()).filter(|t| !t.is_empty())?;
    // a Kubernetes platform does only its own acts (the others are refused there, asking nothing)
    if vcft_kube::is(t) && !matches!(path, "restart container" | "restart pod" | "restart workload" | "scale workload" | "update workload" | "rollback workload" | "delete pod" | "exec container") {
        return None;
    }
    if (vcft_docker::swarm::is(t) && !crate::swarm::acts(path)) || (vcft_nomad::is(t) && !crate::nomad::acts(path)) {
        return None;
    }
    let reg = crate::registry::load().ok()?;
    let engine = if t.contains("://") { reg.split(t)?.0.uri } else { crate::registry::default_engine() };
    let (rows, _, _) = crate::container::collect(Some(&engine), &[], &Default::default()).ok()?;
    let full = if t.contains("://") { t.to_string() } else { format!("{engine}/{t}") };
    let classes = classes_of_target(&rows, &full);
    for c in classes.iter() {
        if let Err(code) = gate(ctx, &full, Some(c), path) {
            return Some(Err(code));
        }
    }
    None
}

/// Does a node pass a class's `nodes` rule?
pub fn node_allowed(rule: &str, node: &str) -> bool {
    let r = rule.trim();
    if r.is_empty() || r == "all" {
        return true;
    }
    let parts: Vec<&str> = r.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let (deny, allow): (Vec<&str>, Vec<&str>) = parts.iter().partition(|p| p.starts_with('!'));
    if deny.iter().any(|d| d.trim_start_matches('!') == node) {
        return false;
    }
    allow.is_empty() || allow.contains(&node)
}

/// WHAT `check` NAMES of one container's row: a lab or test container
/// without an owner, a container on a node its class may not run on, an
/// infrastructure container that is not running.
pub fn findings(row: &Value) -> Vec<String> {
    let s = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let Some(class) = row.get("class").and_then(Value::as_str) else { return Vec::new() };
    let mut out = Vec::new();
    if matches!(class, "lab" | "test") && row.get("lab_owner").and_then(Value::as_str).is_none_or(str::is_empty) {
        out.push(format!("a {class} container without an owner — label it lab=<account>"));
    }
    let node = s("node");
    let rule = nodes_rule(class);
    if !node.is_empty() && !node_allowed(&rule, &node) {
        out.push(format!("runs on {node}, which estm.class.{class}.nodes ({rule}) does not allow"));
    }
    if class == "infra" && !matches!(s("state").as_str(), "running" | "Running") {
        out.push(format!("an infrastructure container that is {}", if s("state").is_empty() { "in no known state".to_string() } else { s("state") }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plat(labels: &[(&str, &str)]) -> Entry {
        Entry { uri: "podman+node://ao02/system".into(), labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Entry::default() }
    }

    fn l(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    // tests: list containers, check
    #[test]
    fn a_containers_class_is_its_label_its_platforms_its_lab_or_what_it_is_recognised_as() {
        let p = plat(&[]);
        // the shapes on ao02: cephadm's daemons, the login cluster, the daemons' account's quadlets
        assert_eq!(class_of(&p, &l(&[]), "ceph-eae811a6-e465-11f1-994f-b8cef62c8f8e-mon-ao02", "quay.io/ceph/ceph@sha256:ab12").as_deref(), Some("infra"));
        assert_eq!(class_of(&p, &l(&[]), "keycloak-pg", "docker.io/library/postgres:18").as_deref(), Some("infra"));
        assert_eq!(class_of(&p, &l(&[]), "x", "quay.io/ceph/ceph:v19").as_deref(), Some("infra"), "by its image");
        assert_eq!(class_of(&p, &l(&[("PODMAN_SYSTEMD_UNIT", "ao-greptime.service")]), "ao-greptime", "docker.io/greptime/greptimedb@sha256:a1").as_deref(), Some("service"));
        assert_eq!(class_of(&p, &l(&[]), "kubevirt-lab-control-plane", "docker.io/kindest/node:v1.37.0").as_deref(), Some("test"));
        assert_eq!(class_of(&p, &l(&[]), "ao-control-plane", "docker.io/kindest/node:v1.37.0").as_deref(), Some("test"), "ao01's rootful kind node, not a service");
        assert_eq!(class_of(&p, &l(&[]), "keycloak-pgaf-monitor", "").as_deref(), Some("infra"), "ao03's pg_auto_failover monitor");
        assert_eq!(class_of(&p, &l(&[]), "web", "docker.io/library/nginx:1.27"), None, "nothing says what it is for");
        // the label wins; none says none; a word that is no class is none
        assert_eq!(class_of(&p, &l(&[("class", "service")]), "keycloak-pg", "").as_deref(), Some("service"));
        assert_eq!(class_of(&p, &l(&[("class", "none")]), "keycloak-pg", ""), None);
        // the platform's, then a lab
        assert_eq!(class_of(&plat(&[("class", "test")]), &l(&[]), "web", "").as_deref(), Some("test"));
        assert_eq!(class_of(&p, &l(&[("lab", "anna")]), "web", "").as_deref(), Some("lab"));
        assert_eq!(lab_of(&plat(&[("lab", "bs29")]), &l(&[])), (true, Some("bs29".into())));
        assert_eq!(lab_of(&plat(&[("lab", "bs29")]), &l(&[("lab", "false")])), (false, None));
        assert_eq!(lab_of(&p, &l(&[("env", "lab"), ("owner", "carl")])), (true, Some("carl".into())));
    }

    // tests: list containers
    #[test]
    fn the_quadlets_of_the_daemons_account_on_ao02_are_services() {
        // recorded on ao02 (lib/podman/tests/fixtures): aoadm's own Podman runs ao-greptime and ao-collabora
        let cs = vcft_podman::json::containers(include_str!("../../lib/podman/tests/fixtures/ao02-aoadm-ps.json")).unwrap();
        let p = Entry { uri: "podman+node://ao02/user?account=aoadm".into(), ..Entry::default() };
        for c in &cs {
            assert_eq!(class_of(&p, &c.labels, &c.name, &c.image).as_deref(), Some("service"), "{}", c.name);
        }
        // the rootful engine's, as systemd starts them on ao02 (podman run --name keycloak-node|keycloak-pg|keycloak-pooler, cephadm's ceph-<fsid>-<daemon>)
        for n in ["keycloak-node", "keycloak-pg", "keycloak-pooler", "ceph-eae811a6-e465-11f1-994f-b8cef62c8f8e-osd-1", "ceph-eae811a6-e465-11f1-994f-b8cef62c8f8e-mds-cephfs-ao02-jidmjs"] {
            assert_eq!(recognised(n, "").as_deref(), Some("infra"), "{n}");
        }
    }

    #[test]
    fn the_patterns_match_names_and_repositories() {
        assert!(glob("ceph-*", "ceph-abc-mon-ao02") && glob("*-worker[0-9]*", "lab-worker2") && !glob("*-worker[0-9]*", "lab-workerx"));
        assert_eq!(repository("quay.io/ceph/ceph:v19@sha256:00"), "quay.io/ceph/ceph");
        assert_eq!(repository("localhost:5000/web"), "localhost:5000/web", "a registry's port is no tag");
    }

    #[test]
    fn infrastructure_is_read_only_by_default_and_restart_allows_the_restart_only() {
        assert_eq!(default_acts("infra"), "none");
        assert_eq!(default_acts("service"), "all");
        assert!(!allowed("none", "restart container"));
        assert!(allowed("restart", "restart container") && allowed("restart", "start container") && !allowed("restart", "stop container") && !allowed("restart", "delete container") && !allowed("restart", "exec container"));
        assert!(allowed("all", "delete container"));
    }

    #[test]
    fn the_gate_reads_the_classes_of_a_container_a_pod_and_a_workload() {
        let rows = vec![
            json!({ "uri": "podman+node://ao02/system/keycloak-pg", "engine": "podman+node://ao02/system", "pod": "", "class": "infra" }),
            json!({ "uri": "podman:///user/web", "engine": "podman:///user", "pod": "shop", "class": "service" }),
            json!({ "uri": "kubernetes://k:6443/kubevirt/virt-api-1/virt-api", "engine": "kubernetes://k:6443", "pod": "virt-api-1", "namespace": "kubevirt", "workload": "deployment/virt-api", "class": "test" }),
        ];
        assert_eq!(classes_of_target(&rows, "podman+node://ao02/system/keycloak-pg"), ["infra"]);
        assert_eq!(classes_of_target(&rows, "podman:///user/pod/shop"), ["service"]);
        assert_eq!(classes_of_target(&rows, "kubernetes://k:6443/kubevirt/virt-api-1"), ["test"], "a pod: its containers");
        assert_eq!(classes_of_target(&rows, "kubernetes://k:6443/kubevirt/deployment/virt-api"), ["test"], "a workload: its pods' containers");
        assert!(classes_of_target(&rows, "podman:///user/other").is_empty());
        assert!(is_act("restart container") && is_act("delete pod") && !is_act("list containers") && !is_act("create container"));
    }

    #[test]
    fn check_names_an_owner_missing_a_node_not_allowed_and_infrastructure_down() {
        let row = json!({ "class": "lab", "node": "ao02", "state": "running" });
        assert_eq!(findings(&row).len(), 1);
        let row = json!({ "class": "lab", "lab_owner": "anna", "node": "ao02", "state": "running" });
        assert!(findings(&row).is_empty());
        let row = json!({ "class": "infra", "node": "ao02", "state": "exited" });
        assert!(findings(&row)[0].contains("exited"));
        assert!(findings(&json!({ "node": "ao02" })).is_empty(), "no class: no rule");
        assert!(node_allowed("", "ao02") && node_allowed("all", "ao02") && node_allowed("ao01,ao02", "ao02") && !node_allowed("ao01", "ao02") && !node_allowed("!ao02", "ao02") && node_allowed("!ao02", "ao03"));
    }
}
