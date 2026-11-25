//! gVISOR — sandboxed containers: an OCI container whose runtime is `runsc`
//! runs its workload on gVisor's user-space kernel (the Sentry), not on the
//! host's. gVisor is no engine: its sandboxes are the containers of Podman
//! (`gvisor:///user`, `gvisor:///system`, the default), of containerd
//! (`?via=containerd`, runtime `io.containerd.runsc.v1`) or of Docker
//! (`?via=docker`, runtime `runsc`) that were created with it — vcft lists
//! exactly those, powers them through their host engine and runs a new one
//! with `--runtime runsc`. `runsc list` (the sandboxes runsc itself knows
//! under its root directory) is read by [`sandboxes`].
//!
//! Rootless (`gvisor:///user`): runsc cannot ask systemd for a cgroup nor
//! apply an SELinux label, so Podman is called with `--cgroup-manager
//! cgroupfs --runtime-flag ignore-cgroups` (every call: Podman does not
//! keep a runtime flag with the container, and a start needs it again) and
//! a new sandbox is run with `--security-opt label=disable`.

use serde_json::Value;

use crate::hosted::{self, Hosted, Shell};
use crate::{call, Base, Client, Instance, Mode, Result};

/// Is this the runtime of a gVisor sandbox? (`runsc`, a path to it, `io.containerd.runsc.v1`)
pub fn is_runsc(runtime: &str) -> bool {
    let r = runtime.trim();
    r.rsplit('/').next() == Some("runsc") || r.starts_with("io.containerd.runsc.")
}

/// `runsc --root <dir> list --format json` read: the sandboxes runsc knows.
pub fn sandboxes(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("runsc's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let status = s(c, "status");
                    Instance {
                        name: s(c, "id"),
                        id: s(c, "id"),
                        kind: "container".into(),
                        state: match status.as_str() {
                            "running" => "running",
                            "paused" => "paused",
                            "created" | "creating" => "created",
                            "stopped" => "exited",
                            _ => "unknown",
                        }
                        .into(),
                        status,
                        image: s(c, "bundle"),
                        created: s(c, "created"),
                        labels: c["annotations"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default(),
                        pid: c["pid"].as_u64().unwrap_or(0),
                        ..Instance::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    let tool = hosted::via(&base, "podman", &["podman", "nerdctl", "docker"])?;
    let runsc = base.bin("runsc");
    let rootless = base.conn.mode == Mode::User;
    let (conn, run_flags) = match tool {
        "podman" => {
            // runsc's own flag goes with every call: Podman does not keep it with the container
            (if rootless { call(&["--cgroup-manager", "cgroupfs", "--runtime-flag", "ignore-cgroups"]) } else { vec![] }, call(&["--runtime", &runsc, "--security-opt", "label=disable"]))
        }
        "nerdctl" => (hosted::nerdctl_conn(&base, None), call(&["--runtime", "io.containerd.runsc.v1"])),
        _ => (vec![], call(&["--runtime", "runsc"])),
    };
    Ok(Box::new(Hosted {
        over_ssh: true,
        inspect: hosted::inspect_runtime(tool),
        ours: is_runsc,
        column: "runtime",
        run_flags,
        probe: Some(vec![runsc, "--version".into()]),
        shell: Shell::Posix,
        what: "gVisor sandbox",
        tool,
        conn,
        base,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    /// Recorded on ao01 from rootless Podman 6.1.4 with runsc release-20261123.0 (three containers of the lab: two with runsc, one with crun).
    const REC: &str = include_str!("../fixtures/gvisor.json");

    #[test]
    fn only_the_containers_whose_runtime_is_runsc_are_sandboxes() {
        let (c, r) = replay("gvisor:///user", REC);
        assert_eq!(c.version().unwrap(), "runsc version release-20261123.0 under podman version 6.1.4");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str())).collect::<Vec<_>>(),  [("vcft-gv1", "running"), ("vcft-gv2", "exited")], "the crun container is Podman's, not gVisor's");
        assert_eq!(l[0].labels.get("runtime").map(String::as_str), Some("/srv/ao-build/v118-ctp-c/tools/runsc/runsc"));
        assert_eq!(l[0].labels.get("vcft.lane").map(String::as_str), Some("v118-ctp-c"));
        assert!(r.asked().iter().all(|a| a.starts_with("podman --cgroup-manager cgroupfs --runtime-flag ignore-cgroups ") || a.starts_with("runsc ")), "{:?}", r.asked());
    }

    #[test]
    fn power_and_the_session_are_the_host_engines() {
        let (c, _) = replay("gvisor:///user", REC);
        let l = c.list().unwrap();
        assert!(c.plan(&l[0], Act::Start, 10).unwrap().is_empty(), "already running");
        assert_eq!(c.plan(&l[0], Act::Stop, 7).unwrap()[0].join(" "), "podman --cgroup-manager cgroupfs --runtime-flag ignore-cgroups stop -t 7 vcft-gv1");
        assert_eq!(c.plan(&l[1], Act::Start, 10).unwrap()[0].join(" "), "podman --cgroup-manager cgroupfs --runtime-flag ignore-cgroups start vcft-gv2");
        assert_eq!(c.console(&l[0], "dmesg", false).unwrap().join(" "), "podman --cgroup-manager cgroupfs --runtime-flag ignore-cgroups exec -i vcft-gv1 sh -c dmesg");
        assert_eq!(c.logs(&l[0], 5).unwrap(), "hello from the sandbox\n");
        // a sandbox that is not there is run from its image, with the runtime
        let e = c.plan_absent("sb9", &Default::default()).unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("gvisor:///user/sb9?image=<reference>"), "{}", e.message);
        let opts = [("image".to_string(), "docker.io/library/debian:trixie".to_string()), ("command".to_string(), "sleep+600".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("sb9", &opts).unwrap()[0].join(" "), "podman --cgroup-manager cgroupfs --runtime-flag ignore-cgroups run -d --name sb9 --runtime runsc --security-opt label=disable docker.io/library/debian:trixie sleep 600");
    }

    #[test]
    fn under_containerd_and_docker_the_runtime_has_their_name() {
        assert!(is_runsc("runsc") && is_runsc("/usr/local/bin/runsc") && is_runsc("io.containerd.runsc.v1"));
        assert!(!is_runsc("crun") && !is_runsc("io.containerd.runc.v2") && !is_runsc(""));
        let (c, _) = replay("gvisor://h1?via=containerd&namespace=k8s.io", "[]");
        let opts = [("image".to_string(), "alpine".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("sb1", &opts).unwrap()[0].join(" "), "ssh -o BatchMode=yes h1 -- nerdctl --namespace k8s.io run -d --name sb1 --runtime io.containerd.runsc.v1 alpine");
        assert!(crate::client("gvisor:///user?via=lxc", Default::default(), std::sync::Arc::new(crate::run::Real)).unwrap().is_err());
    }

    #[test]
    fn runscs_own_list_is_read() {
        let l = sandboxes(r#"[{"ociVersion":"1.2.1","id":"135bcd5a8375","status":"running","pid":854522,"bundle":"/home/u/.local/share/containers/storage/overlay-containers/135bcd5a8375/userdata","annotations":{"io.container.manager":"libpod"}}]"#).unwrap();
        assert_eq!((l[0].id.as_str(), l[0].state.as_str(), l[0].pid), ("135bcd5a8375", "running", 854522));
        assert!(sandboxes("[]").unwrap().is_empty() && sandboxes("null").unwrap().is_empty());
    }
}
