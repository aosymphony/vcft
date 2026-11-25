//! LXC without a daemon — the liblxc tools on the host: `lxc-ls --fancy`
//! lists, `lxc-start` and `lxc-stop` power, `lxc-attach` is the session.
//! `lxc:///user` is the caller's unprivileged containers, `lxc:///system`
//! the host's (the tools run as the caller: root's containers answer to
//! root), `lxc://<host>` another host's over ssh.

use crate::{call, refused, shell_line, Act, Base, Call, Client, Instance, Result};

pub struct Lxc(pub Base);

const FIELDS: &str = "NAME,STATE,PID,IPV4,IPV6,UNPRIVILEGED";

/// `lxc-ls --fancy` read: the columns stand under their heads.
pub fn instances(text: &str) -> Vec<Instance> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(head) = lines.next() else { return vec![] };
    let mut starts: Vec<(usize, &str)> = Vec::new();
    let mut at = 0;
    for w in head.split_whitespace() {
        let i = head[at..].find(w).map(|i| i + at).unwrap_or(at);
        starts.push((i, w));
        at = i + w.len();
    }
    lines
        .map(|l| {
            let cell = |name: &str| {
                let Some(k) = starts.iter().position(|(_, w)| *w == name) else { return String::new() };
                let from = starts[k].0.min(l.len());
                let to = starts.get(k + 1).map(|(i, _)| (*i).min(l.len())).unwrap_or(l.len());
                Some(l.get(from..to).unwrap_or("").trim()).filter(|c| *c != "-").unwrap_or("").to_string()
            };
            let status = cell("STATE");
            let mut addresses: Vec<String> = [cell("IPV4"), cell("IPV6")].iter().flat_map(|c| c.split(',').map(|a| a.trim().to_string()).collect::<Vec<_>>()).filter(|a| !a.is_empty()).collect();
            addresses.dedup();
            Instance {
                name: cell("NAME"),
                kind: "container".into(),
                state: match status.as_str() {
                    "RUNNING" | "STARTING" | "STOPPING" | "ABORTING" => "running",
                    "STOPPED" => "stopped",
                    "FROZEN" | "FREEZING" | "THAWED" => "paused",
                    _ => "unknown",
                }
                .into(),
                status,
                image: if cell("UNPRIVILEGED") == "true" { "unprivileged".into() } else { String::new() },
                addresses,
                pid: cell("PID").parse().unwrap_or(0),
                ..Instance::default()
            }
        })
        .filter(|i| !i.name.is_empty())
        .collect()
}

impl Lxc {
    fn argv(&self, tool: &str, words: &[&str]) -> Call {
        let mut a = vec![self.0.bin(tool)];
        if let Some(p) = self.0.conn.option("lxcpath") {
            a.extend(["-P".to_string(), p.to_string()]);
        }
        a.extend(call(words));
        a
    }
}

impl Client for Lxc {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        Ok(format!("LXC {}", self.0.ask(&self.0.wrap(self.argv("lxc-ls", &["--version"]), false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(instances(&self.0.ask(&self.0.wrap(self.argv("lxc-ls", &["--fancy", "--fancy-format", FIELDS]), false))?))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        let start = || self.0.wrap(self.argv("lxc-start", &["-n", &i.name]), false);
        let stop = || self.0.wrap(self.argv("lxc-stop", &["-n", &i.name, "-t", &t]), false);
        Ok(match act {
            Act::Start if i.running() => vec![],
            Act::Start if i.stopped() => vec![start()],
            Act::Stop if i.stopped() => vec![],
            Act::Stop if i.running() => vec![stop()],
            Act::Restart if i.running() => vec![stop(), start()],
            Act::Restart if i.stopped() => vec![start()],
            _ => return Err(refused(format!("the container is {} ({}); LXC does not {} a frozen one — lxc-unfreeze it first", i.state, i.status, act.word()))),
        })
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("LXC keeps no output of a container: {} writes a log only when it was started with one (lxc-start -n {} -L <file>, or lxc.console.logfile in its config) — read that file on its host", i.name, i.name)))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if !i.running() {
            return Err(refused(format!("the container is {}; lxc-attach needs it running (start container)", i.state)));
        }
        Ok(self.0.wrap(self.argv("lxc-attach", &["-n", &i.name, "--clear-env", "--", "sh", "-c", &shell_line(command)]), tty))
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    // tested against recordings only: lxc-ls --fancy as LXC 6.0 prints it
    const REC: &str = include_str!("../fixtures/lxc.json");

    #[test]
    fn the_fancy_table_is_read_by_its_columns() {
        let (c, _) = replay("lxc:///user", REC);
        assert_eq!(c.version().unwrap(), "LXC 6.0.4");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str(), i.pid)).collect::<Vec<_>>(), [("build", "paused", 30211), ("db", "stopped", 0), ("web", "running", 28114)]);
        assert_eq!(l[2].addresses, ["10.0.3.15", "10.0.3.99", "fd42:1::15"], "two addresses in one cell");
        assert!(l[1].addresses.is_empty());
    }

    #[test]
    fn power_is_lxc_start_and_lxc_stop_and_restart_is_both() {
        let (c, r) = replay("lxc:///user", REC);
        let l = c.list().unwrap();
        let plan = c.plan(&l[2], Act::Restart, 20).unwrap();
        assert_eq!(plan.iter().map(|p| p.join(" ")).collect::<Vec<_>>(), ["lxc-stop -n web -t 20", "lxc-start -n web"]);
        c.run(&plan).unwrap();
        assert_eq!(r.asked()[1..], ["lxc-stop -n web -t 20", "lxc-start -n web"]);
        assert_eq!(c.plan(&l[1], Act::Start, 10).unwrap()[0].join(" "), "lxc-start -n db");
        assert!(c.plan(&l[1], Act::Stop, 10).unwrap().is_empty());
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap_err().kind, ErrorKind::Refused, "frozen");
        // a start the host refuses says liblxc's reason
        let e = c.run(&c.plan(&l[1], Act::Start, 10).unwrap()).unwrap_err();
        assert!(e.message.contains("The container failed to start"), "{e}");
        assert!(c.logs(&l[2], 10).unwrap_err().message.contains("lxc-start -n web -L"));
        assert_eq!(c.console(&l[2], "", true).unwrap()[..5].join(" "), "lxc-attach -n web --clear-env --");
        let (h, _) = replay("lxc://h3?lxcpath=/srv/lxc", REC);
        assert_eq!(h.plan(&l[1], Act::Start, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes h3 -- lxc-start -P /srv/lxc -n db");
    }
}
