//! THE PROCESSES VCFT KEEPS — WasmEdge and Spin have no daemon and no list
//! of what runs: vcft starts a module or an application detached (its
//! output into a log), writes a record beside it (`<data>/<engine>/<name>.json`:
//! what runs, the process, the moment the kernel started it) and reads the
//! records back — it is running while that very process lives. Stop is
//! SIGTERM to that process (then SIGKILL after the time limit); start runs
//! the recorded one again. The same shape as the wasmtime modules of the
//! engines crate.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{call, failed, refused, tail_of, Act, Base, Call, Client, ErrorKind, Instance, Mode, Result};

/// What vcft keeps of a module or an application it ran.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub name: String,
    /// the module file, the application's directory, manifest or registry reference
    pub source: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// the address it listens on (Spin)
    #[serde(default)]
    pub listen: String,
    #[serde(default)]
    pub pid: u32,
    /// the process's start time in the kernel's ticks (/proc/<pid>/stat):
    /// a pid given to another process later is not this one
    #[serde(default)]
    pub start: u64,
    #[serde(default)]
    pub started: String,
    pub log: String,
}

/// What an engine of kept processes is.
pub struct Kind {
    /// the scheme and the directory under vcft's data
    pub scheme: &'static str,
    /// its program
    pub tool: &'static str,
    /// what it runs, in an answer (`module`, `application`)
    pub what: &'static str,
    /// the option of the target that names it (`module`, `from`)
    pub option: &'static str,
    /// the command line that runs a record
    pub line: fn(&Base, &Record) -> Call,
    /// the record of a new one from the target's options
    pub record: fn(&str, &BTreeMap<String, String>) -> Result<Record>,
    /// why there is no session
    pub no_shell: &'static str,
}

pub struct Kept {
    base: Base,
    kind: Kind,
    /// the one the last plan is about (what `run` starts or stops)
    planned: Mutex<Option<Record>>,
}

/// UTC as RFC 3339 from seconds since the epoch.
pub fn rfc3339(secs: u64) -> String {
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

impl Kept {
    pub fn new(base: Base, kind: Kind) -> Result<Kept> {
        if base.conn.mode != Mode::User {
            return Err(refused(format!("{} {}s are processes vcft itself keeps for the calling account: the engine is {}:///user (on another host, vcft there); the containers of its containerd shim are {}://<host>?via=containerd", kind.tool, kind.what, kind.scheme, kind.scheme)));
        }
        Ok(Kept { base, kind, planned: Mutex::new(None) })
    }

    fn dir(&self) -> PathBuf {
        self.base.set.data.join(self.kind.scheme)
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

    fn plan_for(&self, r: Record, calls: Vec<Call>) -> Vec<Call> {
        if let Ok(mut p) = self.planned.lock() {
            *p = Some(r);
        }
        calls
    }

    /// Start it detached, its output into its log; the record written.
    fn spawn(&self, mut r: Record) -> Result<()> {
        let io = |what: &str, e: std::io::Error| failed(ErrorKind::Failed, format!("{what}: {e}"));
        std::fs::create_dir_all(self.dir()).map_err(|e| io(&self.dir().display().to_string(), e))?;
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&r.log).map_err(|e| io(&r.log, e))?;
        let err = log.try_clone().map_err(|e| io(&r.log, e))?;
        let argv = (self.kind.line)(&self.base, &r);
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
        // the process is its own from here on: never waited for
        std::mem::forget(child);
        self.write(&r)
    }

    /// End its process: SIGTERM, then SIGKILL after the time limit.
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
        image: r.source.clone(),
        created: r.started.clone(),
        addresses: Some(r.listen.clone()).filter(|l| !l.is_empty()).into_iter().collect(),
        labels: [("log".to_string(), r.log.clone())].into_iter().collect(),
        pid: if alive { u64::from(r.pid) } else { 0 },
        ..Instance::default()
    }
}

impl Client for Kept {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        // (WasmEdge names itself by the path it was called with)
        let out = self.base.ask(&[self.base.bin(self.kind.tool), "--version".to_string()])?;
        let line = out.lines().next().unwrap_or("").trim();
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        Ok(format!("{} {rest}", first.rsplit('/').next().unwrap_or(first)).trim().to_string())
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(self.records()?.iter().map(instance).collect())
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        let r = self.records()?.into_iter().find(|r| r.name == i.name).ok_or_else(|| failed(ErrorKind::NotFound, format!("no such {} {}", self.kind.what, i.name)))?;
        let kill = call(&["kill", "-TERM", &r.pid.to_string()]);
        let run = (self.kind.line)(&self.base, &r);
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
        if !options.get(self.kind.option).is_some_and(|m| !m.is_empty() && !m.starts_with('-')) {
            return Err(refused(format!("no {} {name} is kept: run it — --container {}:///user/{name}?{}=<…>", self.kind.what, self.kind.scheme, self.kind.option)));
        }
        let mut r = (self.kind.record)(name, options)?;
        r.name = name.to_string();
        r.log = self.dir().join(format!("{name}.log")).display().to_string();
        let run = (self.kind.line)(&self.base, &r);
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

    fn console(&self, i: &Instance, _command: &str, _tty: bool) -> Result<Call> {
        Err(refused(format!("{}: {} — its output is logs container", i.name, self.kind.no_shell)))
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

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

    /// Wait until the process is gone or a zombie (the test is its parent).
    pub fn reap(pid: u32) {
        for _ in 0..100 {
            if started_ticks(pid).is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("process {pid} did not end");
    }

    /// A program that stands in: `--version` says `version`, anything else says its arguments and stays.
    pub fn stand_in(dir: &std::path::Path, tool: &str, version: &str) -> PathBuf {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let w = bin.join(tool);
        std::fs::write(&w, format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo '{version}'; exit 0; }}\necho \"{tool} $*\"\nexec sleep 300\n")).unwrap();
        make_executable(&w);
        bin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pid_given_to_another_process_is_not_the_kept_one() {
        let r = Record { name: "x".into(), source: "m.wasm".into(), pid: std::process::id(), start: 1, ..Record::default() };
        assert!(!r.alive(), "this test's pid, another start time");
        assert_eq!(rfc3339(1_795_651_200), "2026-11-26T00:00:00Z");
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
        fndn_prim::fixtures::assert_divergences("civil", "op/vcft lib/types kept.rs rfc3339", &fndn_prim::fixtures::unix_seconds(false), |s| legacy_rfc3339(s.parse().unwrap()), |s| super::rfc3339(s.parse().unwrap()), &[]);
    }
}
