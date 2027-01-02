#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The standalone spec binary answers the same identity probe as `vibe`.
//!
//! `vibe` runs this tool in-process, but the binary this crate builds is a second way into it,
//! and a caller that has to decide whether a `vibe-spec` on disk is ours asks the file, not the
//! path (`crates/vibe/src/cmd/review.rs` sets the contract for the engine).

use std::process::Command;

#[test]
fn the_spec_binary_answers_the_identity_probe() {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe-spec"))
        .arg("--vibe-multicall")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "the probe must exit 0, got {:?} with stderr {:?}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or_default();
    assert_eq!(
        first,
        format!("vibe-multicall {}", env!("CARGO_PKG_VERSION")),
        "the first line of the probe answer is the marked version line"
    );
}
