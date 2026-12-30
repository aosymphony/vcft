//! WHAT A vcft COMMAND NEEDS — the access check's card (ao-clap
//! `command_spec::access`): one permission per operation, the same on the
//! CLI, REST and the GUI (architecture.md "Rights").
//!
//! | operations | permission |
//! |---|---|
//! | list, show, status, logs, top, stats, verify, probe, info, docs, config, check | read |
//! | list files, show file (what is inside a container: its configuration, its secrets) | operate |
//! | start, stop, restart, scale, kill, pause, unpause, exec, attach (the console), detect, scan | operate |
//! | create, run, update, rollback, delete, commit, revert, pull, build, tag, push, load, save, sign, prune, export, import, backup, restore, verify backup | change |
//! | add engine, remove engine, add platform, remove platform, import platforms (credentials move into the estate store), add registry, update registry, remove registry, add runtime, remove runtime, create image-rule, delete image-rule | configure |
//!
//! FOUR EYES (an approval by a second person, `--approval <id>`) are the
//! edition's: the enterprise edition registers its rule — the destructive
//! operations on a container labelled env=prod ([`crate::ext::FourEyes`]);
//! the community edition asks for none of its own.

use std::collections::BTreeMap;

use vcft_lib_core::surface;

use crate::ext::FourEyes;

/// The permission an operation (its verb-first path) needs.
pub fn permission(path: &[String]) -> &'static str {
    let verb = path.first().map(String::as_str).unwrap_or("");
    let object = path.get(1).map(String::as_str).unwrap_or("");
    match verb {
        "verify" if object == "backup" => "change",
        // what is inside a container is what a console in it shows
        "list" | "show" if matches!(object, "files" | "file") => "operate",
        "list" | "show" | "status" | "logs" | "top" | "stats" | "verify" | "probe" | "info" | "docs" | "config" | "check" | "help" | "" => "read",
        // a stopped stack loses its containers (they are removed, its volumes stay): a change, as before its rename
        "stop" if object == "stack" => "change",
        "start" | "stop" | "restart" | "scale" | "kill" | "pause" | "resume" | "exec" | "attach" | "detect" | "scan" | "watch" => "operate",
        "add" | "remove" if matches!(object, "engine" | "platform" | "registry" | "runtime") => "configure",
        "update" if object == "registry" => "configure",
        // a node's platform registry and its credentials move into the estate store: what add platform is
        "import" if object == "platforms" => "configure",
        "create" | "delete" if object == "image-rule" => "configure",
        _ => "change",
    }
}

/// The object's value in a call (its path, verb first): the flag of the
/// command's own object word (`--container`, `--pod`, `--engine` …) — and,
/// while the former form is accepted, `--target`, so that an old call is
/// judged as its new form is.
pub fn object_of(path: &[String], args: &[String]) -> Option<String> {
    let p = path.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(" ");
    let value = |k: &str| args.iter().enumerate().find_map(|(i, a)| if a == &format!("--{k}") { args.get(i + 1).cloned() } else { a.strip_prefix(&format!("--{k}=")).map(str::to_string) });
    vcft_lib_core::objects(&surface::FAMILY, &p).into_iter().chain(["target"]).find_map(value)
}

/// The card the access check reads for a call: `permission:` and
/// `four-eyes:` (the edition's rule decides the latter; `labels` reads a
/// container's labels from its engine).
pub fn card_with(verbs: &[String], args: &[String], labels: &dyn Fn(&str) -> Option<BTreeMap<String, String>>, four_eyes: Option<FourEyes>) -> Option<String> {
    // a released form, or the other syntax order: the rule sees the command
    let path = surface::verb_first(verbs).map(|(p, _, _)| p).unwrap_or_else(|| {
        let t = crate::tree();
        command_spec::syntax_order::canonical("vcft", verbs, &|p| command_spec::syntax_order::clap_node(&t, p)).unwrap_or_else(|_| verbs.to_vec())
    });
    let path: Vec<String> = path.into_iter().take(2).collect();
    let perm = permission(&path);
    let four = four_eyes.is_some_and(|f| f(&path, args, labels));
    Some(format!("permission: {perm}\nfour-eyes: {four}\n"))
}

/// Every command of the CLI spec says the permission it asks
/// (`permission:`): the specification declares what this table decides, so
/// the router, REST and the GUI name it before a call.
pub fn declare(top: &mut BTreeMap<String, command_spec::CommandNode>) {
    for (word, node) in top.iter_mut() {
        if node.subcommands.is_empty() {
            node.permission = Some(permission(std::slice::from_ref(word)).into());
        }
        for (object, sub) in node.subcommands.iter_mut() {
            sub.permission = Some(permission(&[word.clone(), object.clone()]).into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_specification_says_what_each_command_needs() {
        use clap::CommandFactory;
        let mut top = command_spec::clap_bridge::dump(&crate::Cli::command(), "vcft", "aoex-vcft", false).commands.subcommands;
        declare(&mut top);
        for (w, n) in &top {
            for (o, s) in &n.subcommands {
                assert!(s.permission.is_some(), "{w} {o}");
            }
        }
        let not_read: Vec<&str> = top["list"].subcommands.iter().filter(|(_, s)| s.permission.as_deref() != Some("read")).map(|(o, _)| o.as_str()).collect();
        assert_eq!(not_read, ["files"]);
    }

    // tests: attach container, exec container
    #[test]
    fn each_operation_needs_its_permission() {
        assert_eq!(permission(&v(&["list", "containers"])), "read");
        assert_eq!(permission(&v(&["logs", "container"])), "read");
        // a container's files hold its passwords and keys: as a console in it
        assert_eq!(permission(&v(&["list", "files"])), "operate");
        assert_eq!(permission(&v(&["show", "file"])), "operate");
        assert_eq!(permission(&v(&["exec", "container"])), "operate");
        assert_eq!(permission(&v(&["attach", "container"])), "operate");
        assert_eq!(permission(&v(&["start", "container"])), "operate");
        assert_eq!(permission(&v(&["exec", "container"])), "operate", "the console");
        assert_eq!(permission(&v(&["create", "container"])), "change");
        assert_eq!(permission(&v(&["update", "workload"])), "change");
        assert_eq!(permission(&v(&["rollback", "container"])), "change");
        assert_eq!(permission(&v(&["detect", "software"])), "operate");
        assert_eq!(permission(&v(&["pull", "image"])), "change");
        assert_eq!(permission(&v(&["revert", "snapshot"])), "change");
        assert_eq!(permission(&v(&["add", "engine"])), "configure");
        assert_eq!(permission(&v(&["remove", "engine"])), "configure");
        assert_eq!(permission(&v(&["add", "platform"])), "configure");
        assert_eq!(permission(&v(&["remove", "platform"])), "configure");
        // credentials move: as add platform, never the change an operator's role holds
        assert_eq!(permission(&v(&["import", "platforms"])), "configure");
        assert_eq!(permission(&v(&["import", "volume"])), "change");
        assert_eq!(permission(&v(&["add", "registry"])), "configure");
        assert_eq!(permission(&v(&["update", "registry"])), "configure");
        assert_eq!(permission(&v(&["add", "failover"])), "change");
        // a runtime class is the engine's configuration
        assert_eq!(permission(&v(&["add", "runtime"])), "configure");
        assert_eq!(permission(&v(&["remove", "runtime"])), "configure");
        assert_eq!(permission(&v(&["list", "runtimes"])), "read");
        assert_eq!(permission(&v(&["show", "runtime"])), "read");
        assert_eq!(permission(&v(&["create", "image-rule"])), "configure");
        assert_eq!(permission(&v(&["delete", "image-rule"])), "configure");
        assert_eq!(permission(&v(&["sign", "image"])), "change");
        assert_eq!(permission(&v(&["verify", "platform"])), "read");
    }

    #[test]
    fn four_eyes_are_the_editions_rule_and_the_other_order_is_the_command() {
        let none = |_: &str| None;
        let t = v(&["--target", "podman:///user/web"]);
        assert_eq!(card_with(&v(&["delete", "container"]), &t, &none, None).unwrap(), "permission: change\nfour-eyes: false\n");
        fn kill_only(p: &[String], _: &[String], _: &dyn Fn(&str) -> Option<BTreeMap<String, String>>) -> bool {
            p == ["kill", "container"]
        }
        assert_eq!(card_with(&v(&["container", "kill"]), &t, &none, Some(kill_only)).unwrap(), "permission: operate\nfour-eyes: true\n");
        assert_eq!(card_with(&v(&["image", "list"]), &t, &none, None).unwrap(), "permission: read\nfour-eyes: false\n");
        assert_eq!(card_with(&v(&["engine", "check"]), &t, &none, None).unwrap(), card_with(&v(&["verify", "engine"]), &t, &none, None).unwrap());
        assert_eq!(object_of(&v(&["kill", "container"]), &v(&["--container=x"])).as_deref(), Some("x"));
        assert_eq!(object_of(&v(&["kill", "container"]), &v(&["--container", "x"])).as_deref(), Some("x"));
        assert_eq!(object_of(&v(&["add", "failover"]), &v(&["--pod", "p"])).as_deref(), Some("p"));
        assert_eq!(object_of(&v(&["kill", "container"]), &v(&["--target", "old"])).as_deref(), Some("old"));
    }
}
