//! # aoex-csmg — container management
//!
//! The command of the family csmg, a member of the suite vmcs: OCI containers
//! and pods, system containers, sandboxed and HPC containers, Wasm modules,
//! images and registries.
//! Its surface is the table in `csmg-lib-core` (`surface.rs`): every command
//! with its help, flags and the phase that builds it.
//!
//! - built: `info`, `docs`, `config`, `check`; `policy set | get` (the
//!   fleet's parameter policies, ao-clap) and `serve` (the family's REST
//!   API, ao-clap `command_spec::rest`);
//! - every other command (container, pod, stack, image, registry, network,
//!   volume, runtime, engine, snapshot, stats) answers "not built yet (phase
//!   Pn)" (message CSMG1001E) and exits 2 — nothing is done.

use std::path::Path;
use std::process::ExitCode;

use clap::{Arg, ArgMatches, Command};
use csmg_lib_core::{self as core, surface::FAMILY};

/// THE PARSER over the table: the clap tree is built from the command
/// table, so the shared parser (policy, empty values, the access gate)
/// takes it like any derived one.
struct Cli(ArgMatches);

fn tree() -> Command {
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

/// THE FAMILY'S REST API (`aoex csmg serve [--listen ADDR]`, ao-ao
/// docs/md/rest-api.md): the activities of the command spec over HTTP.
fn rest_family() -> command_spec::router::Family {
    command_spec::router::Family {
        name: "csmg",
        env_prefix: "CSMG",
        share_dir: "ao-csmg",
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

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some(command_spec::rest::SERVE_VERB) {
        return match command_spec::rest::server::serve_main(&rest_family(), &argv[1..], command_spec::rest::server::Options::default()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        };
    }
    // A COMMAND NOT BUILT YET says so before anything else (no workload
    // hand-over for a call that does nothing); its --help still shows it
    if !argv.iter().any(|a| a == "-h" || a == "--help") {
        if let Some((path, c)) = core::unbuilt(&FAMILY, &argv) {
            core::refuse_unbuilt(&FAMILY, &path, c);
        }
    }
    let cli = command_spec::clap_bridge::parse_nested_help::<Cli>();
    if run(&cli.0) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn output(m: &ArgMatches) -> String {
    m.try_get_one::<String>("output").ok().flatten().cloned().unwrap_or_else(|| "text".into())
}

/// The path of the subcommands a call chose (`host add`).
fn chosen(m: &ArgMatches) -> (String, &ArgMatches) {
    let mut path = Vec::new();
    let mut cur = m;
    while let Some((name, sub)) = cur.subcommand() {
        path.push(name.to_string());
        cur = sub;
    }
    (path.join(" "), cur)
}

fn run(m: &ArgMatches) -> bool {
    let (path, sm) = chosen(m);
    match path.as_str() {
        "info" => {
            core::info(&FAMILY, &output(sm));
            true
        }
        "docs" => core::docs(&FAMILY, sm.get_one::<String>("name").map(String::as_str), &output(sm)),
        "config" => core::config(&FAMILY, &output(sm)),
        "check" => core::check(&FAMILY, &tree(), &output(sm)),
        "gen-man" => gen_man(Path::new(sm.get_one::<String>("out").map(String::as_str).unwrap_or("cli/man"))),
        "gen-specs-cli" => gen_specs_cli(Path::new(sm.get_one::<String>("out").map(String::as_str).unwrap_or("specs/run/cli/cli.yaml"))),
        other => match core::unbuilt(&FAMILY, &other.split(' ').collect::<Vec<_>>()) {
            Some((p, c)) => core::refuse_unbuilt(&FAMILY, &p, c),
            None => {
                eprintln!("aoex csmg: {other}: no implementation");
                false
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
    let r = std::fs::create_dir_all(out)
        .map_err(|e| e.to_string())
        .and_then(|_| write(&command_spec::clap_bridge::with_policy(Cli::command(), "csmg"), "aoex-csmg", out));
    match r {
        Ok(n) => {
            println!("wrote {n} man page(s) to {}", out.display());
            true
        }
        Err(e) => {
            eprintln!("aoex csmg gen-man: {e}");
            false
        }
    }
}

fn gen_specs_cli(out: &Path) -> bool {
    use clap::CommandFactory;
    let cmd = command_spec::clap_bridge::with_policy(Cli::command(), "csmg");
    let spec = command_spec::clap_bridge::dump(&cmd, "csmg", "aoex-csmg", false);
    let head = "\
# `csmg` — CLI surface spec: the valid commands at every level (a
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
            eprintln!("aoex csmg gen-specs-cli: {e}");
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
}
