//! `aoex-vcft` — the open binary: the command (the library `aoex_vcft`)
//! with nothing registered — the community edition.

/// THE READS whose verb is no read (the dry-run registry's `class: read`
/// records of vcft, ao-ao specs/catalogs/dry-run.yaml): under the dry
/// run's latch they run — never reported as not run.
const READS: &[&str] = &["config", "docs", "logs container", "scan image", "stats container", "stats engine", "top container"];

fn main() -> std::process::ExitCode {
    // the release this binary was built from: `--version`, `info`, the GUI
    command_spec::release_main!();
    // the reads whose verb is no read run under the dry run's latch (READS)
    command_spec::dry_run::declare_reads(READS);
    aoex_vcft::main_with(aoex_vcft::ext::Ext::default())
}
