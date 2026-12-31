//! The simplify pass: which files the branch changes, and the receipt that says
//! a pass over them ended with passing checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::candidate;
use crate::cursor::{now_utc_seconds, read_cursor};
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;
use crate::review::settings::{base_point, git};

/// Dependency lock files: written by tools, so there is nothing to simplify.
const LOCKS: [&str; 9] = [
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "poetry.lock",
    "uv.lock",
    "go.sum",
    "Gemfile.lock",
    "composer.lock",
];

/// One file of the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// Relative to its root.
    pub path: String,
    /// Neither a plain document nor a lock file.
    pub code: bool,
}

/// What the last pass recorded.
pub(crate) struct Receipt {
    pub roots: Vec<PathBuf>,
    pub tree: String,
    pub files: BTreeMap<String, String>,
    pub at: String,
    /// `--base` of the pass, when it named one.
    pub base: Option<String>,
}

/// Whether a Markdown file is one an agent runs or reads: an agent or command
/// file, or part of a skill.
fn is_agent_text(root: &Path, path: &Path) -> bool {
    if path.extension().is_none_or(|e| e != "md") {
        return false;
    }
    // A file at the root is a plain document, whatever lies beside it.
    let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) else {
        return false;
    };
    // `docs/` writes about agents and commands, and about a skill at the root.
    let docs = path.starts_with("docs");
    let named = !docs && folder.iter().any(|f| f == "agents" || f == "commands");
    named
        || folder
            .ancestors()
            .filter(|f| !docs || !f.as_os_str().is_empty())
            .any(|f| root.join(f).join("SKILL.md").is_file())
}

fn is_code(root: &Path, path: &str) -> bool {
    let path = Path::new(path);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // Agents run a skill file.
    if name == "SKILL.md" {
        return true;
    }
    if name != "README.md" && is_agent_text(root, path) {
        return true;
    }
    let document = path.starts_with("docs")
        || path
            .extension()
            .is_some_and(|e| ["md", "rst"].iter().any(|d| e == *d));
    !document && !LOCKS.contains(&name)
}

/// Files changed since the branch point, committed or not, plus untracked ones.
pub fn changed(root: &Path, base: Option<&str>) -> Result<Vec<Changed>, String> {
    let unborn = base.is_none() && git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_err();
    let names = if unborn {
        let listed = git(
            root,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ],
        )?;
        listed.split('\0').map(str::to_string).collect()
    } else {
        crate::review::brief::changed_files(root, &base_point(root, base)?)?
    };
    Ok(names
        .into_iter()
        // A name ending in `/` is a nested repository, which no tree identity covers.
        .filter(|p| !p.is_empty() && !p.ends_with('/'))
        .filter(|p| !candidate::OWN.iter().any(|own| p.starts_with(own)))
        .map(|path| Changed {
            code: is_code(root, &path),
            path,
        })
        .collect())
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(path).map_err(|e| format!("worktree {}: {e}", path.display()))
}

/// The project root, canonical, when it is itself a Git work tree. A task
/// workspace is not one.
pub(crate) fn project_tree(paths: &FlowPaths) -> Option<PathBuf> {
    let root = paths.root();
    std::fs::symlink_metadata(root.join(".git")).ok()?;
    canonical(root).ok()
}

/// The roots a pass covers: the project's tree and the named worktrees. A
/// project root that is no work tree stands only when nothing is named.
pub(crate) fn roots(paths: &FlowPaths, worktrees: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if worktrees.is_empty() {
        return Ok(vec![paths.root().to_path_buf()]);
    }
    let mut roots = worktrees
        .iter()
        .map(|w| canonical(w))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(project) = project_tree(paths)
        && !roots.contains(&project)
    {
        roots.insert(0, project);
    }
    Ok(roots)
}

/// Refuses a root that is no Git work tree. An old task folder is one: its
/// repositories are member folders, so the message lists them.
pub(crate) fn repositories(paths: &FlowPaths, roots: &[PathBuf]) -> Result<(), String> {
    let Some(plain) = roots
        .iter()
        .find(|root| git(root, &["rev-parse", "--is-inside-work-tree"]).is_err())
    else {
        return Ok(());
    };
    let mut members: Vec<PathBuf> = std::fs::read_dir(paths.root())
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.join(".git").exists())
        .filter_map(|path| canonical(&path).ok())
        .collect();
    members.sort();
    let listed: String = members
        .iter()
        .map(|m| format!("\n  --worktree {}", shell_word(&m.display().to_string())))
        .collect();
    let under = if listed.is_empty() {
        ""
    } else {
        "\nGit worktrees here:"
    };
    Err(format!(
        "{} is no Git repository; pass --worktree <repo> for each repository of the change.{under}{listed}",
        diagnostic_value(&plain.display().to_string())
    ))
}

/// `path` as one word of a shell command.
fn shell_word(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c);
    if path.chars().all(plain) {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// ` --worktree <path>` for each of `roots` that can be read and is not the
/// project's own tree, so that a printed command keeps what a pass covered.
pub(crate) fn worktree_flags<'a>(
    paths: &FlowPaths,
    roots: impl IntoIterator<Item = &'a PathBuf>,
) -> String {
    let project = project_tree(paths);
    let named: BTreeSet<PathBuf> = roots
        .into_iter()
        .filter(|r| candidate::tree_of(std::slice::from_ref(*r)).is_ok())
        .filter_map(|r| canonical(r).ok())
        .filter(|r| Some(r) != project.as_ref())
        .collect();
    named
        .iter()
        .map(|r| format!(" --worktree {}", shell_word(&r.display().to_string())))
        .collect()
}

/// A file's name in the receipt: its path, below its root when there are several.
fn key(roots: &[PathBuf], root: &Path, path: &str) -> String {
    if roots.len() == 1 {
        path.to_string()
    } else {
        format!("{}/{path}", root.display())
    }
}

fn digest(roots: &[PathBuf], name: &str) -> String {
    let found = match roots {
        [root] => Some((root, name)),
        _ => roots.iter().find_map(|root| {
            let path = name.strip_prefix(&format!("{}/", root.display()))?;
            Some((root, path))
        }),
    };
    found
        .and_then(|(root, path)| candidate::snapshot_of(root, &[path.as_bytes().to_vec()]).ok())
        .unwrap_or_else(|| "unreadable".to_string())
}

/// Every changed file of `roots`, by receipt name.
fn names(roots: &[PathBuf], base: Option<&str>) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    for root in roots {
        out.extend(
            changed(root, base)?
                .into_iter()
                .map(|file| key(roots, root, &file.path)),
        );
    }
    Ok(out)
}

/// The files to look at: all that changed, or those that differ from `receipt`.
pub(crate) fn to_review(
    roots: &[PathBuf],
    base: Option<&str>,
    receipt: Option<&Receipt>,
) -> Result<Vec<String>, String> {
    let mut all = names(roots, base)?;
    if let Some(receipt) = receipt {
        all.extend(receipt.files.keys().cloned());
        all.retain(|name| receipt.files.get(name) != Some(&digest(roots, name)));
    }
    Ok(all.into_iter().collect())
}

/// Refuses while Git tracks the engine's own state: a receipt may then have come
/// with the change, so none counts.
fn untracked(paths: &FlowPaths) -> Result<(), String> {
    let file = paths.simplify_path();
    match candidate::tracked_engine_state(paths.root(), file.exists().then_some(file.as_path())) {
        Ok(None) => Ok(()),
        Ok(Some(name)) => Err(format!(
            "Git tracks the engine's own state, so no receipt can count.\n  tracked: {}\n  delete it (git rm -r <path>, then commit), then run this again.",
            diagnostic_value(&name)
        )),
        Err(why) => Err(format!(
            "where the receipt comes from could not be checked: {why}"
        )),
    }
}

/// The receipt on disk. One that Git tracks may have come with the change, and
/// one that leaves out the project's tree speaks for other work.
pub(crate) fn receipt(paths: &FlowPaths) -> Option<Receipt> {
    let bytes = std::fs::read(paths.simplify_path()).ok()?;
    untracked(paths).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    let roots: Vec<PathBuf> = doc["roots"]
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str().map(PathBuf::from))
        .collect();
    let covered = project_tree(paths).is_none_or(|project| {
        roots
            .iter()
            .any(|r| canonical(r).is_ok_and(|r| r == project))
    });
    if roots.is_empty() || !covered {
        return None;
    }
    Some(Receipt {
        roots,
        tree: doc["tree"].as_str()?.to_string(),
        files: serde_json::from_value(doc["files"].clone()).ok()?,
        at: doc["at"].as_str()?.to_string(),
        base: doc["base"].as_str().map(str::to_string),
    })
}

fn write(paths: &FlowPaths, body: &Value) -> Result<(), String> {
    let file = paths.simplify_path();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    vibe_core::fs::write_atomic(&file, format!("{body}\n").as_bytes()).map_err(|e| e.to_string())
}

/// Takes the tree out of the last receipt, so that it opens no edge; its files
/// still say what the next pass has to look at. `true` when there was one.
fn void(paths: &FlowPaths) -> Result<bool, String> {
    let Ok(bytes) = std::fs::read(paths.simplify_path()) else {
        return Ok(false);
    };
    let Ok(mut body @ Value::Object(_)) = serde_json::from_slice(&bytes) else {
        return Ok(false);
    };
    body["tree"] = "".into();
    write(paths, &body)?;
    Ok(true)
}

/// A project that is no work tree, asked for a pass with no worktree named,
/// cannot record one. A receipt whose worktrees are all gone would then refuse
/// for good, so it goes.
fn remove_emptied(paths: &FlowPaths, roots: &[PathBuf]) -> Result<(), String> {
    if project_tree(paths).is_some() || roots != [paths.root()] {
        return Ok(());
    }
    let Some(last) = receipt(paths).filter(|r| r.roots.iter().all(|r| !r.is_dir())) else {
        return Ok(());
    };
    let file = paths.simplify_path();
    std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let gone: Vec<String> = last
        .roots
        .iter()
        .map(|r| diagnostic_value(&r.display().to_string()))
        .collect();
    Err(format!(
        "the last pass names only worktrees that are gone ({}); its receipt is removed.\n  run: vibe flow simplify done --check \"<the test command>\" with --worktree for each current worktree",
        gone.join(", ")
    ))
}

/// Runs `check` in the project root and, when it passes and leaves the tree as
/// it was, records the pass over `roots`. The last pass ends here, however this
/// one does.
pub fn record(
    paths: &FlowPaths,
    roots: &[PathBuf],
    base: Option<&str>,
    check: &str,
) -> Result<(), String> {
    if check.trim().is_empty() {
        return Err("--check needs a command".to_string());
    }
    untracked(paths)?;
    remove_emptied(paths, roots)?;
    // Roots that can hold no receipt end no earlier pass.
    repositories(paths, roots)?;
    candidate::tree_of(roots)?;
    let had = void(paths)?;
    pass(paths, roots, base, check).map_err(|why| {
        if had {
            format!("{why} The last pass no longer holds.")
        } else {
            why
        }
    })?;
    untracked(paths)
}

fn pass(
    paths: &FlowPaths,
    roots: &[PathBuf],
    base: Option<&str>,
    check: &str,
) -> Result<(), String> {
    let shown: Vec<&str> = roots
        .iter()
        .map(|r| r.to_str().ok_or("a worktree path is not UTF-8"))
        .collect::<Result<_, _>>()?;
    let tree = candidate::tree_of(roots)?;
    let files: BTreeMap<String, String> = names(roots, base)?
        .into_iter()
        .map(|name| {
            let digest = digest(roots, &name);
            (name, digest)
        })
        .collect();
    let status = Command::new("sh")
        .args(["-c", check])
        .current_dir(paths.root())
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cannot run the check: {e}"))?;
    if !status.success() {
        return Err(format!(
            "the check failed ({status}); no receipt was written."
        ));
    }
    if candidate::tree_of(roots)? != tree {
        return Err(
            "the check changed the tree; no receipt was written. Run it again, or ignore the files it writes."
                .to_string(),
        );
    }
    let feature = read_cursor(paths).map_or(Value::Null, |cursor| cursor.feature);
    let body = json!({
        "v": 1,
        "feature": feature,
        "roots": shown,
        "tree": tree,
        "check": check,
        "base": base,
        "files": files,
        "at": now_utc_seconds(),
    });
    write(paths, &body)
}
