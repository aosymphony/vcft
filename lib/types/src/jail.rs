//! FREEBSD JAILS — the jails of a FreeBSD host, through its own tools:
//! `jail://<[user@]host>` over ssh, `jail:///system` on the host itself.
//! The running ones are `jls -n` (every parameter as `name=value`), the
//! configured ones `jail -e` (the jails of /etc/jail.conf and the files it
//! `.include`s — jail(8) reads no /etc/jail.conf.d of its own, rc.d/jail
//! does; a host keeping its jails there includes it): a jail that is configured and not running is listed
//! stopped. Start is `jail -c <name>`, stop `jail -r <name>`, restart
//! `jail -rc <name>` — from its configuration, with its exec.start and
//! exec.stop; a session is `jexec -l <name>`; its output is the console log
//! of its start (`/var/log/jail_<name>_console.log`). `?as=doas|sudo` puts
//! that word before the commands that need the host's root.

use std::collections::BTreeMap;

use crate::{refused, shell_line, tail_of, Act, Base, Call, Client, Instance, Mode, Result};

pub struct Jail {
    base: Base,
    /// doas | sudo | none
    elevate: Option<String>,
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.mode == Mode::User {
        return Err(refused("jails are a FreeBSD host's: the engine is jail://<[user@]host> over ssh, or jail:///system on the host"));
    }
    let elevate = match base.conn.option("as") {
        None => None,
        Some(a @ ("doas" | "sudo")) => Some(a.to_string()),
        Some(a) => return Err(refused(format!("as={a}: the commands are run as they are, or through doas or sudo"))),
    };
    Ok(Box::new(Jail { base, elevate }))
}

/// One line of `name=value` parameters split: values may be quoted
/// (`host.hostname="a b"`), a bare word is a flag (`persist`, `nopersist`).
pub fn params(line: &str, separator: char) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let (mut token, mut quoted, mut escaped) = (String::new(), false, false);
    let mut push = |t: &mut String| {
        if !t.is_empty() {
            let (k, v) = t.split_once('=').unwrap_or((t.as_str(), ""));
            out.insert(k.to_string(), v.to_string());
            t.clear();
        }
    };
    for c in line.chars() {
        if escaped {
            token.push(c);
            escaped = false;
        } else if c == '\\' && quoted {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted && (c == separator || (separator == ' ' && c.is_whitespace())) {
            push(&mut token);
        } else {
            token.push(c);
        }
    }
    push(&mut token);
    out
}

fn jail_of(p: &BTreeMap<String, String>, running: bool) -> Option<Instance> {
    let g = |k: &str| p.get(k).cloned().unwrap_or_default();
    let name = g("name");
    if name.is_empty() || name.contains('*') {
        return None;
    }
    let dying = p.contains_key("dying") && !p.contains_key("nodying");
    let addresses: Vec<String> = [g("ip4.addr"), g("ip6.addr")].iter().flat_map(|a| a.split(',').map(|x| x.trim().rsplit('|').next().unwrap_or("").split('/').next().unwrap_or("").to_string()).collect::<Vec<_>>()).filter(|a| !a.is_empty() && a != "-").collect();
    let labels: BTreeMap<String, String> = [("hostname", g("host.hostname")), ("osrelease", g("osrelease")), ("vnet", if p.contains_key("vnet") { "new".to_string() } else { String::new() })].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect();
    Some(Instance {
        name,
        id: g("jid"),
        kind: "container".into(),
        state: if running { "running" } else { "stopped" }.into(),
        status: if dying { "dying".into() } else if running { format!("active, jid {}", g("jid")) } else { "configured, not running".into() },
        image: g("path"),
        addresses,
        labels,
        ..Instance::default()
    })
}

/// `jls -n` read: the running jails.
pub fn running(text: &str) -> Vec<Instance> {
    text.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| jail_of(&params(l, ' '), true)).collect()
}

/// `jail -e <tab>` read: the configured jails, their parameters separated by tabs.
pub fn configured(text: &str) -> Vec<Instance> {
    text.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| jail_of(&params(l, '\t'), false)).collect()
}

impl Jail {
    fn argv(&self, words: &[&str], root: bool, tty: bool) -> Call {
        let mut a: Vec<String> = Vec::new();
        if root {
            a.extend(self.elevate.clone());
        }
        a.extend(words.split_first().map(|(tool, rest)| std::iter::once(self.base.bin(tool)).chain(rest.iter().map(|w| w.to_string())).collect::<Vec<_>>()).unwrap_or_default());
        self.base.wrap(a, tty)
    }
}

impl Client for Jail {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        Ok(format!("FreeBSD {}, jails", self.base.ask(&self.argv(&["freebsd-version"], false, false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let mut out = running(&self.base.ask(&self.argv(&["jls", "-n"], false, false))?);
        // the configured ones that do not run; a host whose jail(8) has no -e lists the running ones alone
        if let Ok((Some(0), conf, _)) = self.base.out(&self.argv(&["jail", "-e", "\t"], false, false)) {
            for c in configured(&conf) {
                if !out.iter().any(|r| r.name == c.name) {
                    out.push(c);
                }
            }
        }
        Ok(out)
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        Ok(match (act, i.running()) {
            (Act::Start, true) | (Act::Stop, false) => vec![],
            (Act::Start, false) => vec![self.argv(&["jail", "-c", &i.name], true, false)],
            (Act::Stop, true) => vec![self.argv(&["jail", "-r", &i.name], true, false)],
            (Act::Restart, true) => vec![self.argv(&["jail", "-rc", &i.name], true, false)],
            (Act::Restart, false) => vec![self.argv(&["jail", "-c", &i.name], true, false)],
        })
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let log = format!("/var/log/jail_{}_console.log", i.name);
        Ok(tail_of(&self.base.ask(&self.argv(&["cat", &log], true, false))?, tail))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        Ok(self.argv(&["jexec", "-l", &i.name, "/bin/sh", "-c", &shell_line(command)], true, tty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::ErrorKind;

    /// Written from the documented answers of FreeBSD 14 (jls -n, jail -e); the real host is the live scenario jail-live (FreeBSD 14.5).
    const REC: &str = include_str!("../fixtures/jail.json");

    #[test]
    fn the_parameters_of_a_jail_are_parsed() {
        let p = params(r#"devfs_ruleset=4 nodying enforce_statfs=2 host=new ip4=inherit jid=3 name=web osrelease=14.1-RELEASE path=/usr/local/jails/web persist host.hostname="web one.example.org" ip4.addr=192.0.2.10,192.0.2.11 ip6.addr= vnet=inherit"#, ' ');
        assert_eq!((p["jid"].as_str(), p["name"].as_str(), p["host.hostname"].as_str(), p["ip6.addr"].as_str()), ("3", "web", "web one.example.org", ""));
        assert!(p.contains_key("persist") && p.contains_key("nodying") && !p.contains_key("dying"));
        let c = params("name=db\tpath=/usr/local/jails/db\thost.hostname=db.example.org\texec.start=/bin/sh /etc/rc\tip4.addr=em0|192.0.2.20/24\tmount.devfs", '\t');
        assert_eq!((c["name"].as_str(), c["exec.start"].as_str(), c["ip4.addr"].as_str()), ("db", "/bin/sh /etc/rc", "em0|192.0.2.20/24"));
        assert_eq!(configured("name=db\tpath=/j/db\tip4.addr=em0|192.0.2.20/24\n")[0].addresses, ["192.0.2.20"]);
        assert!(params("", ' ').is_empty());
        // a wildcard jail of jail.conf is a template, no jail
        assert!(configured("name=*\tpath=/jails/$name\n").is_empty());
    }

    #[test]
    fn running_and_configured_jails_are_listed_and_powered_from_their_configuration() {
        let (c, _) = replay("jail://root@bsd1", REC);
        assert_eq!(c.version().unwrap(), "FreeBSD 14.1-RELEASE-p5, jails");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str(), i.id.as_str())).collect::<Vec<_>>(), [("web", "running", "3"), ("mail", "running", "7"), ("db", "stopped", "")]);
        assert_eq!((l[0].image.as_str(), l[0].addresses.join(",").as_str(), l[0].labels["hostname"].as_str()), ("/usr/local/jails/web", "192.0.2.10", "web.example.org"));
        assert_eq!(l[1].labels.get("vnet").map(String::as_str), Some("new"));
        assert_eq!(l[2].status, "configured, not running");
        assert_eq!(c.plan(&l[2], Act::Start, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes root@bsd1 -- jail -c db");
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes root@bsd1 -- jail -r web");
        assert_eq!(c.plan(&l[0], Act::Restart, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes root@bsd1 -- jail -rc web");
        assert!(c.plan(&l[0], Act::Start, 10).unwrap().is_empty());
        assert_eq!(c.console(&l[0], "", true).unwrap()[..10].join(" "), "ssh -o BatchMode=yes -t root@bsd1 -- jexec -l web /bin/sh");
        assert_eq!(c.logs(&l[0], 1).unwrap(), "Starting sshd.\n");
        assert_eq!(c.find("nosuch").unwrap_err().kind, ErrorKind::NotFound);
    }

    #[test]
    fn root_is_asked_through_doas_where_said() {
        let (c, _) = replay("jail://ops@bsd1?as=doas", REC);
        let i = Instance { name: "db".into(), state: "stopped".into(), ..Instance::default() };
        assert_eq!(c.plan(&i, Act::Start, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes ops@bsd1 -- doas jail -c db");
        assert!(crate::real("jail:///user", Default::default()).unwrap().is_err());
        assert!(crate::real("jail://h?as=su", Default::default()).unwrap().is_err());
    }
}
