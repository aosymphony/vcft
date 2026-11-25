//! systemd-nspawn — the machines systemd-machined registers
//! (org.freedesktop.machine1), asked through machinectl: the running
//! containers (`machinectl list`; the virtual machines registered there are
//! vvft's) and the images that are not running (`machinectl list-images`);
//! start, poweroff and reboot; a shell through machined. Power acts and the
//! shell need the caller's right in polkit — without it machined's refusal
//! is the answer, never a password prompt.

use serde_json::Value;

use crate::{call, failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Result};

pub struct Nspawn(pub Base);

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// `machinectl list -o json` and `machinectl list-images -o json` read:
/// the running containers, then the images no machine runs.
pub fn instances(machines: &str, images: &str) -> std::result::Result<Vec<Instance>, String> {
    let parse = |t: &str| -> std::result::Result<Vec<Value>, String> {
        if t.trim().is_empty() {
            return Ok(vec![]);
        }
        serde_json::from_str::<Value>(t).map_err(|e| format!("machinectl's answer does not parse: {e}")).map(|v| v.as_array().cloned().unwrap_or_default())
    };
    let mut out: Vec<Instance> = parse(machines)?
        .iter()
        .filter(|m| m["class"] == "container")
        .map(|m| Instance {
            name: text(&m["machine"]),
            kind: "container".into(),
            state: "running".into(),
            status: "running".into(),
            image: [text(&m["os"]), text(&m["version"])].join(" ").trim().to_string(),
            addresses: m["addresses"].as_str().map(|a| a.split(['\n', ',', ' ']).map(str::trim).filter(|x| !x.is_empty() && *x != "…").map(str::to_string).collect()).unwrap_or_default(),
            ..Instance::default()
        })
        .collect();
    for i in parse(images)? {
        let name = text(&i["name"]);
        if name.is_empty() || name.starts_with('.') || out.iter().any(|m| m.name == name) {
            continue;
        }
        out.push(Instance { name, kind: "container".into(), state: "stopped".into(), status: "image, not running".into(), image: text(&i["type"]), ..Instance::default() });
    }
    Ok(out)
}

impl Nspawn {
    fn argv(&self, tool: &str, words: &[&str]) -> Call {
        let mut a = vec![self.0.bin(tool)];
        a.extend(call(words));
        a
    }
    fn ctl(&self, words: &[&str]) -> Call {
        self.0.wrap(self.argv("machinectl", words), false)
    }
}

impl Client for Nspawn {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let out = self.0.ask(&self.ctl(&["--version"]))?;
        Ok(format!("systemd-machined, {}", out.lines().next().unwrap_or("").trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let machines = self.0.ask(&self.ctl(&["list", "--output", "json", "--no-pager"]))?;
        let images = self.0.ask(&self.ctl(&["list-images", "--output", "json", "--no-pager"]))?;
        instances(&machines, &images).map_err(|m| failed(ErrorKind::Failed, m))
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        let ctl = |verb: &str| self.ctl(&["--no-ask-password", verb, &i.name]);
        Ok(match act {
            Act::Start if i.running() => vec![],
            Act::Start => vec![ctl("start")],
            Act::Stop if i.running() => vec![ctl("poweroff")],
            Act::Stop => vec![],
            Act::Restart if i.running() => vec![ctl("reboot")],
            Act::Restart => vec![ctl("start")],
        })
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let t = tail.to_string();
        let unit = format!("systemd-nspawn@{}.service", i.name);
        let mut w = vec!["--unit", &unit, "--no-pager", "--output", "cat"];
        if tail > 0 {
            w.extend(["--lines", &t]);
        } else {
            w.extend(["--lines", "all"]);
        }
        self.0.ask(&self.0.wrap(self.argv("journalctl", &w), false))
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let t = if tail > 0 { tail.to_string() } else { "all".into() };
        let unit = format!("systemd-nspawn@{}.service", i.name);
        Ok(self.0.wrap(self.argv("journalctl", &["--unit", &unit, "--no-pager", "--output", "cat", "--lines", &t, "--follow"]), false))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if !i.running() {
            return Err(refused(format!("the machine is {}; a shell needs it running (start container)", i.state)));
        }
        Ok(self.0.wrap(self.argv("machinectl", &["--no-ask-password", "--quiet", "shell", &i.name, "/bin/sh", "-c", &shell_line(command)]), tty))
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    // machinectl's answers: the list of ao01 (systemd 257: its libvirt VMs,
    // no container) recorded live; the containers from the documented shape
    const REC: &str = include_str!("../fixtures/nspawn.json");

    #[test]
    fn running_containers_and_resting_images_are_listed_and_vms_are_not() {
        let (c, _) = replay("nspawn:///system", REC);
        assert_eq!(c.version().unwrap(), "systemd-machined, systemd 257 (257-33.el10-g990eeb4)");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str())).collect::<Vec<_>>(), [("web", "running"), ("build", "stopped")], "qemu-1-pve8-lab is a VM; .host is the host; web's image is the running web");
        assert_eq!((l[0].image.as_str(), l[0].addresses.len()), ("debian 13", 2));
    }

    #[test]
    fn power_is_start_poweroff_reboot_and_never_asks_for_a_password() {
        let (c, _) = replay("nspawn:///system", REC);
        let l = c.list().unwrap();
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap()[0].join(" "), "machinectl --no-ask-password poweroff web");
        assert_eq!(c.plan(&l[0], Act::Restart, 10).unwrap()[0].join(" "), "machinectl --no-ask-password reboot web");
        assert!(c.plan(&l[0], Act::Start, 10).unwrap().is_empty());
        let start = c.plan(&l[1], Act::Start, 10).unwrap();
        assert_eq!(start[0].join(" "), "machinectl --no-ask-password start build");
        // the caller has no right in polkit: machined's refusal is the answer
        let e = c.run(&start).unwrap_err();
        assert_eq!((e.kind, e.message.as_str()), (ErrorKind::Refused, "Failed to start unit: Access denied"));
        c.run(&c.plan(&l[0], Act::Stop, 10).unwrap()).unwrap();
        assert_eq!(c.logs(&l[0], 2).unwrap(), "Debian GNU/Linux 13 web console\n\n");
        assert_eq!(c.console(&l[0], "", true).unwrap()[..6].join(" "), "machinectl --no-ask-password --quiet shell web /bin/sh");
        assert_eq!(c.console(&l[1], "", true).unwrap_err().kind, ErrorKind::Refused);
        assert_eq!(c.follow(&l[0], 200).unwrap().join(" "), "journalctl --unit systemd-nspawn@web.service --no-pager --output cat --lines 200 --follow");
    }
}
