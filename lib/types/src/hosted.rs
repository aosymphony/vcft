//! A RUNTIME UNDER ANOTHER ENGINE — gVisor's runsc, the Kata shim,
//! firecracker-containerd, the Wasm shims and Windows' isolation modes are
//! not engines of their own: their containers are containers of Podman,
//! containerd or Docker that were created with that runtime. vcft asks the
//! host engine's command (`podman`, `nerdctl`, `docker`) for every container
//! (`ps --all`), then for the runtime of each (`inspect`), and keeps the
//! ones that are the engine's own. Power, logs and the session are the host
//! engine's, on that container; a container that is not there is run from
//! what the target names (`…/<name>?image=<reference>`) with the runtime.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{call, failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Result};

/// The shell of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// `sh -c <line>`
    Posix,
    /// `cmd /S /C <line>`
    Windows,
}

pub struct Hosted {
    pub base: Base,
    /// podman | nerdctl | docker
    pub tool: &'static str,
    /// the host engine's connection arguments (before the subcommand)
    pub conn: Vec<String>,
    /// through ssh on another host (false: the tool reaches the host itself)
    pub over_ssh: bool,
    /// the words of `inspect` that answer `<id> <what tells the runtime>` per container
    pub inspect: Vec<String>,
    /// is a container with this second column one of the engine's?
    pub ours: fn(&str) -> bool,
    /// the label the second column is kept under (`runtime`, `isolation`)
    pub column: &'static str,
    /// the arguments of `run` that make a new container one of the engine's
    pub run_flags: Vec<String>,
    /// the runtime's own program asked for its version (none: the host engine alone)
    pub probe: Option<Call>,
    pub shell: Shell,
    /// what its containers are called in an answer (`gVisor sandbox`)
    pub what: &'static str,
}

/// `podman ps --all --format json` read.
pub fn podman_ps(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("podman's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter(|c| c["IsInfra"].as_bool() != Some(true))
                .map(|c| {
                    let state = match s(c, "State").as_str() {
                        "running" => "running",
                        "paused" => "paused",
                        "created" | "configured" | "initialized" => "created",
                        "exited" => "exited",
                        "stopped" | "stopping" => "stopped",
                        _ => "unknown",
                    };
                    Instance {
                        name: c["Names"].as_array().and_then(|n| n.first()).and_then(Value::as_str).unwrap_or("").to_string(),
                        id: s(c, "Id"),
                        kind: "container".into(),
                        state: state.into(),
                        status: s(c, "Status"),
                        image: s(c, "Image"),
                        created: s(c, "CreatedAt"),
                        pod: s(c, "PodName"),
                        labels: c["Labels"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default(),
                        pid: c["Pid"].as_u64().unwrap_or(0),
                        ..Instance::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The state a Docker-style status line tells (`Up 2 minutes`, `Exited (0) 3 hours ago`).
pub fn state_of_status(status: &str) -> &'static str {
    let l = status.to_ascii_lowercase();
    if l.starts_with("up") {
        if l.contains("(paused)") {
            "paused"
        } else {
            "running"
        }
    } else if l.starts_with("exited") {
        "exited"
    } else if l.starts_with("created") {
        "created"
    } else if l.starts_with("paused") {
        "paused"
    } else if l.starts_with("stopped") || l.starts_with("dead") || l.starts_with("removal") {
        "stopped"
    } else {
        "unknown"
    }
}

/// `docker | nerdctl ps --all --no-trunc --format '{{json .}}'` read: one JSON object a line.
pub fn docker_ps(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let c: Value = serde_json::from_str(line).map_err(|e| format!("the engine's answer does not parse: {e}"))?;
        let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let status = s("Status");
        let state = match s("State").to_ascii_lowercase().as_str() {
            "running" => "running",
            "paused" => "paused",
            "created" => "created",
            "exited" => "exited",
            "dead" | "removing" => "stopped",
            _ => state_of_status(&status),
        };
        out.push(Instance {
            name: s("Names"),
            id: s("ID"),
            kind: "container".into(),
            state: state.into(),
            status,
            image: s("Image"),
            created: s("CreatedAt"),
            labels: s("Labels").split(',').filter(|kv| !kv.is_empty()).map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..Instance::default()
        });
    }
    Ok(out)
}

/// `inspect --format '<id> <column>'` read: the column of each id.
pub fn columns(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(|l| l.trim().split_once(' ').or_else(|| Some((l.trim(), ""))).filter(|(id, _)| !id.is_empty())).map(|(id, c)| (id.to_string(), c.trim().to_string())).collect()
}

impl Hosted {
    /// The host engine's command line of a call, as run from here.
    pub fn argv(&self, words: &[&str], tty: bool) -> Call {
        let mut a = vec![if self.over_ssh { self.base.bin(self.tool) } else { self.base.local_bin(self.tool) }];
        a.extend(self.conn.iter().cloned());
        a.extend(call(words));
        if self.over_ssh {
            self.base.wrap(a, tty)
        } else {
            a
        }
    }

    fn every(&self) -> Result<Vec<Instance>> {
        let parsed = if self.tool == "podman" {
            podman_ps(&self.base.ask(&self.argv(&["ps", "--all", "--format", "json"], false))?)
        } else {
            docker_ps(&self.base.ask(&self.argv(&["ps", "--all", "--no-trunc", "--format", "{{json .}}"], false))?)
        };
        parsed.map_err(|m| failed(ErrorKind::Failed, m))
    }
}

impl Client for Hosted {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        let first = |s: String| s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        let host = first(self.base.ask(&self.argv(&["--version"], false))?);
        // the host engine answers, not only its client program
        self.every()?;
        Ok(match &self.probe {
            Some(p) => {
                let p = if self.over_ssh { self.base.wrap(p.clone(), false) } else { p.clone() };
                format!("{} under {host}", first(self.base.ask(&p)?))
            }
            None => host,
        })
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let all = self.every()?;
        if all.is_empty() {
            return Ok(all);
        }
        let mut words: Vec<&str> = self.inspect.iter().map(String::as_str).collect();
        words.extend(all.iter().map(|i| i.id.as_str()));
        let col = columns(&self.base.ask(&self.argv(&words, false))?);
        Ok(all
            .into_iter()
            .filter_map(|mut i| {
                let c = col.get(&i.id)?;
                if !(self.ours)(c) {
                    return None;
                }
                i.labels.insert(self.column.to_string(), c.clone());
                Some(i)
            })
            .collect())
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        Ok(match (act, i.state.as_str()) {
            (Act::Start, "running") => vec![],
            (Act::Start, "paused") => vec![self.argv(&["unpause", &i.name], false)],
            (Act::Start, _) => vec![self.argv(&["start", &i.name], false)],
            (Act::Stop, "running" | "paused") => vec![self.argv(&["stop", "-t", &t, &i.name], false)],
            (Act::Stop, _) => vec![],
            (Act::Restart, _) => vec![self.argv(&["restart", "-t", &t, &i.name], false)],
        })
    }

    fn plan_absent(&self, name: &str, options: &BTreeMap<String, String>) -> Result<Vec<Call>> {
        let Some(image) = options.get("image").filter(|m| !m.is_empty() && !m.starts_with('-')) else {
            return Err(refused(format!("no {} {name}: run one from its image — --container {}/{name}?image=<reference>", self.what, self.base.conn.uri)));
        };
        let mut words = vec!["run", "-d", "--name", name];
        words.extend(self.run_flags.iter().map(String::as_str));
        words.push(image);
        // the image's own command, or the words of ?command= (separated by `+`)
        let command: Vec<&str> = options.get("command").map(|c| c.split('+').filter(|w| !w.is_empty()).collect()).unwrap_or_default();
        words.extend(command);
        Ok(vec![self.argv(&words, false)])
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let n = tail.to_string();
        let mut words = vec!["logs"];
        if tail > 0 {
            words.extend(["--tail", &n]);
        }
        words.push(&i.name);
        let argv = self.argv(&words, false);
        let (code, out, err) = self.base.out(&argv)?;
        if code == Some(0) {
            Ok(format!("{out}{err}"))
        } else {
            Err(crate::classify(self.tool, &err, code))
        }
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let t = if tail > 0 { tail.to_string() } else { "all".into() };
        Ok(self.argv(&["logs", "--follow", "--tail", &t, &i.name], false))
    }

    fn shell_notes_pid(&self) -> bool {
        self.shell == Shell::Posix
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        let mut words = vec!["exec"];
        words.push(if tty { "-it" } else { "-i" });
        words.push(&i.name);
        let line = shell_line(command);
        match self.shell {
            Shell::Posix => words.extend(["sh", "-c", &line]),
            Shell::Windows if command.trim().is_empty() => words.push("cmd"),
            Shell::Windows => words.extend(["cmd", "/S", "/C", command]),
        }
        Ok(self.argv(&words, tty))
    }
}

/// The host engine `?via=` names (`default` when it names none).
pub fn via(base: &Base, default: &'static str, allowed: &[&'static str]) -> Result<&'static str> {
    match base.conn.option("via") {
        None => Ok(default),
        Some(v) => allowed.iter().copied().find(|a| *a == v || (*a == "nerdctl" && v == "containerd")).ok_or_else(|| refused(format!("via={v} is not an engine this runtime runs under here (via={})", allowed.iter().map(|a| if *a == "nerdctl" { "containerd" } else { a }).collect::<Vec<_>>().join(" | ")))),
    }
}

/// containerd's connection arguments of nerdctl (`?socket=`, `?namespace=`).
pub fn nerdctl_conn(base: &Base, default_socket: Option<&str>) -> Vec<String> {
    let mut c = Vec::new();
    if let Some(s) = base.conn.option("socket").or(default_socket) {
        c.extend(["--address".to_string(), s.to_string()]);
    }
    if let Some(n) = base.conn.option("namespace") {
        c.extend(["--namespace".to_string(), n.to_string()]);
    }
    c
}

/// The words of `inspect` per host engine that answer `<id> <runtime>`.
pub fn inspect_runtime(tool: &str) -> Vec<String> {
    match tool {
        "podman" => call(&["container", "inspect", "--format", "{{.Id}} {{.OCIRuntime}}"]),
        "nerdctl" => call(&["inspect", "--mode=native", "--format", "{{.ID}} {{.Runtime.Name}}"]),
        _ => call(&["inspect", "--format", "{{.Id}} {{.HostConfig.Runtime}}"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_line_tells_the_state() {
        assert_eq!(state_of_status("Up 2 minutes"), "running");
        assert_eq!(state_of_status("Up 2 minutes (Paused)"), "paused");
        assert_eq!(state_of_status("Exited (137) 3 hours ago"), "exited");
        assert_eq!(state_of_status("Created"), "created");
        assert_eq!(state_of_status(""), "unknown");
    }

    #[test]
    fn the_columns_of_an_inspect_are_read_by_id() {
        let c = columns("aaa /opt/runsc/runsc\nbbb crun\nccc\n");
        assert_eq!(c.get("aaa").map(String::as_str), Some("/opt/runsc/runsc"));
        assert_eq!(c.get("ccc").map(String::as_str), Some(""));
        assert_eq!(c.len(), 3);
    }
}
