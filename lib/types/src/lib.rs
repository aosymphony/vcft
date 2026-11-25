//! # vcft's container types beside the OCI and system engines
//!
//! One module per engine, each a [`Client`] in the shape of the engines
//! crate: what runs there ([`Client::list`]), the power acts the engine has
//! ([`Client::plan`] — the calls a dry run shows — and [`Client::run`]), a
//! container's output ([`Client::logs`]) and the command line of a session
//! in it ([`Client::console`]). What an engine cannot do is a
//! [`ErrorKind::Refused`] that says why and what does it instead; nothing is
//! cached and nothing is invented.
//!
//! | type | module | the engine |
//! |---|---|---|
//! | sandboxed | [`gvisor`] | gVisor: containers whose OCI runtime is runsc, under Podman, containerd or Docker |
//! | sandboxed | [`kata`] | Kata Containers: containers whose runtime is the Kata shim, under containerd or Docker |
//! | sandboxed | [`firecracker`] | Firecracker: the microVMs behind API sockets; firecracker-containerd's containers |
//! | wasm | [`wasmedge`] | WasmEdge: modules run as processes vcft keeps; the runwasi shim's containers |
//! | wasm | [`spin`] | Spin: applications run by `spin up` as processes vcft keeps; the Spin shim's containers |
//! | hpc | [`shifter`] | Shifter: the image gateway's images; a session is a container of its own |
//! | non-linux | [`jail`] | FreeBSD jails (jls, jail, jexec) |
//! | non-linux | [`zone`] | Solaris / illumos zones (zoneadm, zlogin) |
//! | non-linux | [`windows`] | Windows containers through a Windows host's Docker Engine |
//!
//! [`hosted`] is what the runtimes under another engine share (the host
//! engine's command), [`kept`] what the engines without a daemon share (the
//! processes vcft keeps). Every call runs through a [`run::Runner`]: the real
//! programs, or recorded answers in the tests of the engines a build host
//! does not have.

pub mod firecracker;
pub mod gvisor;
pub mod hosted;
pub mod jail;
pub mod kata;
pub mod kept;
pub mod run;
pub mod shifter;
pub mod spin;
pub mod uri;
pub mod wasmedge;
pub mod windows;
pub mod zone;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use uri::{Conn, Mode};

/// Why a call did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// the engine's client program is not installed here
    NotInstalled,
    /// the engine is not reached (no socket, no route, refused)
    Unreachable,
    /// no such container
    NotFound,
    /// no answer within the time limit
    Timeout,
    /// the engine does not do this (the message says what does), or not for this caller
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

pub fn refused(message: impl Into<String>) -> Error {
    failed(ErrorKind::Refused, message)
}

/// What a program said went wrong, the kind read from it.
pub fn classify(tool: &str, stderr: &str, code: Option<i32>) -> Error {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let message = if lines.is_empty() { format!("{tool} ended with exit {}", code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())) } else { lines.join("; ") };
    let l = message.to_ascii_lowercase();
    let has = |ps: &[&str]| ps.iter().any(|p| l.contains(p));
    let kind = if has(&["connection refused", "no route to host", "could not resolve host", "couldn't connect", "could not connect", "failed to connect", "cannot connect", "connect: no such file", "host key verification failed", "permission denied (publickey", "rootless containerd not running", "dial unix", "context deadline exceeded", "transport: error while dialing", "is not running", "connection timed out"]) {
        ErrorKind::Unreachable
    } else if has(&["not found", "no such", "does not exist", "doesn't exist", "is not defined", "no instance found", "no machine "]) {
        ErrorKind::NotFound
    } else if has(&["permission denied", "access denied", "must be root", "requires root", "not authorized", "interactive authentication required", "operation not permitted"]) {
        ErrorKind::Refused
    } else {
        ErrorKind::Failed
    };
    failed(kind, message)
}

/// A power act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Start,
    Stop,
    Restart,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Start => "start",
            Act::Stop => "stop",
            Act::Restart => "restart",
        }
    }
}

/// One container (a pod sandbox, a machine, an instance, a module) as its
/// engine has it now.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Instance {
    /// the name vcft's URI carries
    pub name: String,
    /// the engine's own id (empty when the name is all it has)
    pub id: String,
    /// container | pod | microvm | image
    pub kind: String,
    /// running | created | exited | stopped | paused | unknown
    pub state: String,
    /// the engine's own word for the state
    pub status: String,
    /// the image, the root filesystem or the module it runs
    pub image: String,
    pub created: String,
    /// the pod it belongs to
    pub pod: String,
    pub addresses: Vec<String>,
    pub labels: BTreeMap<String, String>,
    /// its main process here (0: not known or not running)
    pub pid: u64,
}

impl Instance {
    pub fn running(&self) -> bool {
        self.state == "running"
    }
    pub fn stopped(&self) -> bool {
        matches!(self.state.as_str(), "created" | "exited" | "stopped")
    }
}

/// A call: the whole command line, the program first.
pub type Call = Vec<String>;

pub fn call(words: &[&str]) -> Call {
    words.iter().map(|s| s.to_string()).collect()
}

/// Where the clients find their programs and keep what is theirs.
#[derive(Debug, Clone)]
pub struct Settings {
    /// directories searched before PATH for an engine's client program
    pub path: Vec<PathBuf>,
    /// a read, a power act
    pub timeout: Duration,
    /// vcft's data directory (the records and logs of the WasmEdge modules and Spin applications it keeps, under `wasmedge/` and `spin/`)
    pub data: PathBuf,
    /// vcft's credentials directory (`<scheme>/client.crt`, `client.key`, `<host>.crt`)
    pub credentials: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { path: vec![], timeout: Duration::from_secs(60), data: std::env::temp_dir().join("vcft"), credentials: PathBuf::from("/appl/ao/config/vcft/credentials") }
    }
}

/// What every client is made of: the engine's URI, the settings, the runner.
#[derive(Clone)]
pub struct Base {
    pub conn: Conn,
    pub set: Settings,
    pub runner: Arc<dyn run::Runner>,
}

/// One word quoted for a remote shell.
pub(crate) fn sh_quote(w: &str) -> String {
    if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "_-./:=@,+%".contains(c)) {
        w.to_string()
    } else {
        format!("'{}'", w.replace('\'', "'\\''"))
    }
}

impl Base {
    /// A client program: on this host the first of the settings' directories
    /// that holds it, else its name (PATH); on another host its name.
    pub fn bin(&self, name: &str) -> String {
        if self.conn.mode != Mode::Remote {
            if let Some(p) = self.set.path.iter().map(|d| d.join(name)).find(|p| p.is_file()) {
                return p.display().to_string();
            }
        }
        name.to_string()
    }

    /// A program of this host whatever the engine's host is (a client that
    /// reaches the other host itself): the settings' directories, else PATH.
    pub fn local_bin(&self, name: &str) -> String {
        self.set.path.iter().map(|d| d.join(name)).find(|p| p.is_file()).map(|p| p.display().to_string()).unwrap_or_else(|| name.to_string())
    }

    /// The call as run from here: on another host through ssh (`tty` for a session).
    pub fn wrap(&self, argv: Call, tty: bool) -> Call {
        if self.conn.mode != Mode::Remote {
            return argv;
        }
        let mut a = vec!["ssh".to_string(), "-o".into(), "BatchMode=yes".into()];
        if tty {
            a.push("-t".into());
        }
        a.extend([self.conn.host.clone(), "--".into()]);
        a.extend(argv.iter().map(|w| sh_quote(w)));
        a
    }

    /// Run a call (already wrapped): what it answered.
    pub fn out(&self, argv: &[String]) -> Result<run::Out> {
        self.runner.run(argv, self.set.timeout)
    }

    /// Run a call (already wrapped): its stdout, or the failure read from stderr.
    pub fn ask(&self, argv: &[String]) -> Result<String> {
        let (code, out, err) = self.out(argv)?;
        if code == Some(0) {
            Ok(out)
        } else {
            let tool = argv.iter().find(|w| !w.starts_with('-') && *w != "ssh" && *w != "BatchMode=yes" && **w != self.conn.host).map(String::as_str).unwrap_or("the engine");
            let tool = tool.rsplit('/').next().unwrap_or(tool);
            Err(classify(tool, if err.trim().is_empty() { &out } else { &err }, code))
        }
    }
}

/// One engine's client.
pub trait Client: Send + Sync {
    fn base(&self) -> &Base;
    /// The engine reached: what it says it is (`containerd v2.1.4`).
    fn version(&self) -> Result<String>;
    /// Every container of the engine, running or not.
    fn list(&self) -> Result<Vec<Instance>>;
    /// The pods of the engine (an engine without pods has none).
    fn pods(&self) -> Result<Vec<Instance>> {
        Ok(vec![])
    }
    /// The container of a name (or of its engine's id, or the id's beginning).
    fn find(&self, name: &str) -> Result<Instance> {
        let all = self.list()?;
        let by_id: Vec<&Instance> = all.iter().filter(|i| !i.id.is_empty() && name.len() >= 6 && i.id.starts_with(name)).collect();
        all.iter().find(|i| i.name == name || (!i.id.is_empty() && i.id == name)).or(if by_id.len() == 1 { Some(by_id[0]) } else { None }).cloned().ok_or_else(|| failed(ErrorKind::NotFound, format!("no such container {name}")))
    }
    /// The calls an act makes from the container's state: none = nothing to
    /// do; `Refused` = the engine has no such act (the message says what has).
    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>>;
    /// A container that is not there started from what the target names
    /// (`?image=`, `?module=`): only the engines whose containers exist
    /// while they run.
    fn plan_absent(&self, name: &str, _options: &BTreeMap<String, String>) -> Result<Vec<Call>> {
        Err(failed(ErrorKind::NotFound, format!("no such container {name}")))
    }
    /// Run the planned calls in order.
    fn run(&self, calls: &[Call]) -> Result<()> {
        for c in calls {
            self.base().ask(c)?;
        }
        Ok(())
    }
    /// The last `tail` lines of a container's output (0 = all).
    fn logs(&self, i: &Instance, tail: u64) -> Result<String>;
    /// The command line of a session in the container: `command` through its
    /// shell (empty = the shell itself), on a terminal or not.
    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call>;
    /// The command line that follows a container's output from its last
    /// `tail` lines on, until the container or the caller ends it.
    fn follow(&self, _i: &Instance, _tail: u64) -> Result<Call> {
        Err(refused("this engine's log is read, not followed: logs container --tail <lines>"))
    }
    /// Is the session's shell a POSIX one in the container that can note its
    /// pid there (so that a hung-up terminal's shell is ended by it)?
    fn shell_notes_pid(&self) -> bool {
        false
    }
    /// Does a session need the container running? (No where the session
    /// itself starts a container of the image — Shifter.)
    fn session_needs_running(&self) -> bool {
        true
    }
}

/// The shell a session opens when no command is given.
pub const SHELL: &str = "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi";

pub(crate) fn shell_line(command: &str) -> String {
    if command.trim().is_empty() {
        SHELL.to_string()
    } else {
        command.to_string()
    }
}

/// The last `tail` lines of a text (0 = all).
pub(crate) fn tail_of(text: &str, tail: u64) -> String {
    if tail == 0 {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(tail as usize);
    let mut s = lines[from..].join("\n");
    if !s.is_empty() {
        s.push('\n');
    }
    s
}

/// The client of an engine URI: `None` = not one of this crate's schemes or
/// no engine's URI; `Err` = the engine cannot be reached in this form (its answer).
pub fn client(engine_uri: &str, set: Settings, runner: Arc<dyn run::Runner>) -> Option<Result<Box<dyn Client>>> {
    let conn = uri::engine(engine_uri)?;
    let base = Base { conn, set, runner };
    Some(match base.conn.scheme.as_str() {
        "gvisor" => gvisor::client(base),
        "kata" => kata::client(base),
        "firecracker" => firecracker::client(base),
        "wasmedge" => wasmedge::client(base),
        "spin" => spin::client(base),
        "shifter" => shifter::client(base),
        "jail" => jail::client(base),
        "zone" => zone::client(base),
        "windows" => windows::client(base),
        s => Err(refused(format!("no client for {s}"))),
    })
}

/// The client with the real programs.
pub fn real(engine_uri: &str, set: Settings) -> Option<Result<Box<dyn Client>>> {
    client(engine_uri, set, Arc::new(run::Real))
}

/// The type of a scheme's containers (the subclass of its provider).
pub fn type_of(scheme: &str) -> &'static str {
    match scheme {
        "gvisor" | "kata" | "firecracker" => "sandboxed",
        "wasmedge" | "spin" => "wasm",
        "shifter" => "hpc",
        "jail" | "zone" | "windows" => "non-linux",
        _ => "",
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A client on recorded answers; the runner is handed back to see what was asked.
    pub fn replay(engine_uri: &str, recording: &str) -> (Box<dyn Client>, Arc<run::Replay>) {
        let r = Arc::new(run::Replay::from_json(recording));
        let c = client(engine_uri, Settings::default(), r.clone()).expect("a URI of this crate").expect("an engine with a client");
        (c, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_are_named_by_their_kind() {
        assert_eq!(classify("docker", "error during connect: Get \"http://win1:2375/v1.47/containers/json\": dial tcp 10.0.0.9:2375: connect: connection refused", Some(1)).kind, ErrorKind::Unreachable);
        assert_eq!(classify("zoneadm", "zoneadm: web: No such zone configured", Some(1)).kind, ErrorKind::NotFound);
        assert_eq!(classify("jail", "jail: \"web\" not found", Some(1)).kind, ErrorKind::NotFound);
        assert_eq!(classify("jail", "jail: jail_set: Operation not permitted", Some(1)).kind, ErrorKind::Refused);
        assert_eq!(classify("runsc", "", Some(3)).message, "runsc ended with exit 3");
    }

    #[test]
    fn every_scheme_has_a_client_and_a_type() {
        for s in uri::SCHEMES {
            assert!(!type_of(s).is_empty(), "{s} has a type");
            // every engine is reached in at least one of the three forms; the others answer why not
            let forms = [format!("{s}:///user?sockets=/x"), format!("{s}:///system"), format!("{s}://h1")];
            assert!(forms.iter().any(|u| real(u, Settings::default()).expect("a scheme of this crate").is_ok()), "{s} has a client");
        }
        assert!(real("docker:///user", Settings::default()).is_none());
    }
}
