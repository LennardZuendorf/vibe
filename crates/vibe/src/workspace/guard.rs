//! The one hard refusal of `remove` and `archive` (design §5.7): a workspace that is mid-flow.
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use vibe_core::dirs::Env;
use vibe_core::exit;
use vibe_flow::cursor;
use vibe_flow::paths::FlowPaths;

use super::git::{self, CheckoutIdentity, Directory};
use super::registry::{Entry, RegistryView};
use crate::flow::FlowEnv;

/// Resolve the existing ancestors of planned paths, including symlinks.
pub(super) fn future_path(path: &Path) -> Result<PathBuf, String> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(e)
            if e.kind() == ErrorKind::NotFound
                && fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound) =>
        {
            let parent = path
                .parent()
                .ok_or_else(|| format!("{}: {e}", path.display()))?;
            let leaf = path
                .file_name()
                .ok_or_else(|| format!("{}: {e}", path.display()))?;
            Ok(future_path(parent)?.join(leaf))
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Compare paths in both directions so an indirect operation cannot touch a
/// registered checkout through an ancestor or through a descendant.
pub(super) fn overlap(a: &Path, b: &Path) -> Result<bool, String> {
    if a.starts_with(b) || b.starts_with(a) {
        return Ok(true);
    }
    let a = future_path(a)?;
    let b = future_path(b)?;
    Ok(a.starts_with(&b)
        || b.starts_with(&a)
        || Directory::read(&a)
            .ok()
            .zip(Directory::read(&b).ok())
            .is_some_and(|(a, b)| a.same_object(&b)))
}

pub(super) fn check_destinations(
    view: &RegistryView,
    id: &str,
    destinations: &[&Path],
) -> Result<(), String> {
    for entry in &view.legacy.workspaces {
        if entry.id == id {
            continue;
        }
        for occupied in std::iter::once(entry.root.clone())
            .chain(entry.repos.iter().map(|repo| repo.path.clone()))
            .chain(claims_for(view, &entry.id).filter_map(CheckoutIdentity::linked_checkout))
        {
            for destination in destinations {
                if overlap(destination, &occupied)? {
                    return Err(format!(
                        "{} overlaps workspace {}",
                        destination.display(),
                        entry.id
                    ));
                }
            }
        }
        if let Some(root) = view.owned_roots.get(&entry.id)
            && root.inode != 0
            && !root.current()
        {
            for destination in destinations {
                if future_path(destination)?.ancestors().any(|ancestor| {
                    fs::symlink_metadata(ancestor).is_ok_and(|meta| {
                        meta.is_dir() && git::directory_key(&meta) == (root.device, root.inode)
                    })
                }) {
                    return Err(format!(
                        "{} overlaps workspace {}",
                        destination.display(),
                        entry.id
                    ));
                }
            }
        }
        if let Some(cleanup) = view.cleanup.get(&entry.id) {
            for occupied in &cleanup.destinations {
                for destination in destinations {
                    if overlap(destination, occupied)? {
                        return Err(format!(
                            "{} overlaps planned cleanup of {}",
                            destination.display(),
                            entry.id
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

fn claims_for<'a>(view: &'a RegistryView, id: &str) -> impl Iterator<Item = &'a CheckoutIdentity> {
    view.owned.get(id).into_iter().flatten().chain(
        view.registrations
            .get(id)
            .map(|registration| &registration.checkout),
    )
}

fn other_claims<'a>(
    view: &'a RegistryView,
    id: &'a str,
) -> impl Iterator<Item = (&'a str, &'a CheckoutIdentity)> {
    view.legacy
        .workspaces
        .iter()
        .filter(move |entry| entry.id != id)
        .flat_map(move |entry| claims_for(view, &entry.id).map(|claim| (entry.id.as_str(), claim)))
}

pub(super) fn protected_common(view: &RegistryView, id: &str, common: &Directory) -> bool {
    view.registrations
        .values()
        .any(|reg| reg.checkout.common.same_object(common))
        || view.owned.iter().any(|(owner, claims)| {
            owner != id
                && claims.iter().any(|checkout| {
                    checkout.common.same_object(common)
                        && !checkout.still_located()
                        && checkout.linked_checkout().is_none()
                })
        })
}

/// Only unavailable locators need a physical search through the cleanup tree.
pub(super) fn offline_directories(view: &RegistryView, id: &str) -> BTreeMap<(u64, u64), String> {
    other_claims(view, id)
        .map(|(owner, checkout)| (owner, &checkout.directory))
        .chain(
            view.owned_roots
                .iter()
                .filter(|(owner, _)| owner.as_str() != id)
                .map(|(owner, root)| (owner.as_str(), root)),
        )
        .filter(|(_, dir)| dir.inode != 0 && !dir.current())
        .map(|(owner, dir)| ((dir.device, dir.inode), owner.to_owned()))
        .collect()
}

/// Git does not track the new locator of an ordinary checkout moved as a
/// directory. Scan only cleanup trees, and never follow a directory symlink.
pub(super) fn check_cleanup_trees(
    roots: &[PathBuf],
    offline: &BTreeMap<(u64, u64), String>,
) -> Result<(), String> {
    if offline.is_empty() {
        return Ok(());
    }
    let mut pending = roots.to_vec();
    while let Some(path) = pending.pop() {
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => meta,
            Ok(_) => continue,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        if let Some(owner) = offline.get(&git::directory_key(&meta)) {
            return Err(format!(
                "{} overlaps checkout reserved by {owner}",
                path.display()
            ));
        }
        let children =
            fs::read_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        for child in children {
            let child = child.map_err(|error| format!("{}: {error}", path.display()))?;
            if child
                .file_type()
                .map_err(|error| format!("{}: {error}", child.path().display()))?
                .is_dir()
            {
                pending.push(child.path());
            }
        }
    }
    Ok(())
}

pub(super) fn check_owned_root(view: &RegistryView, entry: &Entry) -> Result<(), String> {
    let root = future_path(&entry.root)?;
    if let Some(claim) = view.owned_roots.get(&entry.id) {
        let occupied = match fs::symlink_metadata(&entry.root) {
            Ok(_) => !claim.current(),
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => return Err(format!("{}: {error}", entry.root.display())),
        };
        if claim.path != root || occupied {
            return Err(format!(
                "{} no longer resolves to the reserved owned workspace",
                entry.root.display()
            ));
        }
    }
    if view
        .owned
        .get(&entry.id)
        .into_iter()
        .flatten()
        .any(|checkout| checkout.directory.path.parent() != Some(root.as_path()))
    {
        return Err(format!(
            "{} no longer resolves to the reserved owned workspace",
            entry.root.display()
        ));
    }
    Ok(())
}

/// A cleanup target and its nearest enclosing Git checkout.
pub(super) struct CleanupTarget {
    path: PathBuf,
    physical: PathBuf,
    checkout: Option<CheckoutIdentity>,
}

impl CleanupTarget {
    pub fn read(path: &Path) -> Result<Self, String> {
        let physical = future_path(path)?;
        let checkout = if let Some(parent) = physical.ancestors().find(|path| path.is_dir())
            && super::git::is_repo(parent)
        {
            let root = super::git::toplevel(parent)?;
            Some(CheckoutIdentity::read(&root)?)
        } else {
            None
        };
        Ok(Self {
            path: path.to_owned(),
            physical,
            checkout,
        })
    }
}

/// Check the live target identities as well as persisted paths. A moved
/// checkout can be present at a path formerly reserved by an owned task.
pub(super) fn check_cleanup(
    view: &RegistryView,
    entry: &Entry,
    targets: &[CleanupTarget],
) -> Result<(), String> {
    check_owned_root(view, entry)?;
    let paths = targets
        .iter()
        .map(|target| target.path.as_path())
        .collect::<Vec<_>>();
    check_destinations(view, &entry.id, &paths)?;
    for target in targets {
        if future_path(&target.path)? != target.physical {
            return Err(format!(
                "{} changed during cleanup admission",
                target.path.display()
            ));
        }
        if let Some(checkout) = &target.checkout {
            if !checkout.still_located() {
                return Err(format!(
                    "{} changed during cleanup admission",
                    target.path.display()
                ));
            }
            if let Some((id, _)) =
                other_claims(view, &entry.id).find(|(_, claim)| claim.same_checkout(checkout))
            {
                return Err(format!(
                    "{} overlaps checkout reserved by {id}",
                    target.path.display()
                ));
            }
        }
        if let Some(repo) = entry.repos.iter().find(|repo| repo.path == target.path)
            && fs::symlink_metadata(&target.path).is_ok()
        {
            let mut expected = claims_for(view, &entry.id)
                .filter(|claim| {
                    claim
                        .directory
                        .path
                        .file_name()
                        .is_some_and(|name| name == repo.name.as_str())
                })
                .peekable();
            if expected.peek().is_some()
                && !expected.any(|claim| target.checkout.as_ref() == Some(claim))
            {
                return Err(format!(
                    "{} no longer holds the reserved owned checkout",
                    target.path.display()
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn check_checkout(
    view: &RegistryView,
    id: &str,
    branch: &str,
    identity: &CheckoutIdentity,
) -> Result<(), String> {
    check_destinations(view, id, &[&identity.directory.path])?;
    for (other, registration) in &view.registrations {
        if other != id
            && (registration.checkout.same_checkout(identity)
                || view.legacy.find(other).is_some_and(|entry| {
                    entry.branch == branch
                        && registration.checkout.common.same_object(&identity.common)
                }))
        {
            return Err(format!(
                "the checkout or branch is already reserved by {other}"
            ));
        }
    }
    for (other, checkouts) in &view.owned {
        if other != id
            && checkouts
                .iter()
                .any(|checkout| checkout.same_checkout(identity))
        {
            return Err(format!("the checkout is already reserved by {other}"));
        }
    }
    for (other, cleanup) in &view.cleanup {
        if other != id
            && cleanup
                .prune
                .iter()
                .any(|common| common.same_object(&identity.common))
        {
            return Err(format!("repository cleanup in progress for {other}"));
        }
    }
    Ok(())
}

/// Refuses when the workspace root, or any repository worktree, is not idle.
///
/// Every cursor is read through the flow tool's own reader, rooted at the folder that owns
/// it. An unreadable cursor refuses too: it cannot be treated as idle. The error is one line,
/// ready for `vibe: <msg>`; it names the root whose cursor is live, so the way out it offers
/// works.
pub fn mid_flow(env: &Env, entry: &Entry) -> Result<(), String> {
    let roots =
        std::iter::once(entry.root.as_path()).chain(entry.repos.iter().map(|r| r.path.as_path()));
    for root in roots {
        let paths = FlowPaths::resolve(Some(root), None, root, &FlowEnv(env));
        match cursor::read_cursor(&paths) {
            Ok(c) if c.flow == "idle" => {}
            Ok(c) => {
                return Err(format!(
                    "refused: {} is mid-flow ({}) — finish with compound or run: vibe flow --root {} state set idle",
                    entry.id,
                    c.state,
                    root.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "refused: {} has an unreadable flow cursor and cannot be treated as idle: {e}",
                    entry.id
                ));
            }
        }
    }
    Ok(())
}

/// Prints a failure as one `vibe: <msg>` line and maps the result to an exit code.
pub(super) fn finish(result: Result<(), String>, err: &mut dyn Write) -> u8 {
    match result {
        Ok(()) => exit::OK,
        Err(msg) => {
            let _ = writeln!(err, "vibe: {}", super::start::one_line(&msg));
            exit::FINDINGS
        }
    }
}
