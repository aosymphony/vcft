//! HOW AN ENGINE IS ASKED — a program run with `LC_ALL=C`, stdin closed and
//! a time limit ([`Real`]), or its recorded answers replayed ([`Replay`]:
//! the tests of an engine this host does not have).

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
        let mut child = Command::new(bin).args(args).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                failed(ErrorKind::NotInstalled, format!("{bin} is not installed here"))
            } else {
                failed(ErrorKind::Failed, format!("{bin}: {e}"))
            }
        })?;
        let mut so = child.stdout.take();
        let mut se = child.stderr.take();
        let t_out = std::thread::spawn(move || {
            let mut s = Vec::new();
            if let Some(o) = so.as_mut() {
                let _ = o.read_to_end(&mut s);
            }
            String::from_utf8_lossy(&s).into_owned()
        });
        let t_err = std::thread::spawn(move || {
            let mut s = Vec::new();
            if let Some(e) = se.as_mut() {
                let _ = e.read_to_end(&mut s);
            }
            String::from_utf8_lossy(&s).into_owned()
        });
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(failed(ErrorKind::Timeout, format!("{bin} gave no answer within {} s", timeout.as_secs())));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => return Err(failed(ErrorKind::Failed, format!("{bin}: {e}"))),
            }
        };
        Ok((status.code(), t_out.join().unwrap_or_default(), t_err.join().unwrap_or_default()))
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
