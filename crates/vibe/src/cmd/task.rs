//! `vibe task`: the answer for folders that an earlier vibe made, whose `AGENTS.md` tells
//! agents to run it. Remove together with `old_workspaces.rs`, one release later.
use std::io::Write;

use vibe_core::exit;

/// Points at `vibe doctor`, whatever the arguments are.
pub fn task(err: &mut dyn Write) -> u8 {
    let _ = writeln!(
        err,
        "vibe no longer manages task folders; vibe doctor lists yours"
    );
    exit::USAGE
}
