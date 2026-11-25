//! SPIN — WebAssembly applications (components behind HTTP and other
//! triggers). Two ways they run:
//!
//! * **applications vcft keeps** (`spin:///user`): `spin up --from <app>
//!   --listen <address>` as a process of the calling account
//!   ([`crate::kept`]): run from its directory, its `spin.toml` or a
//!   registry reference (`…/<name>?from=<app>`, `&listen=<ip:port>`, default
//!   127.0.0.1:3000), listed from vcft's records with the address it
//!   listens on, stopped by its process, started again from the record; its
//!   output is its log. An application has no shell.
//! * **the Spin shim's containers** (`spin://<host>?via=containerd`):
//!   containerd's containers whose runtime is `io.containerd.spin.v2`,
//!   through nerdctl ([`crate::hosted`]); on Kubernetes the SpinApps of the
//!   Spin operator are the Kubernetes platform's.
//!
//! `spin deploy` publishes to Fermyon Cloud, a service of its own: what
//! runs there is not on any engine vcft reaches and is not listed.

use std::collections::BTreeMap;

use crate::hosted::{self, Hosted, Shell};
use crate::kept::{Kept, Kind, Record};
use crate::{call, refused, Base, Call, Client, Result};

/// The address an application listens on when none is said.
pub const LISTEN: &str = "127.0.0.1:3000";

fn line(base: &Base, r: &Record) -> Call {
    let mut a = vec![base.bin("spin"), "up".to_string(), "--from".into(), r.source.clone(), "--listen".into(), r.listen.clone()];
    a.extend(r.args.iter().cloned());
    a
}

fn record(_name: &str, options: &BTreeMap<String, String>) -> Result<Record> {
    let from = options.get("from").cloned().unwrap_or_default();
    let listen = options.get("listen").cloned().filter(|l| !l.is_empty()).unwrap_or_else(|| LISTEN.to_string());
    if !listen.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && !h.starts_with('-') && p.parse::<u16>().is_ok()) {
        return Err(refused(format!("listen={listen}: an address is <ip>:<port> (default {LISTEN})")));
    }
    Ok(Record { source: from, listen, ..Record::default() })
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.option("via").is_some() {
        hosted::via(&base, "nerdctl", &["nerdctl"])?;
        return Ok(Box::new(Hosted {
            over_ssh: true,
            inspect: hosted::inspect_runtime("nerdctl"),
            ours: |r| r.trim().starts_with("io.containerd.spin."),
            column: "runtime",
            run_flags: call(&["--runtime", "io.containerd.spin.v2", "--platform", "wasi/wasm"]),
            probe: None,
            shell: Shell::Posix,
            what: "Spin container",
            tool: "nerdctl",
            conn: hosted::nerdctl_conn(&base, None),
            base,
        }));
    }
    Ok(Box::new(Kept::new(base, Kind { scheme: "spin", tool: "spin", what: "application", option: "from", line, record, no_shell: "a Spin application has no shell and nothing to exec in — its components are Wasm, called by its triggers" })?))
}

#[cfg(test)]
mod tests {
    use crate::kept::testing::{reap, stand_in};
    use crate::{real, Act, ErrorKind, Settings};
    use std::collections::BTreeMap;

    #[test]
    fn an_application_is_run_listed_with_its_address_and_stopped() {
        let d = tempfile::tempdir().unwrap();
        let set = Settings { path: vec![stand_in(d.path(), "spin", "spin 4.3.0 (stand-in)")], data: d.path().join("data"), ..Settings::default() };
        let s = real("spin:///user", set).unwrap().unwrap();
        assert_eq!(s.version().unwrap(), "spin 4.3.0 (stand-in)");
        assert!(s.plan_absent("shop", &Default::default()).unwrap_err().message.contains("spin:///user/shop?from=<…>"));
        let opts = |listen: &str| -> BTreeMap<String, String> { [("from".to_string(), "/apps/shop".to_string()), ("listen".to_string(), listen.to_string())].into_iter().collect() };
        assert_eq!(s.plan_absent("shop", &opts("nowhere")).unwrap_err().kind, ErrorKind::Refused);
        let plan = s.plan_absent("shop", &opts("127.0.0.1:3111")).unwrap();
        assert_eq!(plan[0][1..].join(" "), "up --from /apps/shop --listen 127.0.0.1:3111");
        s.run(&plan).unwrap();
        let l = s.list().unwrap();
        assert_eq!((l[0].name.as_str(), l[0].state.as_str(), l[0].addresses.join(",").as_str()), ("shop", "running", "127.0.0.1:3111"));
        assert_eq!(s.console(&l[0], "", true).unwrap_err().kind, ErrorKind::Refused);
        let pid = l[0].pid as u32;
        s.run(&s.plan(&l[0], Act::Stop, 10).unwrap()).unwrap();
        reap(pid);
        assert_eq!(s.list().unwrap()[0].state, "exited");
        assert!(real("spin:///system", Settings::default()).unwrap().is_err());
    }
}
