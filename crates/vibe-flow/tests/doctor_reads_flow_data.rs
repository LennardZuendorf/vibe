#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! tooling-skill-reliability/5 — "current doctor reads flow data".
//!
//! The source repository keeps its flow data in `flow/`, reached from the project root
//! through the `.agents/flow -> ../flow` symlink; an installed tree carries the same data
//! under `.agents/skills/vibe`. `doctor --root <this checkout>` must resolve the repository's
//! own data home and report the machine from there.
//!
//! This assertion used to live in `flow/tests/run.sh` behind `[[ -x "$candidate" ]]`, and the
//! CI suites job has no Rust toolchain, so the binary never existed there and the item never
//! executed. A cargo test cannot be skipped that way: the run builds the binary it drives.

use std::path::{Path, PathBuf};
use std::process::Command;

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the checkout root is reachable from crates/vibe-flow")
}

#[test]
fn doctor_reads_the_split_dogfood_layout() {
    let root = checkout();
    // Stated as a precondition, never skipped past: a checkout without the split layout is not
    // the tree this assertion is about, and staying quiet about that is the defect being fixed.
    let machine = root.join(".agents/flow/state-machine.json");
    assert!(
        machine.is_file(),
        "{} is missing — this test asserts the checkout's own split dogfood layout",
        machine.display()
    );

    let out = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
        .arg("--root")
        .arg(&root)
        .arg("doctor")
        .output()
        .expect("run vibe-flow doctor");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(0), "doctor is warn-only:\n{text}");

    // The report is about this root.
    assert!(
        text.contains(&format!("# vibe doctor — {}\n", root.display())),
        "{text}"
    );
    // ...and it read the repository's own data home, not the legacy skills directory.
    let core_vibe = text
        .lines()
        .find(|line| line.starts_with("ok   core.vibe"))
        .unwrap_or_else(|| panic!("no `ok   core.vibe` line:\n{text}"));
    assert!(
        core_vibe.contains(".agents/flow"),
        "doctor resolved another data home: {core_vibe:?}\n{text}"
    );

    // The acceptance item: the machine was read from the repository's flow data.
    assert!(
        text.contains("ok   machine state-machine.json present"),
        "{text}"
    );
    // Not from the copy embedded in a binary: that line would read `… embedded` and be true
    // without the repository ever being read.
    assert!(!text.contains("state-machine.json embedded"), "{text}");
}
