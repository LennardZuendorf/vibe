//! `vibe debug`: probes marked in the tree, and the guard that looks for them.

pub mod clean;
pub mod markers;
pub mod probe;
pub mod report;
pub mod run;
pub mod session;

use std::path::Path;

use crate::hook::diagnostic_value;

/// An error that names the file it is about.
fn fail(path: &Path, why: impl std::fmt::Display) -> String {
    format!("{}: {why}", diagnostic_value(&path.display().to_string()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    vibe_core::fs::write_atomic(path, bytes).map_err(|e| e.to_string())
}
