//! `aoex-vcft` — the open binary: the command (the library `aoex_vcft`)
//! with nothing registered — the community edition.

fn main() -> std::process::ExitCode {
    aoex_vcft::main_with(aoex_vcft::ext::Ext::default())
}
