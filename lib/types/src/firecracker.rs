//! FIRECRACKER — microVMs as sandboxes. Two things carry the name:
//!
//! * **the microVMs behind API sockets** (`firecracker:///system`,
//!   `firecracker:///user`, `firecracker://<host>` over ssh): every
//!   Firecracker process serves one microVM on one Unix socket. vcft finds
//!   the sockets under a directory (`?sockets=<dir>`, default
//!   `/run/firecracker`, for an account `$XDG_RUNTIME_DIR/firecracker`; the
//!   jailer's `<id>/root/run/firecracker.socket` lie below it) or takes one
//!   (`?socket=<path>`), asks each who it is (`GET /`) and what it is made
//!   of (`GET /vm/config`). Start is the API's `InstanceStart` on a microVM
//!   that is configured and not started, or `Resumed` on a paused one; stop
//!   is `SendCtrlAltDel` (the guest shuts down; x86_64). A microVM that
//!   ended is gone with its process — Firecracker has no restart: what
//!   launched it starts another.
//! * **firecracker-containerd's containers** (`?via=containerd`): the
//!   containers of the containerd that runs the `aws.firecracker` runtime,
//!   each in a microVM — listed, powered and entered through nerdctl on its
//!   socket (default `/run/firecracker-containerd/containerd.sock`).
//!
//! WHO OWNS WHAT: a Firecracker microVM that is a machine of its own — a
//! kernel and a root disk somebody boots, snapshots and keeps — is a VM and
//! vvft's (its Firecracker provider creates, snapshots and removes it). vcft
//! shows the microVMs as the sandboxes containers run in, and powers them;
//! it never creates one, never changes its machine and has no console of it
//! (the serial console is the standard input and output of the Firecracker
//! process, held by what launched it).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::hosted::{self, Hosted, Shell};
use crate::{call, failed, refused, Act, Base, Call, Client, ErrorKind, Instance, Mode, Result};

pub struct Firecracker {
    base: Base,
    /// the directory the sockets lie under (empty with one socket)
    dir: String,
    /// the one socket of `?socket=`
    socket: Option<String>,
}

/// Is this the runtime of a firecracker-containerd container?
pub fn is_firecracker(runtime: &str) -> bool {
    runtime.trim().contains("firecracker")
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.option("via").is_some() {
        hosted::via(&base, "nerdctl", &["nerdctl"])?;
        let conn = hosted::nerdctl_conn(&base, Some("/run/firecracker-containerd/containerd.sock"));
        return Ok(Box::new(Hosted {
            over_ssh: true,
            inspect: hosted::inspect_runtime("nerdctl"),
            ours: is_firecracker,
            column: "runtime",
            run_flags: call(&["--runtime", "aws.firecracker", "--snapshotter", "devmapper"]),
            probe: Some(vec![base.bin("firecracker"), "--version".into()]),
            shell: Shell::Posix,
            what: "firecracker-containerd container",
            tool: "nerdctl",
            conn,
            base,
        }));
    }
    let socket = base.conn.option("socket").map(str::to_string);
    let dir = match (base.conn.option("sockets"), base.conn.mode) {
        (Some(d), _) => d.trim_end_matches('/').to_string(),
        (None, Mode::User) => match std::env::var("XDG_RUNTIME_DIR") {
            Ok(x) if !x.is_empty() => format!("{}/firecracker", x.trim_end_matches('/')),
            _ if socket.is_some() => String::new(),
            _ => return Err(refused("no XDG_RUNTIME_DIR for this account: name the directory of the Firecracker sockets — firecracker:///user?sockets=<dir>")),
        },
        (None, _) => "/run/firecracker".to_string(),
    };
    if dir.starts_with('-') || socket.as_deref().is_some_and(|s| s.starts_with('-')) {
        return Err(refused("a socket or its directory is a path, never an option"));
    }
    Ok(Box::new(Firecracker { base, dir, socket }))
}

/// What `GET /` and `GET /vm/config` of one socket say, as a microVM.
pub fn microvm(name: &str, socket: &str, info: &str, config: &str) -> std::result::Result<Instance, String> {
    let i: Value = serde_json::from_str(info.trim()).map_err(|e| format!("Firecracker's answer on {socket} does not parse: {e}"))?;
    let c: Value = serde_json::from_str(config.trim()).unwrap_or(Value::Null);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let status = s(&i, "state");
    let mut labels: BTreeMap<String, String> = [("socket".to_string(), socket.to_string())].into_iter().collect();
    if let Some(n) = c["machine-config"]["vcpu_count"].as_u64() {
        labels.insert("vcpus".into(), n.to_string());
    }
    if let Some(n) = c["machine-config"]["mem_size_mib"].as_u64() {
        labels.insert("memory_mib".into(), n.to_string());
    }
    let kernel = s(&c["boot-source"], "kernel_image_path");
    if !kernel.is_empty() {
        labels.insert("kernel".into(), kernel);
    }
    let root = c["drives"].as_array().and_then(|d| d.iter().find(|x| x["is_root_device"].as_bool() == Some(true))).map(|d| s(d, "path_on_host")).unwrap_or_default();
    Ok(Instance {
        name: name.to_string(),
        id: s(&i, "id"),
        kind: "microvm".into(),
        state: match status.as_str() {
            "Running" => "running",
            "Paused" => "paused",
            "Not started" => "created",
            _ => "unknown",
        }
        .into(),
        status: format!("{status} ({} {})", s(&i, "app_name"), s(&i, "vmm_version")),
        image: root,
        labels,
        ..Instance::default()
    })
}

/// The name of a microVM by its socket: the path below the directory without
/// the socket's own file name where that says nothing (`firecracker.socket`).
pub fn name_of(dir: &str, socket: &str) -> String {
    let rel = socket.strip_prefix(dir).unwrap_or(socket).trim_start_matches('/');
    let rel = rel.strip_suffix("/root/run/firecracker.socket").or_else(|| rel.strip_suffix("/firecracker.socket")).or_else(|| rel.strip_suffix("/firecracker.sock")).unwrap_or(rel);
    let rel = rel.strip_suffix(".socket").or_else(|| rel.strip_suffix(".sock")).unwrap_or(rel);
    rel.to_string()
}

impl Firecracker {
    fn wrap(&self, words: Vec<String>) -> Call {
        self.base.wrap(words, false)
    }

    fn curl(&self, socket: &str, more: &[&str], path: &str) -> Call {
        let mut a = vec![self.base.bin("curl"), "-sS".to_string(), "--fail-with-body".into(), "--max-time".into(), "5".into(), "--unix-socket".into(), socket.to_string()];
        a.extend(call(more));
        a.push(format!("http://localhost{path}"));
        self.wrap(a)
    }

    fn sockets(&self) -> Result<Vec<String>> {
        if let Some(s) = &self.socket {
            return Ok(vec![s.clone()]);
        }
        let (code, out, err) = self.base.out(&self.wrap(call(&["find", &self.dir, "-maxdepth", "6", "-type", "s"])))?;
        if code != Some(0) {
            if err.contains("No such file or directory") {
                return Err(failed(ErrorKind::Unreachable, format!("no directory of Firecracker sockets {} (name it: ?sockets=<dir>, or one socket: ?socket=<path>)", self.dir)));
            }
            return Err(crate::classify("find", &err, code));
        }
        let mut v: Vec<String> = out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
        v.sort();
        Ok(v)
    }

    fn put(&self, socket: &str, method: &str, path: &str, body: &str) -> Call {
        self.curl(socket, &["-X", method, "-H", "Content-Type: application/json", "-d", body], path)
    }
}

impl Client for Firecracker {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        let v = self.base.ask(&self.wrap(vec![self.base.bin("firecracker"), "--version".into()]))?;
        let n = self.sockets()?.len();
        Ok(format!("{}, {n} socket{} under {}", v.lines().next().unwrap_or("").trim(), if n == 1 { "" } else { "s" }, self.socket.as_deref().unwrap_or(&self.dir)))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let mut out = Vec::new();
        for s in self.sockets()? {
            let name = match &self.socket {
                Some(one) => std::path::Path::new(one).file_stem().and_then(|x| x.to_str()).unwrap_or("microvm").to_string(),
                None => name_of(&self.dir, &s),
            };
            let (code, info, _) = self.base.out(&self.curl(&s, &[], "/"))?;
            if code != Some(0) {
                // Firecracker leaves its socket behind when it ends
                out.push(Instance { name, kind: "microvm".into(), state: "exited".into(), status: "no Firecracker answers on the socket".into(), labels: [("socket".to_string(), s.clone())].into_iter().collect(), ..Instance::default() });
                continue;
            }
            let (_, config, _) = self.base.out(&self.curl(&s, &[], "/vm/config"))?;
            out.push(microvm(&name, &s, &info, &config).map_err(|m| failed(ErrorKind::Failed, m))?);
        }
        Ok(out)
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        let socket = i.labels.get("socket").cloned().unwrap_or_default();
        match (act, i.state.as_str()) {
            (Act::Start, "running") | (Act::Stop, "created" | "exited") => Ok(vec![]),
            (Act::Start, "created") => Ok(vec![self.put(&socket, "PUT", "/actions", r#"{"action_type":"InstanceStart"}"#)]),
            (Act::Start, "paused") => Ok(vec![self.put(&socket, "PATCH", "/vm", r#"{"state":"Resumed"}"#)]),
            (Act::Stop, "running" | "paused") => Ok(vec![self.put(&socket, "PUT", "/actions", r#"{"action_type":"SendCtrlAltDel"}"#)]),
            (Act::Start, _) => Err(refused(format!("the Firecracker process of {} has ended and a microVM does not start twice: what launched it starts another (firecracker-containerd, the VM family vvft, the operator's unit)", i.name))),
            (Act::Restart, _) => Err(refused("Firecracker has no restart: a microVM that shuts down ends with its process — stop container, then what launched it starts another")),
            (Act::Stop, _) => Err(refused(format!("the microVM {} is {}: nothing to stop", i.name, i.state))),
        }
    }

    /// The API's calls; what Firecracker says of a refused one (its
    /// `fault_message`) is the failure's reason.
    fn run(&self, calls: &[Call]) -> Result<()> {
        for c in calls {
            let (code, out, err) = self.base.out(c)?;
            if code != Some(0) {
                let fault = serde_json::from_str::<Value>(out.trim()).ok().and_then(|v| v["fault_message"].as_str().map(str::to_string));
                return Err(match fault {
                    Some(f) => failed(ErrorKind::Failed, format!("Firecracker: {f}")),
                    None => crate::classify("curl", &err, code),
                });
            }
        }
        Ok(())
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("the log of the microVM {} is the file its launcher named (--log-path) and its console the launcher's own standard output: vcft has neither — firecracker-containerd's containers have logs (firecracker://…?via=containerd)", i.name)))
    }

    fn console(&self, i: &Instance, _command: &str, _tty: bool) -> Result<Call> {
        Err(refused(format!("a Firecracker microVM has no exec: the serial console of {} is the standard input and output of its Firecracker process, held by what launched it — enter a container in it through firecracker-containerd (firecracker://…?via=containerd) or the guest through ssh", i.name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;

    /// Recorded on ao01 from Firecracker v1.18.0 (two processes: one booted, one configured and not started; one socket left behind).
    const REC: &str = include_str!("../fixtures/firecracker.json");

    #[test]
    fn the_microvms_behind_the_sockets_are_listed_with_what_they_are_made_of() {
        let (c, _) = replay("firecracker:///user?sockets=/srv/fc", REC);
        assert_eq!(c.version().unwrap(), "Firecracker v1.18.0, 3 sockets under /srv/fc");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.kind.as_str(), i.state.as_str())).collect::<Vec<_>>(), [("gone", "microvm", "exited"), ("vm1", "microvm", "running"), ("vm2", "microvm", "created")]);
        assert_eq!((l[1].id.as_str(), l[1].labels["vcpus"].as_str(), l[1].labels["memory_mib"].as_str()), ("vm1", "2", "256"));
        assert!(l[1].image.ends_with("rootfs.ext4") && l[1].status.starts_with("Running (Firecracker 1.18.0"), "{} {}", l[1].image, l[1].status);
        assert_eq!(l[0].status, "no Firecracker answers on the socket");
    }

    #[test]
    fn power_is_the_api_and_what_firecracker_has_not_is_said() {
        let (c, _) = replay("firecracker:///user?sockets=/srv/fc", REC);
        let l = c.list().unwrap();
        assert_eq!(c.plan(&l[2], Act::Start, 10).unwrap()[0].join(" "), r#"curl -sS --fail-with-body --max-time 5 --unix-socket /srv/fc/vm2.socket -X PUT -H Content-Type: application/json -d {"action_type":"InstanceStart"} http://localhost/actions"#);
        assert!(c.plan(&l[1], Act::Start, 10).unwrap().is_empty());
        assert!(c.plan(&l[1], Act::Stop, 10).unwrap()[0].join(" ").contains("SendCtrlAltDel"));
        assert!(c.plan(&l[0], Act::Start, 10).unwrap_err().message.contains("does not start twice"));
        assert_eq!(c.plan(&l[1], Act::Restart, 10).unwrap_err().kind, ErrorKind::Refused);
        assert!(c.console(&l[1], "", true).unwrap_err().message.contains("serial console"));
        assert_eq!(c.logs(&l[1], 0).unwrap_err().kind, ErrorKind::Refused);
    }

    #[test]
    fn what_firecracker_says_of_a_refused_call_is_the_reason() {
        // recorded on ao01: InstanceStart on a microVM without a kernel
        let (c, _) = replay(
            "firecracker:///user?socket=/srv/fc/x.socket",
            r#"[{"argv":["curl","-sS","--fail-with-body","--max-time","5","--unix-socket","/srv/fc/x.socket","-X","PUT","-H","Content-Type: application/json","-d","{\"action_type\":\"InstanceStart\"}","http://localhost/actions"],"code":22,"stdout":"{\"fault_message\":\"Start microvm error: Cannot start microvm without kernel configuration.\"}","stderr":"curl: (22) The requested URL returned error: 400\n"}]"#,
        );
        let i = Instance { name: "x".into(), state: "created".into(), labels: [("socket".to_string(), "/srv/fc/x.socket".to_string())].into_iter().collect(), ..Instance::default() };
        let e = c.run(&c.plan(&i, Act::Start, 10).unwrap()).unwrap_err();
        assert_eq!(e.message, "Firecracker: Start microvm error: Cannot start microvm without kernel configuration.");
    }

    #[test]
    fn a_socket_names_its_microvm_and_firecracker_containerd_is_containerds() {
        assert_eq!(name_of("/run/firecracker", "/run/firecracker/vm1.socket"), "vm1");
        assert_eq!(name_of("/srv/jailer/firecracker", "/srv/jailer/firecracker/web-7/root/run/firecracker.socket"), "web-7");
        assert_eq!(name_of("/run/firecracker", "/run/firecracker/a/b.sock"), "a/b");
        let (c, _) = replay("firecracker://fc1?via=containerd", "[]");
        let opts = [("image".to_string(), "docker.io/library/alpine:3.20".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("a1", &opts).unwrap()[0].join(" "), "ssh -o BatchMode=yes fc1 -- nerdctl --address /run/firecracker-containerd/containerd.sock run -d --name a1 --runtime aws.firecracker --snapshotter devmapper docker.io/library/alpine:3.20");
        let (c, _) = replay("firecracker:///system", r#"[{"argv":["find","/run/firecracker","-maxdepth","6","-type","s"],"code":1,"stderr":"find: '/run/firecracker': No such file or directory\n"}]"#);
        assert_eq!(c.list().unwrap_err().kind, ErrorKind::Unreachable);
    }
}
