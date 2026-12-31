//! HOW AN ENGINE IS ASKED — a program run with `LC_ALL=C`, stdin closed and
//! a time limit ([`Real`]), or its recorded answers replayed ([`Replay`]:
//! the tests of an engine this host does not have).

use std::time::Duration;

use fndn_prim::call::Call;
use fndn_prim::run::{self, NoAnswer};

use crate::{failed, ErrorKind, Result};

/// What a program answered: exit code, stdout, stderr.
pub type Out = (Option<i32>, String, String);

pub trait Runner: Send + Sync {
    fn run(&self, argv: &[String], timeout: Duration) -> Result<Out>;
}

/// The real programs.
pub struct Real;

impl Runner for Real {
    fn run(&self, argv: &[String], timeout: Duration) -> Result<Out> {
        let Some((bin, args)) = argv.split_first() else {
            return Err(failed(ErrorKind::Failed, "an empty call"));
        };
        let no = |kind, why: &str| failed(kind, format!("{bin} {why}"));
        let a = run::ask(Call::program(bin).args(args).env("LC_ALL", "C"), timeout).map_err(|e| match &e {
            NoAnswer::NotInstalled(_) => no(ErrorKind::NotInstalled, "is not installed here"),
            NoAnswer::TooLate(_) => no(ErrorKind::Timeout, &format!("gave no answer within {} s", timeout.as_secs())),
            NoAnswer::NotStarted(why) | NoAnswer::TooLong(why) => no(ErrorKind::Failed, &format!("gave no answer: {why}")),
        })?;
        Ok((a.code, a.stdout, a.stderr))
    }
}

/// One recorded answer: the call as run, and what the engine said.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Recorded {
    pub argv: Vec<String>,
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
}

/// Recorded answers replayed: a call that was not recorded fails, said —
/// a test never passes on an answer nobody recorded. The calls asked are
/// kept, in order.
pub struct Replay {
    pub answers: Vec<Recorded>,
    pub asked: std::sync::Mutex<Vec<Vec<String>>>,
}

impl Replay {
    /// A recording: a JSON list of [`Recorded`].
    pub fn from_json(text: &str) -> Replay {
        Replay { answers: serde_json::from_str(text).expect("the recording parses"), asked: Default::default() }
    }
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().map(|a| a.iter().map(|c| c.join(" ")).collect()).unwrap_or_default()
    }
}

impl Runner for Replay {
    fn run(&self, argv: &[String], _timeout: Duration) -> Result<Out> {
        if let Ok(mut a) = self.asked.lock() {
            a.push(argv.to_vec());
        }
        match self.answers.iter().find(|r| r.argv == argv) {
            Some(r) => Ok((Some(r.code), r.stdout.clone(), r.stderr.clone())),
            None => Err(failed(ErrorKind::Failed, format!("no recorded answer for: {}", argv.join(" ")))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_programs_keep_the_laws_of_a_runner() {
        fndn_prim::run_laws::assert_laws("vcft-engines", &|w, limit| match Real.run(w, limit) {
            Ok((code, stdout, _)) => fndn_prim::run_laws::Seen { ok: code == Some(0), stdout: Some(stdout) },
            Err(_) => fndn_prim::run_laws::Seen { ok: false, stdout: None },
        });
    }
}
