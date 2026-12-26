//! # The command table and the shared verbs of a VIFT family
//!
//! The surface of the family's command (`aoex <family>`) is DATA — the
//! module [`surface`]: every command with its help, its flags and the phase
//! of the build plan that delivers it. The binary builds its clap tree from
//! the table ([`command`]), so the table, the man pages, the CLI spec and
//! the atomic cards cannot drift apart.
//!
//! A command whose phase is not reached answers the catalogued message 1001
//! "not built yet (phase Pn)" and exits 2 ([`refuse_unbuilt`]) — it never
//! pretends to have done something.
//!
//! The verbs every VIFT family has, built here once: `info` (what the family
//! is and which of its commands are built), `docs` (its documents), `config`
//! (its settings and the values in force) and `check` (the self-test: the
//! message catalogue, the settings catalogue and the command table agree).
//!
//! The same engine stands in vift-lib-core, vvft-lib-core and vcft-lib-core;
//! the members build with vift-lib-core once ao-vift is published (the
//! suite's library, the `lib` plane).

pub mod providers;
pub mod surface;
#[cfg(test)]
mod prim_roots_diff;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use clap::{Arg, ArgAction, Command};
use serde_json::{json, Value};

// ── THE TABLE ──────────────────────────────────────────────────────────

/// How a flag takes its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// one value
    One,
    /// one value the command refuses to run without — a must (the object
    /// a command acts on); no default
    Must,
    /// one value with its default — what the command takes when the call
    /// gives none (create: --cpus 1, --memory 1GiB)
    Default(&'static str),
    /// the flag may be given more than once
    Many,
    /// a switch: present = true
    Switch,
}

/// One flag of a command. `value` is the parameter's NAME in the fleet
/// vocabulary (ao-ao/specs/params/params.yaml) — the clap value name.
pub struct Flag {
    pub long: &'static str,
    pub value: &'static str,
    pub takes: Takes,
    pub help: &'static str,
}

/// One command: a verb, or an object whose subcommands are the verbs.
pub struct Cmd {
    pub name: &'static str,
    pub about: &'static str,
    pub long: &'static str,
    /// the phase that builds it: 0 = built, 1..=5 = P1..P5 (a command with
    /// subcommands carries 0; its subcommands carry their own)
    pub phase: u8,
    pub flags: &'static [Flag],
    pub subs: &'static [Cmd],
}

/// A member of the suite (vift only).
pub struct Member {
    pub code: &'static str,
    pub title: &'static str,
    pub discipline: &'static str,
}

/// What the family is, and its catalogues (compiled in).
pub struct Family {
    pub code: &'static str,
    pub binary: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub long_about: &'static str,
    /// the classification as a phrase ("suite (vm and container)")
    pub class: &'static str,
    pub suite: Option<&'static str>,
    pub members: &'static [Member],
    pub community: &'static str,
    pub enterprise: &'static str,
    pub commands: &'static [Cmd],
    pub catalog: &'static str,
    pub settings: &'static str,
}

/// The phases of the build plan.
pub const PHASES: &[(&str, &str)] = &[
    ("P0", "the skeleton"),
    ("P1", "the first live slice"),
    ("P2", "the open breadth"),
    ("P3", "the commercial breadth"),
    ("P4", "the integration"),
    ("P5", "the GUI depth"),
];

/// The flag every built verb takes.
pub const OUTPUT: Flag = Flag { long: "output", value: "OUTPUT", takes: Takes::One, help: "text for a person, json for a program" };

/// THE DRY RUN (ao-ao docs/md/dry-run.md): the fleet's switch form —
/// `--dry-run`, `--dry-run true|false` — taken by every command that
/// changes something and implements its own preview.
pub const DRY_RUN: Flag = Flag { long: "dry-run", value: "DRY_RUN", takes: Takes::Switch, help: "true = change nothing: say what would be done (the engine's calls, the state now); false (default) = do it" };

/// The message numbers this engine emits (each family's catalogue carries them).
pub const MSG_NOT_BUILT: u16 = 1001;
pub const MSG_INFO: u16 = 1002;
pub const MSG_DOCS: u16 = 1003;
pub const MSG_NO_DOC: u16 = 1004;
pub const MSG_NO_DOCS_DIR: u16 = 1005;
pub const MSG_CONFIG: u16 = 1006;
pub const MSG_CHECK_OK: u16 = 1007;
pub const MSG_CHECK_FINDING: u16 = 1008;

fn arg_of(f: &Flag) -> Arg {
    let mut a = Arg::new(f.long).long(f.long).help(f.help);
    // A FILESYSTEM PATH held as text (surface::PATH_VALUED): typed `path` in
    // the spec and judged by the router's PATH VALUES rule (P-parameters row 4)
    if surface::is_path_valued(f) {
        a = a.value_hint(clap::ValueHint::AnyPath);
    }
    match f.takes {
        Takes::Switch if f.long == "dry-run" => a
            .value_name(f.value)
            .num_args(0..=1)
            .require_equals(false)
            .default_missing_value("true")
            .default_value("false")
            .value_parser(clap::value_parser!(bool)),
        // A BOOLEAN IS WRITTEN WITH ITS VALUE (`--force true`, `--force false`):
        // false where the call does not name it
        Takes::Switch => a.value_name(f.value).num_args(1).default_value("false").value_parser(clap::value_parser!(bool)),
        Takes::Many => a.value_name(f.value).action(ArgAction::Append),
        Takes::One if f.long == "output" => a.value_name(f.value).value_parser(["text", "json"]).default_value("text"),
        Takes::One => a.value_name(f.value),
        Takes::Must => a.value_name(f.value).required(true),
        Takes::Default(d) => a.value_name(f.value).default_value(d),
    }
}

fn command_of(c: &Cmd) -> Command {
    let mut cmd = Command::new(c.name).about(c.about);
    if !c.long.is_empty() {
        cmd = cmd.long_about(format!("{}.\n\n{}", c.about, c.long));
    }
    // A COMMAND OF SEVERAL OBJECTS (a container, a pod or a stack): one of
    // them, a must where any is — judged by the command ([`either_must`]):
    // an empty value is none (a card passes every flag)
    let either = c.flags.iter().filter(|f| surface::is_object(f)).count() > 1;
    for f in c.flags {
        let a = arg_of(f);
        cmd = cmd.arg(if either && surface::is_object(f) { a.required(false) } else { a });
    }
    if !c.subs.is_empty() {
        cmd = cmd.subcommand_required(true).arg_required_else_help(true);
        for s in c.subs {
            cmd = cmd.subcommand(command_of(s));
        }
    }
    cmd
}

/// The family's clap tree, built from the table.
pub fn command(f: &Family) -> Command {
    let mut cmd = Command::new(f.binary)
        .bin_name(format!("aoex {}", f.code))
        .version(env!("CARGO_PKG_VERSION"))
        .about(f.about)
        .long_about(f.long_about)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .after_help(format!("Also:\n  serve    The REST API of {c} (`aoex {c} serve --help`)", c = f.code));
    for c in f.commands {
        cmd = cmd.subcommand(command_of(c));
    }
    cmd
}

/// Every runnable command of the table: (path, command).
pub fn leaves(f: &Family) -> Vec<(String, &'static Cmd)> {
    fn walk(prefix: &str, cs: &'static [Cmd], out: &mut Vec<(String, &'static Cmd)>) {
        for c in cs {
            let path = if prefix.is_empty() { c.name.to_string() } else { format!("{prefix} {}", c.name) };
            if c.subs.is_empty() {
                out.push((path, c));
            } else {
                walk(&path, c.subs, out);
            }
        }
    }
    let mut out = Vec::new();
    walk("", f.commands, &mut out);
    out
}

/// The object flags of a command (its path, verb first): the one flag that
/// names what it acts on, or those of a command of several objects
/// (`add failover`: --container, --pod, --stack).
pub fn objects(f: &Family, path: &str) -> Vec<&'static str> {
    leaves(f).into_iter().find(|(p, _)| p == path).map(|(_, c)| c.flags.iter().filter(|x| surface::is_object(x)).map(|x| x.long).collect()).unwrap_or_default()
}

/// A command of several objects: whether one of them is a must.
pub fn either_must(f: &Family, path: &str) -> bool {
    leaves(f).into_iter().find(|(p, _)| p == path).is_some_and(|(_, c)| c.flags.iter().filter(|x| surface::is_object(x)).count() > 1 && c.flags.iter().any(|x| surface::is_object(x) && x.takes == Takes::Must))
}

/// The command a call names, when it is not built yet: the leaf whose path
/// the call's leading words are.
pub fn unbuilt<S: AsRef<str>>(f: &Family, argv: &[S]) -> Option<(String, &'static Cmd)> {
    let words: Vec<&str> = argv.iter().map(|a| a.as_ref()).take_while(|a| !a.starts_with('-')).collect();
    leaves(f).into_iter().filter(|(_, c)| c.phase > 0).find(|(p, _)| {
        let n = p.split(' ').count();
        words.len() >= n && words[..n].join(" ") == *p
    })
}

/// The phase as `P1 (the first live slice)`.
pub fn phase_name(phase: u8) -> (&'static str, &'static str) {
    PHASES.get(phase as usize).copied().unwrap_or(("P?", "a later phase"))
}

// ── MESSAGES ───────────────────────────────────────────────────────────

static HANDLER: Mutex<Option<msgh_lib::Handler>> = Mutex::new(None);

/// The command a message names: the leading words of the call.
fn command_words() -> String {
    std::env::args().skip(1).take_while(|a| !a.starts_with('-')).take(3).collect::<Vec<_>>().join(" ")
}

/// Emit message `number` of the family's catalogue (msgh: stderr and the
/// family's message file).
pub fn msg(f: &Family, number: u16, params: &[(&str, &str)]) {
    let mut g = HANDLER.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let h = msgh_lib::Handler::from_env(f.code)
            .unwrap_or_else(|_| msgh_lib::Handler::with_sinks(f.code, vec![Box::new(msgh_lib::StderrSink)]));
        let mut h = h.with_command(&command_words());
        if let Ok(cat) = msgh_lib::Catalog::from_yaml(f.catalog) {
            h = h.with_catalog(cat);
        }
        *g = Some(h);
    }
    if let Some(h) = g.as_mut() {
        if h.emitc(number, params).is_ok() {
            return;
        }
    }
    let text = params.iter().map(|(_, v)| v.to_string()).collect::<Vec<_>>().join(" ");
    eprintln!("[{}] #{number} {text}", f.code);
}

/// A command that is not built yet: message 1001, exit 2 — nothing was done.
pub fn refuse_unbuilt(f: &Family, path: &str, c: &Cmd) -> ! {
    let (p, name) = phase_name(c.phase);
    let command = format!("aoex {} {path}", f.code);
    msg(f, MSG_NOT_BUILT, &[("command", &command), ("phase", p), ("phase_name", name), ("about", c.about)]);
    std::process::exit(2)
}

// ── OUTPUT ─────────────────────────────────────────────────────────────

/// Print the answer: the JSON value, or the text.
pub fn report(output: &str, v: &Value, text: &str) {
    if output == "json" {
        println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    } else if !text.is_empty() {
        println!("{text}");
    }
}

// ── info ───────────────────────────────────────────────────────────────

/// What the family is, the release the binary was built from (`release`,
/// command_spec::release), and which of its commands are built.
pub fn info(f: &Family, release: &str, output: &str) {
    let all = leaves(f);
    let built = all.iter().filter(|(_, c)| c.phase == 0).count();
    let rows: Vec<Value> = all
        .iter()
        .map(|(p, c)| json!({ "command": p, "phase": phase_name(c.phase).0, "built": c.phase == 0, "about": c.about }))
        .collect();
    let width = all.iter().map(|(p, _)| p.len()).max().unwrap_or(8);
    let mut text = format!("{} — {}\nrelease {release}\n{}\n", f.code, f.title, f.class);
    if let Some(s) = f.suite {
        text.push_str(&format!("member of the suite {s}\n"));
    }
    if !f.members.is_empty() {
        let m: Vec<String> = f.members.iter().map(|m| format!("{} ({})", m.code, m.title)).collect();
        text.push_str(&format!("members: {}\n", m.join(", ")));
    }
    text.push_str(&format!("open source: {}\nclosed source: {}\n\n", f.community, f.enterprise));
    text.push_str(&format!("{built} of {} command(s) built; the others answer \"not built yet\" with their phase\n", all.len()));
    for (p, c) in &all {
        let state = if c.phase == 0 { "built".to_string() } else { phase_name(c.phase).0.to_string() };
        text.push_str(&format!("  {p:<width$}  {state:<5}  {}\n", c.about));
    }
    msg(f, MSG_INFO, &[("family", f.code), ("title", f.title), ("built", &built.to_string()), ("total", &all.len().to_string())]);
    let v = json!({
        "family": f.code,
        "title": f.title,
        "binary": f.binary,
        "version": release,
        "class": f.class,
        "suite": f.suite,
        "members": f.members.iter().map(|m| json!({ "family": m.code, "title": m.title, "discipline": m.discipline })).collect::<Vec<_>>(),
        "editions": { "community": f.community, "enterprise": f.enterprise },
        "built": built,
        "commands": rows,
    });
    report(output, &v, text.trim_end());
}

// ── docs ───────────────────────────────────────────────────────────────

/// Where the family's documents are: the installation, else the checkout
/// the binary was built from.
pub fn docs_dirs(f: &Family) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(h) = fndn_prim::place::home_given(&|k| std::env::var(k).ok()) {
        out.push(h.join(f.code).join("docs").join("md"));
    }
    out.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/md"));
    out
}

fn title_of(text: &str) -> String {
    text.lines().find_map(|l| l.strip_prefix("# ")).unwrap_or("").trim().to_string()
}

/// The family's documents, or one of them (`--name`). Exit 1 when it is not found.
pub fn docs(f: &Family, name: Option<&str>, output: &str) -> bool {
    let dirs = docs_dirs(f);
    let Some(dir) = dirs.iter().find(|d| d.is_dir()) else {
        let looked = dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ");
        msg(f, MSG_NO_DOCS_DIR, &[("family", f.code), ("dirs", &looked)]);
        return false;
    };
    let dir_s = dir.display().to_string();
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        let p = dir.join(format!("{}.md", n.trim_end_matches(".md")));
        let Ok(text) = std::fs::read_to_string(&p) else {
            msg(f, MSG_NO_DOC, &[("name", n), ("dir", &dir_s)]);
            return false;
        };
        report(output, &json!({ "name": n, "path": p.display().to_string(), "title": title_of(&text), "text": text }), &text);
        return true;
    }
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "md")).collect())
        .unwrap_or_default();
    names.sort();
    let rows: Vec<(String, String)> = names
        .iter()
        .map(|p| (p.file_stem().unwrap_or_default().to_string_lossy().to_string(), title_of(&std::fs::read_to_string(p).unwrap_or_default())))
        .collect();
    let width = rows.iter().map(|(n, _)| n.len()).max().unwrap_or(8);
    let text = rows.iter().map(|(n, t)| format!("{n:<width$}  {t}")).collect::<Vec<_>>().join("\n");
    msg(f, MSG_DOCS, &[("count", &rows.len().to_string()), ("dir", &dir_s)]);
    report(output, &json!({ "dir": dir_s, "documents": rows.iter().map(|(n, t)| json!({ "name": n, "title": t })).collect::<Vec<_>>() }), &text);
    true
}

// ── config ─────────────────────────────────────────────────────────────

/// The value in force of one setting: the process environment, else its
/// environment file under $AO_HOME, else its default. A renamed variable
/// (the catalogue's `env_legacy`) is read under its former name after both
/// until its release, with a warning (`fndn_prim::envname::lookup_renamed`;
/// `aoex cfgs migrate envs` renames it in a node's file).
fn value_in_force(s: &serde_yaml::Value) -> (String, &'static str) {
    let get = |k: &str| s.get(k).and_then(serde_yaml::Value::as_str).unwrap_or("").to_string();
    let env = get("env");
    let file = get("file");
    let text = match (file.is_empty() || env.is_empty(), fndn_prim::place::home_given(&|k| std::env::var(k).ok())) {
        (false, Some(h)) => std::fs::read_to_string(h.join(&file)).unwrap_or_default(),
        _ => String::new(),
    };
    let in_file = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(&format!("{k}=")).map(|v| v.trim_matches('"').to_string()));
    let from = std::cell::Cell::new("file");
    let one = |k: &str| match std::env::var(k).ok() {
        Some(v) => {
            from.set("environment");
            Some(v)
        }
        None => in_file(k),
    };
    let former = s.get("env_legacy").and_then(|l| Some((l.get("name")?.as_str()?.to_string(), l.get("until")?.as_str()?.to_string())));
    let found = match (&former, env.is_empty()) {
        (_, true) => None,
        (Some((name, until)), false) => fndn_prim::envname::lookup_renamed(one, &env, name, until),
        (None, false) => one(&env),
    };
    if let Some(v) = found {
        return (v, from.get());
    }
    let d = s.get("default").map(|d| match d {
        serde_yaml::Value::String(x) => x.clone(),
        other => serde_yaml::to_string(other).unwrap_or_default().trim().to_string(),
    });
    (d.unwrap_or_default(), "default")
}

/// The family's settings (its catalogue specs/configs/settings.yaml) and
/// the value each has here.
pub fn config(f: &Family, output: &str) -> bool {
    let doc: serde_yaml::Value = match serde_yaml::from_str(f.settings) {
        Ok(d) => d,
        Err(e) => {
            msg(f, MSG_CHECK_FINDING, &[("finding", &format!("the settings catalogue does not parse: {e}"))]);
            return false;
        }
    };
    let settings = doc.get("settings").and_then(serde_yaml::Value::as_sequence).cloned().unwrap_or_default();
    let mut rows = Vec::new();
    let mut text = String::new();
    for s in &settings {
        let key = s.get("key").and_then(serde_yaml::Value::as_str).unwrap_or("?");
        let (value, from) = value_in_force(s);
        let help = s.get("help").and_then(serde_yaml::Value::as_str).unwrap_or("");
        let first = help.split(". ").next().unwrap_or("").trim_end_matches('.');
        text.push_str(&format!("{key} = {value:?}  ({from})\n  {first}\n"));
        rows.push(json!({ "key": key, "value": value, "from": from, "env": s.get("env").and_then(serde_yaml::Value::as_str), "help": help }));
    }
    msg(f, MSG_CONFIG, &[("count", &rows.len().to_string()), ("family", f.code)]);
    report(output, &json!({ "family": f.code, "settings": rows }), text.trim_end());
    true
}

/// The value in force of the setting `key` of the family's catalogue: the
/// process environment, else its environment file under $AO_HOME, else its
/// default (`None`: no such setting).
pub fn setting(f: &Family, key: &str) -> Option<String> {
    let doc: serde_yaml::Value = serde_yaml::from_str(f.settings).ok()?;
    let s = doc.get("settings")?.as_sequence()?.iter().find(|s| s.get("key").and_then(serde_yaml::Value::as_str) == Some(key))?.clone();
    Some(value_in_force(&s).0)
}

/// $AO_HOME (default /appl/ao).
pub fn ao_home_dir() -> PathBuf {
    fndn_prim::place::ao_home(&|k| std::env::var(k).ok())
}

// ── check ──────────────────────────────────────────────────────────────

/// The messages every VIFT family catalogue carries: the engine's and the
/// fleet's shared blocks (policy 8001–8004, user exits 8110–8113, dry run
/// 8120–8122).
pub const REQUIRED_MESSAGES: &[u16] = &[1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 8001, 8002, 8003, 8004, 8110, 8111, 8112, 8113, 8120, 8121, 8122];

/// The findings of the self-test (empty = the catalogues and the table agree).
pub fn findings(f: &Family, tree: &Command) -> Vec<String> {
    let mut out = Vec::new();
    match msgh_lib::Catalog::from_yaml(f.catalog) {
        Ok(cat) => {
            for n in REQUIRED_MESSAGES {
                if !cat.messages.contains_key(n) {
                    out.push(format!("the message catalogue lacks message {n}"));
                }
            }
        }
        Err(e) => out.push(format!("the message catalogue does not parse: {e}")),
    }
    match serde_yaml::from_str::<serde_yaml::Value>(f.settings) {
        Ok(doc) => {
            if doc.get("family").and_then(serde_yaml::Value::as_str) != Some(f.code) {
                out.push(format!("the settings catalogue is not the family {}'s", f.code));
            }
            for s in doc.get("settings").and_then(serde_yaml::Value::as_sequence).cloned().unwrap_or_default() {
                let key = s.get("key").and_then(serde_yaml::Value::as_str).unwrap_or("");
                if !key.starts_with(&format!("{}.", f.code)) {
                    out.push(format!("the setting {key:?} is not named after the family"));
                }
                if s.get("group").and_then(serde_yaml::Value::as_str).unwrap_or("").is_empty() {
                    out.push(format!("the setting {key} names no group"));
                }
            }
        }
        Err(e) => out.push(format!("the settings catalogue does not parse: {e}")),
    }
    // the clap tree is the table: every visible leaf has a row, every row a leaf
    fn tree_leaves(prefix: &str, c: &Command, out: &mut Vec<String>) {
        for s in c.get_subcommands().filter(|s| !s.is_hide_set() && s.get_name() != "help") {
            let p = if prefix.is_empty() { s.get_name().to_string() } else { format!("{prefix} {}", s.get_name()) };
            if s.get_subcommands().next().is_none() {
                out.push(p);
            } else {
                tree_leaves(&p, s, out);
            }
        }
    }
    let mut tl = Vec::new();
    tree_leaves("", tree, &mut tl);
    let table: Vec<String> = leaves(f).into_iter().map(|(p, _)| p).collect();
    for p in &tl {
        if !table.contains(p) && !matches!(p.as_str(), "get policy" | "set policy") {
            out.push(format!("the command {p} has no row in the command table"));
        }
    }
    for p in &table {
        if !tl.contains(p) {
            out.push(format!("the command table names {p}, which the command does not have"));
        }
    }
    for (p, c) in leaves(f) {
        if c.phase as usize >= PHASES.len() {
            out.push(format!("the command {p} names phase {}, which the plan does not have", c.phase));
        }
        if c.about.is_empty() {
            out.push(format!("the command {p} has no help"));
        }
    }
    out
}

/// `check`: the self-test. Exit 1 on a finding.
pub fn check(f: &Family, tree: &Command, output: &str) -> bool {
    let (ok, v, text) = check_said(f, tree);
    report(output, &v, &text);
    ok
}

/// The self-test said (its messages), its answer and its text — for a
/// `check` that adds its own findings to the answer.
pub fn check_said(f: &Family, tree: &Command) -> (bool, Value, String) {
    let found = findings(f, tree);
    let commands = leaves(f).len();
    let messages = msgh_lib::Catalog::from_yaml(f.catalog).map(|c| c.messages.len()).unwrap_or(0);
    let settings = serde_yaml::from_str::<serde_yaml::Value>(f.settings)
        .ok()
        .and_then(|d| d.get("settings").and_then(serde_yaml::Value::as_sequence).map(Vec::len))
        .unwrap_or(0);
    for x in &found {
        msg(f, MSG_CHECK_FINDING, &[("finding", x)]);
    }
    if found.is_empty() {
        msg(f, MSG_CHECK_OK, &[("family", f.code), ("commands", &commands.to_string()), ("messages", &messages.to_string()), ("settings", &settings.to_string())]);
    }
    let text = if found.is_empty() { "ok".to_string() } else { found.join("\n") };
    (found.is_empty(), json!({ "ok": found.is_empty(), "findings": found, "commands": commands, "messages": messages, "settings": settings }), text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use surface::FAMILY;

    #[test]
    fn the_tree_is_consistent() {
        command(&FAMILY).debug_assert();
    }

    // tests: check
    #[test]
    fn the_catalogues_and_the_table_agree() {
        assert_eq!(findings(&FAMILY, &command(&FAMILY)), Vec::<String>::new());
    }

    #[test]
    fn config_takes_a_settings_value_from_the_environment_then_its_default() {
        let s: serde_yaml::Value = serde_yaml::from_str("key: x.y\nenv: AO_VCFT_CORE_TEST_SETTING\ndefault: fallback\n").unwrap();
        assert_eq!(value_in_force(&s), ("fallback".to_string(), "default"));
        std::env::set_var("AO_VCFT_CORE_TEST_SETTING", "from-env");
        assert_eq!(value_in_force(&s), ("from-env".to_string(), "environment"));
        std::env::remove_var("AO_VCFT_CORE_TEST_SETTING");
        let n: serde_yaml::Value = serde_yaml::from_str("key: x.n\ndefault: 30\n").unwrap();
        assert_eq!(value_in_force(&n).0, "30", "a number reads as its text");
        // every setting of the family has a key, and one that is not there is none
        let doc: serde_yaml::Value = serde_yaml::from_str(FAMILY.settings).unwrap();
        let all = doc["settings"].as_sequence().unwrap();
        assert!(!all.is_empty() && all.iter().all(|s| s["key"].as_str().is_some_and(|k| k.starts_with(FAMILY.code))));
        assert!(setting(&FAMILY, all[0]["key"].as_str().unwrap()).is_some());
        assert_eq!(setting(&FAMILY, "no.such.setting"), None);
    }

    #[test]
    fn docs_are_the_markdown_documents_named_by_their_title() {
        assert_eq!(title_of("---\nkind: reference\n---\n\n# The commands\n\ntext\n"), "The commands");
        assert_eq!(title_of("no heading"), "");
        let dirs = docs_dirs(&FAMILY);
        let checkout = dirs.last().expect("the checkout's docs/md");
        assert!(checkout.ends_with("docs/md"));
        assert!(checkout.join("commands.md").is_file(), "the family's commands document is in {}", checkout.display());
    }

    #[test]
    fn an_unbuilt_command_is_found_by_its_words() {
        // a planned command, when the table has one, is found with its flags behind it
        if let Some((path, c)) = leaves(&FAMILY).into_iter().find(|(_, c)| c.phase > 0) {
            let mut argv: Vec<String> = path.split(' ').map(String::from).collect();
            argv.push("--output".into());
            let (p, found) = unbuilt(&FAMILY, &argv).expect("found");
            assert_eq!((p.as_str(), found.phase), (path.as_str(), c.phase));
        }
        assert!(unbuilt(&FAMILY, &["info"]).is_none(), "info is built");
        assert!(unbuilt(&FAMILY, &["--help"]).is_none());
    }

    #[test]
    fn every_number_the_engine_emits_is_catalogued() {
        let cat = msgh_lib::Catalog::from_yaml(FAMILY.catalog).expect("the catalogue parses");
        for n in [MSG_NOT_BUILT, MSG_INFO, MSG_DOCS, MSG_NO_DOC, MSG_NO_DOCS_DIR, MSG_CONFIG, MSG_CHECK_OK, MSG_CHECK_FINDING] {
            assert!(cat.messages.contains_key(&n), "{n}");
        }
    }

    #[test]
    fn every_flag_names_a_parameter_in_upper_case() {
        fn walk(cs: &[Cmd]) {
            for c in cs {
                for f in c.flags {
                    if f.takes != Takes::Switch {
                        assert!(f.value.chars().all(|x| x.is_ascii_uppercase() || x == '_'), "{} --{}", c.name, f.long);
                    }
                }
                walk(c.subs);
            }
        }
        walk(FAMILY.commands);
    }
}
