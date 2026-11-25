//! SOLARIS / ILLUMOS ZONES — the non-global zones of a Solaris 11, OmniOS,
//! SmartOS or OpenIndiana host, through its own tools: `zone://<[user@]host>`
//! over ssh, `zone:///system` on the host. `zoneadm list -cp` is every
//! configured zone with its state, path, brand and IP type; start is
//! `zoneadm -z <name> boot`, stop `zoneadm -z <name> halt` (or the zone's
//! own orderly shutdown with `?stop=shutdown`), restart `zoneadm -z <name>
//! reboot`. A session is `zlogin <name>` (a command through its shell, or
//! the login itself); its output is the zone's /var/adm/messages. The
//! global zone is the host and no container. `?as=pfexec|sudo` puts that
//! word before the commands (a profile that has Zone Management).

use crate::{refused, shell_line, Act, Base, Call, Client, Instance, Mode, Result};

pub struct Zone {
    base: Base,
    elevate: Option<String>,
    /// halt | shutdown
    stop: &'static str,
}

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.mode == Mode::User {
        return Err(refused("zones are a Solaris or illumos host's: the engine is zone://<[user@]host> over ssh, or zone:///system on the host"));
    }
    let elevate = match base.conn.option("as") {
        None => None,
        Some(a @ ("pfexec" | "sudo")) => Some(a.to_string()),
        Some(a) => return Err(refused(format!("as={a}: the commands are run as they are, or through pfexec or sudo"))),
    };
    let stop = match base.conn.option("stop") {
        None | Some("halt") => "halt",
        Some("shutdown") => "shutdown",
        Some(s) => return Err(refused(format!("stop={s}: a zone is stopped by halt (at once) or shutdown (its own orderly shutdown)"))),
    };
    Ok(Box::new(Zone { base, elevate, stop }))
}

/// The fields of one `zoneadm list -p` line: `:` separates, `\:` is a colon.
pub fn fields(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut esc) = (Vec::new(), String::new(), false);
    for c in line.chars() {
        if esc {
            cur.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == ':' {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out
}

/// `zoneadm list -cp` read: `zoneid:zonename:state:zonepath:uuid:brand:ip-type[:…]`, the global zone left out.
pub fn zones(text: &str) -> Vec<Instance> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f = fields(l.trim());
            if f.len() < 4 || f[1] == "global" {
                return None;
            }
            let g = |n: usize| f.get(n).cloned().unwrap_or_default();
            let state = match f[2].as_str() {
                "running" | "shutting_down" => "running",
                "installed" | "ready" | "down" | "mounted" => "stopped",
                "configured" | "incomplete" | "unavailable" => "created",
                _ => "unknown",
            };
            Some(Instance {
                name: f[1].clone(),
                id: g(4),
                kind: "container".into(),
                state: state.into(),
                status: if f[0] == "-" { f[2].clone() } else { format!("{}, zone id {}", f[2], f[0]) },
                image: g(5),
                labels: [("zonepath", g(3)), ("brand", g(5)), ("ip-type", g(6))].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect(),
                ..Instance::default()
            })
        })
        .collect()
}

impl Zone {
    fn argv(&self, words: &[&str], tty: bool) -> Call {
        let mut a: Vec<String> = self.elevate.clone().into_iter().collect();
        a.extend(words.split_first().map(|(tool, rest)| std::iter::once(self.base.bin(tool)).chain(rest.iter().map(|w| w.to_string())).collect::<Vec<_>>()).unwrap_or_default());
        self.base.wrap(a, tty)
    }
}

impl Client for Zone {
    fn base(&self) -> &Base {
        &self.base
    }

    fn version(&self) -> Result<String> {
        Ok(format!("{}, zones", self.base.ask(&self.base.wrap(vec![self.base.bin("uname"), "-sv".into()], false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(zones(&self.base.ask(&self.argv(&["zoneadm", "list", "-cp"], false))?))
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        if i.state == "created" {
            return Err(refused(format!("the zone {} is {}: it is not installed (zoneadm -z {} install) — nothing to {}", i.name, i.status, i.name, act.word())));
        }
        Ok(match (act, i.running()) {
            (Act::Start, true) | (Act::Stop, false) => vec![],
            (Act::Start, false) | (Act::Restart, false) => vec![self.argv(&["zoneadm", "-z", &i.name, "boot"], false)],
            (Act::Stop, true) => vec![self.argv(&["zoneadm", "-z", &i.name, self.stop], false)],
            (Act::Restart, true) => vec![self.argv(&["zoneadm", "-z", &i.name, "reboot"], false)],
        })
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        if !i.running() {
            return Err(refused(format!("the zone {} is {}: its /var/adm/messages is read in it, running", i.name, i.status)));
        }
        let n = format!("-{}", if tail == 0 { 100_000 } else { tail });
        self.base.ask(&self.argv(&["zlogin", &i.name, "tail", &n, "/var/adm/messages"], false))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if command.trim().is_empty() && tty {
            // the zone's own login
            return Ok(self.argv(&["zlogin", &i.name], true));
        }
        Ok(self.argv(&["zlogin", &i.name, "/bin/sh", "-c", &shell_line(command)], tty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::ErrorKind;

    /// Written from the documented answers of zoneadm on illumos (OmniOS r151050) and Solaris 11.4; no such host in the lab.
    const REC: &str = include_str!("../fixtures/zone.json");

    #[test]
    fn a_zoneadm_line_is_split_at_its_unescaped_colons() {
        assert_eq!(fields(r"3:web:running:/zones/web:6f0c2e1a-0000-4000-8000-00144ff8c1a3:lipkg:excl"), ["3", "web", "running", "/zones/web", "6f0c2e1a-0000-4000-8000-00144ff8c1a3", "lipkg", "excl"]);
        assert_eq!(fields(r"-:odd:installed:/zones/a\:b::sparse:shared")[3], "/zones/a:b");
        assert!(zones("0:global:running:/::ipkg:shared\n").is_empty(), "the global zone is the host");
    }

    #[test]
    fn zones_are_listed_with_brand_and_state_and_powered_by_zoneadm() {
        let (c, _) = replay("zone://admin@omni1?as=pfexec", REC);
        assert_eq!(c.version().unwrap(), "SunOS omnios-r151050-b3e8b04a7c, zones");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.state.as_str(), i.image.as_str())).collect::<Vec<_>>(), [("web", "running", "lipkg"), ("db", "stopped", "pkgsrc"), ("lx-build", "running", "lx"), ("draft", "created", "sparse")]);
        assert_eq!((l[0].status.as_str(), l[0].labels["zonepath"].as_str(), l[0].labels["ip-type"].as_str()), ("running, zone id 3", "/zones/web", "excl"));
        assert_eq!(c.plan(&l[1], Act::Start, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes admin@omni1 -- pfexec zoneadm -z db boot");
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes admin@omni1 -- pfexec zoneadm -z web halt");
        assert_eq!(c.plan(&l[0], Act::Restart, 10).unwrap()[0].join(" "), "ssh -o BatchMode=yes admin@omni1 -- pfexec zoneadm -z web reboot");
        let e = c.plan(&l[3], Act::Start, 10).unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("not installed"), "{}", e.message);
        assert_eq!(c.console(&l[0], "", true).unwrap().join(" "), "ssh -o BatchMode=yes -t admin@omni1 -- pfexec zlogin web");
        assert_eq!(c.console(&l[0], "svcs -x", false).unwrap().join(" "), "ssh -o BatchMode=yes admin@omni1 -- pfexec zlogin web /bin/sh -c 'svcs -x'");
        assert_eq!(c.logs(&l[0], 2).unwrap(), "Nov 25 21:02:11 web sshd[812]: [ID 800047 auth.info] Server listening on :: port 22.\n");
        assert_eq!(c.logs(&l[1], 2).unwrap_err().kind, ErrorKind::Refused);
    }

    #[test]
    fn an_orderly_shutdown_is_asked_for_where_said() {
        let (c, _) = replay("zone:///system?stop=shutdown", "[]");
        let i = Instance { name: "web".into(), state: "running".into(), ..Instance::default() };
        assert_eq!(c.plan(&i, Act::Stop, 10).unwrap()[0].join(" "), "zoneadm -z web shutdown");
        assert!(crate::real("zone:///user", Default::default()).unwrap().is_err());
        assert!(crate::real("zone://h?stop=kill", Default::default()).unwrap().is_err());
    }
}
