//! The scratch copy a review agent works in: `git worktree add --detach` at HEAD
//! plus an overlay of the live tree's modified and untracked, non-ignored files.
//!
//! It lives under the vibe state directory, never inside the builder's tree, and
//! is only handed out after its tracked-and-untracked digest equals the live one.
//! Then every symlink that leads out of it is replaced: the diff under review is
//! untrusted, and a review agent may follow a link.
use crate::candidate::{
    excluded, git_command, is_nested_repository, snapshot_tracked_untracked, staged_removals,
};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use vibe_core::dirs::{Env, Kind};

/// A scratch worktree. Dropping it removes the worktree and its directory.
#[derive(Debug)]
pub struct Scratch {
    root: PathBuf,
    path: PathBuf,
    run_dir: PathBuf,
    ignored: Vec<String>,
    commit: Option<String>,
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git_command(root)
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// Held while a copy enters a run directory, the directory becomes a git root
/// or it is removed, so that no removal takes the root from under a new copy.
static RUN_DIRS: Mutex<()> = Mutex::new(());

fn run_dirs() -> MutexGuard<'static, ()> {
    RUN_DIRS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Make `dir` a git work tree of its own unless it is one, so that a host that
/// looks for the project root finds it here and never in an ancestor. Public
/// for the host canaries.
#[doc(hidden)]
pub fn make_git_root(dir: &Path) -> Result<(), String> {
    let _held = run_dirs();
    if fs::symlink_metadata(dir.join(".git")).is_ok() {
        return Ok(());
    }
    git(dir, &["init", "-q", "--template="]).map(drop)
}

/// Remove a run directory once its last copy is gone, with the git directory
/// [`make_git_root`] left in it.
fn remove_run_dir(run_dir: &Path) {
    let only_git = fs::read_dir(run_dir)
        .is_ok_and(|entries| entries.flatten().all(|e| e.file_name() == ".git"));
    if only_git {
        let _ = fs::remove_dir_all(run_dir.join(".git"));
        let _ = fs::remove_dir(run_dir);
    }
}

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// FNV-1a over the canonical root: short, and stable across runs and toolchains.
fn repo_key(root: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in root.to_string_lossy().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn split(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect()
}

/// Whether the index marks a tracked file as left out of the work tree.
fn has_skipped_files(root: &Path) -> Result<bool, String> {
    let listed = split(&git(root, &["ls-files", "-t", "-z"])?);
    Ok(listed.iter().any(|entry| entry.starts_with("S ")))
}

fn safe_rel(rel: &str) -> Result<(), String> {
    let p = Path::new(rel);
    if p.is_absolute()
        || p.components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(format!("unsafe path {rel:?}"));
    }
    Ok(())
}

fn clear(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path).map_err(|e| e.to_string()),
        Ok(_) => fs::remove_file(path).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// True when a directory above `rel` is a symlink, so `base.join(rel)` is not inside `base`.
fn through_link(base: &Path, rel: &str) -> bool {
    Path::new(rel)
        .ancestors()
        .skip(1)
        .filter(|p| !p.as_os_str().is_empty())
        .any(|p| fs::symlink_metadata(base.join(p)).is_ok_and(|m| m.file_type().is_symlink()))
}

/// Linux follows 40 links in one lookup; a longer chain counts as a loop.
const MAX_HOPS: usize = 40;

/// Whether every step of following the link stays under `root` and ends at an
/// existing entry. `root` is canonical and `link` is under it with real parents.
/// A chain that leaves and comes back counts as leaving, as does a dangling or
/// looping one.
fn stays_inside(root: &Path, link: &Path) -> bool {
    let mut at = link.to_path_buf();
    let mut todo: Vec<std::ffi::OsString> = Vec::new();
    let mut hops = 0;
    loop {
        let Ok(meta) = fs::symlink_metadata(&at) else {
            return false;
        };
        if meta.file_type().is_symlink() {
            hops += 1;
            let Ok(target) = fs::read_link(&at) else {
                return false;
            };
            if hops > MAX_HOPS {
                return false;
            }
            let rest = if target.is_absolute() {
                let Ok(rest) = target.strip_prefix(root) else {
                    return false;
                };
                at = root.to_path_buf();
                rest
            } else {
                at.pop();
                target.as_path()
            };
            todo.extend(rest.components().rev().map(|c| c.as_os_str().to_owned()));
            continue;
        }
        let Some(next) = todo.pop() else {
            return true;
        };
        if !meta.is_dir() {
            return false;
        }
        if next == ".." {
            if at == root {
                return false;
            }
            at.pop();
        } else if next != "." {
            at.push(next);
        }
    }
}

/// Make a checked copy safe to hand out: no link leads out of it, and no file
/// has a name in `reserved`. Public for the host canaries.
#[doc(hidden)]
pub fn finish_copy(root: &Path, reserved: &[&str]) -> Result<(), String> {
    neutralise_links(root)?;
    hide_reserved(root, reserved)
}

/// What [`hide_reserved`] adds to a name.
const HIDDEN: &str = ".vibe-data";

/// The path in the change of a file an agent read in its copy: each component
/// [`hide_reserved`] renamed gets its own name back. A path the change itself
/// has, or that names nothing in `root`, is returned as it is.
pub(crate) fn original_name(root: &Path, reserved: &[&str], file: &str) -> String {
    let there = |rel: &str| fs::symlink_metadata(root.join(rel)).is_ok();
    // Part by part against the real tree, so a suffix the source already had
    // stays.
    let mut original = String::new();
    for part in file.split('/') {
        let kept = format!("{original}{part}");
        let next = match part.strip_suffix(HIDDEN) {
            Some(name)
                if reserved.iter().any(|r| name.eq_ignore_ascii_case(r))
                    && safe_rel(&kept).is_ok()
                    && !there(&kept) =>
            {
                format!("{original}{name}")
            }
            _ => kept,
        };
        original = format!("{next}/");
    }
    original.pop();
    if original != file && safe_rel(&original).is_ok() && !there(file) && there(&original) {
        original
    } else {
        file.to_string()
    }
}

/// Rename every entry named in `reserved`, in any letter case, to
/// `<name>.vibe-data`, so a host that loads that name finds none. A copy that
/// already holds that name is refused: the reviewer is told to read it.
fn hide_reserved(root: &Path, reserved: &[&str]) -> Result<(), String> {
    if reserved.is_empty() {
        return Ok(());
    }
    let mut found = Vec::new();
    walk(root, root, &mut found, &|entry, _| {
        let name = entry.file_name();
        reserved.iter().any(|r| name.eq_ignore_ascii_case(r))
    })?;
    found.sort_unstable();
    // Deepest first, so a renamed directory never strands a path below it.
    for path in found.into_iter().rev() {
        let failed = |e: std::io::Error| format!("rename {}: {e}", path.display());
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(HIDDEN);
        let to = path.with_file_name(&name);
        if fs::symlink_metadata(&to).is_ok() {
            let taken = to.strip_prefix(root).unwrap_or(&to);
            return Err(format!(
                "the change ships {}, the name review gives its own copy of a file beside it",
                taken.display()
            ));
        }
        fs::rename(&path, &to).map_err(failed)?;
    }
    Ok(())
}

/// Every entry under `dir` that `wanted` picks, without following a link. The
/// `.git` of `root` is skipped.
fn walk(
    root: &Path,
    dir: &Path,
    out: &mut Vec<PathBuf>,
    wanted: &dyn Fn(&fs::DirEntry, fs::FileType) -> bool,
) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("scan {}: {e}", dir.display());
    for entry in fs::read_dir(dir).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        if dir == root && entry.file_name() == ".git" {
            continue;
        }
        let kind = entry.file_type().map_err(failed)?;
        if wanted(&entry, kind) {
            out.push(entry.path());
        }
        if kind.is_dir() {
            walk(root, &entry.path(), out, wanted)?;
        }
    }
    Ok(())
}

/// Replace each symlink under `root` that does not stay inside it with a plain
/// file naming its target. Returns the replaced paths, relative and sorted.
pub(crate) fn neutralise_links(root: &Path) -> Result<Vec<String>, String> {
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let mut links = Vec::new();
    walk(&root, &root, &mut links, &|_, kind| kind.is_symlink())?;
    // Judge all links before changing any, so the order cannot change a verdict.
    links.retain(|link| !stays_inside(&root, link));
    links.sort_unstable();
    let mut replaced = Vec::new();
    for link in links {
        let rel = link.strip_prefix(&root).map_err(|e| e.to_string())?;
        let failed = |e: std::io::Error| format!("replace link {}: {e}", rel.display());
        let target = fs::read_link(&link).map_err(failed)?;
        let mut text = b"symlink to ".to_vec();
        text.extend_from_slice(target.as_os_str().as_encoded_bytes());
        text.extend_from_slice(b" (not followed by review)");
        fs::remove_file(&link).map_err(failed)?;
        // `create_new` never writes through anything already at the path.
        fs::File::create_new(&link)
            .and_then(|mut f| f.write_all(&text))
            .map_err(failed)?;
        replaced.push(rel.display().to_string());
    }
    Ok(replaced)
}

fn copy_entry(from: &Path, to: &Path) -> Result<(), String> {
    clear(to)?;
    if let Some(parent) = to.parent() {
        // A parent that is a file in the checkout but a directory live.
        let mut p = parent;
        while !p.exists() {
            match p.parent() {
                Some(up) => p = up,
                None => break,
            }
        }
        if p.exists() && !p.is_dir() {
            clear(p)?;
        }
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let meta = fs::symlink_metadata(from).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, to).map_err(|e| e.to_string());
        #[cfg(not(unix))]
        {
            let _ = target;
            return Err("symlinks are not supported here".to_string());
        }
    }
    if meta.is_file() {
        // `fs::copy` carries the permission bits the digest frames.
        fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
    } else {
        Err(format!("unsupported entry {}", from.display()))
    }
}

/// One agent's own directory, mode 0700. It sits beside the scratch runs, so
/// no agent's working directory holds it. Dropping it removes it.
#[derive(Debug)]
pub(crate) struct Private {
    path: PathBuf,
}

impl Private {
    pub(crate) fn create(
        roots: &[&Path],
        run_id: &str,
        role: &str,
        env: &Env,
    ) -> Result<Private, String> {
        if !name_ok(run_id) || !name_ok(role) {
            return Err(format!("{run_id:?}/{role:?} is not a safe name"));
        }
        let roots = roots
            .iter()
            .map(|r| fs::canonicalize(r).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        let first = roots.first().ok_or("no worktree to review")?;
        let parent = state_dir(env)?.join("review-private");
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        let failed = |e: std::io::Error| format!("private directory: {e}");
        builder.recursive(true).create(&parent).map_err(failed)?;
        let parent = fs::canonicalize(&parent).map_err(failed)?;
        if roots.iter().any(|r| parent.starts_with(r)) {
            return Err("private directory must not be inside the repository".into());
        }
        let path = parent.join(format!("{}-{run_id}-{role}", repo_key(first)));
        builder.recursive(false).create(&path).map_err(failed)?;
        Ok(Private { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn state_dir(env: &Env) -> Result<PathBuf, String> {
    env.app_dir("VIBE_STATE", Kind::State, "vibe")
        .map_err(|e| e.to_string())
}

impl Scratch {
    pub fn create(root: &Path, run_id: &str, role: &str, env: &Env) -> Result<Scratch, String> {
        create_with_overlay_filter(root, run_id, role, env, &|_| false)
    }

    /// A copy of `root` in the run directory of `primary`, so the copies of
    /// every reviewed worktree are siblings. `role` must be unique among them.
    pub(crate) fn create_beside(
        primary: &Path,
        root: &Path,
        run_id: &str,
        role: &str,
        env: &Env,
        reserved: &[&str],
    ) -> Result<Scratch, String> {
        create_at(primary, root, run_id, role, env, &|_| false, reserved)
    }

    pub(crate) fn branch_point(
        root: &Path,
        revision: &str,
        private: &Private,
    ) -> Result<Self, String> {
        let scratch = Self::at_revision(root, revision, private, "branch-point", false)?;
        finish_copy(scratch.path(), &[])?;
        Ok(scratch)
    }

    pub(crate) fn empty_at_head(root: &Path, private: &Private) -> Result<Self, String> {
        Self::at_revision(root, "HEAD", private, "index-view", true)
    }

    fn at_revision(
        root: &Path,
        revision: &str,
        private: &Private,
        name: &str,
        no_checkout: bool,
    ) -> Result<Self, String> {
        let path = private.path().join(name);
        let target = path.to_str().ok_or("review snapshot path is not UTF-8")?;
        let mut args = vec!["worktree", "add", "--detach"];
        if no_checkout {
            args.push("--no-checkout");
        }
        args.extend([target, revision]);
        git(root, &args)?;
        Ok(Self {
            root: root.to_owned(),
            path,
            run_dir: private.path().to_owned(),
            ignored: Vec::new(),
            commit: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Top-level ignored entries that exist live and were not copied.
    pub fn ignored_files_not_copied(&self) -> &[String] {
        &self.ignored
    }

    /// The commit whose content this copy is. `None` when anything uncommitted
    /// was laid over it, as no commit then describes what was reviewed.
    pub fn commit(&self) -> Option<&str> {
        self.commit.as_deref()
    }

    /// Removes the worktree and its directory. Safe to call more than once.
    pub fn remove(&mut self) {
        let path = self.path.display().to_string();
        let _ = git(&self.root, &["worktree", "remove", "--force", &path]);
        let _ = clear(&self.path);
        let _ = git(&self.root, &["worktree", "prune"]);
        let _held = run_dirs();
        remove_run_dir(&self.run_dir);
    }

    /// Take what the live index removed out of the copy's index, or the copy
    /// would count as missing files that the live tree no longer has.
    fn mark_staged_removals(&self, root: &Path) -> Result<(), String> {
        let removed = split(&staged_removals(root)?.join(&0));
        for some in removed.chunks(200) {
            let mut args = vec!["update-index", "--force-remove", "--"];
            args.extend(some.iter().map(String::as_str));
            git(&self.path, &args)?;
        }
        Ok(())
    }

    /// Tell the copy's index which files the live index added. Without that a
    /// copy of one under an output tree or a `.gitignore` rule counts as
    /// untracked or ignored there, and the comparison below would miss it.
    fn mark_staged_additions(&self, root: &Path) -> Result<(), String> {
        let added = split(&git(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "--no-renames",
                "--diff-filter=A",
                "-z",
                "HEAD",
            ],
        )?);
        // An addition where HEAD has a directory would drop the files below it
        // from the copy's index, and with them the refusal of a path under a link.
        let dirs = split(&git(
            root,
            &["ls-tree", "-r", "-d", "-z", "--name-only", "HEAD"],
        )?);
        let present: Vec<&str> = added
            .iter()
            .filter(|n| !dirs.contains(n))
            .map(String::as_str)
            .filter(|n| fs::symlink_metadata(self.path.join(n)).is_ok_and(|m| !m.is_dir()))
            .collect();
        for some in present.chunks(200) {
            let mut args = vec!["--literal-pathspecs", "add", "--intent-to-add", "-f", "--"];
            args.extend_from_slice(some);
            git(&self.path, &args)?;
        }
        Ok(())
    }

    fn fill(
        &mut self,
        root: &Path,
        skip: &dyn Fn(&str) -> bool,
        reserved: &[&str],
    ) -> Result<(), String> {
        let changed = split(&git(
            root,
            &["diff", "HEAD", "--name-only", "--no-renames", "-z"],
        )?);
        let untracked = split(&git(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
        )?);
        // Only the untracked are left out of the output trees: a large build
        // output is not copied, and a tracked file there is.
        let untracked = untracked.into_iter().filter(|n| !excluded(Path::new(n)));
        let mut names: Vec<String> = changed.into_iter().chain(untracked).collect();
        names.sort_unstable();
        names.dedup();
        let mut writes = Vec::new();
        let mut overlaid = false;
        for name in &names {
            safe_rel(name)?;
            if is_nested_repository(root, name.as_bytes()) {
                continue;
            }
            overlaid = true;
            // A live path behind a symlink is, to Git, a deleted one.
            if through_link(root, name) || fs::symlink_metadata(root.join(name)).is_err() {
                if !through_link(&self.path, name) {
                    clear(&self.path.join(name))?;
                }
            } else {
                writes.push(name);
            }
        }
        for name in writes {
            if skip(name) {
                continue;
            }
            if through_link(&self.path, name) {
                return Err(format!("{name:?} would be written through a link"));
            }
            copy_entry(&root.join(name), &self.path.join(name))?;
        }
        self.mark_staged_removals(root)?;
        self.mark_staged_additions(root)?;
        let ignored = split(&git(
            root,
            &[
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "-z",
            ],
        )?);
        self.ignored = ignored
            .into_iter()
            .filter(|f| !excluded(Path::new(f.trim_end_matches('/'))))
            .collect();
        self.ignored.sort_unstable();
        crate::candidate::align_modes(root, &self.path)?;
        if snapshot_tracked_untracked(root)? != snapshot_tracked_untracked(&self.path)? {
            return Err("scratch not reproducible: the copy differs from the live tree".into());
        }
        // A sparse checkout carries over to the copy, so both miss the same
        // files and the comparison above cannot tell.
        if !overlaid && !has_skipped_files(&self.path)? {
            let head = git(&self.path, &["rev-parse", "HEAD"])?;
            self.commit = Some(String::from_utf8_lossy(&head).trim().to_string());
        }
        // After the comparison: the copy differs from the live tree on purpose.
        finish_copy(&self.path, reserved)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Like [`Scratch::create`], but `skip` names live paths whose overlay is left out.
/// It exists so tests can plant a divergence the self-check must catch.
#[doc(hidden)]
pub fn create_with_overlay_filter(
    root: &Path,
    run_id: &str,
    role: &str,
    env: &Env,
    skip: &dyn Fn(&str) -> bool,
) -> Result<Scratch, String> {
    create_at(root, root, run_id, role, env, skip, &[])
}

fn create_at(
    primary: &Path,
    root: &Path,
    run_id: &str,
    role: &str,
    env: &Env,
    skip: &dyn Fn(&str) -> bool,
    reserved: &[&str],
) -> Result<Scratch, String> {
    if !name_ok(run_id) {
        return Err(format!("run id {run_id:?} is not a safe name"));
    }
    if !name_ok(role) {
        return Err(format!("role {role:?} is not a safe name"));
    }
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let primary = fs::canonicalize(primary).map_err(|e| e.to_string())?;
    let state = state_dir(env)?;
    let run_dir = state.join("review").join(repo_key(&primary)).join(run_id);
    let path = run_dir.join(role);
    if path.starts_with(&root) || path.starts_with(&primary) {
        return Err("scratch path must not be inside the repository".into());
    }
    if fs::symlink_metadata(&path).is_ok() {
        return Err(format!("scratch {} already exists", path.display()));
    }
    fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
    // A copy with files still to rename is filled outside the run directory,
    // where no running agent can read it, and moved in when done.
    let filled_at = match run_dir.parent() {
        Some(parent) if !reserved.is_empty() => parent.join(format!(".filling-{run_id}-{role}")),
        _ => path.clone(),
    };
    let path_arg = filled_at.display().to_string();
    git(&root, &["worktree", "add", "--detach", &path_arg, "HEAD"])?;
    let mut scratch = Scratch {
        root: root.clone(),
        path: filled_at,
        run_dir,
        ignored: Vec::new(),
        commit: None,
    };
    scratch.fill(&root, skip, reserved)?;
    if scratch.path != path {
        let _held = run_dirs();
        fs::create_dir_all(&scratch.run_dir).map_err(|e| e.to_string())?;
        let to = path.display().to_string();
        git(&root, &["worktree", "move", &path_arg, &to])?;
        scratch.path = path;
    }
    Ok(scratch)
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn review_providers_12_a_suffix_the_source_had_is_kept() {
        let dir = vibe_core::testscratch::scratch("vibe-scratch", "own-suffix");
        let kept = dir.join(".opencode.vibe-data");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("AGENTS.md"), "x\n").unwrap();
        let got = original_name(
            &dir,
            &[".opencode", "AGENTS.md"],
            ".opencode.vibe-data/AGENTS.md.vibe-data",
        );
        assert_eq!(got, ".opencode.vibe-data/AGENTS.md");
    }
    use std::os::unix::fs::symlink;

    #[test]
    fn review_providers_2_neutralise_reports_once_and_skips_git() {
        let base = vibe_core::testscratch::scratch("vibe-scratch", "links");
        let root = base.join("copy");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        symlink("/", root.join(".git/kept")).unwrap();
        symlink("/", root.join("sub/out")).unwrap();
        symlink("sub", root.join("in")).unwrap();
        symlink("in/out", root.join("chain")).unwrap();
        assert_eq!(neutralise_links(&root).unwrap(), ["chain", "sub/out"]);
        assert!(neutralise_links(&root).unwrap().is_empty());
        assert!(fs::read_link(root.join(".git/kept")).is_ok());
    }

    #[test]
    fn review_providers_2_neutralise_fails_when_it_cannot_scan() {
        assert!(neutralise_links(Path::new("/nonexistent-scratch-root")).is_err());
    }
}
