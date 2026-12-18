//! WASM MODULES run by wasmtime as processes vcft keeps (`wasm:///user`).
//! wasmtime has no daemon and no list of what runs: vcft starts a module
//! detached (`wasmtime run <module>`, its output into a log), writes a
//! record beside it (`<data>/wasm/<name>.json`: the module, the process, the
//! moment the kernel started it) and reads the records back — a module is
//! running while that very process lives. Stop is SIGTERM to that process
//! (then SIGKILL after the time limit); start runs the recorded module
//! again. A module has no shell: the session's answer says so.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{call, failed, refused, tail_of, Act, Base, Call, Client, ErrorKind, Instance, Mode, Result};

/// What vcft keeps of a module it ran.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub name: String,
    pub module: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub pid: u32,
    /// the process's start time in the kernel's ticks (/proc/<pid>/stat):
    /// a pid given to another process later is not this module
    #[serde(default)]
    pub start: u64,
    #[serde(default)]
    pub started: String,
    pub log: String,
}

pub struct Wasm {
    base: Base,
    /// the module the last plan is about (what `run` starts or stops)
    planned: Mutex<Option<Record>>,
}

/// UTC as RFC 3339 from seconds since the epoch.
fn rfc3339(secs: u64) -> String {
    fndn_prim::time::rfc3339(secs as i64)
}

/// The start time of a live process (`None`: gone, or a zombie).
pub fn started_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    let f: Vec<&str> = after.split_whitespace().collect();
    if f.first() == Some(&"Z") {
        return None;
    }
    f.get(19)?.parse().ok()
}

impl Record {
    pub fn alive(&self) -> bool {
        self.pid > 0 && started_ticks(self.pid) == Some(self.start)
    }
}

impl Wasm {
    pub fn new(base: Base) -> Result<Wasm> {
        if base.conn.mode != Mode::User {
            return Err(refused("Wasm modules are processes vcft itself keeps for the calling account: the engine is wasm:///user (on another host, vcft there)"));
        }
        Ok(Wasm { base, planned: Mutex::new(None) })
    }

    fn dir(&self) -> PathBuf {
        self.base.set.data.join("wasm")
    }

    fn records(&self) -> Result<Vec<Record>> {
        let mut out = Vec::new();
        let rd = match std::fs::read_dir(self.dir()) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(failed(ErrorKind::Failed, format!("{}: {e}", self.dir().display()))),
        };
        for f in rd.flatten() {
            let p = f.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&p).map_err(|e| failed(ErrorKind::Failed, format!("{}: {e}", p.display())))?;
            out.push(serde_json::from_str(&text).map_err(|e| failed(ErrorKind::Failed, format!("{} does not parse: {e}", p.display())))?);
        }
        out.sort_by(|a: &Record, b: &Record| a.name.cmp(&b.name));
        Ok(out)
    }

    fn write(&self, r: &Record) -> Result<()> {
        let io = |e: std::io::Error| failed(ErrorKind::Failed, format!("{}: {e}", self.dir().display()));
        std::fs::create_dir_all(self.dir()).map_err(io)?;
        let tmp = self.dir().join(format!(".{}.{}.tmp", r.name, std::process::id()));
        std::fs::write(&tmp, serde_json::to_string_pretty(r).unwrap_or_default()).map_err(io)?;
        std::fs::rename(&tmp, self.dir().join(format!("{}.json", r.name))).map_err(io)
    }

    fn line(&self, r: &Record) -> Call {
        let mut a = vec![self.base.bin("wasmtime"), "run".to_string(), r.module.clone()];
        a.extend(r.args.iter().cloned());
        a
    }

    fn plan_for(&self, r: Record, calls: Vec<Call>) -> Vec<Call> {
        if let Ok(mut p) = self.planned.lock() {
            *p = Some(r);
        }
        calls
    }

    /// Start the module detached, its output into its log; the record written.
    fn spawn(&self, mut r: Record) -> Result<()> {
        let io = |what: &str, e: std::io::Error| failed(ErrorKind::Failed, format!("{what}: {e}"));
        std::fs::create_dir_all(self.dir()).map_err(|e| io(&self.dir().display().to_string(), e))?;
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&r.log).map_err(|e| io(&r.log, e))?;
        let err = log.try_clone().map_err(|e| io(&r.log, e))?;
        let argv = self.line(&r);
        let child = Command::new(&argv[0]).args(&argv[1..]).stdin(Stdio::null()).stdout(log).stderr(err).process_group(0).spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                failed(ErrorKind::NotInstalled, format!("{} is not installed here", argv[0]))
            } else {
                io(&argv[0], e)
            }
        })?;
        r.pid = child.id();
        r.start = started_ticks(r.pid).unwrap_or(0);
        r.started = rfc3339(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
        // the process is the module's own from here on: never waited for
        std::mem::forget(child);
        self.write(&r)
    }

    /// End the module's process: SIGTERM, then SIGKILL after the time limit.
    fn end(&self, r: &Record, timeout: Duration) -> Result<()> {
        if !r.alive() {
            return Ok(());
        }
        let pid = r.pid.to_string();
        self.base.ask(&call(&["kill", "-TERM", &pid]))?;
        let until = Instant::now() + timeout;
        while r.alive() {
            if Instant::now() >= until {
                self.base.ask(&call(&["kill", "-KILL", &pid]))?;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

fn instance(r: &Record) -> Instance {
    let alive = r.alive();
    Instance {
        name: r.name.clone(),
        id: String::new(),
        kind: "container".into(),
        state: if alive { "running" } else { "exited" }.into(),
        status: if alive { format!("process {}", r.pid) } else { "ended".into() },
        image: r.module.clone(),
        created: r.started.clone(),
        labels: [("log".to_string(), r.log.clone())].into_iter().collect(),
        pid: if alive { u64::from(r.pid) } else { 0 },
        ..Instance::default()
    }
}

impl Client for Wasm {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        Ok(self.base.ask(&[self.base.bin("wasmtime"), "--version".to_string()])?.trim().to_string())
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(self.records()?.iter().map(instance).collect())
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        let r = self.records()?.into_iter().find(|r| r.name == i.name).ok_or_else(|| failed(ErrorKind::NotFound, format!("no such module {}", i.name)))?;
        let kill = call(&["kill", "-TERM", &r.pid.to_string()]);
        let run = self.line(&r);
        let calls = match (act, r.alive()) {
            (Act::Start, true) | (Act::Stop, false) => vec![],
            (Act::Start, false) => vec![run],
            (Act::Stop, true) => vec![kill],
            (Act::Restart, true) => vec![kill, run],
            (Act::Restart, false) => vec![run],
        };
        Ok(self.plan_for(r, calls))
    }

    fn plan_absent(&self, name: &str, options: &BTreeMap<String, String>) -> Result<Vec<Call>> {
        let Some(module) = options.get("module").filter(|m| !m.is_empty() && !m.starts_with('-')) else {
            return Err(refused(format!("no module {name} is kept: run it from its file — --container wasm:///user/{name}?module=<file.wasm>")));
        };
        if !std::path::Path::new(module).is_file() {
            return Err(failed(ErrorKind::NotFound, format!("no such module file {module}")));
        }
        let r = Record { name: name.to_string(), module: module.clone(), args: vec![], pid: 0, start: 0, started: String::new(), log: self.dir().join(format!("{name}.log")).display().to_string() };
        let run = self.line(&r);
        Ok(self.plan_for(r, vec![run]))
    }

    fn run(&self, calls: &[Call]) -> Result<()> {
        let Some(r) = self.planned.lock().ok().and_then(|mut p| p.take()) else {
            return Err(failed(ErrorKind::Failed, "nothing was planned"));
        };
        for c in calls {
            if c.first().is_some_and(|w| w == "kill") {
                self.end(&r, self.base.set.timeout.min(Duration::from_secs(10)))?;
            } else {
                self.spawn(r.clone())?;
            }
        }
        Ok(())
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let Some(log) = i.labels.get("log") else { return Ok(String::new()) };
        match std::fs::read(log) {
            Ok(b) => Ok(tail_of(&String::from_utf8_lossy(&b), tail)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(failed(ErrorKind::Failed, format!("{log}: {e}"))),
        }
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let Some(log) = i.labels.get("log") else { return Err(refused(format!("no log of {} is kept", i.name))) };
        let n = if tail > 0 { tail.to_string() } else { "+1".into() };
        let mut w = vec!["tail".to_string(), "-n".into(), n, "-F".into()];
        if i.pid > 0 {
            // until the module's process ends
            w.push(format!("--pid={}", i.pid));
        }
        w.push(log.clone());
        Ok(w)
    }

    fn console(&self, i: &Instance, _command: &str, _tty: bool) -> Result<Call> {
        Err(refused(format!("a Wasm module has no shell and nothing to exec in: {} is one process of this host with the capabilities wasmtime gave it — its output is logs container", i.name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{uri, Settings};
    use std::sync::Arc;

    /// MAKE A FILE THIS TEST WROTE RUNNABLE, without "Text file busy": a file
    /// written by this process is, for a moment, open for writing in every child
    /// another test's thread forks just then (the descriptor is closed at that
    /// child's exec, not at its fork) — and running a file someone holds open for
    /// writing is ETXTBSY. So the file that is run is a fresh copy a child process
    /// (`install`) writes and this process only renames into place: no process of
    /// this test ever holds the executable open for writing.
    fn make_executable(path: impl AsRef<std::path::Path>) {
        let path = path.as_ref();
        let mut fresh = path.as_os_str().to_owned();
        fresh.push(".fresh");
        let st = std::process::Command::new("install").args(["-m", "755"]).arg(path).arg(&fresh).status().expect("run install");
        assert!(st.success(), "install {} failed", path.display());
        std::fs::rename(&fresh, path).unwrap();
    }

    /// A wasmtime that stands in: `run <module>` says so and stays.
    fn engine(dir: &std::path::Path) -> Wasm {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let w = bin.join("wasmtime");
        std::fs::write(&w, "#!/bin/sh\n[ \"$1\" = --version ] && { echo 'wasmtime 51.0.0 (stand-in)'; exit 0; }\necho \"module $2 runs\"\nexec sleep 300\n").unwrap();
        make_executable(&w);
        let set = Settings { path: vec![bin], data: dir.join("data"), ..Settings::default() };
        Wasm::new(Base { conn: uri::engine("wasm:///user").unwrap(), set, runner: Arc::new(crate::run::Real) }).unwrap()
    }

    #[test]
    fn a_module_is_run_listed_stopped_and_started_again() {
        let d = tempfile::tempdir().unwrap();
        let w = engine(d.path());
        assert_eq!(w.version().unwrap(), "wasmtime 51.0.0 (stand-in)");
        assert!(w.list().unwrap().is_empty());
        // not kept and no module named: the answer says how
        assert!(w.plan_absent("hello", &Default::default()).unwrap_err().message.contains("?module=<file.wasm>"));
        let module = d.path().join("hello.wasm");
        std::fs::write(&module, b"\0asm").unwrap();
        let opts: BTreeMap<String, String> = [("module".to_string(), module.display().to_string())].into_iter().collect();
        let plan = w.plan_absent("hello", &opts).unwrap();
        assert_eq!(plan[0][1..].join(" "), format!("run {}", module.display()));
        w.run(&plan).unwrap();
        let l = w.list().unwrap();
        assert_eq!((l[0].name.as_str(), l[0].state.as_str()), ("hello", "running"));
        let pid = l[0].pid as u32;
        assert!(pid > 0 && started_ticks(pid).is_some());
        for _ in 0..40 {
            if !w.logs(&l[0], 0).unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(w.logs(&l[0], 1).unwrap(), format!("module {} runs\n", module.display()));
        assert!(w.plan(&l[0], Act::Start, 10).unwrap().is_empty(), "already running");
        assert_eq!(w.follow(&l[0], 0).unwrap()[..5].join(" "), format!("tail -n +1 -F --pid={pid}"));
        assert_eq!(w.console(&l[0], "", true).unwrap_err().kind, ErrorKind::Refused);
        // stop: that very process, by its pid
        let stop = w.plan(&l[0], Act::Stop, 10).unwrap();
        assert_eq!(stop, vec![call(&["kill", "-TERM", &pid.to_string()])]);
        w.run(&stop).unwrap();
        // the stand-in was this test's child: reaped here (a module vcft started is init's)
        unsafe_reap(pid);
        let l = w.list().unwrap();
        assert_eq!((l[0].state.as_str(), l[0].pid), ("exited", 0));
        assert!(w.plan(&l[0], Act::Stop, 10).unwrap().is_empty());
        // start again: the recorded module
        w.run(&w.plan(&l[0], Act::Start, 10).unwrap()).unwrap();
        let l = w.list().unwrap();
        assert_eq!(l[0].state, "running");
        assert_ne!(l[0].pid as u32, pid);
        w.run(&w.plan(&l[0], Act::Stop, 10).unwrap()).unwrap();
        unsafe_reap(l[0].pid as u32);
    }

    /// Wait until the process is gone or a zombie (the test is its parent).
    fn unsafe_reap(pid: u32) {
        for _ in 0..100 {
            if started_ticks(pid).is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("process {pid} did not end");
    }

    #[test]
    fn a_pid_given_to_another_process_is_not_the_module() {
        let r = Record { name: "x".into(), module: "m.wasm".into(), args: vec![], pid: std::process::id(), start: 1, started: String::new(), log: String::new() };
        assert!(!r.alive(), "this test's pid, another start time");
        assert_eq!(rfc3339(1_795_651_200), "2026-11-26T00:00:00Z");
        assert!(Wasm::new(Base { conn: uri::engine("wasm://h1").unwrap(), set: Settings::default(), runner: Arc::new(crate::run::Real) }).is_err());
    }
}

/// `rfc3339` before `fndn_prim::time` (the old copy) against the primitive over
/// the shared corpus: the answers differ only by the expected divergences.
#[cfg(test)]
mod civil_differential_rfc3339 {
    #[allow(unused_imports)]
    use super::*;

    fn legacy_rfc3339(secs: u64) -> String {
        let (days, rem) = (secs / 86_400, secs % 86_400);
        let z = days as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
    }

    #[test]
    fn same_as_before() {
        fndn_prim::fixtures::assert_divergences("civil", "op/vcft lib/engines wasm.rs rfc3339", &fndn_prim::fixtures::unix_seconds(false), |s| legacy_rfc3339(s.parse().unwrap()), |s| super::rfc3339(s.parse().unwrap()), &[]);
    }
}
