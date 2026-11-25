//! SHIFTER (NERSC) — HPC containers: a container is a process of a batch
//! job (`shifter --image=<type>:<tag> <command>` under the workload
//! manager) on an image the site's image gateway has pulled and flattened.
//! It starts with its job and ends with it; nothing lists the running ones
//! and nothing powers one. What Shifter does have is the gateway's images —
//! vcft lists those, each of kind `image` with the gateway's status (READY,
//! PULLING, FAILURE …):
//!
//! * `shifter://<login-node>` (over ssh) and `shifter:///system` ask
//!   `shifterimg images`;
//! * `…?gateway=<http://host:5000>&system=<name>` asks the image gateway's
//!   API (`GET /api/list/<system>/`, authenticated by a munge credential of
//!   the caller: `munge -n`).
//!
//! A session (`exec container`) runs `shifter --image=<image>` — a new
//! container of the image for the length of the session, as a job step
//! would get it. Start, stop and restart are refused with the reason; the
//! jobs themselves are the workload family's.

use serde_json::Value;

use crate::{failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Mode, Result};

pub struct Shifter(pub Base);

pub fn client(base: Base) -> Result<Box<dyn Client>> {
    if base.conn.mode == Mode::User {
        return Err(refused("Shifter is a site's installation: the engine is shifter:///system on a node that has it, or shifter://<login-node> over ssh"));
    }
    if let Some(g) = base.conn.option("gateway") {
        if !(g.starts_with("http://") || g.starts_with("https://")) || base.conn.option("system").is_none() {
            return Err(refused("the image gateway is named with its system: ?gateway=http://<host>:5000&system=<name>"));
        }
    }
    Ok(Box::new(Shifter(base)))
}

fn image(kind: &str, tag: &str, id: &str, status: &str, system: &str, pulled: &str) -> Instance {
    Instance {
        name: format!("{kind}:{tag}"),
        id: id.to_string(),
        kind: "image".into(),
        // an image is no container: it has no power state
        state: "unknown".into(),
        status: format!("image {status}"),
        image: format!("{kind}:{tag}"),
        created: pulled.to_string(),
        labels: [("system".to_string(), system.to_string())].into_iter().filter(|(_, v)| !v.is_empty()).collect(),
        ..Instance::default()
    }
}

/// `shifterimg images` read: `<system> <type> <status> <id> <pulled> <tag>` a line.
pub fn images(text: &str) -> Vec<Instance> {
    text.lines().filter_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() >= 6 && f[1].chars().all(|c| c.is_ascii_alphanumeric())).then(|| image(f[1], f[5], f[3], f[2], f[0], f[4]))
    }).collect()
}

/// The image gateway's `GET /api/list/<system>/` read: one image per tag.
pub fn gateway_images(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("the image gateway's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let list = v["list"].as_array().ok_or_else(|| format!("the image gateway did not list: {}", text.trim()))?;
    let mut out = Vec::new();
    for i in list {
        let pulled = i["last_pull"].as_f64().map(|t| crate::kept::rfc3339(t as u64)).unwrap_or_default();
        let tags: Vec<String> = match &i["tag"] {
            Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            Value::String(t) => vec![t.clone()],
            _ => vec![],
        };
        for t in tags {
            out.push(image(&s(i, "itype"), &t, &s(i, "id"), &s(i, "status"), &s(i, "system"), &pulled));
        }
    }
    Ok(out)
}

impl Shifter {
    fn argv(&self, words: Vec<String>, tty: bool) -> Call {
        self.0.wrap(words, tty)
    }
}

impl Client for Shifter {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let v = self.0.ask(&self.argv(vec![self.0.bin("shifter"), "--version".into()], false))?;
        let v = v.trim();
        Ok(if v.to_ascii_lowercase().contains("shifter") { v.to_string() } else { format!("Shifter {v}") })
    }

    fn list(&self) -> Result<Vec<Instance>> {
        if let (Some(g), Some(system)) = (self.0.conn.option("gateway"), self.0.conn.option("system")) {
            let cred = self.0.ask(&self.argv(vec![self.0.bin("munge"), "-n".into()], false))?;
            let argv = self.argv(vec![self.0.bin("curl"), "-sS".into(), "--fail-with-body".into(), "--max-time".into(), "20".into(), "-H".into(), format!("authentication: {}", cred.trim()), format!("{}/api/list/{system}/", g.trim_end_matches('/'))], false);
            return gateway_images(&self.0.ask(&argv)?).map_err(|m| failed(ErrorKind::Failed, m));
        }
        Ok(images(&self.0.ask(&self.argv(vec![self.0.bin("shifterimg"), "images".into()], false))?))
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        Err(refused(format!("{} is an image of the Shifter gateway, and a Shifter container is a process of its batch job (shifter --image={} …): it starts and ends with the job — nothing to {}; a session in a container of it is exec container, the jobs are the workload manager's", i.name, i.name, act.word())))
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("a container of {} writes into the output of its batch job: the log is the job's (the workload manager's)", i.name)))
    }

    /// A session is a container of the image of its own, for its length.
    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if !i.status.ends_with("READY") {
            return Err(refused(format!("the gateway has {} as {}: a container needs it READY (shifterimg pull {})", i.name, i.status, i.name)));
        }
        Ok(self.argv(vec![self.0.bin("shifter"), format!("--image={}", i.name), "--".into(), "sh".into(), "-c".into(), shell_line(command)], tty))
    }

    fn session_needs_running(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;

    /// Written from the documented answers of Shifter 18.03 / 22.02 (shifterimg, the image gateway's API); no Shifter site in the lab.
    const REC: &str = include_str!("../fixtures/shifter.json");

    #[test]
    fn the_gateways_images_are_listed_by_shifterimg() {
        let (c, _) = replay("shifter://login1", REC);
        assert_eq!(c.version().unwrap(), "Shifter 22.02.1");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.kind.as_str(), i.status.as_str())).collect::<Vec<_>>(), [("docker:ubuntu:22.04", "image", "image READY"), ("docker:nersc/pytorch:2.3", "image", "image READY"), ("docker:lammps/lammps:stable", "image", "image PULLING")]);
        assert_eq!((l[0].id.as_str(), l[0].labels["system"].as_str(), l[0].created.as_str()), ("ad9d66f5ac", "perlmutter", "2026-10-11T12:20:45"));
        assert!(l.iter().all(|i| !i.running()), "an image is no running container");
    }

    #[test]
    fn the_gateways_api_lists_the_same_and_power_is_the_jobs() {
        let (c, r) = replay("shifter://login1?gateway=http://gw1:5000&system=perlmutter", REC);
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.status.as_str())).collect::<Vec<_>>(), [("docker:ubuntu:22.04", "image READY"), ("docker:ubuntu:jammy", "image READY"), ("docker:lammps/lammps:stable", "image PULLING")]);
        assert_eq!(l[0].created, "2026-10-11T12:20:45Z");
        assert!(r.asked()[1].contains("authentication: MUNGE:AwQFAAD9xyz=:") && r.asked()[1].ends_with("http://gw1:5000/api/list/perlmutter/"), "{:?}", r.asked());
        let e = c.plan(&l[0], Act::Start, 10).unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("batch job"), "{}", e.message);
        assert_eq!(c.logs(&l[0], 0).unwrap_err().kind, ErrorKind::Refused);
        assert!(!c.session_needs_running());
        assert_eq!(c.console(&l[0], "cat /etc/os-release", false).unwrap().join(" "), "ssh -o BatchMode=yes login1 -- shifter --image=docker:ubuntu:22.04 -- sh -c 'cat /etc/os-release'");
        assert!(c.console(&l[2], "", true).unwrap_err().message.contains("needs it READY"));
    }

    #[test]
    fn the_ways_in_are_named() {
        let real = |u: &str| crate::real(u, Default::default()).unwrap();
        assert!(real("shifter:///user").is_err());
        assert!(real("shifter://l1?gateway=gw1:5000").is_err(), "the gateway is a URL with its system");
        assert!(gateway_images(r#"{"error":"unauthorized"}"#).is_err());
    }
}
