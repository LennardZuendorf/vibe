//! A linked Git worktree with its own flow cursor is judged by that cursor, not by the one of
//! the checkout the host names as the project. Read from the `.git` files; no Git is run.
use std::path::{Path, PathBuf};

use super::{Event, absolute, absolute_in, resolved, target_key};

/// The directory every worktree of one repository shares, for the checkout whose top is `top`.
fn common_dir(top: &Path) -> Option<PathBuf> {
    let dot_git = top.join(".git");
    if dot_git.is_dir() {
        return std::fs::canonicalize(dot_git).ok();
    }
    let pointer = std::fs::read_to_string(&dot_git).ok()?;
    let git_dir = top.join(pointer.strip_prefix("gitdir:")?.trim());
    let common = std::fs::read_to_string(git_dir.join("commondir")).ok()?;
    std::fs::canonicalize(git_dir.join(common.trim())).ok()
}

/// The worktree that answers for `event` in place of `root`: the one holding the working
/// directory, when it belongs to the same repository and has a cursor of its own. A file tool
/// that targets a file outside it stays with `root`.
pub(super) fn of(event: &Event, root: &Path) -> Option<PathBuf> {
    let cwd = absolute(&event.cwd);
    let top = cwd.ancestors().find(|dir| dir.join(".git").exists())?;
    if resolved(top) == resolved(root) || !top.join(".vibe/run/flow/state.json").is_file() {
        return None;
    }
    if common_dir(top)? != common_dir(root)? {
        return None;
    }
    if let Some((_, target)) = target_key(event)
        && !resolved(&absolute_in(&cwd, Path::new(&target))).starts_with(resolved(top))
    {
        return None;
    }
    Some(top.to_path_buf())
}
