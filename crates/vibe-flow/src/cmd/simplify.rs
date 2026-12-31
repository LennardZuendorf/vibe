//! `vibe-flow simplify [done]`: the change and the checklist, then the receipt.

use std::path::PathBuf;

use crate::cmd::Outcome;
use crate::debug::markers;
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;
use crate::simplify;

const CHECKLIST: &str = "\
Simplify pass. Read the whole change once more and make it smaller, without changing behaviour:
- Reuse: is there already a function, type or test helper for this?
- Delete: dead code, unused options, comments that repeat the code.
- Flatten: needless layers, one-use abstractions, cases that cannot happen.
- Tests: two tests for one behaviour become one.
Use your host's simplify skill when it has one (`simplify` in Claude Code). Run the tests again, then:
  vibe flow simplify done --check \"<the test command>\"
";

fn failed(why: &str) -> Outcome {
    Outcome::new(1, String::new(), format!("vibe flow simplify: {why}\n"))
}

/// The files to look at, then the checklist. Changes nothing.
pub fn list(paths: &FlowPaths, base: Option<&str>, worktrees: &[PathBuf]) -> Outcome {
    let receipt = simplify::receipt(paths);
    let found = simplify::roots(paths, worktrees).and_then(|roots| {
        simplify::repositories(paths, &roots)?;
        let files = simplify::to_review(&roots, base, receipt.as_ref())?;
        Ok((roots, files))
    });
    let (roots, files) = match found {
        Ok(found) => found,
        Err(why) => return failed(&why),
    };
    let title = match (receipt.is_some(), files.is_empty()) {
        (false, false) => "Changed files:",
        (false, true) => "No changed files.",
        (true, false) => "Changed since the last pass:",
        (true, true) => "No file changed since the last pass.",
    };
    let mut out = format!("{title}\n");
    for file in files {
        // A file name is data: it must not start a line of its own.
        out.push_str(&format!("  {}\n", diagnostic_value(&file)));
    }
    let recorded = receipt.iter().flat_map(|r| &r.roots);
    let flags = simplify::worktree_flags(paths, recorded.chain(&roots));
    Outcome::new(
        0,
        format!("{out}\n{}{flags}\n", CHECKLIST.trim_end()),
        String::new(),
    )
}

/// Runs the check and writes the receipt.
pub fn done(paths: &FlowPaths, check: &str, base: Option<&str>, worktrees: &[PathBuf]) -> Outcome {
    match simplify::roots(paths, worktrees).and_then(|roots| {
        if let Some(why) = markers::refusal(paths, &roots) {
            return Err(why);
        }
        simplify::record(paths, &roots, base, check)
    }) {
        Ok(()) => Outcome::new(
            0,
            "simplify pass recorded for the current files.\n".to_string(),
            String::new(),
        ),
        Err(why) => failed(&why),
    }
}
