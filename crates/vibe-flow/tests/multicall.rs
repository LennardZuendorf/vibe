#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A build of this engine must answer `vibe`'s identity probe.
//!
//! `vibe review` runs `vibe-flow` as the gate that decides whether code passes, and it decides
//! which candidate to run by one answer, not by a path (`crates/vibe/src/cmd/review.rs`). A
//! genuine build of this crate that stayed silent was refused as a stranger, which made
//! `vibe review` refuse the engine sitting next to it in `target/release`.

use std::process::Command;

#[test]
fn the_engine_answers_the_identity_probe() {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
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
