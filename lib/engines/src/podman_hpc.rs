//! PODMAN-HPC (NERSC) — podman for the nodes of an HPC system: the same
//! commands on a store of its own, squashed images a whole system shares and
//! the site's modules (GPU, MPI). Its containers are podman's in that store:
//! `podman-hpc ps`, start, stop, restart, logs and exec, each handed on by
//! the wrapper with the site's options.

use serde_json::Value;

use crate::{call, failed, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Result};

pub struct PodmanHpc(pub Base);

/// `podman-hpc ps --all --format json` read.
pub fn containers(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("podman-hpc's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter(|i| i["IsInfra"] != Value::Bool(true))
                .map(|i| Instance {
                    name: i["Names"][0].as_str().unwrap_or("").to_string(),
                    id: s(i, "Id"),
                    kind: "container".into(),
                    state: s(i, "State").replace("configured", "created"),
                    status: s(i, "Status"),
                    image: s(i, "Image"),
                    created: s(i, "CreatedAt"),
                    pod: s(i, "PodName"),
                    labels: i["Labels"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default(),
                    pid: i["Pid"].as_u64().unwrap_or(0),
                    ..Instance::default()
                })
                .collect()
        })
        .unwrap_or_default())
}

impl PodmanHpc {
    fn argv(&self, words: &[&str], tty: bool) -> Call {
        let mut a = vec![self.0.bin("podman-hpc")];
        a.extend(call(words));
        self.0.wrap(a, tty)
    }
}

impl Client for PodmanHpc {
    fn base(&self) -> &Base {
        &self.0
    }

    /// `podman-hpc version` is podman's: its own stands first in `infohpc`.
    fn version(&self) -> Result<String> {
        let out = self.0.ask(&self.argv(&["infohpc"], false))?;
        Ok(out.lines().next().unwrap_or("").trim().replace(" Version: ", " "))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        containers(&self.0.ask(&self.argv(&["ps", "--all", "--format", "json"], false))?).map_err(|m| failed(ErrorKind::Failed, m))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        Ok(match act {
            Act::Start if i.running() => vec![],
            Act::Start => vec![self.argv(&["start", &i.name], false)],
            Act::Stop if i.stopped() => vec![],
            Act::Stop => vec![self.argv(&["stop", "--time", &t, &i.name], false)],
            Act::Restart => vec![self.argv(&["restart", "--time", &t, &i.name], false)],
        })
    }

    fn plan_delete(&self, i: &Instance, force: bool) -> Option<Result<Vec<Call>>> {
        Some(Ok(vec![if force { self.argv(&["rm", "--force", &i.name], false) } else { self.argv(&["rm", &i.name], false) }]))
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let n = tail.to_string();
        let a = if tail > 0 { self.argv(&["logs", "--tail", &n, &i.name], false) } else { self.argv(&["logs", &i.name], false) };
        let (code, out, err) = self.0.out(&a)?;
        // a container's stderr comes on stderr
        if code == Some(0) { Ok(format!("{out}{err}")) } else { Err(crate::classify("podman-hpc", &err, code)) }
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let n = tail.to_string();
        Ok(if tail > 0 { self.argv(&["logs", "--follow", "--tail", &n, &i.name], false) } else { self.argv(&["logs", "--follow", &i.name], false) })
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        let line = shell_line(command);
        Ok(if tty { self.argv(&["exec", "--interactive", "--tty", &i.name, "sh", "-c", &line], true) } else { self.argv(&["exec", &i.name, "sh", "-c", &line], false) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;

    // recorded from podman-hpc 1.2.2 on ao01, rootless (containers of alpine:3.20)
    const REC: &str = include_str!("../fixtures/podman-hpc.json");

    #[test]
    fn the_containers_of_its_own_store_are_listed_and_powered() {
        let (c, _) = replay("podman-hpc:///user", REC);
        assert_eq!(c.version().unwrap(), "Podman-HPC 1.2.2");
        let l = c.list().unwrap();
        let by = |n: &str| l.iter().find(|i| i.name == n).unwrap();
        assert!(by("job1").running() && by("job1").pid > 0 && by("job1").image == "docker.io/library/alpine:3.20");
        assert!(by("job2").stopped());
        assert!(c.plan(by("job1"), Act::Start, 5).unwrap().is_empty() && c.plan(by("job2"), Act::Stop, 5).unwrap().is_empty());
        assert_eq!(c.plan(by("job1"), Act::Stop, 5).unwrap()[0].join(" "), "podman-hpc stop --time 5 job1");
        assert_eq!(c.plan_delete(by("job2"), false).unwrap().unwrap()[0].join(" "), "podman-hpc rm job2");
        assert_eq!(c.console(by("job1"), "id", false).unwrap().join(" "), "podman-hpc exec job1 sh -c id");
        assert_eq!(c.logs(by("job2"), 0).unwrap(), "out\nerr\n");
        let (r, _) = replay("podman-hpc://login1", REC);
        assert_eq!(r.console(by("job1"), "", true).unwrap()[..10].join(" "), "ssh -o BatchMode=yes -t login1 -- podman-hpc exec --interactive --tty");
    }
}
