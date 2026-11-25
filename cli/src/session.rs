//! A SESSION in a container on an API platform — `exec container` there:
//! Docker's exec (the connection becomes the terminal) and Proxmox's
//! console (termproxy over a websocket). This terminal is put into raw
//! mode for the session and put back after it, its size follows the
//! window's, a hangup (the browser's console closed, ssh dropped) ends the
//! session inside the container. Opened and closed are events — who, when,
//! how it ended; what is typed is never recorded.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use vcft_docker::{self as dk, Docker};
use vcft_proxmox as lxc;
use vcft_wire::ws;
use vvft_remote as vr;

use crate::ops::{say, Ctx, Done};
use crate::{events, msgs};

const SHELL: &str = "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi";

static HUNG_UP: AtomicBool = AtomicBool::new(false);
static RESIZED: AtomicBool = AtomicBool::new(false);

extern "C" fn note_hangup(_: libc::c_int) {
    HUNG_UP.store(true, Ordering::SeqCst);
}

extern "C" fn note_resize(_: libc::c_int) {
    RESIZED.store(true, Ordering::SeqCst);
}

fn watch() {
    // SAFETY: the handlers only store an atomic
    unsafe {
        libc::signal(libc::SIGHUP, note_hangup as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, note_hangup as *const () as libc::sighandler_t);
        libc::signal(libc::SIGWINCH, note_resize as *const () as libc::sighandler_t);
    }
}

pub fn stdin_is_tty() -> bool {
    // SAFETY: isatty only reads the descriptor's state
    unsafe { libc::isatty(0) == 1 }
}

/// This terminal's size (columns, rows).
fn window() -> Option<(u16, u16)> {
    // SAFETY: TIOCGWINSZ fills the struct it is given
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        (libc::ioctl(0, libc::TIOCGWINSZ, &mut w) == 0 && w.ws_col > 0 && w.ws_row > 0).then_some((w.ws_col, w.ws_row))
    }
}

/// The terminal in raw mode until dropped.
struct RawMode(Option<libc::termios>);

impl RawMode {
    fn on() -> RawMode {
        if !stdin_is_tty() {
            return RawMode(None);
        }
        // SAFETY: tcgetattr/tcsetattr on our own standard input
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return RawMode(None);
            }
            let saved = t;
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
            RawMode(Some(saved))
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if let Some(t) = self.0 {
            // SAFETY: the saved state put back
            unsafe {
                libc::tcsetattr(0, libc::TCSANOW, &t);
            }
        }
    }
}

/// Wait up to `ms` for a key; what was typed (`Some(empty)` = input ended).
fn typed(ms: i32) -> Option<Vec<u8>> {
    let mut fds = [libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 }];
    // SAFETY: poll and read on our own standard input, into our buffer
    unsafe {
        if libc::poll(fds.as_mut_ptr(), 1, ms) <= 0 || fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0 {
            return None;
        }
        let mut buf = [0u8; 4096];
        let n = libc::read(0, buf.as_mut_ptr().cast(), buf.len());
        if n < 0 {
            return if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { None } else { Some(Vec::new()) };
        }
        Some(buf[..n as usize].to_vec())
    }
}

/// A session's message: under the GUI's console (AO_VCFT_CONSOLE=1)
/// standard error IS the terminal the person types in, so it goes to the
/// family's message file only.
fn say_session(n: u16, params: &[(&str, &str)]) {
    if std::env::var("AO_VCFT_CONSOLE").as_deref() != Ok("1") {
        say(n, params);
        return;
    }
    // SAFETY: stderr duplicated, pointed at /dev/null for the message, put back
    unsafe {
        let saved = libc::dup(2);
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY);
        if saved >= 0 && null >= 0 {
            libc::dup2(null, 2);
            say(n, params);
            libc::dup2(saved, 2);
        }
        if null >= 0 {
            libc::close(null);
        }
        if saved >= 0 {
            libc::close(saved);
        }
    }
}

struct Session {
    command: String,
    uri: String,
    id: String,
    started: Instant,
}

fn opened(ctx: &Ctx, uri: &str, interactive: bool) -> Session {
    let id = format!("{}-{}", crate::ops::stamp(), std::process::id());
    say_session(msgs::SESSION_OPENED, &[("session", &id), ("target", uri), ("user", &events::caller())]);
    events::record_with(&ctx.command, uri, "opened", if interactive { "an interactive session" } else { "a command" }, json!({ "session": id, "interactive": interactive }));
    watch();
    Session { command: ctx.command.clone(), uri: uri.to_string(), id, started: Instant::now() }
}

fn closed(s: &Session, how: &str) {
    let secs = s.started.elapsed().as_secs();
    say_session(msgs::SESSION_CLOSED, &[("session", &s.id), ("target", &s.uri), ("duration", &format!("{}m{:02}s", secs / 60, secs % 60)), ("how", how)]);
    events::record_with(&s.command, &s.uri, "closed", how, json!({ "session": s.id, "seconds": secs }));
}

fn failed(ctx: &Ctx, uri: &str, reason: &str) -> u8 {
    say(msgs::FAILED, &[("command", &ctx.command), ("target", uri), ("reason", reason)]);
    events::record(&ctx.command, uri, "failed", reason);
    1
}

/// Docker: a command run, or a shell in a terminal.
pub fn docker(ctx: &Ctx, d: &Docker, uri: &str, name: &str, cmd: &str, interactive: bool) -> Done {
    let stamp = format!("{}-{}", crate::ops::stamp(), std::process::id());
    // the session's shell notes its pid in the container: a hung-up
    // terminal does not end an exec, so vcft ends it by that pid
    let pidfile = format!("/tmp/.vcft-session-{stamp}");
    let line = if cmd.is_empty() { format!("echo $$ > {pidfile} 2>/dev/null; {SHELL}") } else { cmd.to_string() };
    let argv = vec!["sh".to_string(), "-c".into(), line];
    let id = d.exec_create(name, &argv, interactive, interactive).map_err(|e| failed(ctx, uri, &e.message))?;
    let raw = d.exec_start(&id, interactive).map_err(|e| failed(ctx, uri, &e.message))?;
    let s = opened(ctx, uri, interactive);
    let (mut r, mut w, mut closer) = (raw.r, raw.w, raw.closer);
    let ended = Arc::new(AtomicBool::new(false));
    let flag = ended.clone();
    let reader = std::thread::spawn(move || {
        let (mut so, mut se) = (std::io::stdout(), std::io::stderr());
        if interactive {
            let mut buf = [0u8; 8192];
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 || so.write_all(&buf[..n]).and_then(|_| so.flush()).is_err() {
                    break;
                }
            }
        } else {
            let _ = dk::demux(&mut r, &mut |st, b| {
                let _ = if st == 2 { se.write_all(b).and_then(|_| se.flush()) } else { so.write_all(b).and_then(|_| so.flush()) };
            });
        }
        flag.store(true, Ordering::SeqCst);
    });
    let mut how = String::new();
    {
        let _raw = if interactive { RawMode::on() } else { RawMode(None) };
        if interactive {
            if let Some((c, rws)) = window() {
                let _ = d.exec_resize(&id, c, rws);
            }
        }
        while !ended.load(Ordering::SeqCst) {
            if HUNG_UP.load(Ordering::SeqCst) {
                how = "the terminal hung up".into();
                break;
            }
            if interactive && RESIZED.swap(false, Ordering::SeqCst) {
                if let Some((c, rws)) = window() {
                    let _ = d.exec_resize(&id, c, rws);
                }
            }
            if !interactive {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            match typed(200) {
                None => {}
                Some(b) if b.is_empty() => {
                    how = "the terminal hung up".into();
                    break;
                }
                Some(b) => {
                    if dk::put(&mut *w, &b).is_err() {
                        break;
                    }
                }
            }
        }
    }
    let hung = !how.is_empty();
    if hung {
        closer.close();
    }
    let _ = reader.join();
    closer.close();
    let code = if hung { 0 } else { d.exec_exit(&id).ok().flatten().unwrap_or(0) };
    if cmd.is_empty() {
        let end = if hung { format!("kill -HUP $(cat {pidfile} 2>/dev/null) 2>/dev/null; sleep 1; kill -KILL $(cat {pidfile} 2>/dev/null) 2>/dev/null; rm -f {pidfile}") } else { format!("rm -f {pidfile}") };
        if let Ok(x) = d.exec_create(name, &["sh".to_string(), "-c".into(), end], false, false) {
            if let Ok(mut raw) = d.exec_start(&x, false) {
                let _ = std::io::copy(&mut raw.r, &mut std::io::sink());
            }
        }
    }
    if !hung {
        how = format!("exit {code}");
    }
    closed(&s, &how);
    if code == 0 {
        Ok(())
    } else {
        Err(code.clamp(1, 255) as u8)
    }
}

/// Ctrl-] leaves a Proxmox console (its login shell would otherwise hold it).
const DETACH: u8 = 0x1d;

/// Proxmox: the container's console.
pub fn lxc(ctx: &Ctx, c: &vr::Client, cred: &vr::Cred, ct: &lxc::Ct, uri: &str) -> Done {
    let con = lxc::console(c, cred, ct).map_err(|e| failed(ctx, uri, &e))?;
    let s = opened(ctx, uri, true);
    let (mut r, w, mut closer) = (con.raw.r, Arc::new(Mutex::new(con.raw.w)), con.raw.closer);
    let send = |w: &Arc<Mutex<Box<dyn Write + Send>>>, b: &[u8]| w.lock().map(|mut g| ws::send(&mut **g, b).is_ok()).unwrap_or(false);
    let ended = Arc::new(AtomicBool::new(false));
    let (flag, pong) = (ended.clone(), w.clone());
    let reader = std::thread::spawn(move || {
        let mut so = std::io::stdout();
        let mut first = true;
        loop {
            match ws::recv(&mut r) {
                Ok(Some(ws::Msg::Data(mut b))) => {
                    // Proxmox answers the login with OK before the terminal's bytes
                    if first {
                        first = false;
                        if b.starts_with(b"OK") {
                            b.drain(..2);
                        }
                    }
                    if so.write_all(&b).and_then(|_| so.flush()).is_err() {
                        break;
                    }
                }
                Ok(Some(ws::Msg::Ping(p))) => {
                    if let Ok(mut g) = pong.lock() {
                        let _ = ws::send_op(&mut **g, 10, &p);
                    }
                }
                _ => break,
            }
        }
        flag.store(true, Ordering::SeqCst);
    });
    let mut how = "the console closed".to_string();
    {
        let _raw = RawMode::on();
        if let Some((cols, rows)) = window() {
            send(&w, &lxc::size(cols, rows));
        }
        let mut pinged = Instant::now();
        while !ended.load(Ordering::SeqCst) {
            if HUNG_UP.load(Ordering::SeqCst) {
                how = "the terminal hung up".into();
                break;
            }
            if RESIZED.swap(false, Ordering::SeqCst) {
                if let Some((cols, rows)) = window() {
                    send(&w, &lxc::size(cols, rows));
                }
            }
            if pinged.elapsed() > Duration::from_secs(20) {
                pinged = Instant::now();
                send(&w, lxc::PING);
            }
            match typed(200) {
                None => {}
                Some(b) if b.is_empty() => {
                    how = "the terminal hung up".into();
                    break;
                }
                Some(b) if b.contains(&DETACH) => {
                    how = "detached (Ctrl-])".into();
                    break;
                }
                Some(b) => {
                    if !send(&w, &lxc::keys(&b)) {
                        break;
                    }
                }
            }
        }
    }
    if let Ok(mut g) = w.lock() {
        let _ = ws::send_op(&mut **g, 8, &[]);
    }
    closer.close();
    let _ = reader.join();
    closed(&s, &how);
    Ok(())
}
