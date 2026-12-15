//! ENROOT (NVIDIA) — an unprivileged container is a process of its job
//! (`enroot start`) on an unpacked root filesystem or a squashfs file. What
//! there is to manage is what `enroot list --fancy` shows: the caller's root
//! filesystems, and beside each the first process of every container that
//! runs on it. Containers
//! started straight from a squashfs file stand under `<unknown>` there; they
//! are listed by their first process (`pid-<n>`).
//!
//! A session is `enroot exec <pid>` in a running container; a root
//! filesystem is removed with `enroot remove`. Nothing is powered: a
//! container starts with its job (`aoex wlen submit --oci-runtime enroot`)
//! and ends with it, and its output is the job's.

use crate::{call, refused, shell_line, Act, Base, Call, Client, Instance, Result};

pub struct Enroot(pub Base);

/// `enroot list --fancy` read by the places of its header's words: an entry
/// is a name with its processes below it, one a line.
pub fn containers(text: &str) -> Vec<Instance> {
    let mut lines = text.lines();
    let Some(head) = lines.next() else { return vec![] };
    let Some(pid_at) = head.find("PID") else { return vec![] };
    // the columns between PID and COMMAND that hold one word each, from the end
    let started = head.find("STARTED");
    let ns = head.find("MNTNS");
    let col = |l: &str, at: Option<usize>| at.and_then(|a| l.get(a..)).and_then(|r| r.split_whitespace().next()).unwrap_or("").to_string();
    let command = head.find("COMMAND");
    let mut out: Vec<Instance> = Vec::new();
    let mut unknown = false;
    for l in lines.filter(|l| !l.trim().is_empty()) {
        let name = l.get(..pid_at).unwrap_or(l).split_whitespace().next().unwrap_or("").to_string();
        if !name.is_empty() {
            unknown = name == "<unknown>";
            if !unknown {
                out.push(Instance { name, kind: "container".into(), state: "stopped".into(), status: "a root filesystem".into(), ..Instance::default() });
            }
        }
        let Ok(pid) = col(l, Some(pid_at)).parse::<u64>() else { continue };
        let space = col(l, ns);
        if unknown && !out.iter().any(|i| i.labels.get("mntns") == Some(&space)) {
            out.push(Instance { name: format!("pid-{pid}"), kind: "container".into(), image: "a squashfs file".into(), ..Instance::default() });
        }
        let i = if unknown { out.iter_mut().find(|i| i.labels.get("mntns").is_none_or(|s| *s == space) && i.name.starts_with("pid-")) } else { out.last_mut() };
        let Some(i) = i else { continue };
        if i.pid == 0 {
            i.pid = pid;
            i.state = "running".into();
            i.created = col(l, started);
            i.labels.insert("mntns".into(), space);
            i.labels.insert("command".into(), command.and_then(|c| l.get(c..)).unwrap_or("").trim().to_string());
        }
        let n = i.labels.get("pids").map(|p| format!("{p} {pid}")).unwrap_or_else(|| pid.to_string());
        i.status = format!("{} running", n.split(' ').count());
        i.labels.insert("pids".into(), n);
    }
    out
}

const JOBS: &str = "an Enroot container is a process of its job: it starts with it (aoex wlen submit --oci-runtime enroot --oci-image <name>) and ends with it or with the job's cancel";

impl Enroot {
    fn argv(&self, words: &[&str], tty: bool) -> Call {
        let mut a = vec![self.0.bin("enroot")];
        a.extend(call(words));
        self.0.wrap(a, tty)
    }
}

impl Client for Enroot {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        Ok(format!("enroot {}", self.0.ask(&self.argv(&["version"], false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(containers(&self.0.ask(&self.argv(&["list", "--fancy"], false))?))
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        Err(refused(format!("{JOBS} — nothing of {} to {}", i.name, act.word())))
    }

    fn plan_absent(&self, _name: &str, _options: &std::collections::BTreeMap<String, String>) -> Result<Vec<Call>> {
        Err(refused(JOBS))
    }

    /// Its root filesystem is removed; one started from a squashfs file has none.
    fn plan_delete(&self, i: &Instance, force: bool) -> Option<Result<Vec<Call>>> {
        Some(if i.name.starts_with("pid-") && !i.image.is_empty() {
            Err(refused(format!("{} runs straight from a squashfs file: there is no root filesystem of it to delete", i.name)))
        } else if i.running() {
            let _ = force;
            Err(refused(format!("{} has running processes ({}): its root filesystem is deleted when its jobs have ended", i.name, i.labels.get("pids").map(String::as_str).unwrap_or(""))))
        } else {
            Ok(vec![self.argv(&["remove", "--force", &i.name], false)])
        })
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("{} writes into the output of its job: the log is the job's (aoex wlen show output)", i.name)))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if i.pid == 0 {
            return Err(refused(format!("no process runs in {}; {JOBS}", i.name)));
        }
        Ok(self.argv(&["exec", &i.pid.to_string(), "sh", "-c", &shell_line(command)], tty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::ErrorKind;

    // recorded from Enroot 4.2.1 on ao01, unprivileged (root filesystems of alpine:3.20)
    const REC: &str = include_str!("../fixtures/enroot.json");

    #[test]
    fn the_root_filesystems_are_listed_with_what_runs_on_them() {
        let (c, _) = replay("enroot:///user", REC);
        assert_eq!(c.version().unwrap(), "enroot 4.2.1");
        let l = c.list().unwrap();
        let by = |n: &str| l.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("{n} in {l:?}"));
        assert_eq!((by("a2").state.as_str(), by("a2").pid), ("stopped", 0));
        assert!(by("a1").running() && by("a1").status == "1 running" && by("a1").labels["command"].starts_with("sh -c"), "{:?}", by("a1"));
        let direct: Vec<_> = l.iter().filter(|i| i.name.starts_with("pid-")).collect();
        assert_eq!(direct.len(), 1, "the one started from a squashfs file: {l:?}");
        assert!(direct[0].running());
    }

    /// The columns of the documentation's example (SIZE, no COMM).
    #[test]
    fn the_columns_are_read_by_their_header() {
        let l = containers("NAME       SIZE  PID    STATE  STARTED   TIME   MNTNS       USERNS      COMMAND\nalpine     5.9M\ncentos     235M  24353  S+     05:39:23  06:54  4026533442  4026533441  -sh\n                 24522  S+     05:39:31  06:46  4026533439  4026533438  -sh\nubuntu     70M   24733  S+     05:39:48  06:29  4026533445  4026533444  sleep infinity\n");
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.pid, i.status.as_str())).collect::<Vec<_>>(), [("alpine", 0, "a root filesystem"), ("centos", 24353, "2 running"), ("ubuntu", 24733, "1 running")]);
        assert_eq!(l[2].labels["command"], "sleep infinity");
        assert!(containers("").is_empty());
    }

    #[test]
    fn a_session_needs_a_process_and_power_is_the_jobs() {
        let (c, _) = replay("enroot:///user", REC);
        let l = c.list().unwrap();
        let (a1, a2) = (l.iter().find(|i| i.name == "a1").unwrap(), l.iter().find(|i| i.name == "a2").unwrap());
        assert_eq!(c.console(a1, "id", false).unwrap().join(" "), format!("enroot exec {} sh -c id", a1.pid));
        assert!(c.console(a2, "id", false).unwrap_err().message.contains("no process runs in a2"));
        for act in [Act::Start, Act::Stop, Act::Restart] {
            assert_eq!(c.plan(a1, act, 5).unwrap_err().kind, ErrorKind::Refused);
        }
        assert!(c.logs(a1, 0).unwrap_err().message.contains("wlen show output"));
        assert_eq!(c.plan_delete(a2, false).unwrap().unwrap()[0].join(" "), "enroot remove --force a2");
        assert!(c.plan_delete(a1, true).unwrap().is_err());
    }
}
