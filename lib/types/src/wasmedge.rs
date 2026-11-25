//! WASMEDGE — WebAssembly modules. Two ways they run:
//!
//! * **modules vcft keeps** (`wasmedge:///user`): `wasmedge <module.wasm>
//!   [args…]` as a process of the calling account ([`crate::kept`]): run
//!   from its file (`…/<name>?module=<file.wasm>`, arguments
//!   `&args=<a>+<b>`), listed from vcft's records, stopped by its process,
//!   started again from the record; its output is its log. A module has no
//!   shell.
//! * **the runwasi shim's containers** (`wasmedge:///system?via=containerd`,
//!   `wasmedge://<host>?via=containerd`): containerd's containers whose
//!   runtime is `io.containerd.wasmedge.v1` — an OCI image that holds a
//!   module — listed and powered through nerdctl ([`crate::hosted`]).

use std::collections::BTreeMap;

use crate::hosted::{self, Hosted, Shell};
use crate::kept::{Kept, Kind, Record};
use crate::{call, failed, Base, Call, Client, ErrorKind, Result};

fn line(base: &Base, r: &Record) -> Call {
    let mut a = vec![base.bin("wasmedge"), r.source.clone()];
    a.extend(r.args.iter().cloned());
    a
}

fn record(_name: &str, options: &BTreeMap<String, String>) -> Result<Record> {
    let module = options.get("module").cloned().unwrap_or_default();
    if !std::path::Path::new(&module).is_file() {
        return Err(failed(ErrorKind::NotFound, format!("no such module file {module}")));
    }
    Ok(Record { source: module, args: options.get("args").map(|a| a.split('+').filter(|w| !w.is_empty()).map(str::to_string).collect()).unwrap_or_default(), ..Record::default() })
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.option("via").is_some() {
        hosted::via(&base, "nerdctl", &["nerdctl"])?;
        return Ok(Box::new(Hosted {
            over_ssh: true,
            inspect: hosted::inspect_runtime("nerdctl"),
            ours: |r| r.trim().starts_with("io.containerd.wasmedge."),
            column: "runtime",
            run_flags: call(&["--runtime", "io.containerd.wasmedge.v1", "--platform", "wasi/wasm"]),
            probe: None,
            shell: Shell::Posix,
            what: "WasmEdge container",
            tool: "nerdctl",
            conn: hosted::nerdctl_conn(&base, None),
            base,
        }));
    }
    Ok(Box::new(Kept::new(base, Kind { scheme: "wasmedge", tool: "wasmedge", what: "module", option: "module", line, record, no_shell: "a Wasm module has no shell and nothing to exec in — it is one process of this host with the capabilities WasmEdge gave it" })?))
}

#[cfg(test)]
mod tests {
    use crate::kept::testing::{reap, stand_in};
    use crate::{call, real, Act, ErrorKind, Settings};
    use std::collections::BTreeMap;
    use std::time::Duration;

    #[test]
    fn a_module_is_run_listed_stopped_and_started_again() {
        let d = tempfile::tempdir().unwrap();
        let set = Settings { path: vec![stand_in(d.path(), "wasmedge", "wasmedge version 0.18.1 (stand-in)")], data: d.path().join("data"), ..Settings::default() };
        let w = real("wasmedge:///user", set).unwrap().unwrap();
        assert_eq!(w.version().unwrap(), "wasmedge version 0.18.1 (stand-in)");
        assert!(w.list().unwrap().is_empty());
        assert!(w.plan_absent("hello", &Default::default()).unwrap_err().message.contains("wasmedge:///user/hello?module=<…>"));
        let module = d.path().join("hello.wasm");
        std::fs::write(&module, b"\0asm").unwrap();
        let opts: BTreeMap<String, String> = [("module".to_string(), module.display().to_string()), ("args".to_string(), "a+b".to_string())].into_iter().collect();
        let plan = w.plan_absent("hello", &opts).unwrap();
        assert_eq!(plan[0][1..].join(" "), format!("{} a b", module.display()));
        w.run(&plan).unwrap();
        let l = w.list().unwrap();
        assert_eq!((l[0].name.as_str(), l[0].state.as_str(), l[0].image.as_str()), ("hello", "running", module.to_str().unwrap()));
        let pid = l[0].pid as u32;
        for _ in 0..40 {
            if !w.logs(&l[0], 0).unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(w.logs(&l[0], 1).unwrap(), format!("wasmedge {} a b\n", module.display()));
        assert!(w.plan(&l[0], Act::Start, 10).unwrap().is_empty(), "already running");
        assert_eq!(w.console(&l[0], "", true).unwrap_err().kind, ErrorKind::Refused);
        let stop = w.plan(&l[0], Act::Stop, 10).unwrap();
        assert_eq!(stop, vec![call(&["kill", "-TERM", &pid.to_string()])]);
        w.run(&stop).unwrap();
        reap(pid);
        let l = w.list().unwrap();
        assert_eq!((l[0].state.as_str(), l[0].pid), ("exited", 0));
        w.run(&w.plan(&l[0], Act::Start, 10).unwrap()).unwrap();
        let l = w.list().unwrap();
        assert_eq!(l[0].state, "running");
        w.run(&w.plan(&l[0], Act::Stop, 10).unwrap()).unwrap();
        reap(l[0].pid as u32);
    }

    #[test]
    fn kept_modules_are_the_accounts_and_the_shims_are_containerds() {
        assert!(real("wasmedge://h1", Settings::default()).unwrap().is_err(), "kept by vcft on its own host");
        let (c, _) = crate::testing::replay("wasmedge://h1?via=containerd", "[]");
        let opts = [("image".to_string(), "ghcr.io/containerd/runwasi/wasi-demo-app:latest".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("demo", &opts).unwrap()[0].join(" "), "ssh -o BatchMode=yes h1 -- nerdctl run -d --name demo --runtime io.containerd.wasmedge.v1 --platform wasi/wasm ghcr.io/containerd/runwasi/wasi-demo-app:latest");
    }
}
