//! Content identity for tracked and untracked candidate bytes. Records remain untrusted claims.
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The only way review and candidate code start git. A hook or a file monitor
/// named by a relative path is a file of the tree under review, so both are off.
pub(crate) fn git_command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null());
    command
}

/// Git object digest of a length-framed snapshot, without creating an object or commit.
pub fn digest(root: &Path, bytes: &[u8]) -> Result<String, String> {
    let mut child = git_command(root)
        .args(["hash-object", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("digest stdin unavailable")?
        .write_all(bytes)
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("git candidate digest failed".into());
    }
    let hash = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let hash = hash.trim();
    if !matches!(hash.len(), 40 | 64) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid candidate digest output".into());
    }
    Ok(format!("git-object:{hash}"))
}
fn frame(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    out.extend_from_slice(bytes);
}
#[cfg(unix)]
fn path(bytes: &[u8]) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}
#[cfg(not(unix))]
fn path(bytes: &[u8]) -> Result<PathBuf, String> {
    String::from_utf8(bytes.to_vec())
        .map(PathBuf::from)
        .map_err(|e| e.to_string())
}
const ALL: &[&str] = &["ls-files", "--cached", "--others", "-z"];
const NOT_IGNORED: &[&str] = &[
    "ls-files",
    "--cached",
    "--others",
    "--exclude-standard",
    "-z",
];
/// Include files the index holds and the disk does not, file modes, symlink targets and every untracked path, including ignored paths.
/// Only untracked or ignored files of the `.vibe/run/flow` and Cargo `target` output trees, and nested Git
/// repositories, are excluded.
pub fn snapshot(root: &Path) -> Result<String, String> {
    snapshot_listing(root, ALL)
}
/// The same identity as [`snapshot`] over tracked and untracked files that Git does not ignore.
/// A scratch copy never holds ignored files, so this is the digest it can reproduce.
pub fn snapshot_tracked_untracked(root: &Path) -> Result<String, String> {
    snapshot_listing(root, NOT_IGNORED)
}
/// The Spec publisher holds this lock while rechecking its review receipt.
/// Tracked instances of the name stay in scope like any other tracked file.
pub(crate) fn spec_review_snapshot(root: &Path) -> Result<String, String> {
    const LOCK: &[u8] = b".vibe/run/spec-documents.lock";
    let mut names = entries(root, NOT_IGNORED)?;
    if names.iter().any(|name| name == LOCK)
        && !head_files(root)?.contains(LOCK)
        && !listed(root, &["ls-files", "--cached", "-z"])?
            .iter()
            .any(|name| name == LOCK)
    {
        names.retain(|name| name != LOCK);
    }
    snapshot_of(root, &names)
}
/// The file of a review run that names the tree it saw, for the Stop gate.
const TREE: &str = "tree.json";

/// The tracked and untracked, non-ignored content of every reviewed root, as one identity.
/// Ignored files are left out: logs and caches change under a review without changing the work.
pub(crate) fn tree_of(roots: &[PathBuf]) -> Result<String, String> {
    let first = roots.first().ok_or("no worktree was reviewed")?;
    let mut bytes = Vec::new();
    for root in roots {
        frame(&mut bytes, tree_snapshot(root)?.as_bytes());
    }
    digest(first, &bytes)
}

/// Writes the tree of `roots` into the run directory `run`.
pub fn record_tree(run: &Path, roots: &[PathBuf]) -> Result<(), String> {
    let names: Vec<&str> = roots
        .iter()
        .map(|r| r.to_str().ok_or("a worktree path is not UTF-8"))
        .collect::<Result<_, _>>()?;
    let body = serde_json::json!({ "roots": names, "tree": tree_of(roots)? });
    fs::write(run.join(TREE), format!("{body}\n")).map_err(|e| e.to_string())
}

/// Whether the trees the run in `run` reviewed still hold what it saw.
pub(crate) fn tree_is_current(run: &Path) -> Result<bool, String> {
    let text = fs::read_to_string(run.join(TREE)).map_err(|e| format!("{TREE}: {e}"))?;
    let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{TREE}: {e}"))?;
    let roots: Vec<PathBuf> = doc["roots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(PathBuf::from))
        .collect();
    Ok(doc["tree"].as_str() == Some(tree_of(&roots)?.as_str()))
}

/// Untracked or ignored directories that are Git repositories or worktrees, which the digest skips.
/// Paths are relative to `root`, without a trailing slash, sorted.
pub fn nested_repositories(root: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for name in listing(root, ALL)? {
        let rel = path(&name)?;
        if excluded(&rel) || rel.is_absolute() || !is_nested_repository(root, &name) {
            continue;
        }
        out.push(
            String::from_utf8_lossy(&name)
                .trim_end_matches('/')
                .to_string(),
        );
    }
    Ok(out)
}
/// An untracked or ignored listing entry (`dir/`) whose directory holds its own `.git` file or directory.
/// A tracked gitlink is listed without the slash and stays an unsupported entry.
pub(crate) fn is_nested_repository(root: &Path, name: &[u8]) -> bool {
    if name.last() != Some(&b'/') {
        return false;
    }
    let Ok(rel) = path(name) else {
        return false;
    };
    let dir = root.join(&rel);
    fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir())
        && fs::symlink_metadata(dir.join(".git")).is_ok()
}
/// The output trees of the engine and the build. Only what Git does not track
/// there may be left out: a tracked file is part of the change wherever it is.
pub(crate) fn excluded(rel: &Path) -> bool {
    rel.starts_with(".vibe/run/flow") || rel.starts_with("target")
}
fn listing(root: &Path, listing: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let top = git_command(root)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| e.to_string())?;
    if !top.status.success() {
        return Err("candidate requires a Git worktree".into());
    }
    let top = String::from_utf8(top.stdout).map_err(|e| e.to_string())?;
    if fs::canonicalize(top.trim()).map_err(|e| e.to_string())?
        != fs::canonicalize(root).map_err(|e| e.to_string())?
    {
        return Err("candidate root must be worktree root".into());
    }
    let mut names = listed(root, listing)?;
    names.sort_unstable();
    names.dedup();
    Ok(names)
}
/// The NUL-separated names one git listing prints.
fn listed(root: &Path, args: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let output = git_command(root)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("cannot enumerate candidate files".into());
    }
    Ok(output
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}
/// The files HEAD holds; none before the first commit.
fn head_files(root: &Path) -> Result<BTreeSet<Vec<u8>>, String> {
    match listed(root, &["ls-tree", "-r", "-z", "--name-only", "HEAD"]) {
        Ok(names) => Ok(names.into_iter().collect()),
        Err(e) => {
            let head = git_command(root)
                .args(["rev-parse", "--verify", "--quiet", "HEAD"])
                .output()
                .map_err(|e| e.to_string())?;
            if head.status.success() {
                Err(e)
            } else {
                Ok(BTreeSet::new())
            }
        }
    }
}
/// The engine's own state: the cursor, the evidence and the review runs.
const RUN_FLOW: [&str; 3] = [".vibe", "run", "flow"];

/// Whether a tracked path is engine state, or stands where a folder above it
/// belongs. Letter case is folded: on a case-blind disk both spellings are one.
pub(crate) fn is_engine_state(name: &str) -> bool {
    name.split('/')
        .zip(RUN_FLOW)
        .all(|(part, want)| part.to_uppercase() == want.to_uppercase())
}
/// The first path in the index or HEAD that is engine state, or that `file`
/// passes through: by its own name or its target's, as the file or as a folder,
/// link or submodule above it. Whatever Git tracks there may have come with the
/// change. An error for a `file` that resolves outside `root` or into `.git`,
/// and for a Git that fails. `None` outside a work tree and without Git. Names
/// are relative to `root`.
pub(crate) fn tracked_engine_state(
    root: &Path,
    file: Option<&Path>,
) -> Result<Option<String>, String> {
    if !in_work_tree(root)? {
        return Ok(None);
    }
    let mut passed = BTreeSet::new();
    if let Some(file) = file {
        let named = file
            .strip_prefix(root)
            .map_err(|_| "the file is not named below the project")?;
        let real_root = fs::canonicalize(root).map_err(|e| e.to_string())?;
        let target = fs::canonicalize(file).map_err(|e| e.to_string())?;
        let target = target
            .strip_prefix(&real_root)
            .map_err(|_| "the file resolves outside the project")?;
        if target
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err("the file resolves into .git".into());
        }
        for path in [named, target] {
            passed.extend(
                path.ancestors()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(|p| p.to_string_lossy().to_uppercase()),
            );
        }
    }
    let mut names = head_files(root)?;
    names.extend(listed(root, &["ls-files", "--cached", "-z"])?);
    Ok(names
        .iter()
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .find(|name| is_engine_state(name) || passed.contains(&name.to_uppercase())))
}
/// Whether Git sees a work tree at `root`. Only a missing Git, or a folder with
/// no repository in or above it, is a plain "no": any other failure is an error.
fn in_work_tree(root: &Path) -> Result<bool, String> {
    let output = match git_command(root)
        .env("LC_ALL", "C")
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
    {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    if output.status.success() {
        return Ok(true);
    }
    let why = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    // Git's own search: upwards, up to but not into a ceiling.
    let ceilings: Vec<PathBuf> = std::env::var_os("GIT_CEILING_DIRECTORIES")
        .map(|list| {
            std::env::split_paths(&list)
                .filter_map(|p| fs::canonicalize(p).ok())
                .collect()
        })
        .unwrap_or_default();
    let repository = root
        .ancestors()
        .enumerate()
        .take_while(|(i, dir)| *i == 0 || !ceilings.iter().any(|c| c == dir))
        .any(|(_, dir)| {
            // An empty folder holds no repository, so it hides no tracked file.
            let dot = dir.join(".git");
            fs::symlink_metadata(&dot).is_ok()
                && !fs::read_dir(&dot).is_ok_and(|mut entries| entries.next().is_none())
        });
    if !repository && why.contains("not a git repository") {
        Ok(false)
    } else {
        Err(why)
    }
}
/// Whether every folder above `rel` is a real directory, or absent.
fn under_directories(root: &Path, rel: &Path) -> bool {
    rel.ancestors()
        .skip(1)
        .filter(|p| !p.as_os_str().is_empty())
        .all(|p| fs::symlink_metadata(root.join(p)).map_or(true, |m| m.is_dir()))
}
/// Files staged for removal that are gone from the disk too. Committing them
/// must not change the identity, so it leaves them out.
pub(crate) fn staged_removals(root: &Path) -> Result<Vec<Vec<u8>>, String> {
    let index: BTreeSet<Vec<u8>> = listed(root, &["ls-files", "--cached", "-z"])?
        .into_iter()
        .collect();
    let mut out = Vec::new();
    for name in head_files(root)?.difference(&index) {
        let rel = path(name)?;
        if under_directories(root, &rel) && fs::symlink_metadata(root.join(&rel)).is_err() {
            out.push(name.clone());
        }
    }
    Ok(out)
}
/// What the identity covers: `args` and the files taken out of the index but
/// still on disk, without the untracked and ignored files of the output trees.
/// A change of type is left to the entries that replaced it.
fn entries(root: &Path, args: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let mut names = listing(root, args)?;
    let index: BTreeSet<Vec<u8>> = listed(root, &["ls-files", "--cached", "-z"])?
        .into_iter()
        .collect();
    let head = head_files(root)?;
    for name in head.difference(&index) {
        let rel = path(name)?;
        if under_directories(root, &rel)
            && fs::symlink_metadata(root.join(&rel)).is_ok_and(|m| !m.is_dir())
        {
            names.push(name.clone());
        }
    }
    names.sort_unstable();
    names.dedup();
    names.retain(|name| {
        index.contains(name) || head.contains(name) || !path(name).is_ok_and(|p| excluded(&p))
    });
    Ok(names)
}
/// Give the scratch copy of every reproduced path the live tree's permission
/// bits. Git writes a tracked file as `0666 & ~umask`, so a host whose umask is
/// `002` gets `664` where the live tree holds `644`; the digest frames the mode,
/// so the copy would be reported as one it cannot reproduce.
pub(crate) fn align_modes(from: &Path, to: &Path) -> Result<(), String> {
    for name in entries(from, NOT_IGNORED)? {
        let rel = path(&name)?;
        if rel.is_absolute() || is_nested_repository(from, &name) {
            continue;
        }
        if rel
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
            .any(|parent| !fs::symlink_metadata(to.join(parent)).is_ok_and(|m| m.is_dir()))
        {
            continue;
        }
        let source = from.join(&rel);
        let target = to.join(&rel);
        let Ok(meta) = fs::symlink_metadata(&source) else {
            continue;
        };
        if !meta.is_file() || !fs::symlink_metadata(&target).is_ok_and(|m| m.is_file()) {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let live = meta.permissions().mode() & 0o777;
            if fs::symlink_metadata(&target).is_ok_and(|m| m.permissions().mode() & 0o777 == live) {
                continue;
            }
        }
        fs::set_permissions(&target, meta.permissions()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn snapshot_listing(root: &Path, args: &[&str]) -> Result<String, String> {
    snapshot_of(root, &entries(root, args)?)
}

/// What the harness itself writes while it gates: never part of the work under review.
pub(crate) const OWN: [&str; 4] = [
    ".vibe/run/",
    ".vibe/last-inject",
    ".agents/flow/warnings.log",
    ".agents/skills/vibe/warnings.log",
];

/// The reviewed content of one root: tracked and untracked, non-ignored files that are on disk,
/// without the harness's own. A deletion changes the list, and committing it does not.
fn tree_snapshot(root: &Path) -> Result<String, String> {
    tree_without(root, &[])
}

/// The identity of the tree at `root` without the files `skip` names.
pub(crate) fn tree_without(root: &Path, skip: &[String]) -> Result<String, String> {
    let mut names = entries(root, NOT_IGNORED)?;
    names.retain(|name| {
        let shown = String::from_utf8_lossy(name);
        let own = OWN.iter().any(|own| shown.starts_with(own))
            || skip.iter().any(|skipped| shown == skipped.as_str());
        !own && path(name).is_ok_and(|rel| fs::symlink_metadata(root.join(rel)).is_ok())
    });
    snapshot_of(root, &names)
}

pub(crate) fn snapshot_of(root: &Path, names: &[Vec<u8>]) -> Result<String, String> {
    let mut bytes = b"flow-candidate-v1\0".to_vec();
    for name in names {
        let rel = path(name)?;
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("unsafe candidate path".into());
        }
        if is_nested_repository(root, name) {
            continue;
        }
        let full = root.join(&rel);
        frame(&mut bytes, name);
        // Do not traverse a symlinked directory or read outside the worktree.
        for parent in rel
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
        {
            match fs::symlink_metadata(root.join(parent)) {
                Ok(m) if !m.is_dir() => return Err("candidate ancestor is not a directory".into()),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        let meta = match fs::symlink_metadata(&full) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                frame(&mut bytes, b"deleted");
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            frame(
                &mut bytes,
                &(meta.permissions().mode() & 0o777).to_be_bytes(),
            );
        }
        if meta.file_type().is_symlink() {
            frame(&mut bytes, b"symlink");
            let target = fs::read_link(&full).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                frame(&mut bytes, target.as_os_str().as_bytes());
            }
            #[cfg(not(unix))]
            frame(&mut bytes, target.to_string_lossy().as_bytes());
        } else if meta.is_file() {
            frame(&mut bytes, b"file");
            frame(&mut bytes, &fs::read(&full).map_err(|e| e.to_string())?);
        } else {
            return Err(format!("unsupported candidate entry {}", rel.display()));
        }
    }
    digest(root, &bytes)
}
