#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The transcripts in `tests/behaviour/flow.txt`.

#[path = "../../../tests/behaviour/mod.rs"]
mod behaviour;

#[test]
fn the_commands_do_what_the_transcripts_say() {
    let runs = behaviour::check(
        env!("CARGO_BIN_EXE_vibe-flow"),
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        include_str!("../../../tests/behaviour/flow.txt"),
    );
    assert!(runs >= 45, "only {runs} runs");
}
