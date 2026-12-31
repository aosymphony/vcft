//! # vcft's Podman provider
//!
//! The engine behind a Podman connection — the caller's own (`podman:///user`,
//! rootless for a person's account), the host's rootful one through its
//! socket (`podman:///system`), a remote one over ssh (`podman://<host>`) —
//! reached through the `podman` command. Every call runs `podman [--remote
//! --url …] …` with `LC_ALL=C`, stdin closed and a time limit; nothing is
//! cached and nothing is invented: what podman does not answer is an
//! [`Error`] that says why. The engine's store, configuration and
//! credentials are the engine's (`CONTAINERS_CONF`, `CONTAINERS_STORAGE_CONF`,
//! `REGISTRY_AUTH_FILE` pass on).
//!
//! * [`uri`] — vcft's endpoint URIs of engines and their objects;
//! * [`json`] — what podman answers, read;
//! * [`plan`] — the calls a change makes (what a dry run shows);
//! * [`recreate`] — a container made again, from another image or with other settings;
//! * [`catalog`] — the base-image catalogue;
//! * [`Engine`] — one engine: its reads and the changes it runs.

pub mod catalog;
pub mod json;
pub mod plan;
pub mod recreate;
pub mod session;
pub mod uri;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Why a call did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// podman is not installed here
    NotInstalled,
    /// the engine is not reached (no socket, no route, refused)
    Unreachable,
    /// the container, pod, image, volume or network does not exist
    NotFound,
    /// no answer within the time limit
    Timeout,
    /// the engine refuses it in this mode (a checkpoint rootless)
    Refused,
    /// the engine failed the call
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub fn failed(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error { kind, message: message.into() }
}

/// What podman said went wrong: its `Error:` lines, the kind read from them.
pub fn classify(stderr: &str, code: Option<i32>) -> Error {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("time=")).collect();
    let errs: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("Error: ")).collect();
    let message = if !errs.is_empty() {
        errs.join("; ")
    } else if !lines.is_empty() {
        lines.join("; ")
    } else {
        format!("podman ended with exit {}", code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))
    };
    let l = message.to_ascii_lowercase();
    let kind = if ["cannot connect to podman", "unable to connect to podman", "connection refused", "no route to host", "could not resolve hostname", "host key verification failed", "permission denied (publickey", "ssh: handshake failed"]
        .iter()
        .any(|p| l.contains(p))
    {
        ErrorKind::Unreachable
    } else if ["no such container", "no such pod", "no such volume", "no such image", "image not known", "network not found", "unable to find network", "no container with name or id", "no pod with name or id", "no such object", "no such secret", "no secret with name or id"]
        .iter()
        .any(|p| l.contains(p))
    {
        ErrorKind::NotFound
    } else if l.contains("requires root") || l.contains("rootless") && l.contains("not supported") {
        ErrorKind::Refused
    } else {
        ErrorKind::Failed
    };
    failed(kind, message)
}

/// The tools an engine runs and their time limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub podman: PathBuf,
    /// a read, a power act
    pub timeout: Duration,
    /// a pull, a build, a push, a load, a save, a checkpoint
    pub long_timeout: Duration,
}

impl Default for Tools {
    fn default() -> Self {
        Tools { podman: PathBuf::from("podman"), timeout: Duration::from_secs(60), long_timeout: Duration::from_secs(1800) }
    }
}

/// Run `bin args…` with `LC_ALL=C`, stdin closed, within `timeout`:
/// (exit code, stdout, stderr).
pub fn exec(bin: &Path, args: &[String], timeout: Duration) -> Result<(Option<i32>, String, String)> {
    let mut c = Command::new(bin);
    // the account's own session (session.rs): its home, its runtime directory, a working directory it may enter
    session::apply(&mut c);
    let mut child = c
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                failed(ErrorKind::NotInstalled, format!("{} is not installed here", bin.display()))
            } else {
                failed(ErrorKind::Failed, format!("{}: {e}", bin.display()))
            }
        })?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = so.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = se.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(ErrorKind::Timeout, format!("{} gave no answer within {} s", bin.display(), timeout.as_secs())));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(failed(ErrorKind::Failed, format!("{}: {e}", bin.display()))),
        }
    };
    let out = t_out.join().unwrap_or_default();
    let err = t_err.join().unwrap_or_default();
    Ok((status.code(), out, err))
}

/// One engine, reached through podman.
#[derive(Debug, Clone)]
pub struct Engine {
    /// vcft's URI of it (`podman:///user`)
    pub uri: String,
    pub mode: uri::Mode,
    /// podman's connection arguments
    pub conn: Vec<String>,
    pub tools: Tools,
}

impl Engine {
    /// The engine of a URI (`None`: not a Podman engine's URI).
    pub fn new(engine_uri: &str, tools: Tools) -> Option<Engine> {
        let e = uri::engine(engine_uri)?;
        Some(Engine { uri: e.uri, mode: e.mode, conn: e.conn, tools })
    }

    /// The whole podman argument vector of a call.
    pub fn argv(&self, call: &[String]) -> Vec<String> {
        let mut a = self.conn.clone();
        a.extend(call.iter().cloned());
        a
    }

    /// The command line of a call, as run (for a preview and a message).
    pub fn line(&self, call: &[String]) -> Vec<String> {
        let mut a = vec![self.tools.podman.display().to_string()];
        a.extend(self.argv(call));
        a
    }

    fn call_with(&self, call: &[String], timeout: Duration) -> Result<String> {
        let (code, out, err) = exec(&self.tools.podman, &self.argv(call), timeout)?;
        if code == Some(0) {
            Ok(out)
        } else {
            Err(classify(&err, code))
        }
    }

    /// A call the CALLER runs: podman with the connection's arguments and the
    /// account's own session, stdin closed, stdout and stderr the caller's
    /// until it says otherwise. No time limit is set on it.
    pub fn attached(&self, call: &[String]) -> Command {
        let mut c = Command::new(&self.tools.podman);
        session::apply(&mut c);
        c.args(self.argv(call)).env("LC_ALL", "C").stdin(Stdio::null());
        c
    }

    /// A TOOL CONTAINER, ready to run ([`plan::Tool`]). The caller attaches
    /// what it reads and writes — with `stdin`, a pipe is open for it.
    pub fn tool(&self, t: &plan::Tool) -> Command {
        let mut c = self.attached(&plan::tool(t));
        if t.stdin {
            c.stdin(Stdio::piped());
        }
        c
    }

    /// Is the image in the store? An error where podman gives no answer to
    /// that (not installed, no answer in time).
    pub fn has_image(&self, reference: &str) -> Result<bool> {
        match exec(&self.tools.podman, &self.argv(&plan::image_exists(reference)), self.tools.timeout)? {
            (Some(0), ..) => Ok(true),
            (Some(1), ..) => Ok(false),
            (code, _, err) => Err(classify(&err, code)),
        }
    }

    /// THE IMAGE OF A TOOL, there or built: where the store does not have it,
    /// `context` lays the build's directory (its Containerfile in it) and it
    /// is built, the build's messages on this process's stderr. `true`: it
    /// was built now. An unanswered look at the store counts as "not there",
    /// except that podman is not installed.
    pub fn ensure_image(&self, reference: &str, context: impl FnOnce() -> std::io::Result<PathBuf>) -> Result<bool> {
        match self.has_image(reference) {
            Ok(true) => return Ok(false),
            Err(e) if e.kind == ErrorKind::NotInstalled => return Err(e),
            _ => {}
        }
        let dir = context().map_err(|e| failed(ErrorKind::Failed, format!("the build's directory: {e}")))?;
        let call = plan::build(&dir.display().to_string(), "", reference, &[], &[]);
        match self.attached(&call).stdout(Stdio::null()).status() {
            Ok(s) if s.success() => Ok(true),
            Ok(s) => Err(classify("", s.code())),
            Err(e) => Err(failed(ErrorKind::Failed, format!("{}: {e}", self.tools.podman.display()))),
        }
    }

    /// A read or a change; its stdout.
    pub fn call(&self, call: &[String]) -> Result<String> {
        let t = if plan::is_long(call) { self.tools.long_timeout } else { self.tools.timeout };
        self.call_with(call, t)
    }

    fn read(&self, a: &[&str]) -> Result<String> {
        self.call(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn parsed<T>(&self, a: &[&str], f: fn(&str) -> std::result::Result<T, String>) -> Result<T> {
        f(&self.read(a)?).map_err(|m| failed(ErrorKind::Failed, m))
    }

    pub fn info(&self) -> Result<json::Info> {
        self.parsed(&["info", "--format", "json"], json::info)
    }
    pub fn containers(&self) -> Result<Vec<json::Container>> {
        self.parsed(&["ps", "--all", "--format", "json"], json::containers)
    }
    pub fn container(&self, name: &str) -> Result<json::Detail> {
        self.parsed(&["container", "inspect", name], json::detail)
    }
    pub fn pods(&self) -> Result<Vec<json::Pod>> {
        self.parsed(&["pod", "ps", "--format", "json"], json::pods)
    }
    pub fn pod(&self, name: &str) -> Result<json::Pod> {
        self.parsed(&["pod", "inspect", name], json::pod_detail)
    }
    pub fn images(&self) -> Result<Vec<json::Image>> {
        self.parsed(&["images", "--format", "json"], json::images)
    }
    pub fn image(&self, reference: &str) -> Result<json::ImageDetail> {
        self.parsed(&["image", "inspect", reference], json::image_detail)
    }
    pub fn volumes(&self) -> Result<Vec<json::Volume>> {
        self.parsed(&["volume", "ls", "--format", "json"], json::volumes)
    }
    pub fn volume(&self, name: &str) -> Result<json::Volume> {
        let mut v = self.parsed(&["volume", "inspect", name], json::volumes)?;
        if v.is_empty() {
            return Err(failed(ErrorKind::NotFound, format!("no such volume {name}")));
        }
        Ok(v.remove(0))
    }
    pub fn networks(&self) -> Result<Vec<json::Network>> {
        self.parsed(&["network", "ls", "--format", "json"], json::networks)
    }
    pub fn network(&self, name: &str) -> Result<json::Network> {
        let mut v = self.parsed(&["network", "inspect", name], json::networks)?;
        if v.is_empty() {
            return Err(failed(ErrorKind::NotFound, format!("network not found: {name}")));
        }
        Ok(v.remove(0))
    }
    /// every container of `ids` inspected in one call (the list's limits)
    pub fn inspect_all(&self, ids: &[&str]) -> Result<Vec<json::Detail>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut a = vec!["container", "inspect"];
        a.extend(ids);
        self.parsed(&a, json::details)
    }
    /// the statistics of `names` (none = every running container)
    pub fn stats(&self, names: &[&str]) -> Result<Vec<json::Stats>> {
        let mut a = vec!["stats", "--no-stream", "--format", "json"];
        a.extend(names);
        self.parsed(&a, json::stats)
    }
    pub fn top(&self, name: &str) -> Result<(Vec<String>, Vec<Vec<String>>)> {
        Ok(json::top(&self.read(&["top", name])?))
    }
    /// the last `tail` lines of a container's log (0 = all), its stdout and stderr together
    pub fn logs(&self, name: &str, tail: u64) -> Result<String> {
        let mut a = vec!["logs".to_string()];
        if tail > 0 {
            a.extend(["--tail".to_string(), tail.to_string()]);
        }
        a.push(name.to_string());
        let (code, out, err) = exec(&self.tools.podman, &self.argv(&a), self.tools.timeout)?;
        if code == Some(0) {
            Ok(format!("{out}{err}"))
        } else {
            Err(classify(&err, code))
        }
    }
    /// a registry's index or manifest of a reference
    pub fn manifest(&self, reference: &str) -> Result<String> {
        self.read(&["manifest", "inspect", reference])
    }
    /// does the image exist in the store?
    pub fn image_exists(&self, reference: &str) -> bool {
        self.call(&plan::image_exists(reference)).is_ok()
    }
    /// does the container exist?
    pub fn container_exists(&self, name: &str) -> bool {
        self.read(&["container", "exists", name]).is_ok()
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn podmans_failures_are_named_by_their_kind() {
        assert_eq!(classify("Error: no such container \"web\"\n", Some(125)).kind, ErrorKind::NotFound);
        assert_eq!(classify("Error: checkpointing a container requires root\n", Some(125)).kind, ErrorKind::Refused);
        assert_eq!(classify("Cannot connect to Podman. Please verify your connection\nError: unable to connect to Podman socket: dial unix /run/podman/podman.sock: connect: no such file or directory\n", Some(125)).kind, ErrorKind::Unreachable);
        let e = classify("time=\"x\" level=warning msg=\"y\"\nError: something else\n", Some(125));
        assert_eq!((e.kind, e.message.as_str()), (ErrorKind::Failed, "something else"));
        assert_eq!(classify("", Some(3)).message, "podman ended with exit 3");
    }

    #[test]
    fn a_tool_container_takes_stdin_and_its_image_is_built_once() {
        let d = std::env::temp_dir().join(format!("vcft-tool-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // a store that is a file, a build that writes it, a tool that is `cat`
        let fake = d.join("podman");
        let at = d.display();
        std::fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> {at}/calls\ncase \"$1\" in\nimage) [ -f {at}/store ] ;;\nbuild) grep -q FROM \"$5/Containerfile\" && touch {at}/store ;;\nrun) cat ;;\nesac\n")).unwrap();
        make_executable(&fake);
        let e = Engine::new("podman:///user", Tools { podman: fake, ..Tools::default() }).unwrap();
        let context = || {
            std::fs::write(d.join("Containerfile"), "FROM scratch\n")?;
            Ok(d.clone())
        };
        assert_eq!(e.has_image("localhost/tool:1"), Ok(false));
        assert_eq!(e.ensure_image("localhost/tool:1", context), Ok(true), "built");
        assert_eq!(e.ensure_image("localhost/tool:1", || panic!("the image is there")), Ok(false));

        let t = plan::Tool { image: "localhost/tool:1".into(), stdin: true, ..plan::Tool::default() };
        let mut child = e.tool(&t).stdout(Stdio::piped()).spawn().unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"in and out\n").unwrap();
        assert_eq!(child.wait_with_output().unwrap().stdout, b"in and out\n");
        // without it the tool reads nothing of the caller's
        let out = e.tool(&plan::Tool { stdin: false, ..t }).output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty());
        let calls = std::fs::read_to_string(d.join("calls")).unwrap();
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [
                "image exists localhost/tool:1",
                "image exists localhost/tool:1",
                &format!("build --quiet --tag localhost/tool:1 {at}"),
                "image exists localhost/tool:1",
                "run --rm --interactive localhost/tool:1",
                "run --rm localhost/tool:1"
            ]
        );

        // a build that fails is an error; without podman nothing is built
        std::fs::remove_file(d.join("store")).unwrap();
        std::fs::remove_file(d.join("Containerfile")).unwrap();
        assert_eq!(e.ensure_image("localhost/tool:1", || Ok(d.clone())).unwrap_err().kind, ErrorKind::Failed);
        let none = Engine::new("podman:///user", Tools { podman: "/nonexistent/podman".into(), ..Tools::default() }).unwrap();
        assert_eq!(none.ensure_image("x", || panic!("nothing is laid")).unwrap_err().kind, ErrorKind::NotInstalled);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_podman_is_named() {
        let e = exec(Path::new("/nonexistent/podman"), &[], Duration::from_secs(1)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotInstalled);
    }

    #[test]
    fn a_call_without_an_answer_is_given_up() {
        let e = exec(Path::new("sleep"), &["5".to_string()], Duration::from_millis(200)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Timeout);
    }

    #[test]
    fn logs_container_asks_for_the_tail_and_joins_stdout_and_stderr() {
        // a podman that says what it was asked, on both streams
        let d = std::env::temp_dir().join(format!("vcft-logs-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let fake = d.join("podman");
        std::fs::write(&fake, "#!/bin/sh\n[ \"$1\" = logs ] || exit 125\necho \"out: $*\"\necho \"err: line\" >&2\n[ \"$2\" != gone ] || { echo 'Error: no such container \"gone\"' >&2; exit 125; }\n").unwrap();
        make_executable(&fake);
        let e = Engine::new("podman:///user", Tools { podman: fake.clone(), ..Tools::default() }).unwrap();
        assert_eq!(e.logs("web", 5).unwrap(), "out: logs --tail 5 web\nerr: line\n");
        assert_eq!(e.logs("web", 0).unwrap(), "out: logs web\nerr: line\n", "0 = the whole log: no --tail");
        assert_eq!(e.logs("gone", 0).unwrap_err().kind, ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_connection_arguments_come_first() {
        let e = Engine::new("podman://h1", Tools::default()).unwrap();
        assert_eq!(e.argv(&["ps".to_string()]), vec!["--remote", "--url", "ssh://h1/run/podman/podman.sock", "ps"]);
        let u = Engine::new("podman:///user", Tools::default()).unwrap();
        assert_eq!(u.line(&["ps".to_string()]), vec!["podman", "ps"]);
    }
}
