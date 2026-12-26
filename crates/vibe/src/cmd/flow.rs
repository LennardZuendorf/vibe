//! `vibe flow`: the flow tool's argv/stdio adapter, byte-for-byte what `vibe-flow` does.
//!
//! It also remembers the folder of a cursor move for the status screen: `vibe-flow` itself
//! never writes to a per-user directory.
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use vibe_core::dirs::Env;
use vibe_flow::paths::{FlowPaths, Process};

use crate::board::places;
use crate::paths::Paths;

/// Runs the flow tool over `argv` (program name first) and writes its streams.
pub fn run_argv(argv: &[OsString]) -> u8 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (code, stdout, stderr) =
        vibe_flow::cli::run_embedded(&cwd, argv, &Process, Some(crate::payload::flow_embedding()));
    let _ = std::io::stdout().write_all(&stdout);
    let _ = std::io::stderr().write_all(&stderr);
    if code == 0
        && let Some(root) = moved_root(&cwd, argv.get(1..).unwrap_or_default(), &Process)
        && let Ok(paths) = Paths::from_env(&Env::from_process())
    {
        places::note(&paths, &root);
    }
    code
}

/// The flow root whose cursor a successful run of `args` moved: `None` unless they are
/// `state set`, with the global options in any place that `vibe-flow` accepts.
fn moved_root(cwd: &Path, args: &[OsString], env: &dyn vibe_flow::paths::Env) -> Option<PathBuf> {
    let mut root = None;
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => return None,
            Some("--root") => root = args.next().map(PathBuf::from),
            Some("--vibe-dir") => {
                args.next();
            }
            Some("--") => break,
            Some(text) if text.starts_with('-') => {
                if let Some(value) = text.strip_prefix("--root=") {
                    root = Some(PathBuf::from(value));
                }
            }
            _ => words.push(arg),
        }
    }
    (words.len() >= 2 && words[0] == "state" && words[1] == "set").then(|| {
        FlowPaths::resolve(root.as_deref(), None, cwd, env)
            .root()
            .to_path_buf()
    })
}

/// `vibe flow <args…>`: the tail runs as `vibe-flow <args…>`.
pub fn flow(args: &[OsString]) -> u8 {
    let mut argv = vec![OsString::from("vibe-flow")];
    argv.extend_from_slice(args);
    run_argv(&argv)
}
