//! SARUS (CSCS) — a container is a process of its job (`sarus run`). `sarus
//! ps` lists the caller's running containers and `sarus images` the images
//! they were pulled as; both stand in the list, an image of kind `image`.
//!
//! A running container is ended with `sarus kill`; a session (`exec
//! container`) is `sarus run <image>` — a container of the image for the
//! length of the session; an image is deleted with `sarus rmi`. Sarus opens
//! no session in a container that runs.

use crate::{call, refused, shell_line, Act, Base, Call, Client, Instance, Result};

pub struct Sarus(pub Base);

/// `sarus ps` (runc's list): ID, PID, STATUS, BUNDLE, CREATED, OWNER.
pub fn containers(text: &str) -> Vec<Instance> {
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| w.len() >= 5 && w[1].parse::<u64>().is_ok())
        .map(|w| Instance { name: w[0].into(), id: w[0].into(), kind: "container".into(), pid: w[1].parse().unwrap_or(0), state: if w[2] == "running" { "running" } else { "stopped" }.into(), status: w[2].into(), created: w[4].into(), ..Instance::default() })
        .collect()
}

/// `sarus images`: REPOSITORY, TAG, IMAGE ID, CREATED, SIZE, SERVER.
pub fn images(text: &str) -> Vec<Instance> {
    text.lines()
        .skip(1)
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| w.len() >= 6)
        .map(|w| {
            let name = format!("{}:{}", w[0], w[1]);
            Instance { name: name.clone(), id: w[2].into(), kind: "image".into(), image: name, state: "unknown".into(), status: format!("an image, {}", w[4]), created: w[3].into(), labels: [("server".to_string(), w[5].to_string())].into(), ..Instance::default() }
        })
        .collect()
}

const JOBS: &str = "a Sarus container is a process of its job: it starts with it (aoex wlen submit --oci-runtime sarus --oci-image <name>) and ends with it";

impl Sarus {
    fn argv(&self, words: &[&str], tty: bool) -> Call {
        let mut a = vec![self.0.bin("sarus")];
        a.extend(call(words));
        self.0.wrap(a, tty)
    }
}

impl Client for Sarus {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        Ok(format!("Sarus {}", self.0.ask(&self.argv(&["--version"], false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        let mut l = containers(&self.0.ask(&self.argv(&["ps"], false))?);
        l.extend(images(&self.0.ask(&self.argv(&["images"], false))?));
        Ok(l)
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        match act {
            Act::Stop if i.kind == "container" => Ok(vec![self.argv(&["kill", &i.name], false)]),
            _ => Err(refused(format!("{JOBS} — nothing of {} to {}", i.name, act.word()))),
        }
    }

    fn plan_delete(&self, i: &Instance, _force: bool) -> Option<Result<Vec<Call>>> {
        Some(if i.kind == "image" { Ok(vec![self.argv(&["rmi", &i.name], false)]) } else { Err(refused(format!("{} is gone when it has ended: stop container ends it", i.name))) })
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("{} writes into the output of its job: the log is the job's (aoex wlen show output)", i.name)))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        if i.kind != "image" {
            return Err(refused(format!("Sarus opens no session in a running container ({}): name an image, the session is a container of it", i.name)));
        }
        let mut w = vec!["run"];
        w.extend(tty.then_some("--tty"));
        let line = shell_line(command);
        w.extend([i.name.as_str(), "sh", "-c", line.as_str()]);
        Ok(self.argv(&w, tty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;

    // written from the answers in Sarus 1.7.0's user guide; Sarus needs a setuid root program and was not run
    const REC: &str = include_str!("../fixtures/sarus.json");

    #[test]
    fn what_runs_and_the_images_are_listed() {
        let (c, _) = replay("sarus:///user", REC);
        assert_eq!(c.version().unwrap(), "Sarus 1.7.0");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.kind.as_str(), i.running())).collect::<Vec<_>>(), [("my-container", "container", true), ("nvcr.io/nvidia/k8s/cuda-sample:nbody", "image", false)]);
        assert_eq!((l[0].pid, l[1].labels["server"].as_str()), (651945, "nvcr.io"));
        assert_eq!(c.plan(&l[0], Act::Stop, 5).unwrap()[0].join(" "), "sarus kill my-container");
        assert!(c.plan(&l[0], Act::Restart, 5).is_err() && c.plan(&l[1], Act::Stop, 5).is_err() && c.logs(&l[0], 0).is_err());
        assert_eq!(c.console(&l[1], "id", false).unwrap().join(" "), "sarus run nvcr.io/nvidia/k8s/cuda-sample:nbody sh -c id");
        assert!(c.console(&l[0], "id", false).unwrap_err().message.contains("no session in a running container"));
        assert_eq!(c.plan_delete(&l[1], false).unwrap().unwrap()[0].join(" "), "sarus rmi nvcr.io/nvidia/k8s/cuda-sample:nbody");
        assert!(c.plan_delete(&l[0], true).unwrap().is_err());
        assert!(containers("ID   PID   STATUS   BUNDLE   CREATED   OWNER\n").is_empty());
    }
}
