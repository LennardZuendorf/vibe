//! `vibe-flow`'s entry point: parse, run, write the streams, map the code.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // `vibe review` forwards its gate to this engine and proves it is ours by this one answer,
    // never by the path it was found at. Answer before parsing: a build of this crate is an
    // engine of ours whether it sits beside `vibe` or in `target/release`, and a silent one is
    // refused as a stranger.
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
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (code, stdout, stderr) = vibe_flow::cli::run(&cwd, &argv, &vibe_flow::paths::Process);
    let _ = std::io::stdout().write_all(&stdout);
    let _ = std::io::stderr().write_all(&stderr);
    ExitCode::from(code)
}
