//! Standalone argv/stdio adapter for the embedded spec library.
use std::process::ExitCode;
fn main() -> ExitCode {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // The same identity probe `vibe` answers, for the standalone build: `vibe` runs this tool
    // in-process, but a copy named `vibe-spec` and this crate's own binary must both be able to
    // say which binary a caller is talking to without being trusted by path alone.
    if argv
        .get(1)
        .is_some_and(|arg| arg == vibe_core::MULTICALL_PROBE)
    {
        println!(
            "{} {}",
            vibe_core::MULTICALL_MARKER,
            env!("CARGO_PKG_VERSION")
        );
        return ExitCode::SUCCESS;
    }
    ExitCode::from(vibe_spec::run_process(&argv))
}
