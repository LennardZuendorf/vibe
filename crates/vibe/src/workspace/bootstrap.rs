//! Bootstraps a task workspace (design §5.1, §5.4, §5.5).
//!
//! Every step is skip-if-present and byte-stable, so a re-run changes nothing. Paths are
//! inspected with `symlink_metadata`: an unexpected file type is refused, never followed or
//! overwritten.
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use vibe_core::dirs::Env;
use vibe_core::markers::{self, Style};

use super::git;
use super::instructions;
use super::layout::Layout;
use super::lessons;
use super::registry::{Entry, Repo};
use super::residue;
use crate::flow::run_flow;
use crate::links;
use crate::paths::Paths;

/// The marker owner and fragment of the workspace instructions.
const WORKSPACE_OWNER: &str = "workspace";
const WORKSPACE_FRAGMENT: &str = "05-workspace.md";
/// The marker owner and fragment of the merged lessons.
const LESSONS_OWNER: &str = "lessons";
const LESSONS_FRAGMENT: &str = "07-lessons.md";
/// The folders under the artifact folder: designs and plans.
const ARTIFACT_DIRS: [&str; 2] = ["specs", "plans"];
/// The exclude line that keeps a worktree's run directory out of git.
const EXCLUDE_LINE: &str = "/.vibe/run/";

/// Creates or refreshes everything a task workspace needs, and returns advice lines.
///
/// `brief` is the task brief. A brief that differs from an existing `brief.md` is an error and
/// nothing is written. With a brief passed to this call, a missing cursor is seeded at
/// `feature.design`; an existing cursor is never touched.
pub fn run(
    env: &Env,
    paths: &Paths,
    entry: &Entry,
    brief: Option<&str>,
) -> Result<Vec<String>, String> {
    if !entry.root.is_absolute() {
        return Err(format!(
            "workspace root {} is not absolute",
            entry.root.display()
        ));
    }
    let layout = Layout {
        root: entry.root.clone(),
    };
    let mut advice = Vec::new();

    // Decide the brief and the move before any write, so a refusal changes nothing.
    let brief_text = resolve_brief(&layout, brief)?;
    let moves = plan_artifacts(&layout, &entry.repos)?;
    let brief_given = brief.is_some_and(|b| !b.trim_end().is_empty());

    ensure_dir(&layout.root)?;
    ensure_dirs(&layout.root, ".vibe/run")?;
    write_if_absent(
        &layout.root.join(".vibe/spec.json"),
        b"{\"root\":\"spec\"}\n",
    )?;
    ensure_dir(&layout.spec_dir())?;
    let home = layout.artifact_home(&entry.repos);
    if home != layout.old_artifacts() {
        move_artifacts(&layout, &moves)?;
    }
    if !moves.is_empty() {
        advice.push(format!(
            "moved {} files from {} to {}",
            moves.len(),
            below(&layout.root, &layout.old_artifacts())?.display(),
            below(&layout.root, &home)?.display()
        ));
    }
    for dir in ARTIFACT_DIRS {
        let dir = home.join(dir);
        ensure_dirs(&layout.root, below(&layout.root, &dir)?)?;
        write_if_absent(&dir.join(".gitkeep"), b"")?;
    }
    if let Some(text) = &brief_text {
        write_if_absent(&layout.brief(), text.as_bytes())?;
    }

    for repo in &entry.repos {
        prepare_repo(repo)?;
    }

    // Instructions: workspace and lessons first, so the flow block sorts after them.
    let mut rendered = render_instructions(paths, entry, &layout, brief_text.as_deref())?;
    advice.append(&mut rendered.advice);
    write_managed(&layout.agents_md(), rendered.agents_md.as_bytes())?;
    for (fragment, body) in rendered.fragments {
        let dir = ".vibe/run/agents-md";
        ensure_dirs(&layout.root, dir)?;
        write_managed(&layout.root.join(dir).join(fragment), body.as_bytes())?;
    }
    link_claude_md(&layout)?;

    // The flow reads the data embedded in this binary (R31), so the root needs no repository's
    // data and no link to one: `render agents-md` writes the same policy-derived block either
    // way, and this is the layout the installer sets up (issue #157).
    let root = layout
        .root
        .to_str()
        .ok_or_else(|| format!("workspace root {} is not UTF-8", layout.root.display()))?;
    flow(env, &layout.root, root, &["init"])?;
    flow(env, &layout.root, root, &["render", "agents-md", "--write"])?;
    let cursor = layout.root.join(".vibe/run/flow/state.json");
    // Seed only when this invocation was given a brief; a stored brief.md alone (a resume
    // without --brief) never re-seeds a cursor that was removed.
    if brief_given && lstat(&cursor)?.is_none() {
        flow(
            env,
            &layout.root,
            root,
            &["state", "set", "feature.design", &entry.id],
        )?;
    }
    Ok(advice)
}

/// Runs one flow command at the workspace root; a non-zero exit is an error.
fn flow(env: &Env, cwd: &Path, root: &str, args: &[&str]) -> Result<(), String> {
    let mut argv = vec!["--root", root];
    argv.extend_from_slice(args);
    let (code, _, stderr) = run_flow(cwd, &argv, env);
    if code == 0 {
        Ok(())
    } else {
        Err(format!(
            "vibe-flow {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&stderr).trim()
        ))
    }
}

/// The text `brief.md` holds or will hold. A differing brief is refused.
pub(super) fn resolve_brief(
    layout: &Layout,
    brief: Option<&str>,
) -> Result<Option<String>, String> {
    let path = layout.brief();
    let existing = read_regular(&path)?;
    let given = brief.map(str::trim_end).filter(|b| !b.is_empty());
    match (given, existing) {
        (Some(given), Some(existing)) => {
            if given == existing.trim_end() {
                Ok(Some(existing))
            } else {
                Err(format!("brief differs — edit {}", path.display()))
            }
        }
        (Some(given), None) => Ok(Some(format!("{given}\n"))),
        (None, existing) => Ok(existing),
    }
}

/// One file of the old artifact folder and its place in the current one.
pub(super) struct ArtifactMove {
    from: PathBuf,
    to: PathBuf,
}

/// Lists the files that still lie in the old artifact folder. It writes nothing and makes every
/// refusal: a file that exists in both places, or a link or file where a folder belongs.
pub(super) fn plan_artifacts(layout: &Layout, repos: &[Repo]) -> Result<Vec<ArtifactMove>, String> {
    let home = layout.artifact_home(repos);
    let old = layout.old_artifacts();
    for dir in ARTIFACT_DIRS {
        check_dirs(&layout.root, &old.join(dir))?;
        check_dirs(&layout.root, &home.join(dir))?;
    }
    if home == old {
        return Ok(Vec::new());
    }
    let mut moves = Vec::new();
    for from in residue::workspace_files(&old)? {
        let to = home.join(below(&old, &from)?);
        if let Some(parent) = to.parent() {
            check_dirs(&layout.root, parent)?;
        }
        refuse_existing(&from, &to)?;
        moves.push(ArtifactMove { from, to });
    }
    Ok(moves)
}

/// Moves the planned files one rename at a time, then removes the emptied old folders. A run
/// that stops half way leaves each file in exactly one place, and the next run moves the rest.
fn move_artifacts(layout: &Layout, moves: &[ArtifactMove]) -> Result<(), String> {
    for ArtifactMove { from, to } in moves {
        if let Some(parent) = to.parent() {
            ensure_dirs(&layout.root, below(&layout.root, parent)?)?;
        }
        refuse_existing(from, to)?;
        fs::rename(from, to).map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
    }
    let old = layout.old_artifacts();
    if lstat(&old)?.is_some() {
        remove_emptied(&old)?;
    }
    let docs = layout.spec_dir().join("docs");
    let finder = docs.join(".DS_Store");
    if let Some(meta) = lstat(&finder)?
        && residue::is_finder_file(&finder, &meta)
    {
        fs::remove_file(&finder).map_err(|e| format!("{}: {e}", finder.display()))?;
    }
    match fs::remove_dir(&docs) {
        Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => {
            Err(format!("{}: {e}", docs.display()))
        }
        _ => Ok(()),
    }
}

fn refuse_existing(from: &Path, to: &Path) -> Result<(), String> {
    if lstat(to)?.is_none() {
        return Ok(());
    }
    Err(format!(
        "{} already exists, so {} was not moved — keep one of them, then run start again",
        to.display(),
        from.display()
    ))
}

/// Removes a folder tree that holds only empty `.gitkeep` files and Finder files. Any other file stays, and so
/// does its folder, which is an error.
fn remove_emptied(dir: &Path) -> Result<(), String> {
    let at = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    for item in fs::read_dir(dir).map_err(|e| at(dir, e))? {
        let path = item.map_err(|e| at(dir, e))?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| at(&path, e))?;
        if meta.is_dir() {
            remove_emptied(&path)?;
        } else if residue::is_seed(&path, &meta) || residue::is_finder_file(&path, &meta) {
            fs::remove_file(&path).map_err(|e| at(&path, e))?;
        }
    }
    fs::remove_dir(dir).map_err(|e| at(dir, e))
}

/// Creates the repo's run directory and keeps it out of git without touching a tracked file.
fn prepare_repo(repo: &Repo) -> Result<(), String> {
    match lstat(&repo.path)? {
        Some(meta) if meta.is_dir() => {}
        _ => {
            return Err(format!(
                "worktree {} of {} is missing",
                repo.path.display(),
                repo.name
            ));
        }
    }
    ensure_dirs(&repo.path, ".vibe/run")?;
    let probe = ".vibe/run/probe";
    if git::run(&repo.path, &["check-ignore", "-q", "--", probe]).is_ok() {
        return Ok(());
    }
    let common = git::run(&repo.path, &["rev-parse", "--git-common-dir"])
        .map_err(|e| format!("{}: {e}", repo.name))?;
    let common = PathBuf::from(common.trim());
    let common = if common.is_absolute() {
        common
    } else {
        repo.path.join(common)
    };
    ensure_dirs(&common, "info")?;
    let exclude = common.join("info/exclude");
    let mut text = read_regular(&exclude)?.unwrap_or_default();
    if text.lines().any(|l| l.trim() == EXCLUDE_LINE) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(EXCLUDE_LINE);
    text.push('\n');
    vibe_core::fs::write_atomic(&exclude, text.as_bytes()).map_err(|e| e.to_string())
}

/// Points `CLAUDE.md` at `AGENTS.md`.
fn link_claude_md(layout: &Layout) -> Result<(), String> {
    let link = layout.claude_md();
    let target = Path::new("AGENTS.md");
    match lstat(&link)? {
        None => links::create_link(&link, target),
        Some(meta) if meta.file_type().is_symlink() && links::is_link_to(&link, target) => Ok(()),
        Some(_) => Err(format!(
            "{} exists and is not a link to AGENTS.md — refusing to replace it",
            link.display()
        )),
    }
}

/// What the instructions step produces. Nothing is written while it is built.
struct Rendered {
    /// The new `AGENTS.md` text.
    agents_md: String,
    /// The ordered fragment files, as `(file name, body)`.
    fragments: Vec<(&'static str, String)>,
    advice: Vec<String>,
}

fn render_instructions(
    paths: &Paths,
    entry: &Entry,
    layout: &Layout,
    brief: Option<&str>,
) -> Result<Rendered, String> {
    let mut advice = Vec::new();
    let mut repo_lessons: Vec<(String, String)> = Vec::new();
    for repo in &entry.repos {
        match spec_root(&repo.path)? {
            None => advice.push(format!(
                "advice: no spec root in {} — its lessons were skipped",
                repo.name
            )),
            Some(root) => {
                let file = root.join("lessons.md");
                match lstat(&file)? {
                    None => {}
                    Some(meta) if meta.is_file() => {
                        let text = fs::read_to_string(&file)
                            .map_err(|e| format!("{}: {e}", file.display()))?;
                        repo_lessons.push((repo.name.clone(), text));
                    }
                    Some(_) => advice.push(format!(
                        "advice: lessons.md in {} is not a regular file — its lessons were skipped",
                        repo.name
                    )),
                }
            }
        }
    }
    let global_spec = paths.store.join("spec");
    let global = read_global(&global_spec.join("lessons.md"))?;
    let (lessons_body, mut lesson_advice) = lessons::render(global.as_deref(), &repo_lessons);
    advice.append(&mut lesson_advice);
    let lessons_body = format!("## Lessons\n\n{lessons_body}");

    let spec_entry = newest_design(&layout.artifact_home(&entry.repos))?;
    let workspace_body = instructions::workspace_block(entry, &global_spec, brief, spec_entry);

    let agents_path = layout.agents_md();
    let existing = read_regular(&agents_path)?.unwrap_or_default();
    let next = markers::upsert(&existing, Style::Html, WORKSPACE_OWNER, &workspace_body)
        .and_then(|t| markers::upsert(&t, Style::Html, LESSONS_OWNER, &lessons_body))
        .map_err(|e| format!("{}: {e}", agents_path.display()))?;
    let fragments = vec![
        (WORKSPACE_FRAGMENT, with_newline(workspace_body)),
        (LESSONS_FRAGMENT, with_newline(lessons_body)),
    ];
    Ok(Rendered {
        agents_md: next,
        fragments,
        advice,
    })
}

fn with_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// A repository's spec root, as the one resolver (`vibe_spec::discover_root`) names it: the
/// `.vibe/spec.json` `root` — relative or absolute, including `..` — the legacy `.spec/`, <!-- literal -->
/// or `docs/spec`.
///
/// Absent is `None`; an unreadable config, or a `root` that names no directory, is an error.
/// The root used to be re-derived here as `docs/spec` plus a guard that rejected every
/// non-`Normal` component, so a repo whose spec sits outside it (or on the legacy layout)
/// produced a task's AGENTS.md with none of its lessons and an advice line claiming it had no
/// spec root — issue #167.
fn spec_root(worktree: &Path) -> Result<Option<PathBuf>, String> {
    match vibe_spec::discover_root(worktree, None, None) {
        Ok(root) => Ok(Some(root.dir)),
        Err(vibe_spec::RootMiss::NotFound) => Ok(None),
        Err(miss) => Err(miss.message()),
    }
}

/// The user's global lessons; absent is clean.
fn read_global(path: &Path) -> Result<Option<String>, String> {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => fs::read_to_string(path)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Ok(_) => Err(format!("{} is not a file", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The newest `*-design.md` in the artifact folder, as `(path relative to that folder, text)`.
fn newest_design(artifacts: &Path) -> Result<Option<(String, String)>, String> {
    let dir = &artifacts.join("specs");
    let items = match fs::read_dir(dir) {
        Ok(items) => items,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for item in items {
        let item = item.map_err(|e| format!("{}: {e}", dir.display()))?;
        let Some(name) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !name.ends_with("-design.md") {
            continue;
        }
        let meta = fs::symlink_metadata(item.path())
            .map_err(|e| format!("{}: {e}", item.path().display()))?;
        if !meta.is_file() {
            continue;
        }
        let modified = meta
            .modified()
            .map_err(|e| format!("{}: {e}", item.path().display()))?;
        if best
            .as_ref()
            .is_none_or(|b| (modified, &name) > (b.0, &b.1))
        {
            best = Some((modified, name));
        }
    }
    match best {
        None => Ok(None),
        Some((_, name)) => {
            let path = dir.join(&name);
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(Some((format!("specs/{name}"), text)))
        }
    }
}

// --- file helpers ------------------------------------------------------------------------

fn lstat(path: &Path) -> Result<Option<Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The text of a regular file; `None` when absent. Any other file type is refused.
fn read_regular(path: &Path) -> Result<Option<String>, String> {
    match lstat(path)? {
        None => Ok(None),
        Some(meta) if meta.is_file() => fs::read_to_string(path)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Some(_) => Err(format!(
            "{} is not a regular file — refusing to use it",
            path.display()
        )),
    }
}

/// Creates `dir` when absent; an existing non-directory (or a link) is refused.
fn ensure_dir(dir: &Path) -> Result<(), String> {
    match lstat(dir)? {
        Some(meta) if meta.is_dir() => Ok(()),
        Some(_) => Err(not_a_directory(dir)),
        None => fs::create_dir(dir)
            .or_else(|e| match e.kind() {
                ErrorKind::NotFound => fs::create_dir_all(dir),
                _ => Err(e),
            })
            .map_err(|e| format!("{}: {e}", dir.display())),
    }
}

/// Refuses `dir` when any level of it below `base` exists and is not a real folder.
fn check_dirs(base: &Path, dir: &Path) -> Result<(), String> {
    let mut level = base.to_path_buf();
    for part in below(base, dir)?.components() {
        level.push(part);
        match lstat(&level)? {
            None => return Ok(()),
            Some(meta) if meta.is_dir() => {}
            Some(_) => return Err(not_a_directory(&level)),
        }
    }
    Ok(())
}

/// `path` relative to `base`.
fn below<'a>(base: &Path, path: &'a Path) -> Result<&'a Path, String> {
    path.strip_prefix(base)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn not_a_directory(path: &Path) -> String {
    format!("{} is not a directory — refusing to use it", path.display())
}

/// Creates each folder of `rel` under `base`, checking every level.
fn ensure_dirs(base: &Path, rel: impl AsRef<Path>) -> Result<(), String> {
    let mut dir = base.to_path_buf();
    for part in rel.as_ref().components() {
        dir.push(part);
        ensure_dir(&dir)?;
    }
    Ok(())
}

/// Writes `bytes` only when `path` is absent; an existing regular file is left as it is.
fn write_if_absent(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match lstat(path)? {
        None => vibe_core::fs::write_atomic(path, bytes).map_err(|e| e.to_string()),
        Some(meta) if meta.is_file() => Ok(()),
        Some(_) => Err(format!(
            "{} is not a regular file — refusing to replace it",
            path.display()
        )),
    }
}

/// Writes generated `bytes`, skipping the write when they are already there.
fn write_managed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match lstat(path)? {
        None => {}
        Some(meta) if meta.is_file() => {
            if fs::read(path).is_ok_and(|current| current == bytes) {
                return Ok(());
            }
        }
        Some(_) => {
            return Err(format!(
                "{} is not a regular file — refusing to replace it",
                path.display()
            ));
        }
    }
    vibe_core::fs::write_atomic(path, bytes).map_err(|e| e.to_string())
}
