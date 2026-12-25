//! The folders that can hold a task. They come from the workspace registry, the project
//! registry, the notes in `<state>/seen` and `git worktree list`; the disk is never scanned.
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use vibe_core::dirs::Env;
use vibe_core::markers::hash_bytes;

use super::in_parallel;
use crate::paths::Paths;
use crate::workspace::git;
use crate::workspace::registry::{self, Entry};
use crate::workspace::status::parse_ts;

/// How long a note lasts without a new flow move, in seconds: 90 days.
const NOTE_LIFE: u64 = 90 * 86_400;
/// How long Git may take when vibe knows no folder but the one it runs in.
const VISIT_LIMIT: Duration = Duration::from_secs(1);

/// What a folder is to vibe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A checkout or worktree, or a plain folder with a flow cursor.
    Checkout,
    /// The root of a `vibe task` workspace.
    Workspace(Entry),
}

/// One folder that can hold a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The physical path. A workspace whose folder is missing keeps its registered path.
    pub path: PathBuf,
    /// What the folder is.
    pub kind: Kind,
    /// The folder name of the main checkout; for a workspace, that of its first repository.
    pub group: String,
    /// Whether the plans are in the vibe store. Never true for a workspace, which holds its own.
    pub global_first: bool,
}

/// The folders found so far, and what could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// Each folder once: workspaces, registered checkouts, remembered folders, the current one.
    pub places: Vec<Place>,
    /// One line per source that could not be read.
    pub problems: Vec<String>,
    /// The home directory, which is never a place.
    home: PathBuf,
    /// The places that no list names: the folder where vibe runs, and the other worktrees of its
    /// repository.
    visited: Vec<PathBuf>,
}

/// Every folder that the files name, plus the one around `cwd`. Runs no Git, writes nothing.
pub fn known(env: &Env, paths: &Paths, cwd: &Path) -> Known {
    let mut known = Known {
        home: physical(&paths.home),
        ..Known::default()
    };
    match registry::load(paths) {
        Ok(found) => {
            for entry in found.workspaces {
                known.add_workspace(entry);
            }
        }
        Err(e) => known.problems.push(e),
    }
    let mut in_store = BTreeSet::new();
    match vibe_spec::known_projects(&spec_runtime(env, cwd)) {
        Ok(projects) => {
            for project in projects {
                for path in std::iter::once(&project.main_checkout).chain(&project.checkouts) {
                    if project.global_first {
                        in_store.extend(git::common_from_files(path));
                    }
                    known.add_checkout(path, project.global_first);
                }
            }
        }
        Err(e) => known.problems.push(format!("project registry: {e}")),
    }
    match notes(paths) {
        Ok(notes) => {
            for note in notes {
                known.add_checkout(&note.folder, false);
            }
        }
        Err(e) => known.problems.push(e),
    }
    if let Some(folder) = physical(cwd)
        .ancestors()
        .find(|dir| dir.join(".git").exists() || dir.join(".vibe").exists())
    {
        let listed = known.places.len();
        known.add_checkout(folder, false);
        known.visited = known.places[listed..]
            .iter()
            .map(|place| place.path.clone())
            .collect();
    }
    for place in &mut known.places {
        if place.kind == Kind::Checkout
            && git::common_from_files(&place.path).is_some_and(|common| in_store.contains(&common))
        {
            place.global_first = true;
        }
    }
    known
}

/// Adds the other worktrees of every repository in `known`, with one Git call per repository.
/// When no list names a folder, Git gets less time: there may be nothing to show.
pub fn with_worktrees(known: Known) -> Known {
    let listed = known
        .places
        .iter()
        .any(|place| !known.is_visited(&place.path));
    let limit = if listed {
        git::PROBE_LIMIT
    } else {
        VISIT_LIMIT
    };
    with_worktrees_within(known, limit)
}

fn with_worktrees_within(mut known: Known, limit: Duration) -> Known {
    let mut candidates = Vec::new();
    for place in &known.places {
        match &place.kind {
            Kind::Checkout => candidates.push((place.path.clone(), place.global_first)),
            Kind::Workspace(entry) => candidates.extend(
                entry
                    .repos
                    .iter()
                    .map(|repo| (repo.main_checkout.clone(), repo.spec_mode == "global-first")),
            ),
        }
    }
    // Checkouts first: the project registry knows the storage mode better than an old workspace.
    candidates.sort_by_key(|(path, _)| !known.has(path));
    let listed: BTreeSet<PathBuf> = candidates
        .iter()
        .filter(|(path, _)| !known.is_visited(path))
        .filter_map(|(path, _)| git::common_from_files(path))
        .collect();
    let is_listed =
        |path: &Path| git::common_from_files(path).is_some_and(|common| listed.contains(&common));
    known.visited.retain(|path| !is_listed(path));
    let mut asked = BTreeSet::new();
    candidates.retain(|(folder, _)| {
        git::common_from_files(folder).is_some_and(|common| asked.insert(common))
    });
    let answers = in_parallel(&candidates, |(folder, _)| {
        git::worktrees_within(folder, limit)
    });
    for ((folder, global_first), answer) in candidates.iter().zip(answers) {
        match answer {
            Ok(found) => {
                let before = known.places.len();
                for path in found {
                    // For a submodule Git lists its Git directory, not its checkout.
                    if path.join(".git").exists() {
                        known.add_checkout(&path, *global_first);
                    }
                }
                if known.is_visited(folder) {
                    let more = known.places[before..].iter().map(|p| p.path.clone());
                    known.visited.extend(more);
                }
            }
            Err(e) => known.problems.push(format!("{}: {e}", folder.display())),
        }
    }
    known
}

/// Best effort: notes that a cursor moved in `folder`. Never fails the caller.
///
/// Old notes are dropped on the way, by their own time alone: looking at a remembered folder
/// could block on a dead mount, and would forget the tasks of a drive that is not mounted.
pub fn note(paths: &Paths, folder: &Path) {
    let Ok(folder) = folder.canonicalize() else {
        return;
    };
    let Some(path) = folder.to_str() else {
        return;
    };
    if never_a_place(&folder, &physical(&paths.home)) {
        return;
    }
    let dir = paths.seen_dir();
    if fs::create_dir_all(&paths.state_dir).is_err() {
        return;
    }
    let _ = fs::create_dir(&dir);
    if !real_dir(&dir) {
        return;
    }
    let text = json!({
        "v": 1,
        "path": path,
        "seen": vibe_flow::cursor::now_utc_seconds(),
    });
    let _ = vibe_core::fs::write_atomic(&dir.join(note_name(path)), format!("{text}\n").as_bytes());
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        drop_old_notes(paths, now.as_secs());
    }
}

fn drop_old_notes(paths: &Paths, now: u64) {
    for note in notes(paths).unwrap_or_default() {
        if note
            .seen
            .is_some_and(|seen| now.saturating_sub(seen) > NOTE_LIFE)
        {
            let _ = fs::remove_file(&note.file);
        }
    }
}

/// What `<state>/seen` holds, for its removal.
pub struct Seen {
    /// The notes, and the temporary files of interrupted writes.
    pub ours: Vec<PathBuf>,
    /// Whether there is anything else.
    pub foreign: bool,
}

/// The content of `<state>/seen`; `None` when it does not exist.
pub fn seen(paths: &Paths) -> Result<Option<Seen>, String> {
    let dir = paths.seen_dir();
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("{} (not a real directory)", dir.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    }
    let fail = |e| format!("{}: {e}", dir.display());
    let mut seen = Seen {
        ours: Vec::new(),
        foreign: false,
    };
    for entry in fs::read_dir(&dir).map_err(fail)? {
        let file = entry.map_err(fail)?.path();
        if read_note(&file).is_some() || is_leftover(&file) {
            seen.ours.push(file);
        } else {
            seen.foreign = true;
        }
    }
    Ok(Some(seen))
}

impl Known {
    /// Whether vibe knows `path` only because it runs there. Without a task such a folder does
    /// not count as known.
    pub fn is_visited(&self, path: &Path) -> bool {
        self.visited.iter().any(|visited| visited == path)
    }

    /// Adds the worktrees that an earlier [`with_worktrees`] found and that are still there, so
    /// that a reread of the files does not need Git.
    pub fn with_found(mut self, earlier: &Known) -> Known {
        // Git can have found that a list names the repository around a visited folder.
        self.visited
            .retain(|path| !earlier.has(path) || earlier.is_visited(path));
        for place in &earlier.places {
            let still_there = place.kind == Kind::Checkout && place.path.join(".git").exists();
            if still_there && !self.has(&place.path) && !self.is_member(&place.path) {
                if earlier.is_visited(&place.path) {
                    self.visited.push(place.path.clone());
                }
                self.places.push(place.clone());
            }
        }
        for problem in &earlier.problems {
            if !self.problems.contains(problem) {
                self.problems.push(problem.clone());
            }
        }
        self
    }

    fn has(&self, path: &Path) -> bool {
        self.places.iter().any(|place| place.path == path)
    }

    fn add_workspace(&mut self, entry: Entry) {
        let path = physical(&entry.root);
        if never_a_place(&path, &self.home) || self.has(&path) {
            return;
        }
        self.places.push(Place {
            path,
            group: entry
                .repos
                .first()
                .and_then(|repo| folder_name(&repo.main_checkout))
                .unwrap_or_else(|| entry.id.clone()),
            kind: Kind::Workspace(entry),
            global_first: false,
        });
    }

    fn add_checkout(&mut self, folder: &Path, global_first: bool) {
        let Ok(path) = folder.canonicalize() else {
            return;
        };
        if !path.is_dir()
            || never_a_place(&path, &self.home)
            || self.has(&path)
            || self.is_member(&path)
        {
            return;
        }
        self.places.push(Place {
            group: group(&path),
            path,
            kind: Kind::Checkout,
            global_first,
        });
    }

    /// Whether `path` is the worktree of one repository inside a workspace.
    fn is_member(&self, path: &Path) -> bool {
        self.places.iter().any(|place| match &place.kind {
            Kind::Checkout => false,
            Kind::Workspace(entry) => entry.repos.iter().any(|r| physical(&r.path) == path),
        })
    }
}

/// One file of `<state>/seen`.
struct Note {
    file: PathBuf,
    folder: PathBuf,
    /// Epoch seconds; `None` when the time cannot be read.
    seen: Option<u64>,
}

/// The remembered folders. A file that is not a note is skipped, a linked directory is not read.
fn notes(paths: &Paths) -> Result<Vec<Note>, String> {
    let dir = paths.seen_dir();
    if !real_dir(&dir) {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut notes: Vec<Note> = entries
        .filter_map(|entry| read_note(&entry.ok()?.path()))
        .collect();
    notes.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(notes)
}

/// Reads `file` when vibe wrote it: a regular file with the name that belongs to its content.
fn read_note(file: &Path) -> Option<Note> {
    let name = file.file_name()?.to_str()?;
    if !name.ends_with(".json") || !regular_file(file) {
        return None;
    }
    let value: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let path = value.get("path")?.as_str()?;
    let folder = PathBuf::from(path);
    (value.get("v")? == 1 && folder.is_absolute() && name == note_name(path)).then(|| Note {
        file: file.to_path_buf(),
        folder,
        seen: value.get("seen").and_then(Value::as_str).and_then(parse_ts),
    })
}

fn note_name(path: &str) -> String {
    format!("{}.json", hash_bytes(path.as_bytes()))
}

/// Whether `file` is a temporary file of an interrupted `write_atomic` of a note:
/// `.<hash>.json.tmp.<pid>.<count>.<nanoseconds>`.
fn is_leftover(file: &Path) -> bool {
    let parts = file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix('.'))
        .and_then(|name| name.split_once(".json.tmp."));
    parts.is_some_and(|(hash, rest)| {
        let numbers: Vec<&str> = rest.split('.').collect();
        hash.len() == 16
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && numbers.len() == 3
            && numbers
                .iter()
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }) && regular_file(file)
}

fn regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn spec_runtime(env: &Env, cwd: &Path) -> vibe_spec::Runtime {
    vibe_spec::Runtime {
        cwd: cwd.to_path_buf(),
        env: env
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect(),
    }
}

fn physical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn never_a_place(path: &Path, home: &Path) -> bool {
    path.parent().is_none() || path == home
}

fn folder_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

/// The folder name of the main checkout of `checkout`, or the name of its bare repository.
fn group(checkout: &Path) -> String {
    let main = match git::common_from_files(checkout) {
        Some(common) if !common.starts_with(checkout) => common,
        _ => checkout.to_path_buf(),
    };
    let name = folder_name(&main).unwrap_or_default();
    if main == checkout {
        name
    } else if name.starts_with('.') {
        main.parent().and_then(folder_name).unwrap_or(name)
    } else {
        name.strip_suffix(".git").unwrap_or(&name).to_string()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use vibe_core::testscratch::scratch;

    /// `<at>/.git` as Git writes it for a worktree of the repository `common`.
    fn link(common: &Path, name: &str, at: &Path) {
        let admin = common.join("worktrees").join(name);
        fs::create_dir_all(&admin).unwrap();
        fs::create_dir_all(at).unwrap();
        fs::write(admin.join("commondir"), "../..\n").unwrap();
        fs::write(at.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
    }

    #[test]
    fn a_worktree_is_grouped_by_its_main_checkout() {
        let owner = scratch("vibe", "places-group");
        let s = owner.canonicalize().unwrap();
        let main = s.join("api");
        fs::create_dir_all(main.join(".git")).unwrap();
        link(&main.join(".git"), "x", &s.join("x"));
        link(&s.join("tool.git"), "y", &s.join("y"));
        link(&s.join("web/.bare"), "z", &s.join("web/z"));
        fs::create_dir_all(s.join("plain")).unwrap();
        for (folder, want) in [
            ("api", "api"),
            ("x", "api"),
            ("y", "tool"),
            ("web/z", "web"),
            ("plain", "plain"),
        ] {
            assert_eq!(group(&s.join(folder)), want, "{folder}");
        }
    }

    fn paths_in(base: &Path) -> (Env, Paths) {
        let home = base.to_str().unwrap().to_string();
        let env = Env::new([("HOME".to_string(), home)], false);
        let paths = Paths::from_env(&env).unwrap();
        (env, paths)
    }

    #[test]
    fn a_note_lasts_ninety_days() {
        let owner = scratch("vibe", "places-age");
        let (_, paths) = paths_in(&owner);
        let dir = paths.seen_dir();
        fs::create_dir_all(&dir).unwrap();
        for (path, seen) in [
            ("/91-days", "2026-09-25T12:00:00Z"),
            ("/89-days", "2026-09-27T12:00:00Z"),
            ("/future", "2027-09-27T12:00:00Z"),
            ("/unreadable", "long ago"),
        ] {
            let text = json!({"v": 1, "path": path, "seen": seen}).to_string();
            fs::write(dir.join(note_name(path)), text).unwrap();
        }
        drop_old_notes(&paths, parse_ts("2026-12-25T12:00:00Z").unwrap());
        let left: Vec<PathBuf> = notes(&paths)
            .unwrap()
            .into_iter()
            .map(|n| n.folder)
            .collect();
        assert_eq!(
            left,
            ["/89-days", "/future", "/unreadable"].map(PathBuf::from)
        );
    }

    #[cfg(unix)]
    #[test]
    fn repositories_that_hang_do_not_add_up() {
        use crate::workspace::git::tests::{hang, init_repo};
        let owner = scratch("vibe", "places-hang");
        let base = owner.canonicalize().unwrap();
        let (env, paths) = paths_in(&base);
        for name in ["d", "b", "a", "c"] {
            let repo = base.join(name);
            init_repo(&repo);
            hang(&repo);
            note(&paths, &repo);
        }
        let known = known(&env, &paths, &base);
        let start = std::time::Instant::now();
        let all = with_worktrees_within(known, Duration::from_secs(1));
        assert!(start.elapsed() < Duration::from_secs(2));
        let want = ["a", "b", "c", "d"].map(|name| {
            format!(
                "{}: git gave no answer within 1s",
                base.join(name).display()
            )
        });
        assert_eq!(all.problems, want);
        assert_eq!(all.places.len(), 4);
    }

    #[cfg(unix)]
    #[test]
    fn a_reread_of_the_files_keeps_the_worktrees_that_are_still_there() {
        use crate::workspace::git::tests::init_repo;
        let owner = scratch("vibe", "places-found");
        let base = owner.canonicalize().unwrap();
        let (env, paths) = paths_in(&base);
        let (repo, side) = (base.join("api"), base.join("side"));
        init_repo(&repo);
        note(&paths, &repo);
        let add = [
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            side.to_str().unwrap(),
        ];
        let added = std::process::Command::new("git")
            .current_dir(&repo)
            .args(add)
            .status();
        assert!(added.unwrap().success());
        let found = with_worktrees(known(&env, &paths, &base));
        let again = |found: &Known| known(&env, &paths, &base).with_found(found);
        assert_eq!(again(&found), found);
        fs::remove_dir_all(&side).unwrap();
        let folders: Vec<PathBuf> = again(&found).places.into_iter().map(|p| p.path).collect();
        assert_eq!(folders, [repo]);
    }

    #[test]
    fn a_file_that_is_not_a_note_is_skipped() {
        let owner = scratch("vibe", "places-notes");
        let base = owner.canonicalize().unwrap();
        let (env, paths) = paths_in(&base);
        assert_eq!(known(&env, &paths, &base).problems, Vec::<String>::new());
        let (work, stray) = (base.join("work"), base.join("stray"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&stray).unwrap();
        note(&paths, &work);
        note(&paths, &base);
        note(&paths, Path::new("/"));
        let seen = paths.seen_dir();
        assert_eq!(fs::read_dir(&seen).unwrap().count(), 1);
        for (name, text) in [
            ("a.json", "{".to_string()),
            ("b.json", json!({"v": 2, "path": stray}).to_string()),
            ("c.json", json!({"v": 1, "path": "stray"}).to_string()),
            ("d.json", json!({"v": 1}).to_string()),
            (".e.json.tmp.1", json!({"v": 1, "path": stray}).to_string()),
        ] {
            fs::write(seen.join(name), text).unwrap();
        }
        let found = known(&env, &paths, &base);
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(found.places.len(), 1);
        assert_eq!(found.places[0].path, work);
        assert_eq!(found.places[0].group, "work");
    }
}
