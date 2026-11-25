//! containerd's own containers (a namespace's: nerdctl's `default`, or any
//! other with `?namespace=`), reached through nerdctl — the caller's
//! rootless containerd (`containerd:///user`), the host's
//! (`containerd:///system`), another host's over ssh. The CRI's pods and
//! containers of the same daemon are [`crate::cri`]'s (`containerd+cri://`).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{call, failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Result};

pub struct Containerd(pub Base);

impl Containerd {
    /// nerdctl and its connection arguments, then the call's own.
    fn argv(&self, words: &[&str]) -> Call {
        let b = &self.0;
        let mut a = vec![b.bin("nerdctl")];
        if let Some(s) = b.conn.option("socket") {
            a.extend(["--address".to_string(), s.to_string()]);
        }
        if let Some(n) = b.conn.option("namespace") {
            a.extend(["--namespace".to_string(), n.to_string()]);
        }
        a.extend(call(words));
        a
    }
}

/// `nerdctl container inspect` (Docker's shape) read.
pub fn instances(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("nerdctl's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(v.as_array()
        .ok_or("nerdctl's answer is no list")?
        .iter()
        .map(|c| {
            let st = &c["State"];
            let status = s(st, "Status");
            let labels: BTreeMap<String, String> = c["Config"]["Labels"].as_object().map(|m| m.iter().filter(|(k, _)| !k.starts_with("nerdctl/")).map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
            let mut addresses: Vec<String> = c["NetworkSettings"]["Networks"].as_object().map(|m| m.values().map(|n| s(n, "IPAddress")).collect()).unwrap_or_default();
            addresses.push(s(&c["NetworkSettings"], "IPAddress"));
            addresses.retain(|a| !a.is_empty());
            addresses.dedup();
            Instance {
                name: s(c, "Name").trim_start_matches('/').to_string(),
                id: s(c, "Id"),
                kind: "container".into(),
                state: match status.as_str() {
                    "running" | "restarting" => "running",
                    "paused" | "pausing" => "paused",
                    "created" => "created",
                    // nerdctl says nothing of a container that has no task yet
                    "" if st["Pid"].as_u64().unwrap_or(0) == 0 && s(st, "StartedAt").is_empty() => "created",
                    "exited" | "stopped" | "dead" => "exited",
                    _ => "unknown",
                }
                .into(),
                status,
                image: s(&c["Config"], "Image"),
                created: s(c, "Created"),
                pod: String::new(),
                addresses,
                labels,
                pid: st["Pid"].as_u64().unwrap_or(0),
            }
        })
        .collect())
}

impl Client for Containerd {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let out = self.0.ask(&self.0.wrap(self.argv(&["version", "--format", "{{json .}}"]), false))?;
        let v: Value = serde_json::from_str(out.trim()).map_err(|e| failed(ErrorKind::Failed, format!("nerdctl's answer does not parse: {e}")))?;
        let server = v["Server"]["Components"].as_array().and_then(|a| a.iter().find(|c| c["Name"] == "containerd")).and_then(|c| c["Version"].as_str()).unwrap_or("");
        if server.is_empty() {
            return Err(failed(ErrorKind::Unreachable, "nerdctl answers, containerd does not"));
        }
        let rootless = v["Server"]["Components"].as_array().is_some_and(|a| a.iter().any(|c| c["Name"] == "rootlesskit"));
        Ok(format!("containerd {server}{}, nerdctl {}", if rootless { " rootless" } else { "" }, v["Client"]["Version"].as_str().unwrap_or("?")))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let ids = self.0.ask(&self.0.wrap(self.argv(&["ps", "--all", "--quiet", "--no-trunc"]), false))?;
        let ids: Vec<&str> = ids.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let mut w = vec!["container", "inspect", "--mode", "dockercompat"];
        w.extend(ids);
        instances(&self.0.ask(&self.0.wrap(self.argv(&w), false))?).map_err(|m| failed(ErrorKind::Failed, m))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        let w = |c: Call| self.0.wrap(c, false);
        Ok(match act {
            Act::Start if i.running() => vec![],
            Act::Start if i.stopped() => vec![w(self.argv(&["start", &i.name]))],
            Act::Stop if i.stopped() => vec![],
            Act::Stop if i.running() || i.state == "paused" => vec![w(self.argv(&["stop", "--time", &t, &i.name]))],
            Act::Restart if i.running() || i.stopped() => vec![w(self.argv(&["restart", "--time", &t, &i.name]))],
            _ => return Err(refused(format!("the container is {}; containerd does not {} it from that state", i.state, act.word()))),
        })
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let t = tail.to_string();
        let mut w = vec!["logs"];
        if tail > 0 {
            w.extend(["--tail", &t]);
        }
        w.push(&i.name);
        let (code, out, err) = self.0.out(&self.0.wrap(self.argv(&w), false))?;
        if code == Some(0) {
            Ok(format!("{out}{err}"))
        } else {
            Err(crate::classify("nerdctl", &err, code))
        }
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let t = if tail > 0 { tail.to_string() } else { "all".into() };
        Ok(self.0.wrap(self.argv(&["logs", "--follow", "--tail", &t, &i.name]), false))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        let line = shell_line(command);
        let mut w = vec!["exec"];
        if tty {
            w.extend(["--interactive", "--tty"]);
        }
        w.extend([i.name.as_str(), "sh", "-c", &line]);
        Ok(self.0.wrap(self.argv(&w), tty))
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    // recorded from containerd v2.4.2 (rootless) with nerdctl v2.4.2 on ao01
    const REC: &str = include_str!("../fixtures/containerd.json");

    #[test]
    fn the_containers_of_a_namespace_are_listed_with_their_state() {
        let (c, _) = replay("containerd:///user", REC);
        assert_eq!(c.version().unwrap(), "containerd v2.4.2 rootless, nerdctl v2.4.2");
        let l = c.list().unwrap();
        let by = |n: &str| l.iter().find(|i| i.name == n).unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!((by("web").state.as_str(), by("idle").state.as_str(), by("done1").state.as_str()), ("running", "created", "exited"));
        assert_eq!(by("web").image, "docker.io/library/alpine:3.20");
        assert!(by("web").pid > 0 && by("web").id.len() == 64);
        assert!(by("web").labels.keys().all(|k| !k.starts_with("nerdctl/")), "nerdctl's own records are not the container's labels");
        assert_eq!(c.find(&by("web").id[..12]).unwrap().name, "web", "found by the beginning of its id too");
        assert_eq!(c.find("nosuch").unwrap_err().kind, ErrorKind::NotFound);
    }

    #[test]
    fn the_power_acts_are_nerdctls_and_only_from_a_state_that_has_them() {
        let (c, _) = replay("containerd:///user?namespace=lab", REC);
        let mut web = crate::Instance { name: "web".into(), state: "running".into(), ..Default::default() };
        assert_eq!(c.plan(&web, Act::Stop, 7).unwrap(), vec![crate::call(&["nerdctl", "--namespace", "lab", "stop", "--time", "7", "web"])]);
        assert!(c.plan(&web, Act::Start, 10).unwrap().is_empty(), "already running: nothing to do");
        web.state = "exited".into();
        assert_eq!(c.plan(&web, Act::Start, 10).unwrap()[0].join(" "), "nerdctl --namespace lab start web");
        web.state = "paused".into();
        assert_eq!(c.plan(&web, Act::Restart, 10).unwrap_err().kind, ErrorKind::Refused);
        assert_eq!(c.console(&web, "id", false).unwrap().join(" "), "nerdctl --namespace lab exec web sh -c id");
        assert_eq!(c.follow(&web, 50).unwrap().join(" "), "nerdctl --namespace lab logs --follow --tail 50 web");
        let (r, _) = replay("containerd://h1", REC);
        assert_eq!(r.console(&web, "", true).unwrap()[..10].join(" "), "ssh -o BatchMode=yes -t h1 -- nerdctl exec --interactive --tty");
    }
}
