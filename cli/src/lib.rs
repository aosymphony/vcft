//! # aoex-vcft — container management (the open CLI, a library and its binary)
//!
//! The command of the family vcft, a member of the suite vift: OCI containers
//! and pods, system containers, sandboxed and HPC containers, Wasm modules,
//! images and registries.
//! Its surface is the table in `vcft-lib-core` (`surface.rs`): every command
//! with its help, flags and the phase that builds it — VERB FIRST (`aoex vcft
//! start container`); the other order (`container start`) is the same
//! command (the two syntax orders, normalized before the parser); a released
//! form whose words changed (`engine check`) is read for one version, with
//! VCFT1010W naming the new form.
//!
//! - built on the Podman provider (`vcft-podman`): the containers (list,
//!   show, status, create, run, start, stop, restart, kill, pause, unpause,
//!   delete, logs, exec, attach, top, stats, update, commit), the images
//!   (list, show, the base-image catalogue, pull verified by its digest,
//!   create from five sources, build, tag, push, delete, load, save, prune),
//!   the snapshots (commit; checkpoint on a rootful engine), the volumes,
//!   networks and pods, the engines (list, show, add, remove, verify,
//!   probe, stats) and vcft's events; `info`, `docs`, `config`, `check`;
//!   `set | get policy` (ao-clap) and `serve` (the family's REST API);
//! - every other command answers "not built yet (phase Pn)" (VCFT1001E) and
//!   exits 2 — nothing is done; an engine whose provider has no client yet
//!   answers VCFT1015E, exit 2.
//!
//! Every operation needs its permission (`rights`); every change and every
//! console session is recorded in vcft's events (`events`).
//!
//! THE OPEN CLI AND ITS SOCKET (open/closed split, ao-ao docs/md/
//! open-closed-split-layout.md §3a): this library is the command; the open
//! binary runs it with nothing registered ([`ext::Ext::default`]); the
//! enterprise edition's superset binary (cl/vcft) registers the four eyes on
//! prod.

mod container;
mod convert;
mod correlated;
mod checks;
mod classes;
mod compose;
mod engines;
mod estate;
mod estate_ops;
mod events;
pub mod failover;
pub mod ext;
mod image;
mod inventory;
mod docker_move;
mod moving;
mod kube;
mod msgs;
pub mod ops;
mod out;
mod placement;
pub mod history;
pub mod pools;
mod platform;
mod engine_events;
mod engine_lists;
mod registries;
mod registry;
mod runtimes;
mod session;
mod settings;
pub mod rights;
pub mod backup;
pub mod scan;
mod snapshot;
mod system_snapshots;
mod software;
mod nomad;
mod stack;
mod swarm;
mod types;
mod update;

use std::path::Path;
use std::process::ExitCode;

use clap::{Arg, ArgMatches, Command};
use vcft_lib_core::{self as core, surface::FAMILY};

/// THE PARSER over the table: the clap tree is built from the command
/// table, so the shared parser (policy, empty values, the access gate)
/// takes it like any derived one.
struct Cli(ArgMatches);

pub(crate) fn tree() -> Command {
    core::command(&FAMILY)
        .subcommand(Command::new("gen-man").hide(true).about("Write the man pages").arg(Arg::new("out").long("out").default_value("cli/man")))
        .subcommand(Command::new("gen-specs-cli").hide(true).about("Write the CLI surface spec").arg(Arg::new("out").long("out").default_value("specs/run/cli/cli.yaml")))
}

impl clap::CommandFactory for Cli {
    fn command() -> Command {
        tree()
    }
    fn command_for_update() -> Command {
        tree()
    }
}

impl clap::FromArgMatches for Cli {
    fn from_arg_matches(m: &ArgMatches) -> Result<Self, clap::Error> {
        Ok(Cli(m.clone()))
    }
    fn update_from_arg_matches(&mut self, m: &ArgMatches) -> Result<(), clap::Error> {
        self.0 = m.clone();
        Ok(())
    }
}

impl clap::Parser for Cli {}

/// THE FAMILY'S REST API (`aoex vcft serve [--listen ADDR]`, ao-ao
/// docs/md/rest-api.md): the activities of the command spec over HTTP.
fn rest_family() -> command_spec::router::Family {
    command_spec::router::Family {
        name: "vcft",
        env_prefix: "VCFT",
        share_dir: "ao-vcft",
        spec_path: "specs/run/cli/cli.yaml",
        routable_verbs: &[],
        workflow_verbs: &[],
        mode_defaults: &[],
        compiled_verbs: &[],
        restart_verbs: &[],
        idempotent_verbs: &[],
        surface: &[],
        source_wf_dir: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../specs/run/wf")),
        inline_flag: None,
    }
}

/// Is this process a wlen job running a call again (the hint was said once)?
fn inside_wlen() -> bool {
    ["WLEN_JOB_ID", "WLEN_FAST"].iter().any(|k| std::env::var(k).is_ok_and(|v| !v.trim().is_empty()))
}

/// A container's labels for the access check's four eyes (read from its engine).
fn labels_of(target: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let reg = registry::load().ok()?;
    if vcft_kube::is(target) {
        return kube::labels_of(target);
    }
    if vcft_docker::swarm::is(target) {
        return swarm::labels_of(target);
    }
    if vcft_nomad::is(target) {
        return nomad::labels_of(target);
    }
    let on = ops::resolve_quiet(&reg, target)?;
    on.engine.container(&on.name).ok().map(|d| d.labels)
}

/// THE READS whose verb is no read (the dry-run registry's `class: read`
/// records of vcft, ao-ao specs/catalogs/dry-run.yaml): under the dry
/// run's latch they run — never reported as not run.
const READS: &[&str] = &["config", "docs", "logs container", "show scan", "stats container", "stats engine", "top container"];

/// THE COMMAND, with what an edition registers (`ext`).
pub fn main_with(ext: ext::Ext) -> ExitCode {
    // the reads whose verb is no read run under the dry run's latch (READS)
    command_spec::dry_run::declare_reads(READS);
    ext::register(ext);
    // a reader that went away (`| head`) ends the command quietly, as a
    // shell tool does
    // SAFETY: restoring a signal's default disposition
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some(command_spec::rest::SERVE_VERB) {
        return match command_spec::rest::server::serve_main(&rest_family(), &argv[1..], command_spec::rest::server::Options::default()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        };
    }
    // A RELEASED FORM RENAMED runs as its new form, said once
    if let Some((new, old, now)) = core::surface::verb_first(&argv) {
        if !inside_wlen() {
            core::msg(&FAMILY, msgs::RENAMED, &[("old", &old), ("new", &now)]);
        }
        argv = new;
    }
    // TWO SYNTAX ORDERS (ao-clap command_spec::syntax_order): a call typed in
    // the other order (`container start`, `image list`) is the command
    // (`start container`, `list images`) — normalized with the process's own
    // arguments before the access check reads them
    {
        let t = tree();
        if let Ok(a) = command_spec::syntax_order::normalize_or_exit("vcft", &argv, &|p| command_spec::syntax_order::clap_node(&t, p)) {
            argv = a;
        }
    }
    // A COMMAND NOT BUILT YET says so before anything else (no workload
    // hand-over for a call that does nothing); its --help still shows it
    if !argv.iter().any(|a| a == "-h" || a == "--help") {
        if let Some((path, c)) = core::unbuilt(&FAMILY, &argv) {
            core::refuse_unbuilt(&FAMILY, &path, c);
        }
    }
    // THE COMMAND LINE IS CHECKED with what each operation needs (its
    // permission, four eyes for a destructive one on env=prod) — before the
    // shared parser, whose own check then has nothing left to do
    let card = |verbs: &[String], args: &[String]| rights::card_with(verbs, args, &labels_of, ext.four_eyes);
    // the command as vcft's own parser reads it: its clap tree (ao-clap
    // `access::gate_shaped`), never the installed spec or none
    let shape_tree = tree();
    if command_spec::access::gate_shaped("vcft", &card, &command_spec::command_path::ClapShape(&shape_tree)) {
        let keep = command_spec::access::strip_mask(&argv);
        argv = argv.into_iter().zip(keep).filter(|(_, k)| *k).map(|(a, _)| a).collect();
    }
    let _ = ARGV.set(argv.clone());
    let cli = command_spec::clap_bridge::parse_nested_help_from::<Cli, _, _>(argv);
    match run(&cli.0) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}

/// The call's own words (normalized, the access check's flag off) — what a
/// peer node is handed when the target is that node's.
static ARGV: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// A COMMAND ABOUT ANOTHER NODE'S PLATFORM is handed to that node
/// (estate.rs): `Some(exit code)` when it was, or was refused; `None` = it
/// runs here.
fn elsewhere(ctx: &ops::Ctx, path: &str, target: Option<&String>) -> Option<Result<(), u8>> {
    let t = target.map(|t| t.trim()).filter(|t| !t.is_empty())?;
    if matches!(path, "add platform" | "remove platform" | "add engine" | "remove engine" | "list events" | "import platforms" | "list platforms" | "list engines") {
        return None;
    }
    let reg = registry::load().ok()?;
    let node = estate::elsewhere(&reg, t)?;
    if !estate::forwardable(path) {
        ops::say(msgs::ELSEWHERE, &[("target", t), ("node", &node), ("reason", "this command reads or writes files of the node it runs on, or opens a terminal here")]);
        return Some(Err(2));
    }
    let argv = ARGV.get().cloned().unwrap_or_default();
    Some(match estate::forward(&node, &argv) {
        Ok(a) => {
            print!("{}", a.stdout);
            eprint!("{}", a.stderr);
            if a.code == 0 {
                Ok(())
            } else {
                Err(u8::try_from(a.code).unwrap_or(1))
            }
        }
        Err(e) => {
            ops::say(msgs::NODE_NOT_REACHED, &[("node", &node), ("reason", &e)]);
            if ctx.json() {
                ctx.report(&serde_json::json!({ "ok": false, "target": t, "node": node, "reason": e }), "");
            }
            Err(1)
        }
    })
}

fn output(m: &ArgMatches) -> String {
    m.try_get_one::<String>("output").ok().flatten().cloned().unwrap_or_else(|| "text".into())
}

/// The path of the subcommands a call chose (`start container`).
fn chosen(m: &ArgMatches) -> (String, &ArgMatches) {
    let mut path = Vec::new();
    let mut cur = m;
    while let Some((name, sub)) = cur.subcommand() {
        path.push(name.to_string());
        cur = sub;
    }
    (path.join(" "), cur)
}

fn one<'a>(m: &'a ArgMatches, k: &str) -> Option<&'a String> {
    m.try_get_one::<String>(k).ok().flatten()
}

fn many(m: &ArgMatches, k: &str) -> Vec<String> {
    m.try_get_many::<String>(k).ok().flatten().map(|v| v.cloned().collect()).unwrap_or_default()
}

fn switch(m: &ArgMatches, k: &str) -> bool {
    m.try_get_one::<bool>(k).ok().flatten().copied().unwrap_or(false)
}

fn ok(b: bool) -> Result<(), u8> {
    if b {
        Ok(())
    } else {
        Err(1)
    }
}

fn run(m: &ArgMatches) -> Result<(), u8> {
    use container::Power;
    let (path, sm) = chosen(m);
    let ctx = ops::Ctx { output: output(sm), dry: switch(sm, "dry-run"), command: path.clone() };
    // THE OBJECT: the flag of the command's own word (--container, --engine,
    // --pod …); backup …, restore …, verify backup and copy image keep the
    // prot endpoint pair (--source, --target)
    let objects = core::objects(&FAMILY, &path);
    let named: Vec<(&str, &String)> = objects.iter().filter_map(|k| one(sm, k).filter(|v| !v.trim().is_empty()).map(|v| (*k, v))).collect();
    // a command of several objects (a container, a pod or a stack): one of them
    if let [(a, _), (b, v), ..] = named.as_slice() {
        ops::say(msgs::BAD_VALUE, &[("flag", b), ("value", v), ("reason", &format!("name one object: --{a} or --{b}, not both"))]);
        return Err(2);
    }
    if named.is_empty() && core::either_must(&FAMILY, &path) {
        ops::say(msgs::NEEDED, &[("what", &objects.iter().map(|k| format!("--{k}")).collect::<Vec<_>>().join(" or ")), ("hint", "the object's endpoint URI")]);
        return Err(2);
    }
    let t = if objects.is_empty() { one(sm, "target") } else { named.first().map(|(_, v)| *v).or_else(|| objects.iter().find_map(|k| one(sm, k))) };
    // the registries: their addresses are no engine's (oci://)
    match path.as_str() {
        "list registries" => return registries::list(&ctx),
        "show registry" => return registries::show(&ctx, t),
        "add registry" => return registries::add(&ctx, t, one(sm, "name"), one(sm, "credentials"), false),
        "update registry" => return registries::add(&ctx, t, one(sm, "name"), one(sm, "credentials"), true),
        "remove registry" => return registries::remove(&ctx, t),
        "list repositories" => return registries::repositories(&ctx, t, one(sm, "limit")),
        "list tags" => return registries::tags(&ctx, t, one(sm, "limit")),
        "copy image" => return registries::copy(&ctx, one(sm, "source"), t),
        _ => {}
    }
    let options = || update::options(&|k| one(sm, k).cloned());
    let spec = |options| container::Spec {
        image: one(sm, "image"),
        command: one(sm, "command"),
        args: one(sm, "args"),
        tty: one(sm, "tty"),
        runtime: one(sm, "runtime"),
        cpus: one(sm, "cpus"),
        memory: one(sm, "memory"),
        volumes: many(sm, "volume"),
        networks: many(sm, "network"),
        publish: many(sm, "publish"),
        env: many(sm, "env"),
        labels: many(sm, "label"),
        secrets: many(sm, "secret"),
        options,
        pod: one(sm, "pod"),
    };
    // a backup reads its object and writes its chain
    let object = if path.starts_with("backup ") { one(sm, "source") } else { t };
    // a target of another node's platform: handed to that node
    if let Some(done) = elsewhere(&ctx, &path, object) {
        return done;
    }
    // an act on a container of a class that does not allow it is refused
    if let Some(done) = classes::gate_target(&ctx, &path, object) {
        return done;
    }
    checks::not_here(&path, t);
    // a Kubernetes platform's objects are reached by its own client
    if let Some(done) = kube::route(&ctx, &path, t, sm) {
        return done;
    }
    // a swarm's, through the Docker Engine API of one of its managers
    if let Some(done) = swarm::route(&ctx, &path, t, sm) {
        return done;
    }
    // a Nomad cluster's, through its HTTP API
    if let Some(done) = nomad::route(&ctx, &path, t, sm) {
        return done;
    }
    // the snapshots of a system container, which its engine keeps
    if let Some(r) = system_snapshots::route(&ctx, &path, t, &|k| one(sm, k).cloned()) {
        return r;
    }
    // a Docker engine's container moves to another Docker engine
    if let Some(t) = t.filter(|t| path == "migrate container" && t.trim().starts_with("docker")) {
        return docker_move::migrate(&ctx, t, &moving::Given { target: Some(t), host: one(sm, "host"), copy: switch(sm, "copy-storage"), discard: switch(sm, "discard-changes"), timeout: one(sm, "timeout") });
    }
    // a container command on a platform reached over its API (Docker
    // Engine, Proxmox LXC)
    if let Some(r) = platform::route(&ctx, &path, t, &|k| one(sm, k).cloned(), &|k| many(sm, k), switch(sm, "follow")) {
        return r;
    }
    // a container command on a sandboxed, Wasm, HPC or non-Linux engine
    if let Some(r) = types::route(&ctx, &path, t, &|k| one(sm, k).cloned(), switch(sm, "follow")) {
        return r;
    }
    match path.as_str() {
        "info" => {
            core::info(&FAMILY, command_spec::release::get().unwrap_or(env!("AO_RELEASE")), &ctx.output);
            Ok(())
        }
        "docs" => ok(core::docs(&FAMILY, one(sm, "name").map(String::as_str), &ctx.output)),
        "config" => ok(core::config(&FAMILY, &ctx.output)),
        "check" => estate_ops::check(&ctx, &tree()),
        "gen-man" => ok(gen_man(Path::new(one(sm, "out").map(String::as_str).unwrap_or("cli/man")))),
        "gen-specs-cli" => ok(gen_specs_cli(Path::new(one(sm, "out").map(String::as_str).unwrap_or("specs/run/cli/cli.yaml")))),
        // the engines and vcft's events
        "list engines" => ops::list_engines(&ctx),
        "show engine" => ops::show_engine(&ctx, t),
        "add engine" => ops::add_engine(&ctx, t, one(sm, "name"), &many(sm, "label"), ""),
        "remove engine" => ops::remove_engine(&ctx, t),
        "verify engine" => ops::verify_engine(&ctx, t),
        "probe engine" => ops::probe_engines(&ctx, t),
        "stats engine" => ops::stats_engine(&ctx, t, switch(sm, "follow")),
        // the runtime classes of a Podman engine of this host
        "list runtimes" => runtimes::list(&ctx, t),
        "show runtime" => runtimes::show(&ctx, t, one(sm, "name").map(String::as_str).unwrap_or("")),
        "add runtime" => runtimes::add(&ctx, t, one(sm, "name").map(String::as_str).unwrap_or(""), one(sm, "binary").map(String::as_str).unwrap_or("")),
        "remove runtime" => runtimes::remove(&ctx, t, one(sm, "name").map(String::as_str).unwrap_or("")),
        "list events" if switch(sm, "correlated") => ops::list_correlated(&ctx, t, one(sm, "limit")),
        "list events" => ops::list_events(&ctx, t, one(sm, "limit"), switch(sm, "dedup")),
        // the platforms: the engines under management, with their credentials
        "list platforms" => platform::list(&ctx),
        "add platform" => {
            let mut l = many(sm, "label");
            if let Some(c) = one(sm, "class").map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) {
                if !classes::CLASSES.contains(&c.as_str()) {
                    return Err(ops::bad("class", &c, "infra · service · lab · test"));
                }
                l.push(format!("class={c}"));
            }
            platform::add(&ctx, t, one(sm, "name"), one(sm, "credentials"), &l, one(sm, "reach"))
        }
        "import platforms" => estate_ops::import_platforms(&ctx, one(sm, "node"), one(sm, "reach")),
        "remove platform" => platform::remove(&ctx, t),
        "verify platform" => platform::verify(&ctx, t),
        // container failover (docs/md/failover.md)
        "add failover" => failover::add_failover(&ctx, &failover::Given { target: t, priority: one(sm, "priority"), ready: one(sm, "ready"), within: one(sm, "ready-within"), address: one(sm, "address"), starts_empty: switch(sm, "starts-empty") }),
        "remove failover" => failover::remove_failover(&ctx, t),
        "list failovers" => failover::list_failovers(&ctx),
        "status failover" => failover::status_failover(&ctx),
        "verify start" => failover::verify_start(&ctx, t),
        "watch failovers" => failover::watch_failovers(&ctx),
        "watch events" => engine_events::watch(&ctx, t, one(sm, "duration")),
        // the containers
        "list containers" => {
            let f = |k: &str| one(sm, k).map(|v| v.trim().to_string()).unwrap_or_default();
            container::list_containers(&ctx, t, &many(sm, "label"), &inventory::Filters { node: f("node"), class: f("class"), engine: f("engine"), state: f("state"), owner: f("owner") })
        }
        "show container" => container::show_container(&ctx, t),
        "status container" => container::status_container(&ctx, t),
        "create container" | "run container" => {
            let mut o = options()?;
            o.extend(settings::options(&|k| one(sm, k).cloned(), &|k| many(sm, k))?);
            // its share of its pool (label pool=<name>): taken before anything is pulled or made
            let sp = spec(o);
            let share = pools::new_one(&ctx, t, &sp)?;
            let done = container::create(&ctx, t, &sp, path == "run container");
            pools::settled(&share, done.is_ok());
            done
        }
        "start container" => container::power(&ctx, t, Power::Start, None, None),
        "stop container" => container::power(&ctx, t, Power::Stop, one(sm, "timeout"), None),
        "restart container" => container::power(&ctx, t, Power::Restart, one(sm, "timeout"), None),
        "kill container" => container::power(&ctx, t, Power::Kill, None, one(sm, "signal")),
        "pause container" => container::power(&ctx, t, Power::Pause, None, None),
        "resume container" => container::power(&ctx, t, Power::Unpause, None, None),
        "delete container" => container::delete(&ctx, t, switch(sm, "force")).inspect(|_| pools::deleted(&ctx, t)),
        "update container" => update::container(
            &ctx,
            t,
            &update::Given {
                image: one(sm, "image"),
                pull: switch(sm, "pull"),
                cpus: one(sm, "cpus"),
                memory: one(sm, "memory"),
                volumes: many(sm, "volume"),
                networks: many(sm, "network"),
                publish: many(sm, "publish"),
                env: many(sm, "env"),
                labels: many(sm, "label"),
                secrets: many(sm, "secret"),
                options: options()?,
                timeout: one(sm, "timeout"),
            },
        ),
        "migrate container" | "migrate pod" | "migrate stack" => moving::migrate(&ctx, path.rsplit(' ').next().unwrap_or("container"), &moving::Given { target: t, host: one(sm, "host"), copy: switch(sm, "copy-storage"), discard: switch(sm, "discard-changes"), timeout: one(sm, "timeout") }),
        "receive container" => moving::receive(&ctx, t, one(sm, "move"), one(sm, "step"), one(sm, "timeout")),
        "rollback container" => update::rollback(&ctx, t, one(sm, "timeout")),
        "update pod" => update::pod(&ctx, t, &many(sm, "image"), switch(sm, "pull"), one(sm, "timeout")),
        "rollback pod" => update::rollback_pod(&ctx, t, one(sm, "timeout")),
        "commit container" => container::commit(&ctx, t, one(sm, "name")),
        "logs container" => container::logs(&ctx, t, switch(sm, "follow"), one(sm, "tail")),
        "top container" => container::top(&ctx, t),
        "apply stack" => stack::apply(&ctx, one(sm, "source"), t, one(sm, "name"), switch(sm, "pull"), one(sm, "timeout")),
        "update stack" => stack::update(&ctx, t, one(sm, "timeout")),
        "rollback stack" => stack::rollback(&ctx, t, one(sm, "timeout")),
        "stop stack" => stack::down(&ctx, t, false, true),
        "delete stack" => stack::down(&ctx, t, true, switch(sm, "force")),
        "list stacks" => stack::list(&ctx, t),
        "show stack" => stack::show(&ctx, t),
        "detect software" => software::detect(&ctx, t),
        "list software" => software::list(&ctx, t),
        "list files" => container::list_files(&ctx, t, one(sm, "path")),
        "show file" => container::show_file(&ctx, t, one(sm, "path"), one(sm, "file")),
        "stats container" => container::stats(&ctx, t, switch(sm, "follow")),
        "exec container" => container::exec(&ctx, t, one(sm, "command"), one(sm, "tty")),
        "attach container" => container::attach(&ctx, t),
        // the images
        "list images" => image::list_images(&ctx, t),
        "list base-images" => image::list_base_images(&ctx, t),
        "show image" => image::show_image(&ctx, t),
        "pull image" => image::pull_image(&ctx, one(sm, "source"), t, one(sm, "digest")),
        "create image" => image::create_image(&ctx, one(sm, "source"), t, one(sm, "digest"), one(sm, "file"), &many(sm, "build-arg"), &many(sm, "label")),
        "build image" => image::build(&ctx, one(sm, "source").map(String::as_str).unwrap_or(""), t, one(sm, "file"), &many(sm, "build-arg"), &many(sm, "label")),
        "tag image" => image::tag(&ctx, t, one(sm, "name")),
        "push image" => image::push(&ctx, t, one(sm, "name")),
        "delete image" => image::delete(&ctx, t, switch(sm, "force")),
        "load image" => image::load(&ctx, one(sm, "source"), t.map(String::as_str)),
        "save image" => image::save(&ctx, t, one(sm, "archive")),
        "convert image" => convert::image(&ctx, t, one(sm, "format"), one(sm, "archive")),
        "sign image" => checks::sign(&ctx, t, one(sm, "key")),
        "verify image" => checks::verify(&ctx, t, one(sm, "key")),
        "list image-rules" => checks::list(&ctx),
        "create image-rule" => checks::add(&ctx, t, &many(sm, "key"), one(sm, "unsigned"), [one(sm, "vulnerable"), one(sm, "severity"), one(sm, "scan-age")]),
        "backup container" => backup::backup(&ctx, "container", one(sm, "source"), t, one(sm, "consistency")),
        "backup volume" => backup::backup(&ctx, "volume", one(sm, "source"), t, one(sm, "consistency")),
        "backup pod" => backup::backup(&ctx, "pod", one(sm, "source"), t, one(sm, "consistency")),
        "restore container" => backup::restore(&ctx, "container", t, one(sm, "source"), one(sm, "package-id")),
        "restore volume" => backup::restore(&ctx, "volume", t, one(sm, "source"), one(sm, "package-id")),
        "restore pod" => backup::restore(&ctx, "pod", t, one(sm, "source"), one(sm, "package-id")),
        "list backups" => backup::list(&ctx, t),
        "verify backup" => backup::verify(&ctx, t, one(sm, "source"), one(sm, "package-id"), one(sm, "restore-check")),
        "scan image" => scan::image(&ctx, t),
        "scan images" => scan::images(&ctx, t),
        "list scans" => scan::list(&ctx),
        "show scan" => scan::show(&ctx, t),
        "show sbom" => match ext::registered().sbom {
            Some(f) => f(&ctx, t),
            None => Err(ops::refuse(&ctx, t.map_or("", |t| t), "the list of an image's packages is closed source (vcft.enterprise)")),
        },
        "delete image-rule" => checks::remove(&ctx, t),
        "prune images" => image::prune(&ctx, t, switch(sm, "all")),
        // the snapshots
        "list snapshots" => snapshot::list(&ctx, t),
        "show snapshot" => snapshot::show(&ctx, t, one(sm, "name")),
        "create snapshot" => snapshot::create(&ctx, t, one(sm, "name"), one(sm, "snapshot-kind"), one(sm, "leave-running"), one(sm, "retention")),
        "revert snapshot" => snapshot::act(&ctx, t, one(sm, "name"), true),
        "delete snapshot" => snapshot::act(&ctx, t, one(sm, "name"), false),
        // the volumes, networks and pods
        "list volumes" => ops::list_volumes(&ctx, t),
        "show volume" => ops::show_volume(&ctx, t),
        "create volume" => ops::create_volume(&ctx, t, &many(sm, "label")),
        "delete volume" => ops::delete_volume(&ctx, t, switch(sm, "force")),
        "export volume" => ops::export_volume(&ctx, t, one(sm, "archive")),
        "import volume" => ops::import_volume(&ctx, t, one(sm, "source")),
        "list networks" => ops::list_networks(&ctx, t),
        "show network" => ops::show_network(&ctx, t),
        "create network" => ops::create_network(&ctx, t, one(sm, "subnet"), switch(sm, "internal"), &many(sm, "label")),
        "delete network" => ops::delete_network(&ctx, t, switch(sm, "force")),
        "list pods" => ops::list_pods(&ctx, t),
        "show pod" => ops::show_pod(&ctx, t),
        "create pod" => ops::create_pod(&ctx, t, &many(sm, "publish"), &many(sm, "label")),
        "start pod" => ops::pod_act(&ctx, t, "start", false),
        "stop pod" => ops::pod_act(&ctx, t, "stop", false),
        "restart pod" => ops::pod_act(&ctx, t, "restart", false),
        "delete pod" => ops::pod_act(&ctx, t, "rm", switch(sm, "force")),
        // a Kubernetes platform's workloads (kube::route takes a Kubernetes target before this)
        "list workloads" => kube::list_workloads(&ctx, t),
        "restart workload" => kube::no_workload(t),
        "scale workload" => kube::no_workload(t),
        "update workload" => kube::no_workload(t),
        "rollback workload" => kube::no_workload(t),
        // a swarm's own (swarm::route takes a swarm's target before this)
        "delete workload" => swarm::no_swarm(t, "the workload", vcft_docker::swarm::SERVICE_FORM),
        "update node" => swarm::no_swarm(t, "the node", vcft_docker::swarm::NODE_FORM),
        "list nodes" => swarm::list_nodes(&ctx, t),
        "list secrets" => swarm::list_named(&ctx, t, "secrets"),
        "list configs" => swarm::list_named(&ctx, t, "configs"),
        other => match core::unbuilt(&FAMILY, &other.split(' ').collect::<Vec<_>>()) {
            Some((p, c)) => core::refuse_unbuilt(&FAMILY, &p, c),
            None => {
                eprintln!("aoex vcft: {other}: no implementation");
                Err(1)
            }
        },
    }
}

// ── THE GENERATORS ─────────────────────────────────────────────────────

fn gen_man(out: &Path) -> bool {
    use clap::CommandFactory;
    fn write(cmd: &Command, name: &str, out: &Path) -> Result<usize, String> {
        let mut buf = Vec::new();
        clap_mangen::Man::new(cmd.clone().name(name.to_string())).render(&mut buf).map_err(|e| e.to_string())?;
        std::fs::write(out.join(format!("{name}.1")), buf).map_err(|e| e.to_string())?;
        let mut n = 1;
        for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set() && s.get_name() != "help") {
            n += write(sub, &format!("{name}-{}", sub.get_name()), out)?;
        }
        Ok(n)
    }
    let r = std::fs::create_dir_all(out).map_err(|e| e.to_string()).and_then(|_| write(&command_spec::clap_bridge::with_policy(Cli::command(), "vcft"), "aoex-vcft", out));
    match r {
        Ok(n) => {
            println!("wrote {n} man page(s) to {}", out.display());
            true
        }
        Err(e) => {
            eprintln!("aoex vcft gen-man: {e}");
            false
        }
    }
}

fn gen_specs_cli(out: &Path) -> bool {
    use clap::CommandFactory;
    let cmd = command_spec::clap_bridge::with_policy(Cli::command(), "vcft");
    let mut spec = command_spec::clap_bridge::dump(&cmd, "vcft", "aoex-vcft", false);
    rights::declare(&mut spec.commands.subcommands);
    let head = "\
# `vcft` — CLI surface spec: the valid commands at every level (a
# level's children live under its `commands:` wrapper) and every
# parameter (help/type/default/env/possible values).
# Generated by the binary's gen-specs-cli verb from the live clap tree —
# the Rust source stays the single definition. Regenerate after any CLI
# surface change (like gen-man).
";
    let r = spec.to_spec_yaml().map_err(|e| e.to_string()).and_then(|yaml| {
        let yaml = command_spec::stamp_kind_markers(&yaml, &[], &[]);
        if let Some(parent) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(out, format!("{head}{yaml}")).map_err(|e| e.to_string())
    });
    match r {
        Ok(()) => {
            println!("wrote {}", out.display());
            true
        }
        Err(e) => {
            eprintln!("aoex vcft gen-specs-cli: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tree_with_the_generators_is_consistent() {
        tree().debug_assert();
    }

    #[test]
    fn every_built_leaf_has_its_implementation() {
        // a built command that run() does not know would answer "no
        // implementation": the dispatch names every built leaf
        let src = include_str!("lib.rs");
        for (p, c) in core::leaves(&FAMILY) {
            if c.phase == 0 && !["info", "docs", "config", "check"].contains(&p.as_str()) {
                // an arm may name it alone or among others: "a" | "b" =>
                let q = format!("\"{p}\"");
                let dispatched = src.contains(&format!("{q} =>")) || src.contains(&format!("{q} | ")) || src.contains(&format!("| {q} =>"));
                assert!(dispatched, "{p} is built but not dispatched");
            }
        }
    }
}

#[cfg(test)]
mod access_shape_tests {
    /// THE ACCESS CHECK READS THE COMMAND WITH VCFT'S OWN CLAP TREE
    /// (`access::gate_shaped`, as the shared parse does): the tree knows the
    /// commands — the installed spec it read before may be absent (a built
    /// binary) or of another release.
    #[test]
    fn the_access_check_reads_the_command_with_the_familys_tree() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let tree = super::tree();
        let shape = command_spec::command_path::ClapShape(&tree);
        assert!(command_spec::command_path::Shape::node(&shape, &["start", "container"]), "start container is a command of the tree");
        assert!(command_spec::command_path::Shape::node(&shape, &["list", "containers"]), "list containers is a command of the tree");
        assert_eq!(command_spec::access::split_shaped(&v(&["start", "container", "--name", "web1"]), &shape).map(|(w, _)| w), Ok(v(&["start", "container"])));
        assert_eq!(command_spec::access::split_shaped(&v(&["list", "containers"]), &shape).map(|(w, _)| w), Ok(v(&["list", "containers"])));
    }
}


/// THE FORMER FORMS (specs/run/cli/former.yaml, the shared layer
/// command_spec::former): an old call runs as its new form with a warning
/// until its release, then it is refused.
#[cfg(test)]
mod former_forms {
    use command_spec::former::{rewrite, Table};

    fn v(line: &str) -> Vec<String> {
        std::iter::once("aoex-vcft").chain(line.split(' ')).map(str::to_string).collect()
    }

    // tests: former forms
    #[test]
    fn the_former_forms_run_with_a_warning_until_their_release() {
        let table = Table::from_yaml(include_str!("../../specs/run/cli/former.yaml")).unwrap();
        let tree = super::tree();
        let shape = command_spec::command_path::ClapShape(&tree);
        let now = |line: &str| rewrite(&v(line), "vcft", Some(&table), &shape, Some("1.1.68"));
        // the object's former --target and a bare boolean: rewritten, each said
        let r = now("delete container --target podman:///user/web --force").unwrap(); // former-form: keep
        assert_eq!(r.argv, v("delete container --container podman:///user/web --force true"));
        assert!(r.warnings.iter().any(|w| w.contains("--target is an old form — write --container (the old one is refused from v1.1.71)")), "{:?}", r.warnings);
        assert!(r.warnings.iter().any(|w| w.contains("--force without a value is an old form — write --force true")), "{:?}", r.warnings);
        // a command of several objects: the former --target is the container
        assert_eq!(now("add failover --target podman:///user/web").unwrap().argv, v("add failover --container podman:///user/web")); // former-form: keep
        // the new form: nothing to say
        assert!(now("delete container --container podman:///user/web --force true").unwrap().warnings.is_empty());
        // from its release on: refused, naming the new form
        let e = rewrite(&v("delete container --target podman:///user/web --force"), "vcft", Some(&table), &shape, Some("1.1.71")).unwrap_err(); // former-form: keep
        assert!(e.contains("refused since v1.1.71") && e.contains("--container"), "{e}");
    }
}
