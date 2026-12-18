//! APPTAINER / SingularityCE — the caller's instances (`apptainer instance
//! list`): an instance exists only while it runs, so starting one names its
//! image (`…/<name>?image=<file.sif | docker://…>`), stopping ends it and a
//! restart is both from the image it ran. Its output is the two log files
//! the instance writes; a session is `apptainer exec instance://<name>`.
//! `?client=singularity` asks SingularityCE's program instead.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{call, failed, refused, shell_line, Act, Base, Call, Client, ErrorKind, Instance, Result};

pub struct Apptainer(pub Base);

/// `apptainer instance list --json` read; the log files ride in the labels.
pub fn instances(text: &str) -> std::result::Result<Vec<Instance>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("apptainer's answer does not parse: {e}"))?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(v["instances"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| Instance {
                    name: s(i, "instance"),
                    kind: "container".into(),
                    state: "running".into(),
                    status: "running".into(),
                    image: s(i, "img"),
                    addresses: Some(s(i, "ip")).filter(|x| !x.is_empty()).into_iter().collect(),
                    labels: [("log.out", s(i, "logOutPath")), ("log.err", s(i, "logErrPath"))].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect(),
                    pid: i["pid"].as_u64().unwrap_or(0),
                    ..Instance::default()
                })
                .collect()
        })
        .unwrap_or_default())
}

impl Apptainer {
    fn argv(&self, words: &[&str]) -> Call {
        let mut a = vec![self.0.bin(self.0.conn.option("client").filter(|c| *c == "singularity").unwrap_or("apptainer"))];
        a.extend(call(words));
        self.0.wrap(a, false)
    }
}

impl Client for Apptainer {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        let out = self.0.ask(&self.argv(&["--version"]))?;
        Ok(out.trim().replace(" version ", " "))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        instances(&self.0.ask(&self.argv(&["instance", "list", "--json"]))?).map_err(|m| failed(ErrorKind::Failed, m))
    }

    fn plan(&self, i: &Instance, act: Act, timeout: u64) -> Result<Vec<Call>> {
        let t = timeout.to_string();
        Ok(match act {
            Act::Start => vec![],
            Act::Stop => vec![self.argv(&["instance", "stop", "--timeout", &t, &i.name])],
            Act::Restart => vec![self.argv(&["instance", "stop", "--timeout", &t, &i.name]), self.argv(&["instance", "start", &i.image, &i.name])],
        })
    }

    fn plan_absent(&self, name: &str, options: &BTreeMap<String, String>) -> Result<Vec<Call>> {
        match options.get("image").filter(|i| !i.is_empty()) {
            Some(image) if !image.starts_with('-') => Ok(vec![self.argv(&["instance", "start", image, name])]),
            _ => Err(refused(format!("no instance {name} runs, and an Apptainer instance exists only while it runs: start it from its image — --container {}/{name}?image=<file.sif | docker://…>", self.0.conn.uri))),
        }
    }

    fn logs(&self, i: &Instance, tail: u64) -> Result<String> {
        let mut text = String::new();
        for k in ["log.out", "log.err"] {
            let Some(f) = i.labels.get(k) else { continue };
            let n = if tail > 0 { tail.to_string() } else { "+1".into() };
            text.push_str(&self.0.ask(&self.0.wrap(call(&["tail", "-n", &n, f]), false))?);
        }
        Ok(text)
    }

    fn follow(&self, i: &Instance, tail: u64) -> Result<Call> {
        let files: Vec<&str> = ["log.out", "log.err"].iter().filter_map(|k| i.labels.get(*k).map(String::as_str)).collect();
        if files.is_empty() {
            return Err(refused(format!("apptainer names no log file of {}", i.name)));
        }
        let n = if tail > 0 { tail.to_string() } else { "+1".into() };
        let pid = format!("--pid={}", i.pid);
        // the instance's two files, until its process ends
        let mut w = vec!["tail", "-q", "-n", &n, "-F"];
        if i.pid > 0 {
            w.push(&pid);
        }
        w.extend(files);
        Ok(self.0.wrap(call(&w), false))
    }

    fn console(&self, i: &Instance, command: &str, _tty: bool) -> Result<Call> {
        let mut a = self.argv(&["exec", &format!("instance://{}", i.name), "sh", "-c", &shell_line(command)]);
        if _tty && a.first().is_some_and(|w| w == "ssh") {
            a.insert(3, "-t".into());
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::replay;
    use crate::{Act, ErrorKind};

    // recorded from Apptainer 1.5.5 on ao01 (an instance of alpine:3.20)
    const REC: &str = include_str!("../fixtures/apptainer.json");

    #[test]
    fn the_running_instances_are_listed() {
        let (c, _) = replay("apptainer:///user", REC);
        assert_eq!(c.version().unwrap(), "apptainer 1.5.5-1.el9");
        let l = c.list().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].name.as_str(), l[0].state.as_str(), l[0].image.as_str()), ("web1", "running", "/srv/ao-build/v118-ctp-b/tools/sif/alpine.sif"));
        assert!(l[0].pid > 0);
    }

    #[test]
    fn an_instance_is_started_from_its_image_stopped_and_restarted_as_both() {
        let (c, r) = replay("apptainer:///user", REC);
        let l = c.list().unwrap();
        assert_eq!(c.plan(&l[0], Act::Stop, 10).unwrap()[0].join(" "), "apptainer instance stop --timeout 10 web1");
        assert_eq!(c.plan(&l[0], Act::Restart, 10).unwrap()[1].join(" "), "apptainer instance start /srv/ao-build/v118-ctp-b/tools/sif/alpine.sif web1");
        assert!(c.plan(&l[0], Act::Start, 10).unwrap().is_empty());
        let e = c.plan_absent("web2", &Default::default()).unwrap_err();
        assert!(e.kind == ErrorKind::Refused && e.message.contains("apptainer:///user/web2?image="), "{e}");
        let opts = [("image".to_string(), "/img/a.sif".to_string())].into_iter().collect();
        assert_eq!(c.plan_absent("web2", &opts).unwrap()[0].join(" "), "apptainer instance start /img/a.sif web2");
        // stopping one that is gone: apptainer's own words, a NotFound
        let gone = crate::Instance { name: "nosuch".into(), ..Default::default() };
        assert_eq!(c.run(&c.plan(&gone, Act::Stop, 10).unwrap()).unwrap_err().kind, ErrorKind::NotFound);
        assert_eq!(c.console(&l[0], "id", false).unwrap().join(" "), "apptainer exec instance://web1 sh -c id");
        assert!(c.logs(&l[0], 5).is_ok());
        assert!(c.follow(&l[0], 5).unwrap().join(" ").starts_with(&format!("tail -q -n 5 -F --pid={} /home/", l[0].pid)));
        assert!(r.asked().iter().any(|a| a.starts_with("tail -n 5 /home/")));
        let (s, _) = replay("apptainer://hpc1?client=singularity", REC);
        assert_eq!(s.console(&l[0], "", true).unwrap()[..8].join(" "), "ssh -o BatchMode=yes -t hpc1 -- singularity exec");
    }
}
