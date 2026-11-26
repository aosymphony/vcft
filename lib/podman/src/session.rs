//! THE ACCOUNT'S OWN SESSION — what a rootless podman needs of the account
//! it runs as, set from that account itself, never from another one.
//!
//! A call that runs as the daemons' account through `sudo -u` (or from a
//! service) inherits what is not its own: the caller's working directory
//! (`/home/<operator>`, which the account may not enter — podman's rootless
//! re-exec then says "cannot chdir to /home/<operator>"), a `HOME` of
//! another account, no `XDG_RUNTIME_DIR` (podman then keeps its run state
//! under /tmp and does not see the containers its systemd user session
//! runs). Before each podman call:
//!
//! | what | kept | else |
//! |---|---|---|
//! | `HOME` | a directory the account owns | the account's home of `/etc/passwd` |
//! | `XDG_RUNTIME_DIR` | a directory the account owns | `/run/user/<uid>` where the account owns it (its systemd session, lingering), else unset |
//! | `DBUS_SESSION_BUS_ADDRESS` | with its runtime directory kept | `unix:path=<runtime dir>/bus` where that socket is there, else unset |
//! | the working directory | one the account may enter | its `HOME`, else `/` |
//!
//! Only the account's own directories are ever named: one owned by another
//! account is never handed to podman.

use std::path::{Path, PathBuf};

/// What a call is given: the environment to set (`None` = unset) and the
/// working directory to run in (`None` = the caller's own).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fix {
    pub env: Vec<(String, Option<String>)>,
    pub cwd: Option<PathBuf>,
}

/// What the fix is decided from (the process's own, or a test's).
pub struct Seen<'a> {
    pub uid: u32,
    pub home: Option<&'a str>,
    pub runtime_dir: Option<&'a str>,
    pub bus: Option<&'a str>,
    /// the account's home in /etc/passwd
    pub passwd_home: Option<&'a str>,
    /// may the account enter the working directory it was started in?
    pub cwd_ok: bool,
    /// the uid that owns a path (`None`: not there)
    pub owner: &'a dyn Fn(&Path) -> Option<u32>,
    /// is the path there (a socket)?
    pub exists: &'a dyn Fn(&Path) -> bool,
}

/// THE FIX for what was seen (pure: the tests give it what they see).
pub fn fix(s: &Seen) -> Fix {
    let own = |p: &str| !p.is_empty() && (s.owner)(Path::new(p)) == Some(s.uid);
    let mut f = Fix::default();
    let home = match s.home.filter(|h| own(h)) {
        Some(h) => Some(h.to_string()),
        None => {
            let h = s.passwd_home.filter(|h| own(h)).map(str::to_string);
            f.env.push(("HOME".into(), h.clone()));
            h
        }
    };
    if s.runtime_dir.is_none_or(|r| !own(r)) {
        let run = format!("/run/user/{}", s.uid);
        let mine = own(&run);
        f.env.push(("XDG_RUNTIME_DIR".into(), mine.then(|| run.clone())));
        let bus = format!("{run}/bus");
        f.env.push(("DBUS_SESSION_BUS_ADDRESS".into(), (mine && (s.exists)(Path::new(&bus))).then(|| format!("unix:path={bus}"))));
    } else if let (Some(r), Some(b)) = (s.runtime_dir, s.bus) {
        // a bus of another runtime directory is not this session's
        if b.starts_with("unix:path=/run/user/") && !b.starts_with(&format!("unix:path={r}/")) {
            f.env.push(("DBUS_SESSION_BUS_ADDRESS".into(), None));
        }
    }
    if !s.cwd_ok {
        f.cwd = Some(home.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/")));
    }
    f
}

fn uid_here() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|v| v.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(u32::MAX)
}

/// The home of a uid in /etc/passwd.
pub fn passwd_home(uid: u32) -> Option<String> {
    std::fs::read_to_string("/etc/passwd").ok()?.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.get(2)?.parse::<u32>().ok()? == uid).then(|| f.get(5).map(|h| h.to_string())).flatten()
    })
}

/// The account name of a uid in /etc/passwd (the uid itself where it has none).
pub fn account_of(uid: u32) -> String {
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                let f: Vec<&str> = l.split(':').collect();
                (f.get(2)?.parse::<u32>().ok()? == uid).then(|| f[0].to_string())
            })
        })
        .unwrap_or_else(|| uid.to_string())
}

/// The account this process runs as (its effective uid's name).
pub fn account() -> String {
    account_of(uid_here())
}

/// THE FIX for this process.
pub fn here() -> Fix {
    use std::os::unix::fs::MetadataExt;
    let uid = uid_here();
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (home, run, bus) = (env("HOME"), env("XDG_RUNTIME_DIR"), env("DBUS_SESSION_BUS_ADDRESS"));
    let ph = passwd_home(uid);
    // a lookup of "." needs the right to enter the working directory
    let cwd_ok = std::fs::metadata(".").is_ok() && std::fs::read_dir(".").is_ok();
    let owner = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.is_dir()).map(|m| m.uid());
    let exists = |p: &Path| p.exists();
    fix(&Seen { uid, home: home.as_deref(), runtime_dir: run.as_deref(), bus: bus.as_deref(), passwd_home: ph.as_deref(), cwd_ok, owner: &owner, exists: &exists })
}

/// Give a command the account's own session.
pub fn apply(c: &mut std::process::Command) {
    let f = here();
    for (k, v) in &f.env {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
    if let Some(d) = &f.cwd {
        c.current_dir(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen<'a>(home: Option<&'a str>, run: Option<&'a str>, cwd_ok: bool, owner: &'a dyn Fn(&Path) -> Option<u32>, exists: &'a dyn Fn(&Path) -> bool) -> Seen<'a> {
        Seen { uid: 2000, home, runtime_dir: run, bus: None, passwd_home: Some("/app/aoadm"), cwd_ok, owner, exists }
    }

    fn get<'a>(f: &'a Fix, k: &str) -> Option<&'a Option<String>> {
        f.env.iter().find(|(x, _)| x == k).map(|(_, v)| v)
    }

    // tests: list containers, list platforms
    #[test]
    fn a_call_through_sudo_gets_the_accounts_own_home_runtime_dir_and_working_dir() {
        // aoadm (2000) started by sudo from aoops' home: HOME of aoops, no runtime dir, cwd not enterable
        let owner = |p: &Path| match p.to_str().unwrap() {
            "/app/aoadm" | "/run/user/2000" => Some(2000),
            "/home/aoops" | "/run/user/2001" => Some(2001),
            _ => None,
        };
        let exists = |p: &Path| p == Path::new("/run/user/2000/bus");
        let f = fix(&seen(Some("/home/aoops"), None, false, &owner, &exists));
        assert_eq!(get(&f, "HOME"), Some(&Some("/app/aoadm".to_string())));
        assert_eq!(get(&f, "XDG_RUNTIME_DIR"), Some(&Some("/run/user/2000".to_string())));
        assert_eq!(get(&f, "DBUS_SESSION_BUS_ADDRESS"), Some(&Some("unix:path=/run/user/2000/bus".to_string())));
        assert_eq!(f.cwd.as_deref(), Some(Path::new("/app/aoadm")), "the account's home, never the caller's");
        // another account's runtime directory is never kept
        let f = fix(&seen(Some("/app/aoadm"), Some("/run/user/2001"), true, &owner, &exists));
        assert_eq!(get(&f, "HOME"), None, "its own home is kept");
        assert_eq!(get(&f, "XDG_RUNTIME_DIR"), Some(&Some("/run/user/2000".to_string())));
        assert_eq!(f.cwd, None, "a working directory it may enter is kept");
        // its own session already: nothing to change
        let f = fix(&seen(Some("/app/aoadm"), Some("/run/user/2000"), true, &owner, &exists));
        assert_eq!(f, Fix::default());
        // no session of its own (no lingering): unset, never another's
        let none = |p: &Path| (p == Path::new("/app/aoadm")).then_some(2000);
        let f = fix(&seen(None, Some("/run/user/2001"), false, &none, &exists));
        assert_eq!(get(&f, "XDG_RUNTIME_DIR"), Some(&None));
        assert_eq!(get(&f, "DBUS_SESSION_BUS_ADDRESS"), Some(&None));
        assert_eq!(get(&f, "HOME"), Some(&Some("/app/aoadm".to_string())));
        // no home of its own either: the working directory is /
        let nothing = |_: &Path| None;
        let f = fix(&seen(None, None, false, &nothing, &exists));
        assert_eq!((get(&f, "HOME"), f.cwd.as_deref()), (Some(&None), Some(Path::new("/"))));
    }
}
