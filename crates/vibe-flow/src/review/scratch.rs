//! The scratch copy a review agent works in: `git worktree add --detach` at HEAD
//! plus an overlay of the live tree's modified and untracked, non-ignored files.
//!
//! It lives under the vibe state directory, never inside the builder's tree, and
//! is only handed out after its tracked-and-untracked digest equals the live one.
use crate::candidate::{is_nested_repository, snapshot_tracked_untracked};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use vibe_core::dirs::{Env, Kind};

/// A scratch worktree. Dropping it removes the worktree and its directory.
#[derive(Debug)]
pub struct Scratch {
    root: PathBuf,
    path: PathBuf,
    run_dir: PathBuf,
    ignored: Vec<String>,
    cleanup: Cleanup,
}

#[derive(Debug)]
enum Cleanup {
    Standalone,
    Guided(Box<GuidedOwnership>),
    Done,
}

#[derive(Debug)]
struct GuidedOwnership {
    path: fs::Metadata,
    admin: PathBuf,
    admin_identity: fs::Metadata,
    gitfile: String,
    backlink: String,
    residue: Arc<Mutex<Vec<String>>>,
}

fn git_path(root: &Path, args: &[&str]) -> Result<PathBuf, String> {
    let output = git(root, args)?;
    let value = std::str::from_utf8(&output).map_err(|e| e.to_string())?;
    let value = value.strip_suffix('\n').unwrap_or(value);
    Ok(PathBuf::from(value))
}

fn regular_text(path: &Path) -> Result<String, String> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(format!("{} is not a regular Git pointer", path.display()));
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}

#[cfg(unix)]
fn same_directory(saved: &fs::Metadata, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && m.dev() == saved.dev() && m.ino() == saved.ino())
}

#[cfg(not(unix))]
fn same_directory(_saved: &fs::Metadata, _path: &Path) -> bool {
    false
}

impl GuidedOwnership {
    fn capture(root: &Path, path: &Path, residue: Arc<Mutex<Vec<String>>>) -> Result<Self, String> {
        let common = git_path(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let admin = git_path(path, &["rev-parse", "--absolute-git-dir"])?;
        if admin.parent() != Some(common.join("worktrees").as_path())
            || fs::canonicalize(&admin).map_err(|e| e.to_string())? != admin
            || fs::canonicalize(path).map_err(|e| e.to_string())? != path
        {
            return Err(
                "scratch registration does not belong to the selected Git common directory".into(),
            );
        }
        let gitfile = regular_text(&path.join(".git"))?;
        let backlink = regular_text(&admin.join("gitdir"))?;
        if gitfile != format!("gitdir: {}\n", admin.display())
            || backlink != format!("{}\n", path.join(".git").display())
        {
            return Err("scratch registration pointers disagree".into());
        }
        Ok(Self {
            path: fs::symlink_metadata(path).map_err(|e| e.to_string())?,
            admin_identity: fs::symlink_metadata(&admin).map_err(|e| e.to_string())?,
            admin,
            gitfile,
            backlink,
            residue,
        })
    }

    fn remove(&self, root: &Path, path: &Path) -> Result<(), String> {
        let common = git_path(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        if self.admin.parent() != Some(common.join("worktrees").as_path())
            || fs::canonicalize(path).ok().as_deref() != Some(path)
            || fs::canonicalize(&self.admin).ok().as_ref() != Some(&self.admin)
            || !same_directory(&self.path, path)
            || !same_directory(&self.admin_identity, &self.admin)
            || regular_text(&path.join(".git"))? != self.gitfile
            || regular_text(&self.admin.join("gitdir"))? != self.backlink
        {
            return Err("scratch ownership changed".into());
        }
        git(
            root,
            &[
                "worktree",
                "remove",
                "--force",
                path.to_str().ok_or("non-UTF-8 scratch path")?,
            ],
        )?;
        for entry in [path, self.admin.as_path()] {
            if !matches!(fs::symlink_metadata(entry), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err("exact scratch removal could not be verified".into());
            }
        }
        Ok(())
    }
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null())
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

/// The digest excludes these, and nested repositories; the scratch copy neither copies nor reports them.
fn excluded(rel: &Path) -> bool {
    rel.starts_with(".vibe/run/flow") || rel.starts_with("target")
}

fn split(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect()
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

impl Scratch {
    pub fn create(root: &Path, run_id: &str, role: &str, env: &Env) -> Result<Scratch, String> {
        create_with_overlay_filter(root, run_id, role, env, &|_| false)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Top-level ignored entries that exist live and were not copied.
    pub fn ignored_files_not_copied(&self) -> &[String] {
        &self.ignored
    }

    /// Removes the worktree and its directory. Safe to call more than once.
    pub fn remove(&mut self) {
        match std::mem::replace(&mut self.cleanup, Cleanup::Done) {
            Cleanup::Done => return,
            Cleanup::Guided(owned) => {
                match owned.remove(&self.root, &self.path) {
                    Ok(()) => {
                        let _ = fs::remove_dir(&self.run_dir);
                    }
                    Err(error) => {
                        let error = format!("scratch residue at {}: {error}", self.path.display());
                        eprintln!("{error}");
                        owned
                            .residue
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(error);
                    }
                }
                return;
            }
            Cleanup::Standalone => {}
        }
        let path = self.path.display().to_string();
        let _ = git(&self.root, &["worktree", "remove", "--force", &path]);
        let _ = clear(&self.path);
        let _ = git(&self.root, &["worktree", "prune"]);
        let _ = fs::remove_dir(&self.run_dir);
    }

    pub(crate) fn create_guided(
        root: &Path,
        run_id: &str,
        role: &str,
        env: &Env,
        head: &str,
        digest: &str,
        residue: Arc<Mutex<Vec<String>>>,
    ) -> Result<Scratch, String> {
        let scratch =
            create_guided_with_overlay_filter(root, run_id, role, env, head, residue, &|_| false)?;
        if crate::candidate::snapshot_guided(scratch.path())? != digest {
            return Err("scratch does not match the captured guided candidate".into());
        }
        Ok(scratch)
    }

    fn fill(&mut self, root: &Path, skip: &dyn Fn(&str) -> bool) -> Result<(), String> {
        let changed = split(&git(
            root,
            &["diff", "HEAD", "--name-only", "--no-renames", "-z"],
        )?);
        let untracked = split(&git(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
        )?);
        let mut names: Vec<String> = changed.iter().chain(&untracked).cloned().collect();
        names.sort_unstable();
        names.dedup();
        let mut writes = Vec::new();
        for name in &names {
            safe_rel(name)?;
            let excluded = match self.cleanup {
                Cleanup::Guided(_) => {
                    (excluded(Path::new(name)) && !changed.contains(name))
                        || crate::candidate::guided_runtime_leaf(root, Path::new(name))?
                }
                _ => excluded(Path::new(name)),
            };
            if excluded || is_nested_repository(root, name.as_bytes()) {
                continue;
            }
            if fs::symlink_metadata(root.join(name)).is_err() {
                clear(&self.path.join(name))?;
            } else {
                writes.push(name);
            }
        }
        for name in writes {
            if skip(name) {
                continue;
            }
            copy_entry(&root.join(name), &self.path.join(name))?;
        }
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
        let snapshot = match self.cleanup {
            Cleanup::Guided(_) => crate::candidate::snapshot_guided_nonignored,
            _ => snapshot_tracked_untracked,
        };
        if snapshot(root)? != snapshot(&self.path)? {
            return Err("scratch not reproducible: the copy differs from the live tree".into());
        }
        Ok(())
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
    create(root, run_id, role, env, None, skip)
}

#[doc(hidden)]
pub fn create_guided_with_overlay_filter(
    root: &Path,
    run_id: &str,
    role: &str,
    env: &Env,
    head: &str,
    residue: Arc<Mutex<Vec<String>>>,
    skip: &dyn Fn(&str) -> bool,
) -> Result<Scratch, String> {
    if !matches!(head.len(), 40 | 64) || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("guided scratch requires a pinned commit".into());
    }
    create(root, run_id, role, env, Some((head, residue)), skip)
}

fn create(
    root: &Path,
    run_id: &str,
    role: &str,
    env: &Env,
    guided: Option<(&str, Arc<Mutex<Vec<String>>>)>,
    skip: &dyn Fn(&str) -> bool,
) -> Result<Scratch, String> {
    if !name_ok(run_id) {
        return Err(format!("run id {run_id:?} is not a safe name"));
    }
    if !name_ok(role) {
        return Err(format!("role {role:?} is not a safe name"));
    }
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let mut state = env
        .app_dir("VIBE_STATE", Kind::State, "vibe")
        .map_err(|e| e.to_string())?;
    if guided.is_some() {
        fs::create_dir_all(&state).map_err(|e| e.to_string())?;
        state = fs::canonicalize(&state).map_err(|e| e.to_string())?;
    }
    let run_dir = state.join("review").join(repo_key(&root)).join(run_id);
    let path = run_dir.join(role);
    if path.starts_with(&root) {
        return Err("scratch path must not be inside the repository".into());
    }
    if fs::symlink_metadata(&path).is_ok() {
        return Err(format!("scratch {} already exists", path.display()));
    }
    if guided.is_some() {
        let mut dir = state;
        for component in ["review", &repo_key(&root), run_id] {
            dir.push(component);
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
            if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                return Err("guided scratch parent crosses a link".into());
            }
        }
    } else {
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
    }
    let path_arg = path.display().to_string();
    let head = guided.as_ref().map_or("HEAD", |(head, _)| *head);
    let add = if guided.is_some() {
        git(
            &root,
            &[
                "--no-replace-objects",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "worktree.useRelativePaths=false",
                "worktree",
                "add",
                "--detach",
                &path_arg,
                head,
            ],
        )
    } else {
        git(&root, &["worktree", "add", "--detach", &path_arg, head])
    };
    let cleanup = match guided {
        Some((_, residue)) => {
            add.map_err(|e| format!("scratch creation at {}: {e}", path.display()))?;
            Cleanup::Guided(Box::new(
                GuidedOwnership::capture(&root, &path, residue).map_err(|e| {
                    format!("unverified scratch residue at {}: {e}", path.display())
                })?,
            ))
        }
        None => {
            add?;
            Cleanup::Standalone
        }
    };
    let mut scratch = Scratch {
        root: root.clone(),
        path,
        run_dir,
        ignored: Vec::new(),
        cleanup,
    };
    scratch.fill(&root, skip)?;
    Ok(scratch)
}
