#![cfg(unix)]
// vibe-spec: literal-file
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe-spec scan-merges` is byte-identical to `scan-merges.sh`.
mod common;

use common::{project, write};

const HEAD: &str = "---\ntype: feature-tech\nupdated: 2026-01-15\n---\n\n";

#[test]
fn usage_errors_exit_2() {
    // skill-revision/13: the contract's usage code, messages unchanged.
    let p = project("merges-usage");
    write(&p, ".spec/features/auth/tech.md", &format!("{HEAD}x\n"));
    for (args, msg) in [
        (&["scan-merges", "--bogus"][..], "Unknown option: --bogus"),
        (&["scan-merges", "--format"], "--format requires"),
        (&["scan-merges", "--"], "Unknown option: --"),
        (&["scan-merges", "--", "auth"], "Unknown option: --"),
    ] {
        let out = common::spec(&p, args, &[]);
        assert_eq!(out.code, 2, "{args:?}: {}", out.stderr);
        assert!(out.stdout.is_empty(), "{args:?}: {}", out.text());
        assert!(out.stderr.contains(msg), "{args:?}: {}", out.stderr);
    }
}
