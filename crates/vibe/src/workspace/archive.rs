//! `vibe task archive` (design §5.8): rescue spec residue, then remove the workspace.
//!
//! Residue is defined in [`residue`]. It moves to the store's `archive/<id>/`, outside every
//! repository: a worktree file goes to `repos/<name>/` under its worktree-relative path, the
//! workspace's own `spec/` to `workspace-spec/` and its own `docs/` to `workspace-docs/`.
//! Folders are 0700 and files 0600.
//! [`remove::preflight`] runs first, so a stray file, a symlinked repository folder, a bad
//! registry entry or a mid-flow workspace refuses before anything moves; so does a destination
//! that already exists. After the move the command checks that no residue is left and that
//! every destination file exists, and fails loudly when not.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vibe_core::dirs::Env;
use vibe_core::exit;

use super::guard;
use super::id;
use super::layout::Layout;
use super::registry::Entry;
use super::remove;
use super::residue;
use super::start::{lock_workspace, one_line};
use crate::paths::Paths;

/// One file to move.
struct Move {
    from: PathBuf,
    to: PathBuf,
}

/// Runs `vibe task archive <id>`; returns the exit code. Warnings go to `err`.
pub fn run(env: &Env, paths: &Paths, id: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if let Err(msg) = id::validate(id) {
        let _ = writeln!(err, "vibe: {}", one_line(&msg));
        return exit::USAGE;
    }
    let result = lock_workspace(paths, id, "archive").and_then(|_held| {
        // Slow work under the workspace lock only; see `remove::run`.
        let entry = remove::owned_entry(paths, id)?;
        // Everything that can refuse runs before a single file moves.
        remove::preflight(env, &entry)?;
        let dest = paths.store_archive().join(&entry.id);
        let mut moves = plan(&entry, &dest)?;
        let roots = [dest.clone()];
        let targets = moves.iter().map(|m| m.to.as_path()).collect::<Vec<_>>();
        check_destinations(&moves)?;
        let cleanup = remove::reserve_cleanup(paths, &entry, &roots, &targets)?;
        for (movement, pinned) in moves.iter_mut().zip(&cleanup.archive) {
            movement.to.clone_from(pinned);
        }
        cleanup.verify(paths, &entry)?;
        archive(&entry, &dest, moves, out)?;
        remove::execute(env, paths, &entry, &cleanup, out, err)?;
        remove::drop_entry(paths, &entry, "archived")
    });
    guard::finish(result, err)
}

fn check_destinations(moves: &[Move]) -> Result<(), String> {
    for m in moves {
        if residue::exists(&m.to) {
            return Err(format!(
                "archive destination already exists: {} — nothing was moved",
                m.to.display()
            ));
        }
        if let Some(blocker) = blocking_ancestor(&m.to) {
            return Err(format!(
                "archive destination {} is blocked by {} — nothing was moved",
                m.to.display(),
                blocker.display()
            ));
        }
    }

    Ok(())
}

/// Moves the planned residue and checks the result.
fn archive(
    entry: &Entry,
    dest: &Path,
    moves: Vec<Move>,
    out: &mut dyn Write,
) -> Result<(), String> {
    let before = moves.len();
    if before == 0 {
        let _ = writeln!(out, "archived 0 files");
        return Ok(());
    }
    check_destinations(&moves)?;
    for m in &moves {
        move_file(&m.from, &m.to).map_err(|e| {
            format!(
                "{e} — {} was kept; files moved before it are in {}, re-run to archive the rest",
                m.from.display(),
                dest.display()
            )
        })?;
    }

    let layout = Layout {
        root: entry.root.clone(),
    };
    let mut after = 0;
    for (_, folder) in residue::workspace_folders(&layout, &entry.repos) {
        after += residue::workspace_files(&folder)?.len();
    }
    for repo in &entry.repos {
        after += residue::worktree_files(repo, &entry.id)?.len();
    }
    let moved = moves
        .iter()
        .filter(|m| {
            fs::symlink_metadata(&m.to).is_ok_and(|x| x.is_file() || x.file_type().is_symlink())
        })
        .count();
    if after != 0 || moved < before {
        return Err(format!(
            "archive check failed: {before} residue files before, {after} left, {moved} found at the destinations — the workspace was not removed"
        ));
    }

    let _ = writeln!(out, "archived {before} files");
    let _ = writeln!(out, "  -> {}", dest.display());
    Ok(())
}

/// Every residue file with its destination under `dest`.
fn plan(entry: &Entry, dest: &Path) -> Result<Vec<Move>, String> {
    let layout = Layout {
        root: entry.root.clone(),
    };
    let mut moves = Vec::new();
    for (name, folder) in residue::workspace_folders(&layout, &entry.repos) {
        let base = dest.join(format!("workspace-{name}"));
        for from in residue::workspace_files(&folder)? {
            let rel = from
                .strip_prefix(&folder)
                .map_err(|e| format!("{}: {e}", from.display()))?
                .to_path_buf();
            moves.push(Move {
                to: base.join(rel),
                from,
            });
        }
    }
    for repo in &entry.repos {
        let base = dest.join("repos").join(&repo.name);
        for rel in residue::worktree_files(repo, &entry.id)? {
            moves.push(Move {
                from: repo.path.join(&rel),
                to: base.join(&rel),
            });
        }
    }
    Ok(moves)
}

/// The nearest existing ancestor of `path` when it is not a folder.
fn blocking_ancestor(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|a| fs::symlink_metadata(a).is_ok())
        .filter(|a| !fs::metadata(a).is_ok_and(|m| m.is_dir()))
}

/// Moves one file; a rename across devices falls back to copy and delete.
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    move_with(from, to, &|a, b| fs::rename(a, b), &|a, b| fs::copy(a, b))
}

/// [`move_file`] with its two file operations as seams, so the failure paths can be tested.
///
/// The copy goes to a temporary name in the destination folder and is renamed into place, so
/// a copy that fails half way never leaves a partial file at the destination (which would make
/// every retry refuse with "destination already exists"). The temporary file is removed on
/// every error, and the source is deleted only after the copy is synced and read back equal.
/// A link is recreated, never followed. A file is made 0600 before it moves.
fn move_with(
    from: &Path,
    to: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
    copy: &dyn Fn(&Path, &Path) -> io::Result<u64>,
) -> Result<(), String> {
    let parent = to
        .parent()
        .ok_or_else(|| format!("{}: has no parent folder", to.display()))?;
    create_private_dirs(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let meta = fs::symlink_metadata(from).map_err(|e| format!("{}: {e}", from.display()))?;
    if meta.is_file() {
        make_private(from).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    if rename(from, to).is_ok() {
        return Ok(());
    }
    if meta.file_type().is_symlink() {
        copy_link(from, to).map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
        return fs::remove_file(from).map_err(|e| format!("{}: {e}", from.display()));
    }
    if !meta.is_file() {
        return Err(format!(
            "{}: cannot move a non-regular file to {}",
            from.display(),
            to.display()
        ));
    }
    let name = to
        .file_name()
        .ok_or_else(|| format!("{}: has no file name", to.display()))?
        .to_string_lossy();
    let temp = parent.join(format!(".{name}.vibe-archive-{}.tmp", std::process::id()));
    let staged = copy(from, &temp)
        .and_then(|_| verify_copy(from, &temp))
        .map_err(|e| format!("{} -> {}: {e}", from.display(), temp.display()))
        .and_then(|()| {
            rename(&temp, to).map_err(|e| format!("{} -> {}: {e}", temp.display(), to.display()))
        });
    if let Err(msg) = staged {
        let _ = fs::remove_file(&temp);
        return Err(msg);
    }
    fs::remove_file(from).map_err(|e| format!("{}: {e}", from.display()))
}

/// Creates `dir` and its missing parents, readable by the user only.
fn create_private_dirs(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

fn make_private(file: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(file, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

/// Syncs the copy to disk and reads both files back.
fn verify_copy(from: &Path, copy: &Path) -> io::Result<()> {
    fs::File::open(copy)?.sync_all()?;
    if fs::read(from)? != fs::read(copy)? {
        return Err(io::Error::other("the copy differs from the source"));
    }
    Ok(())
}

/// Recreates the link `from` at `to`; fails when `to` exists.
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    let target = fs::read_link(from)?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, to)
    }
    #[cfg(not(unix))]
    {
        let _ = (target, to);
        Err(io::Error::other("cannot move a link across filesystems"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use vibe_core::testscratch::scratch;

    fn cross_device(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::other("cross-device link"))
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_failing_copy_leaves_no_partial_destination_and_keeps_the_source() {
        let dir = scratch("vibe", "archive-copy-fails");
        let from = dir.join("from.md");
        fs::write(&from, "precious\n").unwrap();
        let to = dir.join("dest/deep/to.md");
        // The copy writes half a file, then fails, as a full disk would.
        let half_copy = |_: &Path, temp: &Path| -> io::Result<u64> {
            fs::write(temp, "pre")?;
            Err(io::Error::other("no space left on device"))
        };
        let err = move_with(&from, &to, &cross_device, &half_copy).unwrap_err();
        assert!(err.contains("no space left"), "{err}");
        assert_eq!(fs::read_to_string(&from).unwrap(), "precious\n");
        assert!(!residue::exists(&to), "no partial destination");
        assert!(
            names(to.parent().unwrap()).is_empty(),
            "the temporary file is removed"
        );
    }

    #[test]
    fn a_failing_rename_into_place_cleans_up_and_keeps_the_source() {
        let dir = scratch("vibe", "archive-rename-fails");
        let from = dir.join("from.md");
        fs::write(&from, "precious\n").unwrap();
        let to = dir.join("dest/to.md");
        let err = move_with(&from, &to, &cross_device, &|a, b| fs::copy(a, b)).unwrap_err();
        assert!(err.contains("cross-device"), "{err}");
        assert_eq!(fs::read_to_string(&from).unwrap(), "precious\n");
        assert!(names(to.parent().unwrap()).is_empty());
    }

    #[test]
    fn the_copy_fallback_moves_through_a_temporary_name() {
        let dir = scratch("vibe", "archive-copy-ok");
        let from = dir.join("from.md");
        fs::write(&from, "payload\n").unwrap();
        let to = dir.join("dest/to.md");
        let renames = std::cell::RefCell::new(Vec::new());
        let rename = |a: &Path, b: &Path| -> io::Result<()> {
            renames.borrow_mut().push(b.to_path_buf());
            if renames.borrow().len() == 1 {
                return Err(io::Error::other("cross-device link"));
            }
            fs::rename(a, b)
        };
        move_with(&from, &to, &rename, &|a, b| fs::copy(a, b)).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "payload\n");
        assert!(!residue::exists(&from));
        assert_eq!(names(to.parent().unwrap()), ["to.md"]);
        assert_eq!(
            renames.borrow().len(),
            2,
            "direct rename, then temp into place"
        );
    }

    #[test]
    fn a_copy_that_differs_keeps_the_source() {
        let dir = scratch("vibe", "archive-copy-differs");
        let from = dir.join("from.md");
        fs::write(&from, "precious\n").unwrap();
        let to = dir.join("dest/to.md");
        // A copy that reports success but wrote less than the source holds.
        let short = |_: &Path, temp: &Path| -> io::Result<u64> {
            fs::write(temp, "pre")?;
            Ok(3)
        };
        let err = move_with(&from, &to, &cross_device, &short).unwrap_err();
        assert!(err.contains("differs"), "{err}");
        assert_eq!(fs::read_to_string(&from).unwrap(), "precious\n");
        assert!(names(to.parent().unwrap()).is_empty());
    }

    #[test]
    fn a_link_is_recreated_across_filesystems() {
        let dir = scratch("vibe", "archive-link");
        let from = dir.join("link.md");
        std::os::unix::fs::symlink("elsewhere.md", &from).unwrap();
        let to = dir.join("d/l.md");
        move_with(&from, &to, &cross_device, &|a, b| fs::copy(a, b)).unwrap();
        assert_eq!(fs::read_link(&to).unwrap(), Path::new("elsewhere.md"));
        assert!(!residue::exists(&from));
    }

    #[test]
    fn a_non_regular_source_is_refused_when_rename_fails() {
        let dir = scratch("vibe", "archive-non-regular");
        let from = dir.join("sock");
        let _socket = std::os::unix::net::UnixListener::bind(&from).unwrap();
        let err = move_with(&from, &dir.join("d/l.md"), &cross_device, &|a, b| {
            fs::copy(a, b)
        })
        .unwrap_err();
        assert!(err.contains("non-regular"), "{err}");
        assert!(residue::exists(&from));
    }
}
