//! The folders that can hold a task. They come from the workspace registry, the project
//! registry, the notes in `<state>/seen` and `git worktree list`; the disk is never scanned.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use vibe_core::dirs::Env;
use vibe_core::markers::hash_bytes;

use super::{Limited, in_parallel};
use crate::paths::Paths;
use crate::workspace::git;
use crate::workspace::registry::{self, Entry};
use crate::workspace::status::parse_ts;

/// How long a note lasts without a new flow move, in seconds: 90 days.
const NOTE_LIFE: u64 = 90 * 86_400;
/// How long Git may take when vibe knows no folder but the one it runs in.
const VISIT_LIMIT: Duration = Duration::from_secs(1);

/// How long a folder may take to answer before vibe goes on without it.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(2);

/// Every look at a folder that the lists name; shared, so that a hung one is looked at once.
static LOOKS: Limited<Look> = Limited::new();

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
    /// The places that did not answer in time.
    silent: BTreeSet<PathBuf>,
    /// The worktrees that belong to a workspace.
    members: BTreeSet<PathBuf>,
}

/// What the disk says about a folder.
#[derive(Clone)]
struct Look {
    /// The physical path.
    path: PathBuf,
    is_dir: bool,
    /// Whether it holds a `.git`.
    checkout: bool,
    common: Option<PathBuf>,
    group: String,
}

/// A look at a folder, and whether it did not answer in time.
type Seeing = (Look, bool);

fn look(folder: &Path) -> Look {
    let path = physical(folder);
    let common = git::common_from_files(&path);
    Look {
        is_dir: path.is_dir(),
        checkout: path.join(".git").exists(),
        group: group(&path, common.as_deref()),
        common,
        path,
    }
}

/// Looks at all `folders` at once, within [`ANSWER_LIMIT`]. A folder that does not answer is
/// what it was the last time; one that never did counts as a checkout.
fn look_at<'a>(folders: impl IntoIterator<Item = &'a Path>) -> BTreeMap<PathBuf, Seeing> {
    let pending: Vec<_> = BTreeSet::from_iter(folders)
        .into_iter()
        .map(|folder| {
            let own = folder.to_path_buf();
            (folder, LOOKS.start(folder, move || look(&own)))
        })
        .collect();
    pending
        .into_iter()
        .map(|(folder, pending)| {
            let (last, answered) = pending.wait(ANSWER_LIMIT);
            let silent = !answered || last.is_none();
            let seen = last.unwrap_or_else(|| Look {
                path: folder.to_path_buf(),
                is_dir: true,
                checkout: true,
                common: None,
                group: folder_name(folder).unwrap_or_default(),
            });
            (folder.to_path_buf(), (seen, silent))
        })
        .collect()
}

/// Every folder that the files name, plus the one around `cwd`. Runs no Git, writes nothing, and
/// waits at most [`ANSWER_LIMIT`] for the folders.
pub fn known(env: &Env, paths: &Paths, cwd: &Path) -> Known {
    let mut known = Known {
        home: physical(&paths.home),
        ..Known::default()
    };
    let workspaces = registry::load(paths).map_or_else(
        |e| {
            known.problems.push(e);
            Vec::new()
        },
        |found| found.workspaces,
    );
    let projects = vibe_spec::known_projects(&spec_runtime(env, cwd)).unwrap_or_else(|e| {
        known.problems.push(format!("project registry: {e}"));
        Vec::new()
    });
    let noted = notes(paths).unwrap_or_else(|e| {
        known.problems.push(e);
        Vec::new()
    });
    let around = physical(cwd)
        .ancestors()
        .find(|dir| dir.join(".git").exists() || dir.join(".vibe").exists())
        .map(Path::to_path_buf);
    let registered: Vec<(&PathBuf, bool)> = projects
        .iter()
        .flat_map(|project| {
            (std::iter::once(&project.main_checkout).chain(&project.checkouts))
                .map(|path| (path, project.global_first))
        })
        .collect();
    let seen = look_at(
        (workspaces.iter())
            .flat_map(|entry| {
                std::iter::once(&entry.root).chain(entry.repos.iter().map(|r| &r.path))
            })
            .chain(registered.iter().map(|(path, _)| *path))
            .chain(noted.iter().map(|note| &note.folder))
            .chain(around.as_ref())
            .map(PathBuf::as_path),
    );
    for entry in workspaces {
        known.add_workspace(entry, &seen);
    }
    let mut in_store = BTreeSet::new();
    for (path, global_first) in registered {
        if let Some(seeing) = seen.get(path) {
            if global_first {
                in_store.extend(seeing.0.common.clone());
            }
            known.add_checkout(seeing, global_first);
        }
    }
    for seeing in noted.iter().filter_map(|note| seen.get(&note.folder)) {
        known.add_checkout(seeing, false);
    }
    if let Some(seeing) = around.and_then(|folder| seen.get(&folder)) {
        let listed = known.places.len();
        known.add_checkout(seeing, false);
        known.visited = known.places[listed..]
            .iter()
            .map(|place| place.path.clone())
            .collect();
    }
    let commons: BTreeMap<&Path, &Path> = seen
        .values()
        .filter_map(|(look, _)| Some((look.path.as_path(), look.common.as_deref()?)))
        .collect();
    for place in &mut known.places {
        if place.kind == Kind::Checkout
            && (commons.get(place.path.as_path())).is_some_and(|common| in_store.contains(*common))
        {
            place.global_first = true;
        }
    }
    known
}

/// Adds the other worktrees of every repository in `known`, with one Git call per repository.
/// When no list names a folder, Git gets less time: there may be nothing to show.
pub fn with_worktrees(known: Known) -> Known {
    with_worktrees_after(known, &Known::default())
}

/// [`with_worktrees`] for a screen that has looked before: a repository that Git is not asked
/// about, or gives no answer for, keeps the folders of `earlier` that are still there.
pub fn with_worktrees_after(known: Known, earlier: &Known) -> Known {
    let listed = known
        .places
        .iter()
        .any(|place| !known.is_visited(&place.path));
    let limit = if listed {
        git::PROBE_LIMIT
    } else {
        VISIT_LIMIT
    };
    with_worktrees_within(known, earlier, limit)
}

fn with_worktrees_within(mut known: Known, earlier: &Known, limit: Duration) -> Known {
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
    let seen = look_at(candidates.iter().map(|(path, _)| path.as_path()));
    let common = |path: &Path| seen.get(path).and_then(|(look, _)| look.common.clone());
    let listed: BTreeSet<PathBuf> = candidates
        .iter()
        .filter(|(path, _)| !known.is_visited(path))
        .filter_map(|(path, _)| common(path))
        .collect();
    let is_listed = |path: &Path| common(path).is_some_and(|common| listed.contains(&common));
    known.visited.retain(|path| !is_listed(path));
    // The repositories that Git has not answered for, each with its storage mode.
    let mut unanswered = BTreeMap::new();
    for (folder, global_first) in &candidates {
        if let Some(common) = common(folder) {
            unanswered.entry(common).or_insert(*global_first);
        }
    }
    // Git on a folder that does not answer would hang too, again in every round.
    let answers = |path: &Path| !known.is_silent(path) && seen.get(path).is_some_and(|s| !s.1);
    let mut asked = BTreeSet::new();
    candidates.retain(|(folder, _)| {
        answers(folder) && common(folder).is_some_and(|common| asked.insert(common))
    });
    let answers = in_parallel(&candidates, |(folder, _)| {
        git::worktrees_within(folder, limit)
    });
    for ((folder, global_first), answer) in candidates.iter().zip(answers) {
        match answer {
            Ok(found) => {
                if let Some(common) = common(folder) {
                    unanswered.remove(&common);
                }
                let before = known.places.len();
                let worktrees = look_at(found.iter().map(PathBuf::as_path));
                for path in &found {
                    // For a submodule Git lists its Git directory, not its checkout.
                    if let Some(seeing) = worktrees.get(path).filter(|(look, _)| look.checkout) {
                        known.add_checkout(seeing, *global_first);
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
    if !unanswered.is_empty() {
        known.keep_worktrees(earlier, &unanswered, &listed);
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
        let worktrees: Vec<&Place> = (earlier.places.iter())
            .filter(|place| place.kind == Kind::Checkout && !self.has(&place.path))
            .collect();
        let seen = look_at(worktrees.iter().map(|place| place.path.as_path()));
        for place in worktrees {
            let there = seen.get(&place.path).filter(|(look, _)| look.checkout);
            if let Some((_, silent)) = there.filter(|_| !self.members.contains(&place.path)) {
                if *silent {
                    self.silent.insert(place.path.clone());
                }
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

    /// Adds the folders of `earlier` that belong to one of the `repositories` and are still there.
    fn keep_worktrees(
        &mut self,
        earlier: &Known,
        repositories: &BTreeMap<PathBuf, bool>,
        listed: &BTreeSet<PathBuf>,
    ) {
        let checkouts = || (earlier.places.iter()).filter(|place| place.kind == Kind::Checkout);
        let seen = look_at(checkouts().map(|place| place.path.as_path()));
        for seeing in checkouts().filter_map(|place| seen.get(&place.path)) {
            let look = &seeing.0;
            let Some(common) = look.common.as_ref().filter(|_| look.checkout) else {
                continue;
            };
            let Some(&global_first) = repositories.get(common) else {
                continue;
            };
            let before = self.places.len();
            self.add_checkout(seeing, global_first);
            if self.places.len() > before && !listed.contains(common) {
                let added = &self.places[before].path;
                if earlier.is_visited(added) {
                    self.visited.push(added.clone());
                }
            }
        }
    }

    /// Whether the folder did not answer in time.
    pub fn is_silent(&self, path: &Path) -> bool {
        self.silent.contains(path)
    }

    fn has(&self, path: &Path) -> bool {
        self.places.iter().any(|place| place.path == path)
    }

    fn add_workspace(&mut self, entry: Entry, seen: &BTreeMap<PathBuf, Seeing>) {
        let Some((root, silent)) = seen.get(&entry.root) else {
            return;
        };
        let path = root.path.clone();
        if never_a_place(&path, &self.home) || self.has(&path) {
            return;
        }
        if *silent {
            self.silent.insert(path.clone());
        }
        let members: Vec<&Seeing> = (entry.repos.iter())
            .filter_map(|repo| seen.get(&repo.path))
            .collect();
        if members.iter().any(|(_, silent)| *silent) {
            self.silent.insert(path.clone());
        }
        self.members
            .extend(members.iter().map(|(look, _)| look.path.clone()));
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

    fn add_checkout(&mut self, (look, silent): &Seeing, global_first: bool) {
        let path = &look.path;
        if !look.is_dir
            || never_a_place(path, &self.home)
            || self.has(path)
            || self.members.contains(path)
        {
            return;
        }
        if *silent {
            self.silent.insert(path.clone());
        }
        self.places.push(Place {
            group: look.group.clone(),
            path: path.clone(),
            kind: Kind::Checkout,
            global_first,
        });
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
fn group(checkout: &Path, common: Option<&Path>) -> String {
    let main = match common {
        Some(common) if !common.starts_with(checkout) => common.to_path_buf(),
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
            let at = s.join(folder);
            let common = git::common_from_files(&at);
            assert_eq!(group(&at, common.as_deref()), want, "{folder}");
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
        let all = with_worktrees_within(known, &Known::default(), Duration::from_secs(1));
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

    #[cfg(unix)]
    #[test]
    fn a_git_that_hangs_for_one_round_keeps_the_worktrees() {
        use crate::workspace::git::tests::{hang, init_repo};
        let owner = scratch("vibe", "places-hang-once");
        let base = owner.canonicalize().unwrap();
        let (env, paths) = paths_in(&base);
        let (repo, side) = (base.join("api"), base.join("side"));
        init_repo(&repo);
        note(&paths, &repo);
        let added = std::process::Command::new("git")
            .current_dir(&repo)
            .args(["worktree", "add", "-q", "-b", "side"])
            .arg(&side)
            .status();
        assert!(added.unwrap().success());
        let round = |earlier: &Known| {
            with_worktrees_within(known(&env, &paths, &base), earlier, Duration::from_secs(1))
        };
        let found = round(&Known::default());
        assert_eq!(found.places.len(), 2);

        let config = fs::read(repo.join(".git/config")).unwrap();
        hang(&repo);
        let hung = round(&found);
        assert_eq!(hung.places, found.places);
        let problem = format!("{}: git gave no answer within 1s", repo.display());
        assert_eq!(hung.problems, [problem]);

        fs::write(repo.join(".git/config"), config).unwrap();
        assert_eq!(round(&hung), found);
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
