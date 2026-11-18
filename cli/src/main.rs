//! `aoex-csmg` — the open binary: the command (the library `aoex_csmg`)
//! with nothing registered — the community edition.

fn main() -> std::process::ExitCode {
    aoex_csmg::main_with(aoex_csmg::ext::Ext::default())
}
