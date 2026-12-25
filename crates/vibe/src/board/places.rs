//! The folders that can hold a task. They come from the workspace registry, the project
//! registry, the notes in `<state>/seen` and `git worktree list`; the disk is never scanned.
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vibe_core::dirs::Env;
use vibe_core::markers::hash_bytes;

use crate::paths::Paths;
use crate::workspace::git;
use crate::workspace::registry::{self, Entry};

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
        known.add_checkout(folder, false);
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
pub fn with_worktrees(mut known: Known) -> Known {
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
    let mut asked = BTreeSet::new();
    for (folder, global_first) in candidates {
        let Some(common) = git::common_from_files(&folder) else {
            continue;
        };
        if !asked.insert(common) {
            continue;
        }
        match git::worktrees(&folder) {
            Ok(found) => {
                for path in found {
                    // For a submodule Git lists its Git directory, not its checkout.
                    if path.join(".git").exists() {
                        known.add_checkout(&path, global_first);
                    }
                }
            }
            Err(e) => known.problems.push(format!("{}: {e}", folder.display())),
        }
    }
    known
}

/// Best effort: notes that a cursor moved in `folder`. Never fails the caller.
///
/// Notes of folders that are gone are dropped on the way.
pub fn note(paths: &Paths, folder: &Path) {
    for note in notes(paths).unwrap_or_default() {
        if fs::metadata(&note.folder).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
            let _ = fs::remove_file(&note.file);
        }
    }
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
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let text = json!({
        "v": 1,
        "path": path,
        "seen": vibe_flow::cursor::now_utc_seconds(),
    });
    let file = dir.join(format!("{}.json", hash_bytes(path.as_bytes())));
    let _ = vibe_core::fs::write_atomic(&file, format!("{text}\n").as_bytes());
}

impl Known {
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
}

/// The remembered folders. A file that is not a note is skipped.
fn notes(paths: &Paths) -> Result<Vec<Note>, String> {
    let dir = paths.seen_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut notes: Vec<Note> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.path();
            if !entry.file_type().ok()?.is_file() || file.extension()? != "json" {
                return None;
            }
            let value: Value = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
            let folder = PathBuf::from(value.get("path")?.as_str()?);
            (value.get("v")? == 1 && folder.is_absolute()).then_some(Note { file, folder })
        })
        .collect();
    notes.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(notes)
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

    #[test]
    fn a_file_that_is_not_a_note_is_skipped() {
        let owner = scratch("vibe", "places-notes");
        let base = owner.canonicalize().unwrap();
        let env = Env::new(
            [("HOME".to_string(), base.to_str().unwrap().to_string())],
            false,
        );
        let paths = Paths::from_env(&env).unwrap();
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
