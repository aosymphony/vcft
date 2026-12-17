//! THE CRI of containerd (`containerd+cri://`) and of CRI-O (`crio://`) —
//! the kubelet's interface, spoken on the runtime's socket by crictl (the
//! CRI's gRPC client): pod sandboxes, their containers, a container's log,
//! a session in it. The CRI starts a created container once and stops a
//! running one; it has no restart — that is the kubelet's, by the pod's
//! restart policy, and the answer says so.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{call, failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Mode, Result};

pub struct Cri(pub Base);

/// The runtime's socket where the runtime puts it.
pub fn default_socket(scheme: &str) -> &'static str {
    if scheme == "crio" {
        "/var/run/crio/crio.sock"
    } else {
        "/run/containerd/containerd.sock"
    }
}

impl Cri {
    fn title(&self) -> &'static str {
        if self.0.conn.scheme == "crio" {
            "CRI-O"
        } else {
            "containerd"
        }
    }

    /// crictl on the runtime's socket. The caller's rootless containerd
    /// (`containerd+cri:///user`) listens inside its RootlessKit namespaces:
    /// crictl is run there (nsenter into the child whose pid RootlessKit wrote;
    /// into its network namespace only when it has one of its own — with
    /// RootlessKit's host network driver the child shares the caller's, and
    /// entering that one is refused).
    fn argv(&self, words: &[&str]) -> Result<Call> {
        let b = &self.0;
        let mut a = Vec::new();
        if b.conn.mode == Mode::User {
            let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/0".into());
            let pidfile = format!("{dir}/containerd-rootless/child_pid");
            let pid = b.conn.option("rootlesskit-pid").map(str::to_string).or_else(|| std::fs::read_to_string(&pidfile).ok().map(|p| p.trim().to_string())).filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
            let Some(pid) = pid else {
                return Err(failed(ErrorKind::Unreachable, format!("the caller's rootless {} is not running (no {pidfile})", self.title())));
            };
            let mut ns = vec!["nsenter", "-U", "--preserve-credentials", "-m"];
            if !shares_my_network(&pid) {
                ns.push("-n");
            }
            ns.extend(["-t", pid.as_str()]);
            a.extend(call(&ns));
        }
        let socket = b.conn.option("socket").unwrap_or(default_socket(&b.conn.scheme));
        a.extend([b.bin("crictl"), "--runtime-endpoint".to_string(), format!("unix://{socket}")]);
        a.extend(call(words));
        Ok(b.wrap(a, false))
    }

    fn json(&self, words: &[&str]) -> Result<Value> {
        let out = self.0.ask(&self.argv(words)?)?;
        serde_json::from_str(&out).map_err(|e| failed(ErrorKind::Failed, format!("crictl's answer does not parse: {e}")))
    }
}

/// The process `pid` is in this process's network namespace (both links
/// read and equal); anything unread counts as a namespace of its own.
fn shares_my_network(pid: &str) -> bool {
    match (std::fs::read_link(format!("/proc/{pid}/ns/net")), std::fs::read_link("/proc/self/ns/net")) {
        (Ok(theirs), Ok(mine)) => theirs == mine,
        _ => false,
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn labels(v: &Value) -> BTreeMap<String, String> {
    v["labels"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
}

/// `crictl pods -o json` read: sandbox id → the pod.
pub fn pods(v: &Value) -> Vec<Instance> {
    v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let status = s(p, "state");
                    let ns = s(&p["metadata"], "namespace");
                    let name = s(&p["metadata"], "name");
                    Instance {
                        name: if ns.is_empty() || ns == "default" { name } else { format!("{ns}.{name}") },
                        id: s(p, "id"),
                        kind: "pod".into(),
                        state: if status == "SANDBOX_READY" { "running" } else { "stopped" }.into(),
                        status,
                        image: s(p, "runtimeHandler"),
                        created: s(p, "createdAt"),
                        labels: labels(p),
                        ..Instance::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `crictl ps -a -o json` read. A container is named `<pod>.<container>`
/// (the CRI's own name is unique in its pod only); an earlier attempt of the
/// same container carries the beginning of its id after the name.
pub fn containers(v: &Value, pods: &[Instance]) -> Vec<Instance> {
    let mut rows: Vec<Instance> = v["containers"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let status = s(c, "state");
                    let pod = pods.iter().find(|p| p.id == s(c, "podSandboxId")).map(|p| p.name.clone()).unwrap_or_default();
                    let own = s(&c["metadata"], "name");
                    Instance {
                        name: if pod.is_empty() { own } else { format!("{pod}.{own}") },
                        id: s(c, "id"),
                        kind: "container".into(),
                        state: match status.as_str() {
                            "CONTAINER_RUNNING" => "running",
                            "CONTAINER_CREATED" => "created",
                            "CONTAINER_EXITED" => "exited",
                            _ => "unknown",
                        }
                        .into(),
                        status,
                        image: Some(s(&c["image"], "image")).filter(|i| !i.is_empty()).unwrap_or_else(|| s(c, "imageRef")),
                        created: s(c, "createdAt"),
                        pod,
                        labels: labels(c),
                        ..Instance::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    // the newest attempt keeps the name
    rows.sort_by(|a, b| a.name.cmp(&b.name).then(b.created.len().cmp(&a.created.len())).then(b.created.cmp(&a.created)));
    for i in 1..rows.len() {
        if rows[i].name == rows[i - 1].name.split('~').next().unwrap_or("") {
            let short: String = rows[i].id.chars().take(8).collect();
            rows[i].name = format!("{}~{short}", rows[i].name);
        }
    }
    rows
}

impl Client for Cri {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let out = self.0.ask(&self.argv(&["version"])?)?;
        let field = |k: &str| out.lines().find_map(|l| l.trim().strip_prefix(k)).map(|v| v.trim().to_string()).unwrap_or_default();
        let (name, ver) = (field("RuntimeName:"), field("RuntimeVersion:"));
        if name.is_empty() {
            return Err(failed(ErrorKind::Failed, "crictl's answer names no runtime"));
        }
        Ok(format!("{name} {ver}, CRI {}", field("RuntimeApiVersion:")))
    }

    fn pods(&self) -> Result<Vec<Instance>> {
        Ok(pods(&self.json(&["pods", "-o", "json"])?))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let p = self.pods()?;
        Ok(containers(&self.json(&["ps", "-a", "-o", "json"])?, &p))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        Ok(match act {
            Act::Start if i.running() => vec![],
            Act::Start if i.state == "created" => vec![self.argv(&["start", &i.id])?],
            Act::Start => return Err(refused(format!("the container is {}; the CRI starts a created container once and never an exited one again — the kubelet makes the next attempt by the pod's restart policy", i.state))),
            Act::Stop if i.running() => vec![self.argv(&["stop", "--timeout", &t, &i.id])?],
            Act::Stop if i.stopped() => vec![],
            Act::Stop => return Err(refused(format!("the container is {}; the CRI stops a running one", i.state))),
            Act::Restart => return Err(refused(format!("the CRI has no restart: {} stops a container (stop container) and the kubelet starts its next attempt by the pod's restart policy", self.title()))),
        })
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let t = tail.to_string();
        let mut w = vec!["logs"];
        if tail > 0 {
            w.extend(["--tail", &t]);
        }
        w.push(&i.id);
        let (code, out, err) = self.0.out(&self.argv(&w)?)?;
        if code == Some(0) {
            Ok(format!("{out}{err}"))
        } else {
            Err(crate::classify("crictl", &err, code))
        }
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let t = tail.to_string();
        let mut w = vec!["logs", "--follow"];
        if tail > 0 {
            w.extend(["--tail", &t]);
        }
        w.push(&i.id);
        self.argv(&w)
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if !i.running() {
            return Err(refused(format!("the container is {}; the CRI execs in a running one", i.state)));
        }
        let line = shell_line(command);
        let mut w = vec!["exec"];
        if tty {
            w.extend(["--interactive", "--tty"]);
        }
        w.extend([i.id.as_str(), "sh", "-c", &line]);
        let mut a = self.argv(&w)?;
        if tty && self.0.conn.mode == Mode::Remote {
            a.insert(3, "-t".into());
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    // tested against recordings only: crictl's documented answers (cri-api v1)
    // of a kubelet's node — two pods, a restarted container
    const REC: &str = include_str!("../fixtures/cri.json");

    #[test]
    fn pods_and_containers_are_read_from_the_cri() {
        let (c, _) = replay("crio:///system", REC);
        assert_eq!(c.version().unwrap(), "cri-o 1.33.4, CRI v1");
        let pods = c.pods().unwrap();
        assert_eq!(pods.iter().map(|p| (p.name.as_str(), p.state.as_str())).collect::<Vec<_>>(), [("kube-system.coredns-7d764666f9-x2x9k", "running"), ("web-0", "stopped")]);
        let l = c.list().unwrap();
        let names: Vec<(&str, &str)> = l.iter().map(|i| (i.name.as_str(), i.state.as_str())).collect();
        assert_eq!(names, [("kube-system.coredns-7d764666f9-x2x9k.coredns", "running"), ("web-0.init", "created"), ("web-0.nginx", "running"), ("web-0.nginx~4c1f0e9a", "exited")], "the newest attempt keeps the name");
        assert_eq!(l[2].pod, "web-0");
        assert_eq!(l[2].image, "docker.io/library/nginx:1.29");
        assert_eq!(l[2].labels.get("io.kubernetes.container.name").map(String::as_str), Some("nginx"));
    }

    #[test]
    fn the_cri_starts_a_created_container_stops_a_running_one_and_has_no_restart() {
        let (c, r) = replay("crio:///system", REC);
        let l = c.list().unwrap();
        let by = |n: &str| l.iter().find(|i| i.name == n).unwrap();
        let stop = c.plan(by("web-0.nginx"), Act::Stop, 30).unwrap();
        assert_eq!(stop[0].join(" "), "crictl --runtime-endpoint unix:///var/run/crio/crio.sock stop --timeout 30 9b2f6c0d1e7a4b5c8d9e0f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e");
        c.run(&stop).unwrap();
        assert!(r.asked().last().unwrap().contains(" stop --timeout 30 9b2f6c0d"));
        assert_eq!(c.plan(by("web-0.init"), Act::Start, 10).unwrap()[0][3..].join(" "), "start 77aa6c0d1e7a4b5c8d9e0f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e");
        let e = c.plan(by("web-0.nginx~4c1f0e9a"), Act::Start, 10).unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("never an exited one"), "{e}");
        assert!(c.plan(by("web-0.nginx"), Act::Restart, 10).unwrap_err().message.contains("CRI has no restart"));
        assert_eq!(c.logs(by("web-0.nginx"), 2).unwrap(), "2026/11/25 20:11:02 [notice] 1#1: start worker processes\n2026/11/25 20:11:02 [notice] 1#1: start worker process 29\n");
        assert_eq!(c.console(by("web-0.nginx"), "", true).unwrap()[3..6].join(" "), "exec --interactive --tty");
        assert_eq!(c.console(by("web-0.init"), "", true).unwrap_err().kind, ErrorKind::Refused);
        assert_eq!(c.follow(by("web-0.nginx"), 200).unwrap()[3..6].join(" "), "logs --follow --tail");
    }

    #[test]
    fn the_rootless_cri_enters_a_network_namespace_only_of_its_own() {
        let i = crate::Instance { id: "abc".into(), state: "running".into(), ..Default::default() };
        let me = std::process::id().to_string();
        let (c, _) = replay(&format!("containerd+cri:///user?rootlesskit-pid={me}"), REC);
        assert_eq!(c.plan(&i, Act::Stop, 5).unwrap()[0][..6].join(" "), format!("nsenter -U --preserve-credentials -m -t {me}"), "host network driver: the caller's own namespace is not entered");
        let (c, _) = replay("containerd+cri:///user?rootlesskit-pid=4194999", REC);
        assert_eq!(c.plan(&i, Act::Stop, 5).unwrap()[0][..7].join(" "), "nsenter -U --preserve-credentials -m -n -t 4194999");
    }

    #[test]
    fn containerds_cri_is_on_its_own_socket_and_a_remote_one_over_ssh() {
        let (c, _) = replay("containerd+cri://node1", REC);
        let i = crate::Instance { id: "abc".into(), state: "running".into(), ..Default::default() };
        assert_eq!(c.plan(&i, Act::Stop, 5).unwrap()[0].join(" "), "ssh -o BatchMode=yes node1 -- crictl --runtime-endpoint unix:///run/containerd/containerd.sock stop --timeout 5 abc");
        assert_eq!(c.console(&i, "", true).unwrap()[..6].join(" "), "ssh -o BatchMode=yes -t node1 --");
    }
}
