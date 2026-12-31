//! A probe sits between a `begin` and an `end` marker line. This module reads
//! those lines, finds them in a tree, and words the refusal of the moves that
//! must not happen while one is there.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::candidate;
use crate::debug::session;
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;
use crate::simplify;

pub(crate) const WORD: &str = concat!("vibe-", "debug:");

/// [`parse`] as `git grep -E` spells it.
const PATTERN: &str = concat!(
    r"^[[:space:]]*(//|#|--|/\*|<!--)[[:space:]]*vibe-",
    r"debug:(begin|end) dbg-[0-9a-f]{6} p[0-9]+"
);

/// One marker line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    pub file: PathBuf,
    /// From 1.
    pub line: usize,
    pub begin: bool,
    pub id: String,
    pub probe: String,
}

/// What a search of one tree found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scan {
    Clean,
    Found(Vec<Marker>),
    /// No Git repository, and none of the named files holds a marker: the tree
    /// was not searched.
    NoGit,
}

/// `(begin, session id, probe)` when `line` is a marker: a comment that starts
/// the line, so that prose and string literals that name one do not count.
pub fn parse(line: &str) -> Option<(bool, String, String)> {
    let text = line.trim_start();
    let text = ["//", "#", "--", "/*", "<!--"]
        .iter()
        .find_map(|open| text.strip_prefix(open))?;
    let text = text.trim_start().strip_prefix(WORD)?;
    let (begin, text) = match text.strip_prefix("begin ") {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix("end ")?),
    };
    let text = text.strip_prefix("dbg-")?;
    let hex = text.get(..6)?;
    if !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let digits = text[6..].strip_prefix(" p")?;
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    (end > 0).then(|| (begin, format!("dbg-{hex}"), format!("p{}", &digits[..end])))
}

type Hits = BTreeMap<(PathBuf, usize), Marker>;

fn hit(hits: &mut Hits, file: &Path, line: usize, text: &str) {
    if let Some((begin, id, probe)) = parse(text) {
        let file = file.to_path_buf();
        hits.insert(
            (file.clone(), line),
            Marker {
                file,
                line,
                begin,
                id,
                probe,
            },
        );
    }
}

/// One `git grep` under `root`. Anything but "found" or "found nothing", with
/// every file read, is an error.
fn grep(root: &Path, scope: &[&str], hits: &mut Hits) -> Result<(), String> {
    let output = candidate::git_command(root)
        .args(["-c", "grep.fullName=false", "grep", "-I", "-n", "-z", "-E"])
        .args(["--no-color", "--no-column"])
        .args(scope)
        .args(["-e", PATTERN])
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let unread = stderr.lines().any(|line| {
        ["error:", "fatal:", "warning: could not open"]
            .iter()
            .any(|start| line.starts_with(start))
    });
    if unread || !matches!(output.status.code(), Some(0 | 1)) {
        return Err(format!(
            "git grep failed in {} ({}): {}",
            diagnostic_value(&root.display().to_string()),
            output.status,
            diagnostic_value(stderr.trim())
        ));
    }
    let mut rest = output.stdout.as_slice();
    while !rest.is_empty() {
        let mut fields = rest.splitn(3, |b| *b == 0);
        let (Some(name), Some(number), Some(tail)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err("git grep printed a line that cannot be read".to_string());
        };
        let end = tail.iter().position(|b| *b == b'\n').unwrap_or(tail.len());
        let number = String::from_utf8_lossy(number)
            .parse()
            .map_err(|_| "git grep printed no line number".to_string())?;
        let file = root.join(os_path(name));
        hit(hits, &file, number, &String::from_utf8_lossy(&tail[..end]));
        rest = tail.get(end + 1..).unwrap_or_default();
    }
    Ok(())
}

#[cfg(unix)]
fn os_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn os_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

/// Whether `root` lies in a repository. A repository that Git cannot read still
/// counts, so that the search fails instead of passing.
fn in_repository(root: &Path) -> Result<bool, String> {
    let root = std::fs::canonicalize(root)
        .map_err(|e| format!("{}: {e}", diagnostic_value(&root.display().to_string())))?;
    Ok(root
        .ancestors()
        .any(|dir| std::fs::symlink_metadata(dir.join(".git")).is_ok()))
}

/// Searches the tracked and untracked files under `root`, and reads `files`
/// (relative to `root`, or absolute) itself, ignored or not.
pub fn scan(root: &Path, files: &[PathBuf]) -> Result<Scan, String> {
    let mut hits = Hits::new();
    let git = in_repository(root)?;
    if git {
        // `--untracked` leaves out a tracked file that an ignore rule names,
        // and only the plain search enters submodules.
        grep(root, &["--recurse-submodules"], &mut hits)?;
        grep(root, &["--untracked", "--no-recurse-submodules"], &mut hits)?;
    }
    for name in files {
        let file = root.join(name);
        let bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(format!(
                    "{}: {e}",
                    diagnostic_value(&file.display().to_string())
                ));
            }
        };
        for (at, line) in bytes.split(|b| *b == b'\n').enumerate() {
            hit(&mut hits, &file, at + 1, &String::from_utf8_lossy(line));
        }
    }
    Ok(if !hits.is_empty() {
        Scan::Found(hits.into_values().collect())
    } else if git {
        Scan::Clean
    } else {
        Scan::NoGit
    })
}

/// The trees the guard covers: the project, the named worktrees, the worktrees
/// of the last simplify pass, and a task workspace's member repositories.
fn trees(paths: &FlowPaths, roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let project = paths.root().to_path_buf();
    let mut all = vec![project.clone()];
    all.extend(roots.iter().cloned());
    if let Some(receipt) = simplify::receipt(paths) {
        all.extend(receipt.roots.into_iter().filter(|root| root.is_dir()));
    }
    if simplify::project_tree(paths).is_none() {
        let listed = std::fs::read_dir(&project).map_err(|e| e.to_string())?;
        for entry in listed {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.join(".git").exists() {
                all.push(path);
            }
        }
    }
    let mut seen = BTreeSet::new();
    all.retain(|root| seen.insert(std::fs::canonicalize(root).unwrap_or_else(|_| root.clone())));
    Ok(all)
}

/// The markers in the trees the guard covers, in `files` and in the files the
/// open debug session probed. An error means that the search did not happen.
pub(crate) fn all(
    paths: &FlowPaths,
    roots: &[PathBuf],
    files: &[PathBuf],
) -> Result<Vec<Marker>, String> {
    let mut files = files.to_vec();
    if let Some(session) = session::current(paths)? {
        files.extend(session.probe_files());
    }
    let mut found = Hits::new();
    for (at, root) in trees(paths, roots)?.iter().enumerate() {
        // `files` are named from the project root.
        let files = if at == 0 { files.as_slice() } else { &[] };
        if let Scan::Found(markers) = scan(root, files)? {
            found.extend(markers.into_iter().map(|m| ((m.file.clone(), m.line), m)));
        }
    }
    Ok(found.into_values().collect())
}

/// `file` as a message names it: from the project root when it lies below.
pub(crate) fn shown(paths: &FlowPaths, file: &Path) -> String {
    let file = file.strip_prefix(paths.root()).unwrap_or(file);
    diagnostic_value(&file.display().to_string())
}

/// One indented `file:line` for each marker.
pub(crate) fn listed(paths: &FlowPaths, markers: &[Marker]) -> String {
    markers
        .iter()
        .map(|m| format!("\n  {}:{}", shown(paths, &m.file), m.line))
        .collect()
}

/// `Some` with the refusal to print while [`all`] finds a marker.
pub fn guard(
    paths: &FlowPaths,
    roots: &[PathBuf],
    files: &[PathBuf],
) -> Result<Option<String>, String> {
    let found = all(paths, roots, files)?;
    Ok((!found.is_empty()).then(|| {
        format!(
            "a debug probe is still in the tree:{}\n  remove the blocks with `vibe debug clean` (in another worktree, run it there), then run this again.",
            listed(paths, &found)
        )
    }))
}

/// What to say when [`guard`] had no tree it could search.
pub(crate) fn unsearched(paths: &FlowPaths, roots: &[PathBuf]) -> Option<&'static str> {
    let searched = trees(paths, roots)
        .is_ok_and(|trees| trees.iter().any(|t| in_repository(t).unwrap_or(false)));
    let probed = session::current(paths)
        .ok()
        .flatten()
        .is_some_and(|session| !session.probe_files().is_empty());
    (!searched).then_some(if probed {
        "no Git repository here, so only the probed files were searched for probes."
    } else {
        "no Git repository here, so no probe was searched for."
    })
}

/// The refusal for a move that needs a tree without probes.
pub(crate) fn refusal(paths: &FlowPaths, roots: &[PathBuf]) -> Option<String> {
    match guard(paths, roots, &[]) {
        Ok(found) => found,
        Err(why) => Some(format!("debug probes could not be searched: {why}")),
    }
}
