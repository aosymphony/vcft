//! CHARLIECLOUD (LANL) — a container is a process of its job (`ch-run`),
//! and nothing lists the running ones. What there is to manage is the
//! storage of `ch-image`: the caller's images, each listed of kind `image`.
//!
//! A session (`exec container`) is `ch-run <image>` — a container of the
//! image for the length of the session; an image is deleted with `ch-image
//! delete`. Where the storage lies is Charliecloud's own matter
//! (`CH_IMAGE_STORAGE`, else its default).

use crate::{call, refused, shell_line, Act, Base, Call, Client, Instance, Result};

pub struct Charliecloud(pub Base);

/// `ch-image list`: an image a line.
pub fn images(text: &str) -> Vec<Instance> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(char::is_whitespace))
        .map(|l| Instance { name: l.into(), kind: "image".into(), image: l.into(), state: "unknown".into(), status: "an image of ch-image's storage".into(), ..Instance::default() })
        .collect()
}

const JOBS: &str = "a Charliecloud container is a process of its job: it starts with it (aoex wlen submit --oci-runtime charliecloud --oci-image <name>) and ends with it or with the job's cancel";

impl Charliecloud {
    fn argv(&self, bin: &str, words: &[&str], tty: bool) -> Call {
        let mut a = vec![self.0.bin(bin)];
        a.extend(call(words));
        self.0.wrap(a, tty)
    }
}

impl Client for Charliecloud {
    fn base(&self) -> &Base {
        &self.0
    }

    fn version(&self) -> Result<String> {
        Ok(format!("Charliecloud {}", self.0.ask(&self.argv("ch-image", &["--version"], false))?.trim()))
    }

    fn list(&self) -> Result<Vec<Instance>> {
        Ok(images(&self.0.ask(&self.argv("ch-image", &["list"], false))?))
    }

    fn plan(&self, i: &Instance, act: Act, _timeout: u64) -> Result<Vec<Call>> {
        Err(refused(format!("{} is an image; {JOBS} — nothing to {}", i.name, act.word())))
    }

    fn plan_delete(&self, i: &Instance, _force: bool) -> Option<Result<Vec<Call>>> {
        // its words are globs: only a name without one deletes this image alone
        Some(if i.name.contains(['*', '?', '[']) { Err(refused(format!("{} is no image's name", i.name))) } else { Ok(vec![self.argv("ch-image", &["delete", &i.name], false)]) })
    }

    fn logs(&self, i: &Instance, _tail: u64) -> Result<String> {
        Err(refused(format!("a container of {} writes into the output of its job: the log is the job's (aoex wlen show output)", i.name)))
    }

    fn console(&self, i: &Instance, command: &str, tty: bool) -> Result<Call> {
        Ok(self.argv("ch-run", &[&i.name, "--", "sh", "-c", &shell_line(command)], tty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::replay;
    use crate::ErrorKind;

    // recorded from Charliecloud 0.45.2 on ao01, unprivileged
    const REC: &str = include_str!("../fixtures/charliecloud.json");

    #[test]
    fn the_storages_images_are_listed_run_and_deleted() {
        let (c, _) = replay("charliecloud:///user", REC);
        assert_eq!(c.version().unwrap(), "Charliecloud 0.45.2");
        let l = c.list().unwrap();
        assert_eq!(l.iter().map(|i| (i.name.as_str(), i.kind.as_str())).collect::<Vec<_>>(), [("other", "image"), ("tools/alpine:3.20", "image")]);
        assert_eq!(c.console(&l[1], "id", false).unwrap().join(" "), "ch-run tools/alpine:3.20 -- sh -c id");
        assert_eq!(c.plan_delete(&l[0], false).unwrap().unwrap()[0].join(" "), "ch-image delete other");
        assert!(c.plan_delete(&Instance { name: "*".into(), ..Instance::default() }, false).unwrap().is_err());
        for act in [Act::Start, Act::Stop, Act::Restart] {
            assert_eq!(c.plan(&l[0], act, 5).unwrap_err().kind, ErrorKind::Refused);
        }
        assert!(c.logs(&l[0], 0).unwrap_err().message.contains("wlen show output"));
    }
}
