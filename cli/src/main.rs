//! `aoex-vcft` — the open binary: the command (the library `aoex_vcft`)
//! with nothing registered — the community edition.

fn main() -> std::process::ExitCode {
    // the release this binary was built from: `--version`, `info`, the GUI
    command_spec::release_main!();
    aoex_vcft::main_with(aoex_vcft::ext::Ext::default())
}
