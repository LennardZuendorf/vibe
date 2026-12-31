//! The receipts an edge of the machine can ask for.

use std::path::{Path, PathBuf};

use crate::candidate::tree_of;
use crate::hook::{self, HumanNeeded, diagnostic_value};
use crate::machine::Requirement;
use crate::paths::FlowPaths;
use crate::review::run::default_base;
use crate::review::settings::git;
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

fn pass_unread(why: &str) -> Result<Option<String>, String> {
    Ok(Some(format!(
        "the tree cannot be read ({why}); the move passes without its receipt."
    )))
}

fn simplified(paths: &FlowPaths) -> Result<Option<String>, String> {
    let receipt = simplify::receipt(paths);
    let start = hook::cycle_start(paths);
    let this_cycle = receipt
        .as_ref()
        .is_some_and(|r| start.is_none_or(|start| r.at >= start));
    let current = receipt
        .as_ref()
        .map(|r| tree_of(&r.roots).is_ok_and(|tree| tree == r.tree));
    if this_cycle && current == Some(true) {
        return Ok(None);
    }
    // Every tree the last pass named, not the project alone: the change may be
    // in a worktree. `receipt` keeps the project's own tree among them.
    let recorded = receipt.as_ref().map_or(&[][..], |r| r.roots.as_slice());
    let flags = simplify::worktree_flags(paths, recorded);
    let (mut roots, gone): (Vec<PathBuf>, Vec<PathBuf>) =
        recorded.iter().cloned().partition(|root| root.is_dir());
    // A worktree removed after earlier work was merged says nothing about this one.
    if let Some(gone) = gone.first().filter(|_| this_cycle) {
        return Err(format!(
            "needs a simplify pass over the current files; the last one names {}, which is gone.\n  run: vibe flow simplify done --check \"<the test command>\"{flags}\n  and add --worktree for each worktree that is new.\n",
            diagnostic_value(&gone.display().to_string())
        ));
    }
    if roots.is_empty() {
        roots.push(paths.root().to_path_buf());
    }
    let project = simplify::project_tree(paths);
    let mut code = false;
    let mut unread = Vec::new();
    for root in &roots {
        let one = std::slice::from_ref(root);
        // A tree with no identity (no Git, a submodule) can never hold a receipt.
        match tree_of(one).and_then(|_| simplify::changed(root, None)) {
            Ok(files) => code |= files.iter().any(|file| file.code),
            Err(why) => {
                let why = format!("{}: {why}", diagnostic_value(&root.display().to_string()));
                // Every pass covers the project's tree: without it none can be
                // recorded, so refusing would never end.
                if project.is_some() && std::fs::canonicalize(root).ok() == project {
                    return pass_unread(&why);
                }
                unread.push(why);
            }
        }
    }
    if !code {
        // A pass over this very tree leaves nothing to ask about.
        let unseen = current != Some(true) && roots.iter().any(|root| commits_unseen(root));
        return if unread.is_empty() && unseen {
            Ok(Some(format!(
                "committed changes cannot be checked: there is no base besides the checked-out branch; the move passes without its receipt. To check them: vibe flow simplify --base <ref>{flags}"
            )))
        } else if unread.is_empty() {
            Ok(None)
        } else if project.is_none() {
            Ok(pass_unread(&unread.join("; "))?.map(|warning| {
                format!("{warning} To record a pass: vibe flow simplify --worktree <repo>")
            }))
        } else {
            pass_unread(&unread.join("; "))
        };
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
    let unread: String = unread
        .iter()
        .map(|why| format!("  not checked, cannot read {why}\n"))
        .collect();
    Err(format!(
        "needs a simplify pass over the current files{since}.\n{unread}  start with: vibe flow simplify{flags}\n"
    ))
}

/// Whether commits of `root` stay out of the changed files: the default base is the
/// checked-out branch itself, or there is none.
fn commits_unseen(root: &Path) -> bool {
    if git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return false;
    }
    default_base(root).is_none_or(|base| {
        git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .is_ok_and(|head| head.trim() == base)
    })
}

fn reviewed(
    paths: &FlowPaths,
    state: &str,
    feature: Option<&str>,
) -> Result<Option<String>, String> {
    let tree = hook::git_porcelain(paths.root());
    // Without Git the Stop gate still asks that the review receipt exists, so
    // shipping does too.
    if !(tree.determined || tree.no_git && state == "feature.verify") {
        return pass_unread("git does not answer");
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
    let human = if state == "feature.verify" {
        HumanNeeded::Confirmed
    } else {
        HumanNeeded::Blocks
    };
    let blocked =
        hook::evidence_receipt_check(paths, evidence, feature, &tree, human, &mut |warning| {
            warnings.push(warning.to_string())
        });
    match blocked {
        Some(why) => Err(why),
        None => Ok((!warnings.is_empty()).then(|| warnings.join("; "))),
    }
}
