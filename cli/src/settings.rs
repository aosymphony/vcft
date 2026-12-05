//! WHAT A NEW CONTAINER IS LIKE beyond its image, limits, mounts and ports
//! (`create container`, `run container`): its user, working directory, host
//! name and DNS; its CPUs and CPU weight, its memory reservation, swap and
//! process limit; the host's devices and GPUs it is given; its capabilities,
//! read-only root and security options; its logging; how it is stopped.
//! Each flag checked here, then passed to the engine as podman takes it
//! (`--<option> <value>`); a value the engine does not have is podman's
//! refusal, said as it is.

use crate::ops::bad;

/// The single flags: (vcft's flag, podman's option, what it takes).
const ONE: &[(&str, &str)] = &[("user", "user"), ("workdir", "workdir"), ("hostname", "hostname"), ("cpu-pin", "cpuset-cpus"), ("cpu-weight", "cpu-shares"), ("memory-reserve", "memory-reservation"), ("swap", "memory-swap"), ("pids-limit", "pids-limit"), ("read-only", "read-only"), ("log-driver", "log-driver"), ("stop-signal", "stop-signal"), ("stop-timeout", "stop-timeout")];
/// The repeatable ones.
const MANY: &[(&str, &str)] = &[("dns", "dns"), ("dns-search", "dns-search"), ("device", "device"), ("gpu", "device"), ("cap-add", "cap-add"), ("cap-drop", "cap-drop"), ("security-opt", "security-opt"), ("log-opt", "log-opt")];

/// Linux's capabilities, as podman names them without CAP_.
const CAPS: &[&str] = &["AUDIT_CONTROL", "AUDIT_READ", "AUDIT_WRITE", "BLOCK_SUSPEND", "BPF", "CHECKPOINT_RESTORE", "CHOWN", "DAC_OVERRIDE", "DAC_READ_SEARCH", "FOWNER", "FSETID", "IPC_LOCK", "IPC_OWNER", "KILL", "LEASE", "LINUX_IMMUTABLE", "MAC_ADMIN", "MAC_OVERRIDE", "MKNOD", "NET_ADMIN", "NET_BIND_SERVICE", "NET_BROADCAST", "NET_RAW", "PERFMON", "SETFCAP", "SETGID", "SETPCAP", "SETUID", "SYSLOG", "SYS_ADMIN", "SYS_BOOT", "SYS_CHROOT", "SYS_MODULE", "SYS_NICE", "SYS_PACCT", "SYS_PTRACE", "SYS_RAWIO", "SYS_RESOURCE", "SYS_TIME", "SYS_TTY_CONFIG", "WAKE_ALARM"];

const SIGNALS: &[&str] = &["SIGTERM", "SIGINT", "SIGQUIT", "SIGHUP", "SIGUSR1", "SIGUSR2", "SIGKILL", "SIGWINCH", "SIGPWR", "SIGRTMIN+3"];

fn name_like(v: &str) -> bool {
    !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn cpu_list(v: &str) -> bool {
    !v.is_empty() && v.split(',').all(|p| {
        let (a, b) = p.split_once('-').unwrap_or((p, p));
        matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if a <= b)
    })
}

fn size(flag: &str, v: &str) -> Result<String, u8> {
    let b = fndn_prim::value::Bytes::parse(v).map_err(|e| bad(flag, v, &e.to_string()))?;
    if b.get() == 0 {
        return Err(bad(flag, v, "a size above zero"));
    }
    Ok(b.to_tool(fndn_prim::value::Tool::Podman))
}

fn cap(flag: &str, v: &str) -> Result<String, u8> {
    let c = v.trim().to_uppercase();
    let c = c.strip_prefix("CAP_").unwrap_or(&c).to_string();
    if c == "ALL" && flag == "cap-add" {
        return Err(bad(flag, v, "every capability is a privileged container by another name: name the ones it needs"));
    }
    if c != "ALL" && !CAPS.contains(&c.as_str()) {
        return Err(bad(flag, v, "a Linux capability: NET_BIND_SERVICE, SYS_TIME … (capabilities(7))"));
    }
    Ok(c)
}

/// One value checked: what podman is given.
fn one(flag: &str, v: &str) -> Result<Option<String>, u8> {
    let ok = |s: &str| Ok(Some(s.to_string()));
    match flag {
        "user" if v.split(':').all(|p| name_like(p)) && v.split(':').count() <= 2 => ok(v),
        "user" => Err(bad(flag, v, "<user>[:<group>], a name or a number (1000:1000)")),
        "workdir" if v.starts_with('/') && !v.contains(['\n', ' ']) => ok(v),
        "workdir" => Err(bad(flag, v, "an absolute path in the container (/srv/app)")),
        "hostname" if v.len() <= 253 && v.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !l.starts_with('-')) => ok(v),
        "hostname" => Err(bad(flag, v, "a host name: letters, digits and hyphens, parts with dots")),
        "cpu-pin" if cpu_list(v) => ok(v),
        "cpu-pin" => Err(bad(flag, v, "the host's CPUs: 0-3,8")),
        "cpu-weight" => match v {
            "low" => ok("512"),
            "normal" => ok("1024"),
            "high" => ok("2048"),
            n if n.parse::<u32>().is_ok_and(|n| (2..=262144).contains(&n)) => ok(n),
            _ => Err(bad(flag, v, "low, normal, high, or a weight 2 to 262144 (normal 1024)")),
        },
        "memory-reserve" => size(flag, v).map(Some),
        "swap" if v == "none" => ok("-1"),
        "swap" => size(flag, v).map(Some),
        "pids-limit" if v == "none" => ok("-1"),
        "pids-limit" if v.parse::<u32>().is_ok_and(|n| n > 0) => ok(v),
        "pids-limit" => Err(bad(flag, v, "the most processes, a whole number from 1, or none")),
        "read-only" if v == "on" => Ok(Some(String::new())),
        "read-only" if v == "off" => Ok(None),
        "read-only" => Err(bad(flag, v, "on or off")),
        "log-driver" if ["k8s-file", "journald", "json-file", "passthrough", "none"].contains(&v) => ok(v),
        "log-driver" => Err(bad(flag, v, "k8s-file, journald, json-file, passthrough or none (podman's)")),
        "log-opt" if ["max-size", "path", "tag"].iter().any(|k| v.strip_prefix(k).is_some_and(|r| r.starts_with('=') && r.len() > 1)) => ok(v),
        "log-opt" => Err(bad(flag, v, "max-size=<size>, path=<file> or tag=<text> (podman's)")),
        "stop-signal" => {
            let s = v.to_uppercase();
            let s = if s.starts_with("SIG") { s } else { format!("SIG{s}") };
            if SIGNALS.contains(&s.as_str()) { ok(&s) } else { Err(bad(flag, v, "a signal: SIGTERM, SIGINT, SIGQUIT, SIGHUP, SIGUSR1, SIGUSR2, SIGPWR, SIGRTMIN+3")) }
        }
        "stop-timeout" => match fndn_prim::value::Duration::parse(v) {
            Ok(d) => ok(&d.as_secs().to_string()),
            Err(_) => Err(bad(flag, v, "a duration (30s, 1m; a bare number = seconds)")),
        },
        "dns" if v.parse::<std::net::IpAddr>().is_ok() || v == "none" => ok(v),
        "dns" => Err(bad(flag, v, "a name server's address (192.0.2.53, 2001:db8::53), or none")),
        "dns-search" if v == "." || v.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) => ok(v),
        "dns-search" => Err(bad(flag, v, "a domain (example.net), or . for none")),
        "device" => {
            // a device file of the host, [:<in the container>][:rwm]; or a CDI name vendor/class=name
            let path = |p: &str| p.starts_with("/dev/") && !p.contains("..");
            let parts: Vec<&str> = v.split(':').collect();
            let fine = match parts.as_slice() {
                [d] if d.contains('/') && d.contains('=') && !d.starts_with('/') => true,
                [d] => path(d),
                [d, c] => path(d) && (path(c) || c.chars().all(|x| "rwm".contains(x))),
                [d, c, m] => path(d) && path(c) && !m.is_empty() && m.chars().all(|x| "rwm".contains(x)),
                _ => false,
            };
            if fine { ok(v) } else { Err(bad(flag, v, "a device of the host, /dev/<file>[:/dev/<in the container>][:rwm], or a CDI device vendor/class=name (nvidia.com/gpu=0)")) }
        }
        "gpu" if v == "all" || v.parse::<u32>().is_ok() => ok(&format!("nvidia.com/gpu={v}")),
        "gpu" if v.contains('/') && v.contains('=') => ok(v),
        "gpu" => Err(bad(flag, v, "all, a GPU's index (0), or a CDI device (amd.com/gpu=0); the engine's host has its GPUs' CDI specification")),
        "cap-add" | "cap-drop" => cap(flag, v).map(Some),
        "security-opt" => {
            let (k, x) = v.split_once('=').unwrap_or((v, ""));
            match (k, x) {
                ("seccomp" | "apparmor", "unconfined") => Err(bad(flag, v, "an unconfined container is a privileged one by another name")),
                ("label", "disable") => Err(bad(flag, v, "SELinux's separation off is a privileged container by another name")),
                ("no-new-privileges", "" | "true" | "false") | ("seccomp" | "apparmor" | "mask" | "unmask" | "proc-opts", _) if !x.is_empty() || k == "no-new-privileges" => ok(v),
                ("label", x) if x.starts_with("type:") || x.starts_with("level:") || x.starts_with("user:") || x.starts_with("role:") => ok(v),
                _ => Err(bad(flag, v, "no-new-privileges, seccomp=<profile>, apparmor=<profile>, label=type:|level:|user:|role:…, mask=, unmask=, proc-opts=")),
            }
        }
        _ => Err(bad(flag, v, "not a setting of a container")),
    }
}

/// THE SETTINGS GIVEN, as podman's options in the order of its manual.
pub fn options(one_of: &dyn Fn(&str) -> Option<String>, many_of: &dyn Fn(&str) -> Vec<String>) -> Result<Vec<(String, String)>, u8> {
    let mut o = Vec::new();
    for (flag, opt) in ONE {
        let Some(v) = one_of(flag).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else { continue };
        if let Some(x) = one(flag, &v)? {
            o.push((if x.is_empty() { format!("{opt}=true") } else { opt.to_string() }, x));
        }
    }
    if o.iter().any(|(k, _)| k == "memory-swap") && one_of("memory").is_none_or(|m| m.trim().is_empty()) {
        return Err(bad("swap", &one_of("swap").unwrap_or_default(), "the swap is counted with the memory: give --memory too"));
    }
    for (flag, opt) in MANY {
        for v in many_of(flag).iter().map(|v| v.trim()).filter(|v| !v.is_empty()) {
            if let Some(x) = one(flag, v)? {
                o.push((opt.to_string(), x));
            }
        }
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: create container, run container
    #[test]
    fn a_containers_settings_are_podmans_options() {
        let ones = |k: &str| match k {
            "user" => Some("1000:1000".to_string()),
            "cpu-weight" => Some("high".into()),
            "read-only" => Some("on".into()),
            "swap" => Some("2GiB".into()),
            "memory" => Some("1GiB".into()),
            "stop-signal" => Some("int".into()),
            "stop-timeout" => Some("1m".into()),
            _ => None,
        };
        let many = |k: &str| match k {
            "dns" => vec!["192.0.2.53".to_string()],
            "cap-drop" => vec!["all".into()],
            "cap-add" => vec!["net_bind_service".into()],
            "gpu" => vec!["0".into()],
            _ => Vec::new(),
        };
        let o = options(&ones, &many).unwrap();
        for want in [("user", "1000:1000"), ("cpu-shares", "2048"), ("read-only=true", ""), ("stop-signal", "SIGINT"), ("stop-timeout", "60"), ("dns", "192.0.2.53"), ("cap-drop", "ALL"), ("cap-add", "NET_BIND_SERVICE"), ("device", "nvidia.com/gpu=0")] {
            assert!(o.contains(&(want.0.to_string(), want.1.to_string())), "{want:?}: {o:?}");
        }
        for (f, v) in [("cap-add", "all"), ("security-opt", "seccomp=unconfined"), ("security-opt", "label=disable"), ("device", "/etc/passwd"), ("dns", "ns1"), ("workdir", "srv"), ("pids-limit", "0"), ("log-driver", "syslog")] {
            assert!(one(f, v).is_err(), "{f} {v}");
        }
        assert!(options(&|k| (k == "swap").then(|| "1GiB".to_string()), &|_| Vec::new()).is_err(), "swap without memory");
    }
}
