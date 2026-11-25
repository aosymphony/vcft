//! KATA CONTAINERS — sandboxed containers: each pod or container runs in a
//! lightweight VM of its own (QEMU, Cloud Hypervisor, Firecracker or
//! Dragonball) behind the containerd shim v2 `io.containerd.kata.v2`. Kata
//! is no engine: its containers are containerd's (`kata:///system`,
//! `kata://<host>` over ssh — through nerdctl, the default) or Docker's
//! (`?via=docker`) that were created with that runtime; vcft lists exactly
//! those, powers them through the host engine and runs a new one with
//! `--runtime io.containerd.kata.v2`. On a Kubernetes node the pods of the
//! RuntimeClass `kata` are the CRI's (the `containerd+cri` and `crio`
//! engines, the Kubernetes platform); the VM behind a sandbox is Kata's own
//! and no VM of vvft.

use crate::hosted::{self, Hosted, Shell};
use crate::{call, Base, Client, Result};

/// Is this the runtime of a Kata container? (`io.containerd.kata.v2`, `io.containerd.kata-qemu.v2`, `kata-runtime`, `kata`)
pub fn is_kata(runtime: &str) -> bool {
    let r = runtime.trim().rsplit('/').next().unwrap_or("");
    r.starts_with("io.containerd.kata") || r == "kata" || r.starts_with("kata-")
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    let tool = hosted::via(&base, "nerdctl", &["nerdctl", "docker"])?;
    let conn = if tool == "nerdctl" { hosted::nerdctl_conn(&base, None) } else { vec![] };
    Ok(Box::new(Hosted {
        over_ssh: true,
        inspect: hosted::inspect_runtime(tool),
        ours: is_kata,
        column: "runtime",
        run_flags: call(&["--runtime", "io.containerd.kata.v2"]),
        probe: Some(vec![base.bin("kata-runtime"), "--version".into()]),
        shell: Shell::Posix,
        what: "Kata container",
        tool,
        conn,
        base,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::Act;

    /// Written from the documented answers of nerdctl 2 and kata-runtime 3 (no Kata host in the lab).
    const REC: &str = include_str!("../fixtures/kata.json");

    #[test]
    fn the_kata_containers_of_containerd_are_listed_and_powered() {
        let (c, r) = replay("kata://kata1", REC);
        assert_eq!(c.version().unwrap(), "kata-runtime  : 3.21.0 under nerdctl version 2.1.6");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str())).collect::<Vec<_>>(), [("web-kata", "running"), ("batch-kata", "exited")]);
        assert_eq!(l[0].labels.get("runtime").map(String::as_str), Some("io.containerd.kata.v2"));
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes kata1 -- nerdctl stop -t 10 web-kata");
        assert_eq!(c.plan(&l[1], Act::Start, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes kata1 -- nerdctl start batch-kata");
        assert_eq!(c.console(&l[0], "", true).unwrap()[..8].join(" "), "ssh -o BatchMode=yes -t kata1 -- nerdctl exec");
        let opts = [("image".to_string(), "docker.io/library/nginx:alpine".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("web2", &opts).unwrap()[0].join(" "), "ssh -o BatchMode=yes kata1 -- nerdctl run -d --name web2 --runtime io.containerd.kata.v2 docker.io/library/nginx:alpine");
        assert_eq!(r.asked().len(), 5);
    }

    #[test]
    fn the_runtime_names_of_kata() {
        assert!(is_kata("io.containerd.kata.v2") && is_kata("io.containerd.kata-qemu.v2") && is_kata("kata") && is_kata("/usr/bin/kata-runtime"));
        assert!(!is_kata("io.containerd.runc.v2") && !is_kata("runsc") && !is_kata(""));
    }
}
