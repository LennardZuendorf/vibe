//! `vibe task remove` (design §5.7).
//!
//! The only hard refusals are a workspace that is mid-flow ([`guard::mid_flow`]) and a
//! registry entry or folder that is not what `task start` made ([`preflight`]). Uncommitted
//! and git-ignored files warn, naming every path, and then go with their worktree.
//!
//! Order: [`preflight`] (nothing changed yet), warn, read the cursors once more, remove the
//! repository worktrees, remove only the recognised workspace files, then drop the registry
//! entry last. Nothing is deleted through a symlink: links are removed, never followed.
//!
//! Locks: the per-workspace lock is held for the command. Reserve cleanup under
//! the registry lock and release it before running Git or moving files.
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use vibe_core::dirs::Env;
use vibe_core::exit;

use super::id;
use super::layout::{self, Layout};
use super::registry::{self, Cleanup, Entry};
use super::residue;
use super::start::{lock_workspace, one_line};
use super::{git, guard};
use crate::paths::Paths;

/// Runs `vibe task remove <id>`; returns the exit code. Warnings go to `err`.
pub fn run(env: &Env, paths: &Paths, id: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if let Err(msg) = id::validate(id) {
        let _ = writeln!(err, "vibe: {}", one_line(&msg));
        return exit::USAGE;
    }
    let result = lock_workspace(paths, id, "remove").and_then(|_held| {
        // The slow work runs under the workspace lock only; the registry lock is taken for the
        // read and again for the final write, so a concurrent `task start other` is not starved.
        let entry = owned_entry(paths, id)?;
        preflight(env, &entry)?;
        let cleanup = reserve_cleanup(paths, &entry, &[], &[])?;
        execute(env, paths, &entry, &cleanup, out, err)?;
        drop_entry(paths, &entry, "removed")
    });
    guard::finish(result, err)
}

pub(super) fn owned_entry(paths: &Paths, id: &str) -> Result<Entry, String> {
    let view = registry::load_view(paths)?;
    view.legacy
        .find(id)
        .cloned()
        .ok_or_else(|| format!("no workspace {id:?}"))
}

pub(super) struct CleanupPermit {
    pub archive: Vec<PathBuf>,
    prune: BTreeMap<String, git::Directory>,
    stale: BTreeMap<String, git::CheckoutIdentity>,
    checked: Vec<guard::CleanupTarget>,
    scan_roots: Vec<PathBuf>,
}

impl CleanupPermit {
    pub fn verify(&self, paths: &Paths, entry: &Entry) -> Result<(), String> {
        let view = registry::load_view(paths)?;
        guard::check_cleanup(&view, entry, &self.checked)?;
        guard::check_cleanup_trees(
            &self.scan_roots,
            &guard::offline_directories(&view, &entry.id),
        )
    }
}

/// Own paths already have a durable reservation. Archive targets and any
/// repo-wide prunes need a separate reservation before their effects.
pub(super) fn reserve_cleanup(
    paths: &Paths,
    entry: &Entry,
    archive_roots: &[PathBuf],
    written_paths: &[&Path],
) -> Result<CleanupPermit, String> {
    let prune = entry
        .repos
        .iter()
        .filter(|repo| {
            fs::symlink_metadata(&repo.path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
        })
        .filter_map(|repo| {
            git::common_directory(&repo.main_checkout)
                .ok()
                .map(|directory| (repo.name.clone(), directory))
        })
        .collect::<BTreeMap<_, _>>();
    let archive_destinations = written_paths
        .iter()
        .map(|path| guard::future_path(path))
        .collect::<Result<Vec<_>, _>>()?;
    for destination in &archive_destinations {
        if guard::overlap(destination, &entry.root)? {
            return Err(format!(
                "archive destination {} overlaps its removal tree",
                destination.display()
            ));
        }
    }
    let targets = std::iter::once(entry.root.as_path())
        .chain(entry.repos.iter().map(|repo| repo.path.as_path()))
        .chain(archive_roots.iter().map(PathBuf::as_path))
        .chain(archive_destinations.iter().map(PathBuf::as_path))
        .map(guard::CleanupTarget::read)
        .collect::<Result<Vec<_>, _>>()?;
    let scan_roots = std::iter::once(guard::future_path(&entry.root))
        .chain(archive_roots.iter().map(|path| guard::future_path(path)))
        .collect::<Result<Vec<_>, _>>()?;
    let snapshot = registry::load_view(paths)?;
    let offline = guard::offline_directories(&snapshot, &entry.id);
    guard::check_cleanup_trees(&scan_roots, &offline)?;
    registry::update_view(paths, |view| {
        if view.legacy.find(&entry.id) != Some(entry) {
            return Err(format!("{} changed before cleanup reservation", entry.id));
        }
        guard::check_cleanup(view, entry, &targets)?;
        if guard::offline_directories(view, &entry.id) != offline {
            return Err(
                "protected checkout locators changed during cleanup admission; retry".into(),
            );
        }
        for (original, resolved) in written_paths.iter().zip(&archive_destinations) {
            if guard::future_path(original)? != *resolved {
                return Err("the archive destination changed before reservation".into());
            }
        }
        let mut stale = BTreeMap::new();
        for repo in &entry.repos {
            if let Some(common) = prune.get(&repo.name)
                && let Some(claim) = view
                    .owned
                    .get(&entry.id)
                    .into_iter()
                    .flatten()
                    .find(|claim| claim.common == *common && claim.claims_missing_path(&repo.path))
            {
                stale.insert(repo.name.clone(), claim.clone());
            }
        }
        let prune = prune
            .into_iter()
            .filter(|(name, _)| !stale.contains_key(name))
            .filter(|(_, common)| {
                common.current() && !guard::protected_common(view, &entry.id, common)
            })
            .collect::<BTreeMap<_, _>>();
        // Reserve the entire enclosing archive destination so a checkout
        // cannot appear under a newly created destination between file moves.
        let destinations = archive_roots
            .iter()
            .filter(|root| written_paths.iter().any(|path| path.starts_with(root)))
            .map(|path| guard::future_path(path))
            .collect::<Result<Vec<_>, _>>()?;
        if !destinations.is_empty() || !prune.is_empty() {
            view.v2 = true;
            view.cleanup.insert(
                entry.id.clone(),
                Cleanup {
                    destinations: destinations
                        .into_iter()
                        .chain(archive_destinations.iter().cloned())
                        .collect(),
                    prune: prune.values().cloned().collect(),
                },
            );
        }
        Ok(CleanupPermit {
            archive: archive_destinations,
            prune,
            stale,
            checked: targets,
            scan_roots,
        })
    })
}

/// Drops `entry` from the registry once its workspace is gone. Under the registry lock it first
/// checks that the entry is still exactly what the command read: every writer of an entry holds
/// the workspace lock, so a difference means a hand edit, and the command stops rather than
/// overwrite it.
pub(super) fn drop_entry(paths: &Paths, entry: &Entry, verb: &str) -> Result<(), String> {
    registry::update_view(paths, |view| {
        if view.legacy.find(&entry.id) != Some(entry) {
            return Err(format!(
                "{} changed in the registry while it was being {verb} — the registry was left as it is; inspect it before re-running",
                entry.id
            ));
        }
        view.legacy.workspaces.retain(|e| e.id != entry.id);
        view.owned.remove(&entry.id);
        view.owned_roots.remove(&entry.id);
        view.cleanup.remove(&entry.id);
        Ok(())
    })
}

/// Everything that can refuse a removal, checked before anything is changed: the paths in the
/// registry entry, the flow cursors, and files the workspace did not create. `archive` runs it
/// before it moves a single file, so a refusal leaves the workspace whole.
pub(super) fn preflight(env: &Env, entry: &Entry) -> Result<(), String> {
    check_paths(env, entry)?;
    guard::mid_flow(env, entry)?;
    let strays = unrecognised(entry)?;
    if !strays.is_empty() {
        return Err(leftover(entry, &strays));
    }
    Ok(())
}

/// Removes the worktrees and the recognised workspace files of `entry`; the caller drops the
/// registry entry afterwards.
pub(super) fn execute(
    env: &Env,
    paths: &Paths,
    entry: &Entry,
    cleanup: &CleanupPermit,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), String> {
    preflight(env, entry)?;
    warn_uncommitted(entry, err)?;
    // The cursors are read once more immediately before the first deletion: a flow started
    // while the warnings were printed still refuses.
    guard::mid_flow(env, entry)?;
    cleanup.verify(paths, entry)?;

    for repo in &entry.repos {
        let target = guard::CleanupTarget::read(&repo.path)?;
        let view = registry::load_view(paths)?;
        guard::check_cleanup(&view, entry, &[target])?;
        guard::check_cleanup_trees(
            std::slice::from_ref(&repo.path),
            &guard::offline_directories(&view, &entry.id),
        )?;
        remove_worktree(
            &repo.name,
            &repo.path,
            &repo.main_checkout,
            cleanup.prune.get(&repo.name),
            cleanup.stale.get(&repo.name),
            err,
        )?;
    }
    let view = registry::load_view(paths)?;
    guard::check_cleanup_trees(
        std::slice::from_ref(&entry.root),
        &guard::offline_directories(&view, &entry.id),
    )?;
    remove_workspace_files(entry)?;
    let left = remaining(&entry.root)?;
    if !left.is_empty() {
        return Err(leftover(entry, &left));
    }
    match fs::remove_dir(&entry.root) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", entry.root.display())),
    }
    let _ = writeln!(out, "removed {}", entry.id);
    Ok(())
}

/// The registry is a file on disk: refuse anything that is not exactly what `task start`
/// made. The root is `<workspaces root>/<id>`, every worktree is `<root>/<repo name>`, no path
/// has a `..`, and neither the root nor a worktree folder is a symlink.
fn check_paths(env: &Env, entry: &Entry) -> Result<(), String> {
    let root = entry.root.as_path();
    let bad = |what: String| Err(format!("refused: {what}"));
    if !root.is_absolute() || has_parent_dir(root) {
        return bad(format!(
            "workspace root {} is not an absolute path without '..'",
            root.display()
        ));
    }
    let base = layout::workspaces_root(env)?;
    let parent_ok = root
        .parent()
        .is_some_and(|p| canonical(p) == canonical(&base));
    let named_for_id = root.file_name().and_then(|n| n.to_str()) == Some(entry.id.as_str());
    if named_for_id && !parent_ok {
        // The entry is shaped as `task start` made it, but under another workspaces root: the
        // environment moved, not the registry.
        let stored = root.parent().unwrap_or(root);
        return bad(format!(
            "workspace root {} is under {}, but the current workspaces root is {} — VIBE_WORKSPACES or HOME changed since {} was created; restore it to {} and re-run",
            root.display(),
            stored.display(),
            base.display(),
            entry.id,
            stored.display()
        ));
    }
    if !named_for_id || !parent_ok {
        return bad(format!(
            "workspace root {} is not {}/{} — the registry entry was edited; fix or delete it by hand",
            root.display(),
            base.display(),
            entry.id
        ));
    }
    if fs::symlink_metadata(root).is_ok_and(|m| m.file_type().is_symlink()) {
        return bad(format!(
            "workspace root {} is a symlink — kept",
            root.display()
        ));
    }
    for repo in &entry.repos {
        let wanted = root.join(&repo.name);
        let single = Path::new(&repo.name).components().count() == 1
            && matches!(
                Path::new(&repo.name).components().next(),
                Some(Component::Normal(_))
            );
        if !single || repo.path != wanted || has_parent_dir(&repo.path) {
            return bad(format!(
                "{}: worktree {} is not {} — the registry entry was edited; fix or delete it by hand",
                repo.name,
                repo.path.display(),
                wanted.display()
            ));
        }
        if !repo.main_checkout.is_absolute() {
            return bad(format!(
                "{}: main checkout {} is not an absolute path",
                repo.name,
                repo.main_checkout.display()
            ));
        }
        match fs::symlink_metadata(&repo.path) {
            Ok(m) if m.file_type().is_symlink() => {
                return bad(format!(
                    "{}: {} is a symlink, not a worktree folder — kept",
                    repo.name,
                    repo.path.display()
                ));
            }
            Ok(m) if !m.is_dir() => {
                return bad(format!(
                    "{}: {} is not a worktree folder — kept",
                    repo.name,
                    repo.path.display()
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", repo.path.display())),
        }
    }
    Ok(())
}

fn has_parent_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

/// The canonical form of `path`, or `path` itself when it does not exist.
fn canonical(path: &Path) -> std::path::PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn leftover(entry: &Entry, names: &[String]) -> String {
    format!(
        "{} holds files the workspace did not create: {} — kept; move or delete them, then re-run remove",
        entry.root.display(),
        names.join(", ")
    )
}

/// What a top-level name in the workspace root is.
enum Kind {
    /// A repository worktree folder; git removes it.
    Worktree,
    /// A file or folder the workspace creates, removed as a whole.
    Owned,
    /// A folder the workspace creates but shares (`.agents`, `docs`).
    Shared,
    /// Anything else.
    Stray,
}

fn classify(entry: &Entry, name: &str, path: &Path) -> Kind {
    let is_dir = fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    if entry.repos.iter().any(|r| r.name == name) {
        return Kind::Worktree;
    }
    if is_finder_file(path) {
        return Kind::Owned;
    }
    match name {
        ".vibe" | "spec" => Kind::Owned,
        "AGENTS.md" | "CLAUDE.md" | "brief.md" if !is_dir => Kind::Owned,
        ".agents" if is_dir => Kind::Shared,
        "docs" if is_dir && !entry.repos.iter().any(layout::takes_docs) => Kind::Shared,
        _ => Kind::Stray,
    }
}

fn is_finder_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| residue::is_finder_file(path, &meta))
}

/// Whether `inner` is what the workspace itself puts in its shared folder `name`: the flow link
/// in `.agents`, and the real folder of designs and plans in `docs`.
fn owns_inner(name: &str, inner: &str, path: &Path) -> bool {
    let is_dir = fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    match (name, inner) {
        ("docs", ".DS_Store") => is_finder_file(path),
        (".agents", "flow") => !is_dir,
        ("docs", "superpowers") => is_dir,
        _ => false,
    }
}

/// Top-level names (and `.agents/<x>`, `docs/<x>`) that the workspace did not create, sorted.
fn unrecognised(entry: &Entry) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (name, path) in entries(&entry.root)? {
        match classify(entry, &name, &path) {
            Kind::Worktree | Kind::Owned => {}
            Kind::Stray => out.push(name),
            Kind::Shared => {
                for (inner, inner_path) in entries(&path)? {
                    if !owns_inner(&name, &inner, &inner_path) {
                        out.push(format!("{name}/{inner}"));
                    }
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Everything still in the workspace root, sorted.
fn remaining(root: &Path) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = entries(root)?.into_iter().map(|(name, _)| name).collect();
    names.sort();
    Ok(names)
}

/// The entries of `dir` as (name, path); a missing folder has none.
fn entries(dir: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut out = Vec::new();
    for item in read {
        let item = item.map_err(|e| format!("{}: {e}", dir.display()))?;
        out.push((item.file_name().to_string_lossy().into_owned(), item.path()));
    }
    Ok(out)
}

/// Names every uncommitted and every git-ignored file that will be lost, and points at
/// `archive` when task spec is among them.
fn warn_uncommitted(entry: &Entry, err: &mut dyn Write) -> Result<(), String> {
    let mut spec_at_risk = false;
    for repo in &entry.repos {
        if !repo.path.is_dir() {
            continue;
        }
        let root = residue::spec_root(&repo.path).map_err(|e| format!("{}: {e}", repo.name))?;
        let changes = super::git::changes(&repo.path).map_err(|e| format!("{}: {e}", repo.name))?;
        // A tracked file that is already gone is not lost by removing the worktree.
        let paths: Vec<String> = changes
            .into_iter()
            .map(|c| c.path)
            .filter(|rel| residue::exists(&repo.path.join(rel)))
            .collect();
        spec_at_risk |= warn_files(
            err,
            &repo.name,
            "uncommitted files",
            paths,
            &entry.id,
            root.as_deref(),
        );
        let ignored = ignored_to_warn(&repo.path, root.as_deref())
            .map_err(|e| format!("{}: {e}", repo.name))?;
        spec_at_risk |= warn_files(
            err,
            &repo.name,
            "ignored paths",
            ignored,
            &entry.id,
            root.as_deref(),
        );
    }
    let layout = Layout {
        root: entry.root.clone(),
    };
    for (name, folder) in residue::workspace_folders(&layout, &entry.repos) {
        let files = residue::workspace_files(&folder)?;
        if files.is_empty() {
            continue;
        }
        let _ = writeln!(err, "warn: workspace {name} holds {} files:", files.len());
        for file in &files {
            let rel = file.strip_prefix(&entry.root).unwrap_or(file);
            let _ = writeln!(err, "  spec  {}", rel.display());
        }
        spec_at_risk = true;
    }
    if spec_at_risk {
        let _ = writeln!(
            err,
            "warn: spec files will be lost — to keep them run: vibe task archive {}",
            entry.id
        );
    }
    Ok(())
}

/// The ignored paths that will be lost, for the warning: spec files one by one (archive decides
/// per file), everything else with a wholly ignored folder as one `name/` entry. A build
/// folder is one line, not one per file.
fn ignored_to_warn(worktree: &Path, root: Option<&str>) -> Result<Vec<String>, String> {
    let mut out = super::git::ignored_spec(worktree, root)?;
    out.extend(
        super::git::ignored_collapsed(worktree, root)?
            .into_iter()
            .filter(|p| !residue::is_spec_path(p, root)),
    );
    Ok(out)
}

/// Prints one `warn:` block naming `paths` (sorted); returns whether task spec is among them.
fn warn_files(
    err: &mut dyn Write,
    repo: &str,
    kind: &str,
    mut paths: Vec<String>,
    id: &str,
    root: Option<&str>,
) -> bool {
    if paths.is_empty() {
        return false;
    }
    paths.sort();
    let _ = writeln!(err, "warn: {repo} has {} {kind}:", paths.len());
    for rel in &paths {
        let tag = if residue::is_spec_path(rel, root) {
            "spec "
        } else {
            "other"
        };
        let _ = writeln!(err, "  {tag} {rel}");
    }
    paths.iter().any(|p| residue::is_task_spec(p, id, root))
}

/// Removes one repository worktree with git. A folder the user already deleted is done once
/// git has dropped its registration, so that a later `task start` can reuse the branch.
fn remove_worktree(
    name: &str,
    path: &Path,
    main: &Path,
    prune: Option<&git::Directory>,
    stale: Option<&git::CheckoutIdentity>,
    err: &mut dyn Write,
) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => super::git::worktree_remove(main, path)
            .map_err(|e| format!("{name}: cannot remove worktree {}: {e}", path.display())),
        Ok(_) => Err(format!(
            "{name}: {} is not a worktree folder — kept",
            path.display()
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Some(claim) = stale {
                if !claim.claims_missing_path(path)
                    || !git::common_directory(main).is_ok_and(|common| common == claim.common)
                {
                    return Err(format!(
                        "{name}: stale worktree registration changed during cleanup"
                    ));
                }
                return git::worktree_remove(main, path).map_err(|e| {
                    format!(
                        "{name}: cannot remove stale worktree registration {}: {e}",
                        path.display()
                    )
                });
            }
            if let Some(permit) = prune
                && permit.current()
                && git::common_directory(main).is_ok_and(|found| found == *permit)
                && let Err(why) = git::worktree_prune(main)
            {
                let _ = writeln!(
                    err,
                    "warn: {name}: could not prune the stale worktree registration in {}: {}",
                    main.display(),
                    one_line(&why)
                );
            }
            Ok(())
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Removes the recognised workspace files; links are removed, never followed.
fn remove_workspace_files(entry: &Entry) -> Result<(), String> {
    for (name, path) in entries(&entry.root)? {
        match classify(entry, &name, &path) {
            Kind::Owned => remove_tree(&path)?,
            Kind::Shared => {
                for (inner, inner_path) in entries(&path)? {
                    if owns_inner(&name, &inner, &inner_path) {
                        remove_tree(&inner_path)?;
                    }
                }
                // Only an empty folder goes; anything else was reported by the scan.
                let _ = fs::remove_dir(&path);
            }
            Kind::Worktree | Kind::Stray => {}
        }
    }
    Ok(())
}

/// Deletes a file, a link, or a folder tree, never following a symlink.
fn remove_tree(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let result = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    result.map_err(|e| format!("{}: {e}", path.display()))
}
