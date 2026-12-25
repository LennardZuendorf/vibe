//! The receipts an edge of the machine can ask for.

use std::path::PathBuf;

use crate::candidate::tree_of;
use crate::hook::{self, diagnostic_value};
use crate::machine::Requirement;
use crate::paths::FlowPaths;
use crate::simplify;

/// Whether the move out of `state` has the receipt it `need`s. `Err` holds the
/// refusal text; for `simplify` it continues a sentence that names the edge.
/// `Ok` may hold a warning.
pub fn check(
    paths: &FlowPaths,
    need: Requirement,
    state: &str,
    feature: Option<&str>,
) -> Result<Option<String>, String> {
    match need {
        Requirement::Simplify => simplified(paths),
        Requirement::Review => reviewed(paths, state, feature),
    }
}

fn unreadable(why: &str) -> Result<Option<String>, String> {
    Ok(Some(format!(
        "the tree cannot be read ({why}); the move passes without its receipt."
    )))
}

fn any_code(roots: &[PathBuf]) -> Result<bool, String> {
    for root in roots {
        if simplify::changed(root, None)?.iter().any(|file| file.code) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn simplified(paths: &FlowPaths) -> Result<Option<String>, String> {
    let receipt = simplify::receipt(paths);
    let start = hook::cycle_start(paths);
    let current = receipt
        .as_ref()
        .map(|r| tree_of(&r.roots).is_ok_and(|tree| tree == r.tree));
    if let (Some(r), Some(true)) = (&receipt, current)
        && start.is_none_or(|start| r.at >= start)
    {
        return Ok(None);
    }
    // Every tree the last pass named, not the project alone: the change may be
    // in a worktree. `receipt` keeps the project's own tree among them.
    let roots = receipt
        .as_ref()
        .map_or_else(|| vec![paths.root().to_path_buf()], |r| r.roots.clone());
    if let Some(gone) = roots.iter().find(|root| !root.is_dir()) {
        return Err(format!(
            "needs a simplify pass over the current files; the last one names {}, which is gone.\n  run: vibe flow simplify done --check \"<the test command>\" with --worktree for each current worktree\n",
            diagnostic_value(&gone.display().to_string())
        ));
    }
    // A tree with no identity (no Git, a submodule) can never hold a receipt.
    match tree_of(&roots).and_then(|_| any_code(&roots)) {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(why) => return unreadable(&why),
    }
    let since = match (&receipt, current) {
        (Some(r), Some(false)) => {
            simplify::to_review(&r.roots, r.base.as_deref(), Some(r)).map_or(0, |files| files.len())
        }
        _ => 0,
    };
    let since = if since == 0 {
        String::new()
    } else {
        format!("; {since} changed since the last one")
    };
    Err(format!(
        "needs a simplify pass over the current files{since}.\n  start with: vibe flow simplify\n"
    ))
}

fn reviewed(
    paths: &FlowPaths,
    state: &str,
    feature: Option<&str>,
) -> Result<Option<String>, String> {
    let tree = hook::git_porcelain(paths.root());
    if !tree.determined {
        return unreadable("git does not answer");
    }
    // Only quick work reads the other receipt; every other edge ships a feature.
    let evidence = if state == "quick.verify" {
        state
    } else {
        "feature.verify"
    };
    // The Stop gate only warns here; a move would ship without any review.
    if evidence == "feature.verify" && feature.is_none() {
        return Err("vibe state: ERROR: shipping needs a feature name, so that its review can be found. Pass it: vibe flow state set feature.compound <feature> --confirm\n".to_string());
    }
    let mut warnings = Vec::new();
    let blocked = hook::evidence_receipt_check(
        paths,
        evidence,
        feature,
        &tree,
        state == "feature.verify",
        &mut |warning| warnings.push(warning.to_string()),
    );
    match blocked {
        Some(why) => Err(why),
        None => Ok((!warnings.is_empty()).then(|| warnings.join("; "))),
    }
}
