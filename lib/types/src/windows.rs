//! WINDOWS CONTAINERS — the containers of a Windows host's Docker Engine
//! (Windows Server with the Containers feature; the engine drives the Host
//! Compute Service). They are reached through the Docker Engine API of that
//! host: `windows://<host>[:2375]` (TCP; `?tls=1` for the verified port
//! 2376 with the docker client's certificates) or `windows://<host>?via=ssh`
//! (the engine's named pipe through OpenSSH on the host). The engine must
//! answer `windows` as its operating system — a Linux engine is the docker
//! provider's. Every container carries its isolation: `process` (shares the
//! host's kernel, as a Linux container does) or `hyperv` (a utility VM of
//! its own); a new one is run with `?isolation=process|hyperv` (the engine's
//! default when not said). A session is `cmd` in the container.

use crate::hosted::{Hosted, Shell};
use crate::{call, refused, Base, Client, Instance, Mode, Result};

pub struct Windows(Hosted);

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.mode != Mode::Remote {
        return Err(refused("Windows containers run on a Windows host: the engine is windows://<host>[:2375], windows://<host>:2376?tls=1 or windows://<host>?via=ssh"));
    }
    let host = base.conn.host.clone();
    let conn = match (base.conn.option("via"), base.conn.option("tls")) {
        (Some("ssh"), _) => call(&["-H", &format!("ssh://{host}")]),
        (Some(v), _) => return Err(refused(format!("via={v}: a Windows engine is reached over TCP (the default) or via=ssh"))),
        (None, Some(_)) => call(&["--tlsverify", "-H", &format!("tcp://{}", if host.contains(':') { host.clone() } else { format!("{host}:2376") })]),
        (None, None) => call(&["-H", &format!("tcp://{}", if host.contains(':') { host.clone() } else { format!("{host}:2375") })]),
    };
    let run_flags = match base.conn.option("isolation") {
        None => vec![],
        Some(i @ ("process" | "hyperv")) => vec![format!("--isolation={i}")],
        Some(i) => return Err(refused(format!("isolation={i}: a Windows container is isolated as process or hyperv"))),
    };
    Ok(Box::new(Windows(Hosted {
        over_ssh: false,
        inspect: call(&["inspect", "--format", "{{.Id}} {{.HostConfig.Isolation}}"]),
        ours: |_| true,
        column: "isolation",
        run_flags,
        probe: None,
        shell: Shell::Windows,
        what: "Windows container",
        tool: "docker",
        conn,
        base,
    })))
}

impl Client for Windows {
    fn base(&self) -> &Base {
        &self.0.base
    }

    /// The engine reached — and a Windows one (`windows/amd64 27.5.1`, its default isolation).
    fn version(&self) -> Result<String> {
        let out = self.0.base.ask(&self.0.argv(&["version", "--format", "{{.Server.Os}}/{{.Server.Arch}} {{.Server.Version}}"], false))?;
        let v = out.trim();
        if !v.starts_with("windows/") {
            return Err(refused(format!("the Docker Engine of {} runs {} containers, not Windows ones: it is the docker provider's (docker://{})", self.0.base.conn.host, v.split('/').next().unwrap_or("other"), self.0.base.conn.host)));
        }
        let iso = self.0.base.ask(&self.0.argv(&["info", "--format", "{{.Isolation}}"], false))?;
        Ok(format!("Docker Engine {v}, default isolation {}", iso.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let mut l = self.0.list()?;
        for i in &mut l {
            // the engine's default isolation is said as `default`; the status names it
            let iso = i.labels.get("isolation").cloned().unwrap_or_default();
            if !iso.is_empty() {
                i.status = format!("{} ({iso} isolation)", i.status);
            }
        }
        Ok(l)
    }

    fn plan(&self, i: &Instance, act: crate::Act, timeout: u64) -> Result<Vec<crate::Call>> {
        self.0.plan(i, act, timeout)
    }

    fn plan_absent(&self, name: &str, options: &std::collections::BTreeMap<String, String>) -> Result<Vec<crate::Call>> {
        // the container's own ?isolation= (…/<name>?image=…&isolation=hyperv)
        // wins over the engine's; it was dropped without a word before — a
        // container asked for as hyperv ran process-isolated (Windows Server
        // 2025, Docker Engine 29.10)
        match options.get("isolation").map(String::as_str) {
            None => self.0.plan_absent(name, options),
            Some(i @ ("process" | "hyperv")) => {
                let mut calls = self.0.plan_absent(name, options)?;
                for c in &mut calls {
                    c.retain(|w| !w.starts_with("--isolation="));
                    if let Some(at) = c.iter().position(|w| w == "--name") {
                        c.insert((at + 2).min(c.len()), format!("--isolation={i}"));
                    }
                }
                Ok(calls)
            }
            Some(i) => Err(refused(format!("isolation={i}: a Windows container is isolated as process or hyperv"))),
        }
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        self.0.logs(i, tail)
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<crate::Call> {
        self.0.follow(i, tail)
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<crate::Call> {
        self.0.console(i, command, tty)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind, Settings};

    /// Written from the documented answers of Docker Engine 27 on Windows Server 2022 (no Windows host in the lab).
    const REC: &str = include_str!("../fixtures/windows.json");

    #[test]
    fn a_windows_engine_lists_its_containers_with_their_isolation() {
        let (c, _) = replay("windows://win1", REC);
        assert_eq!(c.version().unwrap(), "Docker Engine windows/amd64 27.5.1, default isolation process");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str(), i.labels["isolation"].as_str())).collect::<Vec<_>>(), [("iis", "running", "process"), ("legacy-app", "running", "hyperv"), ("build-agent", "exited", "process")]);
        assert_eq!(l[1].status, "Up 3 hours (hyperv isolation)");
        assert_eq!(l[0].image, "mcr.microsoft.com/windows/servercore/iis:windowsservercore-ltsc2022");
        assert_eq!(c.plan(&l[0], Act::Stop, 30).unwrap()[0].join(" "), "docker -H tcp://win1:2375 stop -t 30 iis");
        assert_eq!(c.plan(&l[2], Act::Start, 10).unwrap()[0].join(" "), "docker -H tcp://win1:2375 start build-agent");
        assert_eq!(c.console(&l[0], "", true).unwrap().join(" "), "docker -H tcp://win1:2375 exec -it iis cmd");
        assert_eq!(c.console(&l[0], "ipconfig /all", false).unwrap().join(" "), "docker -H tcp://win1:2375 exec -i iis cmd /S /C ipconfig /all");
        assert_eq!(c.logs(&l[0], 2).unwrap(), "Service 'w3svc' started\n");
    }

    #[test]
    fn a_linux_engine_is_not_a_windows_one_and_the_ways_in_are_named() {
        let (c, _) = replay("windows://lin1", r#"[{"argv":["docker","-H","tcp://lin1:2375","version","--format","{{.Server.Os}}/{{.Server.Arch}} {{.Server.Version}}"],"stdout":"linux/amd64 27.5.1\n"}]"#);
        let e = c.version().unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("docker://lin1"), "{}", e.message);
        let real = |u: &str| crate::real(u, Settings::default()).unwrap();
        assert!(real("windows:///system").is_err(), "a Windows host is another host");
        assert!(real("windows://win1?isolation=chroot").is_err());
        let (c, _) = replay("windows://win1:2376?tls=1&isolation=hyperv", "[]");
        let opts = [("image".to_string(), "mcr.microsoft.com/windows/nanoserver:ltsc2022".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("n1", &opts).unwrap()[0].join(" "), "docker --tlsverify -H tcp://win1:2376 run -d --name n1 --isolation=hyperv mcr.microsoft.com/windows/nanoserver:ltsc2022");
        let (c, _) = replay("windows://admin@win2?via=ssh", "[]");
        assert_eq!(c.plan_absent("n1", &opts).unwrap()[0][..3].join(" "), "docker -H ssh://admin@win2");
    }

    #[test]
    fn a_containers_own_isolation_is_the_one_it_runs_with() {
        // asked for in the target (…/n1?image=…&isolation=hyperv): it was
        // dropped and the container ran process-isolated
        let o = |iso: &str| -> std::collections::BTreeMap<String, String> { [("image", "mcr.microsoft.com/windows/nanoserver:ltsc2025"), ("isolation", iso)].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        let (c, _) = replay("windows://win1", "[]");
        assert_eq!(c.plan_absent("n1", &o("hyperv")).unwrap()[0].join(" "), "docker -H tcp://win1:2375 run -d --name n1 --isolation=hyperv mcr.microsoft.com/windows/nanoserver:ltsc2025");
        let (c, _) = replay("windows://win1?isolation=hyperv", "[]");
        assert_eq!(c.plan_absent("n1", &o("process")).unwrap()[0].join(" "), "docker -H tcp://win1:2375 run -d --name n1 --isolation=process mcr.microsoft.com/windows/nanoserver:ltsc2025");
        assert!(c.plan_absent("n1", &o("chroot")).is_err());
    }
}
