//! STACKS — the containers of one definition, brought up, updated and taken
//! back together: a compose file (compose.rs), the quadlets of a directory
//! (systemd runs them), a Kubernetes YAML (`podman kube play`). vcft keeps
//! the definition in force and the one before, with the images each ran
//! (`$AO_DATA/vcft/stacks/<engine>/<stack>/{current,previous}.json`, mode
//! 0600), so `rollback stack` brings back exactly what was there. A
//! definition that does not come up is taken back by itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_podman::{self as pm, plan, uri, Engine};

use crate::compose::{self, Compose, Service};
use crate::ops::{bad, done, engine_failed, engine_of, engines_of, gather, not_owned, preview, refuse, registry, resolve, say, unreached_note, Ctx, Done, On};
use crate::registry::Entry;
use crate::update::{failed, limit as limit_of, raw, swap_calls, systemctl};
use crate::{events, image, msgs, out};

/// The label compose programs mark a project's containers with.
const PROJECT: &str = "com.docker.compose.project";
const UNIT: &str = "PODMAN_SYSTEMD_UNIT";
/// What a container was made from: another definition makes it again.
const MARK: &str = "ao.vcft.stack";
const QUADLET: &[&str] = &["container", "pod", "network", "volume", "kube", "image", "build"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Stack {
    /// compose · quadlet · kube
    kind: String,
    source: String,
    applied: String,
    /// taken down: its definition is kept
    down: bool,
    compose: Compose,
    /// the quadlets by their file name; a kube YAML as `kube.yaml`
    files: BTreeMap<String, String>,
    /// the image each ran: by service, by reference
    images: BTreeMap<String, String>,
    /// the pods of a kube YAML
    pods: Vec<String>,
    pod_ids: Vec<String>,
}

// ── what is kept ───────────────────────────────────────────────────────

fn dir(engine: &str, name: &str) -> PathBuf {
    let e: String = engine.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    crate::ops::data_dir("", "vcft").join("stacks").join(e).join(name)
}

fn load(engine: &str, name: &str, which: &str) -> Option<Stack> {
    serde_json::from_str(&std::fs::read_to_string(dir(engine, name).join(format!("{which}.json"))).ok()?).ok()
}

/// A file of this account only (a definition may hold passwords).
fn write(p: &Path, t: &str) -> Result<(), String> {
    std::fs::create_dir_all(p.parent().unwrap_or(p)).map_err(|e| e.to_string()).and_then(|_| fndn_prim::durable::atomic_write(p, t.as_bytes(), 0o600).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", p.display()))
}

fn store(engine: &str, name: &str, which: &str, s: &Stack) -> Result<(), String> {
    write(&dir(engine, name).join(format!("{which}.json")), &serde_json::to_string_pretty(s).unwrap_or_default())
}

/// A service's definition as one number (FNV-1a). Of its variables only the
/// names: a label is read by everybody, and a short password is found by trying.
fn mark(x: &Service) -> String {
    let names: Vec<&str> = x.env.iter().map(|e| e.split('=').next().unwrap_or("")).collect();
    let t = format!("{:?}", (&x.image, &x.options, &x.command, names));
    format!("{:016x}", t.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
}

/// Whether a service's container is what its definition makes.
fn as_defined(e: &Engine, x: &Service) -> bool {
    let Ok(v) = raw(e, "container", &x.container) else { return false };
    let env: Vec<&str> = v.pointer("/Config/Env").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    v.pointer(&format!("/Config/Labels/{MARK}")).and_then(Value::as_str) == Some(mark(x).as_str()) && x.env.iter().all(|w| !w.contains('=') || env.contains(&w.as_str()))
}

/// The names of the stacks kept for an engine.
fn kept(engine: &str) -> Vec<String> {
    let d = dir(engine, "x");
    let mut l: Vec<String> = std::fs::read_dir(d.parent().unwrap_or(&d)).into_iter().flatten().flatten().filter(|e| e.path().join("current.json").is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    l
}

// ── a definition, read ─────────────────────────────────────────────────

/// (the stack's own name where it says one, the definition).
fn read(source: &str, name: Option<&str>) -> Result<(String, Stack), String> {
    let p = std::fs::canonicalize(source).map_err(|e| e.to_string())?;
    let text = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let ext = |p: &Path| p.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
    let stem = |p: &Path| p.file_stem().and_then(|e| e.to_str()).unwrap_or("stack").to_string();
    let mut s = Stack { source: p.display().to_string(), ..Default::default() };
    let file = if p.is_dir() {
        let l: Vec<PathBuf> = std::fs::read_dir(&p).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|f| f.is_file()).collect();
        for f in l.iter().filter(|f| QUADLET.contains(&ext(f).as_str())) {
            s.files.insert(f.file_name().unwrap_or_default().to_string_lossy().into_owned(), text(f)?);
        }
        let c = ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"].iter().map(|n| p.join(n)).find(|f| f.is_file());
        if c.is_none() && s.files.is_empty() {
            return Err("it holds no compose file and no quadlets (.container, .pod, .kube …)".into());
        }
        if c.is_some() && !s.files.is_empty() {
            return Err("it holds a compose file and quadlets — name the one meant".into());
        }
        c
    } else if QUADLET.contains(&ext(&p).as_str()) {
        s.files.insert(p.file_name().unwrap_or_default().to_string_lossy().into_owned(), text(&p)?);
        None
    } else {
        Some(p.clone())
    };
    let Some(f) = file else {
        s.kind = "quadlet".into();
        // a kube quadlet names its YAML beside it
        for t in s.files.values().cloned().collect::<Vec<_>>() {
            for y in t.lines().filter_map(|l| l.trim().strip_prefix("Yaml=")).filter(|y| !y.starts_with('/') && !y.contains("..")) {
                let d = if p.is_dir() { p.clone() } else { p.parent().unwrap_or(&p).to_path_buf() };
                s.files.insert(y.trim().to_string(), text(&d.join(y.trim()))?);
            }
        }
        return Ok((name.map(str::to_string).unwrap_or_else(|| stem(&p)), s));
    };
    let t = text(&f)?;
    let home = f.parent().unwrap_or(&f);
    let is_kube = t.lines().any(|l| l.starts_with("apiVersion:"));
    if is_kube {
        s.kind = "kube".into();
        s.files.insert("kube.yaml".into(), t);
        return Ok((name.map(str::to_string).unwrap_or_else(|| stem(&f)), s));
    }
    let n = name.map(str::to_string).or_else(|| compose::named(&t)).unwrap_or_else(|| home.file_name().and_then(|n| n.to_str()).unwrap_or("stack").to_string()).to_ascii_lowercase();
    s.kind = "compose".into();
    s.compose = compose::read(&t, &std::fs::read_to_string(home.join(".env")).unwrap_or_default(), &n, home)?;
    Ok((n, s))
}

/// The images a definition names.
fn references(s: &Stack) -> Vec<String> {
    let mut l: Vec<String> = s.compose.services.iter().map(|x| x.image.clone()).collect();
    for (n, t) in &s.files {
        if n.ends_with(".container") {
            l.extend(t.lines().filter_map(|x| x.trim().strip_prefix("Image=")).map(|x| x.trim().to_string()).filter(|i| !i.ends_with(".image") && !i.ends_with(".build")));
        } else if n.ends_with(".yaml") || n.ends_with(".yml") {
            l.extend(t.lines().filter_map(|x| x.trim().trim_start_matches("- ").strip_prefix("image:")).map(|x| x.trim().trim_matches(['"', '\'']).to_string()));
        }
    }
    l.sort();
    l.dedup();
    l.retain(|i| uri::is_reference(i));
    l
}

/// The names `podman kube play` gives the pods of a Kubernetes YAML: a Pod's
/// own, a workload's with `-pod`.
fn pod_names(yaml: &str) -> Vec<String> {
    use serde::Deserialize as _;
    serde_yaml::Deserializer::from_str(yaml)
        .filter_map(|d| serde_yaml::Value::deserialize(d).ok())
        .filter_map(|v| {
            let n = v.get("metadata")?.get("name")?.as_str()?.to_string();
            match v.get("kind")?.as_str()? {
                "Pod" => Some(n),
                "Deployment" | "DaemonSet" | "Job" => Some(format!("{n}-pod")),
                _ => None,
            }
        })
        .collect()
}

/// The engine's words for a thing another one still uses.
fn in_use(why: &str) -> bool {
    ["in use", "being used", "associated containers", "active endpoints"].iter().any(|w| why.contains(w))
}

// ── up ─────────────────────────────────────────────────────────────────

/// Wait until a container is what is asked: started (its health where it has
/// a check), or — `done` — ended with 0. One that ended with 0 is done.
fn settle(e: &Engine, name: &str, until: &str, limit: Duration) -> Result<String, String> {
    let began = Instant::now();
    loop {
        let d = e.container(name).map_err(|e| e.message)?;
        match (d.state.as_str(), d.health.as_str()) {
            ("exited" | "stopped", _) if d.exit_code == 0 => return Ok("done".into()),
            ("exited" | "stopped" | "dead", _) => return Err(format!("{name} ended (exit {})", d.exit_code)),
            (_, _) if d.restart_count > 0 => return Err(format!("{name} ended and was started again")),
            ("running", "unhealthy") => return Err(format!("the health check of {name} fails")),
            ("running", h) if until != "done" && (h == "healthy" || (h.is_empty() && began.elapsed() >= Duration::from_secs(1)) || (until == "started" && began.elapsed() >= Duration::from_secs(1))) => return Ok(if h.is_empty() { "running".into() } else { format!("running, {h}") }),
            _ => {}
        }
        if began.elapsed() >= limit {
            return Err(format!("{name} is not {} after {} s", if until == "done" { "done" } else { "healthy" }, limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// How one definition is brought up over another.
struct Up<'a> {
    e: &'a Engine,
    name: &'a str,
    limit: Duration,
    /// the images by id, where a former state comes back
    pinned: bool,
}

type Report = Vec<(String, String)>;

impl Up<'_> {
    fn call(&self, c: &[String]) -> Result<String, String> {
        self.e.call(c).map_err(|x| x.message)
    }

    /// The image id a service runs: the recorded one, or its reference's.
    fn image_of(&self, s: &Stack, key: &str, reference: &str) -> Result<String, String> {
        if let Some(i) = s.images.get(key).filter(|_| self.pinned) {
            return if self.e.image_exists(i) { Ok(i.clone()) } else { Err(format!("the image {reference} ({}) it ran is gone from the engine", i.get(..12).unwrap_or(i))) };
        }
        self.e.image(reference).map(|i| i.id).map_err(|x| x.message)
    }

    fn up(&self, old: Option<&Stack>, s: &mut Stack) -> Result<Report, String> {
        match s.kind.as_str() {
            "compose" => self.compose(old, s),
            "quadlet" => self.quadlet(old, s),
            _ => self.kube(old, s),
        }
    }

    fn create(&self, x: &Service, image: &str, name: &str) -> Result<Vec<String>, String> {
        let mut c = vec!["create".to_string(), format!("--name={name}"), "--pull=never".into(), format!("--label={MARK}={}", mark(x))];
        c.extend(x.options.iter().cloned());
        // a variable of several lines has no line of an env file
        c.extend(x.env.iter().filter(|e| e.contains('\n')).map(|e| format!("--env={e}")));
        c.push(image.to_string());
        c.extend(x.command.iter().cloned());
        Ok(c)
    }

    /// The image's own name where that still names it.
    fn word<'a>(&self, x: &'a Service, id: &'a str) -> &'a str {
        if self.e.image(&x.image).is_ok_and(|i| i.id == id) { &x.image } else { id }
    }

    fn made(&self, x: &Service, image: &str, name: &str) -> Result<(), String> {
        let mut c = self.create(x, image, name)?;
        let f = dir("env", self.name).with_extension(std::process::id().to_string());
        let lines: Vec<&str> = x.env.iter().filter(|e| !e.contains('\n')).map(String::as_str).collect();
        if !lines.is_empty() {
            write(&f, &(lines.join("\n") + "\n"))?;
            c.insert(1, format!("--env-file={}", f.display()));
        }
        let r = self.call(&c);
        let _ = std::fs::remove_file(&f);
        r.map(|_| ())
    }

    /// Is the container of this name, if there is one, this stack's? One the
    /// engine does not describe is not.
    fn is_own(&self, container: &str) -> bool {
        self.e.container(container).is_ok_and(|d| d.labels.get(PROJECT).is_some_and(|p| p == self.name))
    }

    fn compose(&self, old: Option<&Stack>, s: &mut Stack) -> Result<Report, String> {
        let c = s.compose.clone();
        // before anything is made: a name somebody else's container has
        for x in &c.services {
            if self.e.container_exists(&x.container) && !self.is_own(&x.container) {
                return Err(format!("a container {} is there that is not this stack's: it is left as it is", x.container));
            }
        }
        let there = |kind: &str, n: &str| self.call(&[kind.into(), "inspect".into(), n.into()]).is_ok();
        for (kind, o) in c.networks.iter().map(|o| ("network", o)).chain(c.volumes.iter().map(|o| ("volume", o))) {
            if !there(kind, &o.name) {
                if o.create.is_empty() {
                    return Err(format!("the {kind} {} is external and not there", o.name));
                }
                self.call(&o.create)?;
            }
        }
        for (n, f) in &c.secrets {
            if Path::new(f).is_file() {
                self.call(&["secret", "create", "--replace", n, f].map(String::from))?;
            } else if !there("secret", n) {
                return Err(format!("the secret {n}: {f} is not there"));
            }
        }
        let mut said = Report::new();
        for x in &c.services {
            for (on, cond) in x.after.iter().filter(|(_, c)| c != "started") {
                let of = c.services.iter().find(|y| y.name == *on).map(|y| y.container.clone()).unwrap_or_default();
                settle(self.e, &of, cond, self.limit)?;
            }
            let image = self.image_of(s, &x.name, &x.image)?;
            s.images.insert(x.name.clone(), image.clone());
            let now = self.e.container(&x.container).ok();
            let same = now.is_some() && as_defined(self.e, x);
            match &now {
                Some(d) if same && d.image_id == image => {
                    if d.state != "running" && !(d.state == "exited" && d.exit_code == 0 && matches!(x.restart.as_str(), "" | "no")) {
                        self.call(&plan::start(&x.container))?;
                    }
                    said.push((x.name.clone(), "unchanged".into()));
                }
                Some(d) => {
                    if d.labels.get(PROJECT).is_none_or(|p| p != self.name) {
                        return Err(format!("a container {} is there that is not this stack's", x.container));
                    }
                    let next = format!("{}-vcft-next", x.container);
                    let _ = self.call(&plan::rm(&next, true));
                    self.made(x, self.word(x, &image), &next)?;
                    let (go, back) = swap_calls(&x.container, &next, true, &x.restart);
                    let r = go.iter().try_for_each(|c| self.call(c).map(|_| ())).and_then(|_| settle(self.e, &x.container, "healthy", self.limit));
                    if let Err(why) = r {
                        for c in &back {
                            let _ = self.e.call(c);
                        }
                        let _ = self.call(&plan::rm(&next, true));
                        return Err(format!("{}: {why}", x.name));
                    }
                    self.call(&plan::rm(&format!("{}-vcft-old", x.container), true))?;
                    said.push((x.name.clone(), "updated".into()));
                }
                None => {
                    self.made(x, self.word(x, &image), &x.container)?;
                    self.call(&plan::start(&x.container)).and_then(|_| settle(self.e, &x.container, "healthy", self.limit)).inspect_err(|_| {
                        let _ = self.e.call(&plan::rm(&x.container, true));
                    })?;
                    said.push((x.name.clone(), "started".into()));
                }
            }
        }
        // the services the new definition does not have any more
        for y in old.map(|o| o.compose.services.as_slice()).unwrap_or_default().iter().filter(|y| !c.services.iter().any(|x| x.container == y.container)) {
            if self.is_own(&y.container) {
                self.call(&plan::rm(&y.container, true))?;
                said.push((y.name.clone(), "removed".into()));
            }
        }
        Ok(said)
    }

    // ── quadlets: systemd runs them ────────────────────────────────────

    fn units_dir(&self) -> PathBuf {
        let base = if self.e.mode == pm::uri::Mode::User && !uri::is_root() {
            std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        } else {
            PathBuf::from("/etc")
        };
        base.join("containers/systemd").join(format!("vcft-{}", self.name))
    }

    fn systemctl(&self, w: &[&str]) -> Result<String, String> {
        systemctl(self.e, w).unwrap_or_else(|| Err("quadlets are systemd's of the engine's own host: run this there".into()))
    }

    fn quadlet(&self, old: Option<&Stack>, s: &mut Stack) -> Result<Report, String> {
        let d = self.units_dir();
        for r in references(s) {
            let id = self.image_of(s, &r, &r)?;
            if self.pinned {
                self.call(&plan::tag(&id, &uri::full_reference(&r)))?;
            }
            s.images.insert(r, id);
        }
        let gone: Vec<&String> = old.filter(|o| o.kind == "quadlet").map(|o| o.files.keys().filter(|k| !s.files.contains_key(*k)).collect()).unwrap_or_default();
        let mut said = Report::new();
        for f in &gone {
            if let Some(u) = unit(f) {
                self.systemctl(&["stop", &u])?;
                said.push((u, "removed".into()));
            }
            let _ = std::fs::remove_file(d.join(f));
        }
        for (f, t) in &s.files {
            std::fs::create_dir_all(&d).and_then(|_| fndn_prim::durable::atomic_write(&d.join(f), t.as_bytes(), 0o644).map_err(|e| std::io::Error::other(e.to_string()))).map_err(|e| format!("{}: {e}", d.join(f).display()))?;
        }
        self.systemctl(&["daemon-reload"])?;
        for (f, t) in &s.files {
            let Some(u) = unit(f).filter(|_| f.ends_with(".container") || f.ends_with(".pod") || f.ends_with(".kube")) else { continue };
            self.systemctl(&["cat", &u]).map_err(|_| format!("systemd makes no unit of {f}: its generator refuses it"))?;
            let same = old.is_some_and(|o| !o.down && o.files.get(f) == Some(t) && o.images == s.images);
            let running = self.systemctl(&["is-active", &u]).is_ok();
            if same && running {
                said.push((u, "unchanged".into()));
                continue;
            }
            self.systemctl(&["restart", &u])?;
            if f.ends_with(".container") {
                let name = t.lines().find_map(|l| l.trim().strip_prefix("ContainerName=")).map(|n| n.trim().to_string()).unwrap_or_else(|| format!("systemd-{}", f.trim_end_matches(".container")));
                settle(self.e, &name, "healthy", self.limit)?;
            }
            said.push((u, if running { "updated" } else { "started" }.into()));
        }
        Ok(said)
    }

    // ── a Kubernetes YAML ──────────────────────────────────────────────

    fn kube(&self, old: Option<&Stack>, s: &mut Stack) -> Result<Report, String> {
        let mut t = s.files.get("kube.yaml").cloned().unwrap_or_default();
        // `--replace` takes away whatever pod has the name
        for n in pod_names(&t) {
            if let Ok(p) = self.e.pod(&n) {
                if !old.is_some_and(|o| o.pod_ids.contains(&p.id)) && !s.pod_ids.contains(&p.id) {
                    return Err(format!("a pod {n} is there that is not this stack's: it is left as it is"));
                }
            }
        }
        for r in references(s) {
            let id = self.image_of(s, &r, &r)?;
            if self.pinned {
                t = t.lines().map(|l| if l.contains("image:") && l.contains(&r) { l.replace(&r, &format!("localhost/vcft-previous/{}:latest", id.get(..12).unwrap_or(&id))) } else { l.to_string() }).collect::<Vec<_>>().join("\n");
                self.call(&plan::tag(&id, &format!("localhost/vcft-previous/{}:latest", id.get(..12).unwrap_or(&id))))?;
            }
            s.images.insert(r, id);
        }
        let f = dir("kube", self.name).with_extension("yaml");
        write(&f, &t)?;
        let r = self.call(&["kube", "play", "--replace", "--quiet", &f.display().to_string()].map(String::from));
        let _ = std::fs::remove_file(&f);
        let o = r?;
        let mut said = Report::new();
        s.pods.clear();
        s.pod_ids.clear();
        let mut on = false;
        for l in o.lines().map(str::trim) {
            on = if l.ends_with(':') { matches!(l, "Pod:" | "Pods:") } else { on };
            if on && !l.is_empty() && l.chars().all(|c| c.is_ascii_hexdigit()) {
                let p = self.e.pod(l).map_err(|x| x.message)?;
                s.pods.push(p.name.clone());
                s.pod_ids.push(p.id);
                for (c, _) in &p.containers {
                    settle(self.e, c, "healthy", self.limit)?;
                }
                said.push((p.name.clone(), if old.is_some_and(|o| o.pods.contains(&p.name)) { "updated" } else { "started" }.into()));
            }
        }
        for p in old.map(|o| o.pods.as_slice()).unwrap_or_default().iter().filter(|p| !s.pods.contains(p)) {
            self.call(&plan::pod_rm(p, true))?;
            said.push((p.clone(), "removed".into()));
        }
        Ok(said)
    }

    /// Everything of it stopped and removed, the volumes on demand only: only
    /// what is this stack's, by its mark, not by its name. What another
    /// container still uses stays and is named; everything else that stays is
    /// the error, when all of it was tried. `fresh`: a first start that failed
    /// — its pods are known by their names alone.
    fn down(&self, s: &Stack, volumes: bool, fresh: bool) -> Result<Vec<String>, String> {
        let (mut left, mut errs): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let mut away = |what: String, kind: &str, name: &str, c: &[String]| {
            if let Err(w) = self.call(c) {
                // only the engine's word that it is not there: an engine that does not answer has not said so
                if self.e.call(&[kind, "inspect", name].map(String::from)).is_err_and(|x| x.kind == pm::ErrorKind::NotFound) {
                    // not there (any more)
                } else if in_use(&w) {
                    left.push(what);
                } else {
                    errs.push(format!("{what}: {w}"));
                }
            }
        };
        match s.kind.as_str() {
            "compose" => {
                for x in s.compose.services.iter().rev().filter(|x| self.is_own(&x.container)) {
                    away(format!("the container {}", x.container), "container", &x.container, &plan::rm(&x.container, true));
                }
                let made = |l: &[compose::Object]| l.iter().filter(|o| !o.create.is_empty()).map(|o| o.name.clone()).collect::<Vec<_>>();
                for n in made(&s.compose.networks) {
                    away(format!("the network {n}"), "network", &n, &plan::network_rm(&n, false));
                }
                if volumes {
                    for v in made(&s.compose.volumes) {
                        away(format!("the volume {v}"), "volume", &v, &plan::volume_rm(&v, false));
                    }
                    for (n, _) in &s.compose.secrets {
                        away(format!("the secret {n}"), "secret", n, &["secret", "rm", n].map(String::from));
                    }
                }
            }
            "quadlet" => {
                let mut stay = Vec::new();
                for u in s.files.keys().filter_map(|f| unit(f)) {
                    if let Err(w) = self.systemctl(&["stop", &u]) {
                        // a unit systemd does not run (never made, ended) is stopped
                        if self.systemctl(&["is-active", &u]).is_ok() {
                            stay.push(format!("{u} runs on: {w}"));
                        }
                    }
                }
                if !stay.is_empty() {
                    // its files stay with it: systemd still knows how to stop it
                    return Err(stay.join("; "));
                }
                match std::fs::remove_dir_all(self.units_dir()) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", self.units_dir().display())),
                    _ => {}
                }
                self.systemctl(&["daemon-reload"])?;
                if volumes {
                    for v in s.files.iter().filter(|(f, _)| f.ends_with(".volume")) {
                        let n = v.1.lines().find_map(|l| l.trim().strip_prefix("VolumeName=")).map(|n| n.trim().to_string()).unwrap_or_else(|| format!("systemd-{}", v.0.trim_end_matches(".volume")));
                        away(format!("the volume {n}"), "volume", &n, &plan::volume_rm(&n, false));
                    }
                }
            }
            _ => {
                let mut pods = s.pods.clone();
                if fresh {
                    pods.extend(pod_names(s.files.get("kube.yaml").map(String::as_str).unwrap_or("")));
                    pods.sort();
                    pods.dedup();
                }
                for p in &pods {
                    // another pod that has taken the name since is not this stack's
                    let other = !fresh && !s.pod_ids.is_empty() && self.e.pod(p).is_ok_and(|x| !s.pod_ids.contains(&x.id));
                    if !other {
                        away(format!("the pod {p}"), "pod", p, &plan::pod_rm(p, true));
                    }
                }
            }
        }
        if errs.is_empty() { Ok(left) } else { Err(format!("still there: {}", errs.join("; "))) }
    }
}

// ── failover (failover.rs) ─────────────────────────────────────────────

/// The definition vcft keeps of a stack it brought up — what container
/// failover keeps in the estate store.
pub(crate) fn kept_definition(engine: &str, name: &str) -> Option<Value> {
    load(engine, name, "current").and_then(|s| serde_json::to_value(s).ok())
}

/// The containers of a stack on its engine now.
pub(crate) fn containers_of(on: &On) -> Result<Vec<String>, String> {
    let cs = on.engine.containers().map_err(|e| e.message)?;
    let mut l: Vec<String> = rows(&on.entry, &cs).into_iter().find(|v| v["name"] == on.name.as_str()).map(|v| v["containers"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(str::to_string)).collect()).unwrap_or_default();
    // in the order they start
    let order = load(&on.entry.uri, &on.name, "current").map(|s| s.compose.services.into_iter().map(|x| x.container).collect::<Vec<_>>()).unwrap_or_default();
    l.sort_by_key(|n| order.iter().position(|o| o == n).unwrap_or(order.len()));
    Ok(l)
}

// ── a move (moving.rs) ─────────────────────────────────────────────────

/// What speaks against moving a stack with this definition and these
/// containers of it: only a compose stack that is up whole is vcft's to move.
pub(crate) fn against_move(def: &Value, there: &[String]) -> Result<Vec<String>, String> {
    let s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    let mut no = Vec::new();
    match s.kind.as_str() {
        "compose" => {}
        "kube" => no.push(format!("it is a Kubernetes YAML's: `aoex vcft migrate pod` moves its pods ({}), or `aoex vcft apply stack` brings it up there", s.pods.join(", "))),
        k => no.push(format!("it is a {k} stack: systemd of this host runs it — `aoex vcft apply stack` brings it up there, `aoex vcft delete stack` takes it off here")),
    }
    if s.down {
        no.push("it is down: there is nothing to move — `aoex vcft apply stack` brings it up on the other host".into());
    } else {
        no.extend(s.compose.services.iter().filter(|x| !there.contains(&x.container)).map(|x| format!("the service {} has no container here: `aoex vcft update stack` brings it back first", x.name)));
        no.extend(there.iter().filter(|c| s.kind == "compose" && !s.compose.services.iter().any(|x| x.container == **c)).map(|c| format!("the container {c} is of no service of it: delete it first")));
    }
    Ok(no)
}

/// Asked on the other host: a stack of that name, a secret it needs.
pub(crate) fn against_arrival(e: &Engine, engine: &str, name: &str, def: &Value) -> Result<Vec<String>, String> {
    let s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    let mut no = Vec::new();
    if load(engine, name, "current").is_some() {
        no.push(format!("a stack {name} is kept there already: `aoex vcft delete stack` there first"));
    }
    no.extend(s.compose.secrets.iter().filter(|(n, _)| e.call(&["secret".into(), "exists".into(), n.clone()]).is_err()).map(|(n, _)| format!("the secret {n} is not there")));
    Ok(no)
}

/// ITS CONTAINERS MADE there from the stack's definition, not started, each
/// of the image `pulls` names for it.
pub(crate) fn make_there(e: &Engine, name: &str, def: &Value, pulls: &BTreeMap<String, String>, undo: &mut Vec<Vec<String>>) -> Result<(), String> {
    let s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    let up = Up { e, name, limit: Duration::ZERO, pinned: false };
    for x in &s.compose.services {
        let image = pulls.get(&x.container).ok_or_else(|| format!("the image of {} is not known", x.container))?;
        up.made(x, image, &x.container).map_err(|w| format!("{}: {w}", x.container))?;
        undo.push(plan::rm(&x.container, true));
    }
    Ok(())
}

/// The networks its definition makes, where they are not.
pub(crate) fn networks_there(e: &Engine, def: &Value, undo: &mut Vec<Vec<String>>) -> Result<(), String> {
    let s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    for o in s.compose.networks.iter().filter(|o| !o.create.is_empty()) {
        if e.call(&["network".into(), "exists".into(), o.name.clone()]).is_err() {
            e.call(&o.create).map_err(|x| format!("the network {}: {}", o.name, x.message))?;
            undo.push(plan::network_rm(&o.name, false));
        }
    }
    Ok(())
}

/// A moved stack runs here now: its definition is this engine's to keep.
pub(crate) fn arrived(e: &Engine, engine: &str, name: &str, def: &Value) -> Result<(), String> {
    let mut s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    for x in &s.compose.services {
        if let Some(i) = raw(e, "container", &x.container).ok().and_then(|c| c["Image"].as_str().map(str::to_string)) {
            s.images.insert(x.name.clone(), i);
        }
    }
    s.applied = events::now();
    store(engine, name, "current", &s)
}

/// What is kept of a stack is gone with it: it moved away, or its arrival
/// is taken back.
pub(crate) fn forget(engine: &str, name: &str) -> Result<(), String> {
    match std::fs::remove_dir_all(dir(engine, name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// The networks its definition made, removed where nothing uses them.
pub(crate) fn networks_away(e: &Engine, def: &Value) {
    if let Ok(s) = serde_json::from_value::<Stack>(def.clone()) {
        for o in s.compose.networks.iter().filter(|o| !o.create.is_empty()) {
            let _ = e.call(&plan::network_rm(&o.name, false));
        }
    }
}

/// A FAILED-OVER STACK brought up on this node from the definition the
/// estate keeps: as `apply stack` does it — what does not come up is taken
/// back by itself, and this node keeps the definition from then on.
pub(crate) fn bring_up(ctx: &Ctx, entry: &Entry, e: &Engine, name: &str, def: &Value) -> Result<(), String> {
    let s: Stack = serde_json::from_value(def.clone()).map_err(|x| format!("the stack's definition: {x}"))?;
    let on = On { uri: uri::object_uri(&entry.uri, "stack", name), entry: entry.clone(), engine: e.clone(), name: name.to_string() };
    change(ctx, &on, s, true, false, Duration::from_secs(300)).map_err(|c| format!("the stack did not come up here (exit {c})"))
}

/// A failover stack's units stopped (a quadlet's: systemd would start them
/// again); `remove` = taken down as `stop stack` does, its volumes kept.
pub(crate) fn stop_units(e: &Engine, def: &Value, name: &str, remove: bool) -> Result<(), String> {
    let s = serde_json::from_value::<Stack>(def.clone()).map_err(|x| format!("the definition of the stack {name} is not read: {x}"))?;
    let up = Up { e, name, limit: Duration::from_secs(60), pinned: false };
    if remove {
        return up.down(&s, false, false).map(|_| ());
    }
    if s.kind == "quadlet" {
        for u in s.files.keys().filter_map(|f| unit(f)) {
            if let Err(w) = up.systemctl(&["stop", &u]) {
                if up.systemctl(&["is-active", &u]).is_ok() {
                    return Err(format!("{u} runs on: {w}"));
                }
            }
        }
    }
    Ok(())
}

/// The unit systemd makes of a quadlet.
fn unit(f: &str) -> Option<String> {
    let (n, e) = f.rsplit_once('.')?;
    match e {
        "container" | "kube" => Some(format!("{n}.service")),
        "pod" | "network" | "volume" | "image" | "build" => Some(format!("{n}-{e}.service")),
        _ => None,
    }
}

// ── the commands ───────────────────────────────────────────────────────

fn summary(said: &Report) -> String {
    said.iter().map(|(n, w)| format!("{n} {w}")).collect::<Vec<_>>().join(", ")
}

/// Bring `s` up over what is there; take it back when it does not come up.
fn change(ctx: &Ctx, on: &On, mut s: Stack, pull: bool, pinned: bool, limit: Duration) -> Done {
    let old = load(&on.entry.uri, &on.name, "current");
    let live = old.as_ref().filter(|o| !o.down);
    if let Some(o) = &old {
        if o.kind != s.kind {
            return Err(refuse(ctx, &on.uri, &format!("it is a {} stack: take it down before a {} one has its name", o.kind, s.kind)));
        }
    }
    let up = Up { e: &on.engine, name: &on.name, limit, pinned };
    let before = match live { Some(_) => "up", None => "down" };
    if ctx.dry {
        let mut calls: Vec<Vec<String>> = references(&s).iter().filter(|r| pull || (!pinned && !on.engine.image_exists(r))).map(|r| plan::pull(r)).collect();
        match s.kind.as_str() {
            "compose" => {
                for x in &s.compose.services {
                    let same = as_defined(&on.engine, x);
                    if !same || pinned {
                        calls.push(up.create(x, s.images.get(&x.name).filter(|_| pinned).unwrap_or(&x.image), &x.container).unwrap_or_default());
                    }
                }
            }
            "kube" => calls.push(["kube", "play", "--replace", &s.source].map(String::from).to_vec()),
            _ => {}
        }
        let how = if s.kind == "quadlet" { format!("{} quadlet(s) would be written to {} and their units started", s.files.len(), up.units_dir().display()) } else { "the stack would be brought up, an unchanged container left as it is".to_string() };
        return preview(ctx, &on.engine, &on.uri, &calls, before, &how);
    }
    if !pinned {
        for r in references(&s) {
            let policy = s.compose.services.iter().find(|x| x.image == r).map(|x| x.pull.as_str()).unwrap_or("missing");
            let wants = (pull || policy == "always") && !r.starts_with("localhost/") && policy != "never";
            if wants || !on.engine.image_exists(&r) {
                image::pull_verified(ctx, &on.entry, &on.engine, &r, "")?;
            }
            crate::checks::podman(ctx, &on.uri, &on.engine, &r)?;
        }
    }
    s.applied = events::now();
    s.down = false;
    let no = |why: String| failed(ctx, &on.uri, &why);
    match up.up(live, &mut s) {
        Ok(said) => {
            // the images of the former one stay: what a prune deletes has no name
            if let Some(o) = &old {
                for (k, i) in &o.images {
                    let _ = on.engine.call(&plan::tag(i, &format!("localhost/vcft-previous/{}-{}:latest", on.name, k.rsplit('/').next().unwrap_or(k).replace([':', '@'], "-"))));
                }
                let changed = o.compose != s.compose || o.files != s.files || o.images != s.images;
                if changed {
                    store(&on.entry.uri, &on.name, "previous", o).map_err(no)?;
                }
            }
            store(&on.entry.uri, &on.name, "current", &s).map_err(no)?;
            let by: BTreeMap<_, _> = said.iter().cloned().collect();
            done(ctx, &on.uri, before, "up", &summary(&said), json!({ "kind": s.kind, "services": by }))
        }
        Err(why) => {
            let tail = match live.cloned() {
                Some(mut o) => match (Up { pinned: true, ..up }).up(Some(&s), &mut o) {
                    Ok(_) => "; the former definition is back".to_string(),
                    Err(e) => format!("; the former definition did not come back either: {e}"),
                },
                None => match up.down(&s, false, true) {
                    Ok(_) => "; what had started is removed".to_string(),
                    Err(e) => format!("; what had started is not removed: {e}"),
                },
            };
            Err(no(format!("{why}{tail}")))
        }
    }
}

pub fn apply(ctx: &Ctx, source: Option<&String>, target: Option<&String>, name: Option<&String>, pull: bool, timeout: Option<&String>) -> Done {
    let given = source.map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or("");
    let limit = limit_of(timeout)?;
    let (entry, engine) = engine_of(&registry()?, target)?;
    let (name, s) = read(given, name.map(|n| n.trim()).filter(|n| !n.is_empty())).map_err(|e| bad("source", given, &e))?;
    if !uri::is_name(&name) {
        return Err(bad("name", &name, "letters, digits, _ . -"));
    }
    let on = On { uri: uri::object_uri(&entry.uri, "stack", &name), entry, engine, name };
    allowed(ctx, &on, "update container")?;
    change(ctx, &on, s, pull, false, limit)
}

/// The stack a its object flag names and what is kept of it.
fn named(ctx: &Ctx, target: Option<&String>) -> Result<(On, Stack), u8> {
    let on = resolve(&registry()?, target, "stack")?;
    match load(&on.entry.uri, &on.name, "current") {
        Some(s) => Ok((on, s)),
        None => Err(refuse(ctx, &on.uri, "vcft did not bring it up — apply stack does (list stacks shows the others' too)")),
    }
}

/// An AO family's containers are changed by that family only, and a
/// container's class says what may be done with it.
fn allowed(ctx: &Ctx, on: &On, act: &str) -> Result<(), u8> {
    let cs = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "stack", &on.name, &e))?;
    let names: Vec<String> = rows(&on.entry, &cs).into_iter().find(|v| v["name"] == on.name.as_str()).map(|v| v["containers"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(str::to_string)).collect()).unwrap_or_default();
    cs.iter().filter(|c| names.contains(&c.name)).try_for_each(|c| {
        not_owned(ctx, &on.uri, &c.labels)?;
        crate::classes::gate_target(ctx, act, Some(&uri::object_uri(&on.entry.uri, "container", &c.name))).unwrap_or(Ok(()))
    })
}

pub fn update(ctx: &Ctx, target: Option<&String>, timeout: Option<&String>) -> Done {
    let limit = limit_of(timeout)?;
    let (on, s) = named(ctx, target)?;
    allowed(ctx, &on, "update container")?;
    change(ctx, &on, s, true, false, limit)
}

pub fn rollback(ctx: &Ctx, target: Option<&String>, timeout: Option<&String>) -> Done {
    let limit = limit_of(timeout)?;
    let (on, _) = named(ctx, target)?;
    allowed(ctx, &on, "update container")?;
    let Some(p) = load(&on.entry.uri, &on.name, "previous") else {
        return Err(refuse(ctx, &on.uri, "there is no former definition of it"));
    };
    change(ctx, &on, p, false, true, limit)
}

pub fn down(ctx: &Ctx, target: Option<&String>, delete: bool, force: bool) -> Done {
    let (on, mut s) = named(ctx, target)?;
    allowed(ctx, &on, "delete container")?;
    let before = if s.down { "down" } else { "up" };
    if delete && !force && !s.down {
        return Err(refuse(ctx, &on.uri, "it is up — take it down first (stop stack), or --force true"));
    }
    let what = if delete { "its containers, networks and volumes would be deleted, and what vcft keeps of it" } else { "its containers and networks would be removed; its volumes and its definition stay" };
    if ctx.dry {
        let calls: Vec<Vec<String>> = s.compose.services.iter().map(|x| plan::rm(&x.container, true)).chain(s.pods.iter().map(|p| plan::pod_rm(p, true))).collect();
        return preview(ctx, &on.engine, &on.uri, &calls, before, what);
    }
    let no = |why: String| failed(ctx, &on.uri, &why);
    let left = Up { e: &on.engine, name: &on.name, limit: Duration::ZERO, pinned: false }.down(&s, delete, false).map_err(no)?;
    let left = if left.is_empty() { String::new() } else { format!("{} stay: another container uses them", left.join(", ")) };
    if delete {
        std::fs::remove_dir_all(dir(&on.entry.uri, &on.name)).map_err(|e| no(e.to_string()))?;
        return done(ctx, &on.uri, before, "deleted", &left, Value::Null);
    }
    s.down = true;
    store(&on.entry.uri, &on.name, "current", &s).map_err(no)?;
    done(ctx, &on.uri, before, "down", &format!("its volumes and its definition stay{}{left}", if left.is_empty() { "" } else { "; " }), Value::Null)
}

/// One engine's stacks: vcft's own, the compose projects and the systemd
/// units others made — each with its containers.
fn rows(entry: &Entry, cs: &[pm::json::Container]) -> Vec<Value> {
    let part = |c: &pm::json::Container| json!({ "name": c.name, "uri": uri::object_uri(&entry.uri, "container", &c.name), "service": c.labels.get("com.docker.compose.service"), "image": c.image, "state": c.state });
    let mut own: BTreeMap<String, (Value, Vec<Value>)> = BTreeMap::new();
    for n in kept(&entry.uri) {
        let Some(s) = load(&entry.uri, &n, "current") else { continue };
        let prev = load(&entry.uri, &n, "previous").map(|p| p.applied);
        own.insert(n.clone(), (json!({ "kind": s.kind, "source": s.source, "applied": s.applied, "down": s.down, "previous": prev, "by": "vcft" }), vec![]));
        let units: Vec<String> = s.files.keys().filter_map(|f| unit(f)).collect();
        let mine = |c: &&pm::json::Container| !c.infra && ((!c.pod.is_empty() && s.pod_ids.contains(&c.pod)) || c.labels.get(UNIT).is_some_and(|u| units.contains(u)) || (s.kind == "compose" && c.labels.get(PROJECT) == Some(&n)));
        own.entry(n.clone()).and_modify(|e| e.1 = cs.iter().filter(mine).map(part).collect());
    }
    let seen: Vec<String> = own.values().flat_map(|(_, l)| l.iter().filter_map(|c| c["name"].as_str().map(str::to_string))).collect();
    for c in cs.iter().filter(|c| !c.infra && !seen.contains(&c.name)) {
        let (n, kind) = match (c.labels.get(PROJECT).or(c.labels.get("io.podman.compose.project")), c.labels.get(UNIT)) {
            (Some(p), _) => (p.clone(), "compose"),
            (_, Some(u)) => (u.trim_end_matches(".service").to_string(), "unit"),
            _ => continue,
        };
        own.entry(n).or_insert_with(|| (json!({ "kind": kind, "by": "others" }), vec![])).1.push(part(c));
    }
    own.into_iter()
        .map(|(n, (mut v, l))| {
            let up = l.iter().filter(|c| c["state"] == "running").count();
            v["uri"] = json!(uri::object_uri(&entry.uri, "stack", &n));
            v["name"] = json!(n);
            v["engine"] = json!(entry.uri);
            v["state"] = json!(if l.is_empty() || v["down"] == true { "down".to_string() } else { format!("{up}/{} running", l.len()) });
            v["containers"] = json!(l);
            v
        })
        .collect()
}

pub fn list(ctx: &Ctx, target: Option<&String>) -> Done {
    let entries = engines_of(&registry()?, target)?;
    let entries: Vec<Entry> = entries.into_iter().filter(|e| !crate::platform::is_api(&e.uri)).collect();
    let (got, mut unreached) = gather(&entries, |x| x.containers())?;
    let mut l: Vec<Value> = got.iter().flat_map(|(e, cs)| rows(e, cs)).collect();
    let (more, _, not) = crate::swarm::stack_rows(&entries);
    l.extend(more);
    unreached.extend(not);
    let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let lines: Vec<Vec<String>> = l.iter().map(|v| vec![t(v, "name"), t(v, "kind"), t(v, "state"), t(v, "applied"), t(v, "by"), t(v, "engine")]).collect();
    ctx.report(&json!({ "stacks": l, "unreached": unreached }), &format!("{}{}", out::table(&["STACK", "KIND", "STATE", "APPLIED", "BY", "ENGINE"], &lines), unreached_note(&unreached)));
    Ok(())
}

pub fn show(ctx: &Ctx, target: Option<&String>) -> Done {
    let on = resolve(&registry()?, target, "stack")?;
    let cs = on.engine.containers().map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "stack", &on.name, &e))?;
    let Some(mut v) = rows(&on.entry, &cs).into_iter().find(|v| v["name"] == on.name.as_str()) else {
        say(msgs::FAILED, &[("command", &ctx.command), ("target", &on.uri), ("reason", "the engine has no such stack")]);
        return Err(1);
    };
    // the definition, without the values of its variables
    if let Some(s) = load(&on.entry.uri, &on.name, "current") {
        v["services"] = s.compose.services.iter().map(|x| json!({ "name": x.name, "image": x.image, "container": x.container, "options": x.options, "command": x.command, "variables": x.env.iter().map(|e| e.split('=').next().unwrap_or("")).collect::<Vec<_>>() })).collect();
        v["files"] = json!(s.files.keys().collect::<Vec<_>>());
    }
    let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let lines: Vec<Vec<String>> = v["containers"].as_array().into_iter().flatten().map(|c| vec![t(c, "service"), t(c, "name"), t(c, "state"), t(c, "image")]).collect();
    let text = format!("{} — {}, {}\nsource: {}\napplied: {}\nformer definition: {}\n{}", on.uri, t(&v, "kind"), t(&v, "state"), t(&v, "source"), t(&v, "applied"), v["previous"].as_str().unwrap_or("none"), out::table(&["SERVICE", "CONTAINER", "STATE", "IMAGE"], &lines));
    ctx.report(&v, &text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: list stacks, show stack
    #[test]
    fn a_stack_others_made_is_its_containers_and_how_many_run() {
        let c = |name: &str, state: &str, labels: &[(&str, &str)]| pm::json::Container { name: name.into(), state: state.into(), labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() };
        // an engine vcft keeps no stack of
        let e = Entry { uri: "podman://unit-test.invalid".into(), ..Default::default() };
        let cs = [c("shop-web-1", "running", &[(PROJECT, "shop"), ("com.docker.compose.service", "web")]), c("shop-db-1", "exited", &[(PROJECT, "shop")]), c("job", "exited", &[(UNIT, "job.service")]), c("alone", "running", &[])];
        let l = rows(&e, &cs);
        let of = |n: &str| l.iter().find(|v| v["name"] == n).unwrap_or_else(|| panic!("{n}: {l:?}"));
        assert_eq!(l.len(), 2, "a container of no stack is none: {l:?}");
        assert_eq!((of("shop")["kind"].as_str(), of("shop")["state"].as_str(), of("shop")["by"].as_str()), (Some("compose"), Some("1/2 running"), Some("others")));
        assert_eq!(of("shop")["containers"][0]["service"], "web");
        assert_eq!((of("job")["kind"].as_str(), of("job")["state"].as_str()), (Some("unit"), Some("0/1 running")));
    }

    // tests: apply stack
    #[test]
    fn the_pods_a_kubernetes_yaml_makes_are_known_by_name() {
        let y = "apiVersion: v1\nkind: Pod\nmetadata: {name: web}\n---\napiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: api\n---\nkind: ConfigMap\nmetadata: {name: c}\n---\n";
        assert_eq!(pod_names(y), ["web", "api-pod"]);
        assert!(pod_names("").is_empty());
        assert!(in_use("Error: volume data is being used by the following container(s): x") && !in_use("permission denied"));
    }

    // tests: apply stack, update stack, rollback stack
    #[test]
    fn a_containers_mark_changes_with_its_definition_and_holds_no_value() {
        let x = Service { name: "web".into(), image: "nginx:1".into(), env: vec!["PW=one".into()], ..Default::default() };
        let m = mark(&x);
        assert_eq!(m, mark(&Service { env: vec!["PW=two".into()], after: vec![("db".into(), "started".into())], ..x.clone() }));
        for other in [Service { image: "nginx:2".into(), ..x.clone() }, Service { env: vec!["PX=one".into()], ..x.clone() }, Service { options: vec!["--publish=80:80".into()], ..x.clone() }] {
            assert_ne!(m, mark(&other));
        }
    }

    // tests: migrate stack
    #[test]
    fn a_stack_moves_only_whole_and_only_when_it_is_a_compose_file_s_and_up() {
        let service = |n: &str| Service { name: n.into(), container: format!("shop-{n}-1"), ..Default::default() };
        let shop = Stack { kind: "compose".into(), compose: Compose { services: vec![service("db"), service("web")], ..Default::default() }, ..Default::default() };
        let no = |s: &Stack, there: &[&str]| against_move(&json!(s), &there.iter().map(|c| c.to_string()).collect::<Vec<_>>()).unwrap();
        let both = ["shop-db-1", "shop-web-1"];
        assert!(no(&shop, &both).is_empty());
        let l = no(&shop, &["shop-web-1"]);
        assert!(l.len() == 1 && l[0].contains("the service db has no container here"), "{l:?}");
        let l = no(&shop, &["shop-db-1", "shop-web-1", "shop-old-1"]);
        assert!(l.len() == 1 && l[0].contains("the container shop-old-1 is of no service of it"), "{l:?}");
        let l = no(&Stack { down: true, ..shop.clone() }, &[]);
        assert!(l.len() == 1 && l[0].contains("it is down"), "{l:?}");
        let l = no(&Stack { kind: "kube".into(), pods: vec!["api-pod".into()], ..Default::default() }, &["api-pod-api"]);
        assert!(l.len() == 1 && l[0].contains("migrate pod") && l[0].contains("api-pod"), "{l:?}");
        assert!(no(&Stack { kind: "quadlet".into(), ..Default::default() }, &[])[0].contains("systemd of this host runs it"));
        assert!(against_move(&json!("no stack"), &[]).is_err());
    }

    // tests: apply stack
    #[test]
    fn a_stacks_definition_is_whole_on_the_disk_before_it_has_its_name() {
        let d = tempfile::tempdir().unwrap();
        let before = fndn_prim::durable::written_here();
        write(&d.path().join("e/shop/now.json"), "{}").unwrap();
        assert!(fndn_prim::durable::written_here() > before, "not written through fndn_prim::durable");
    }
}
