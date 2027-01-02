//! The one `vibe debug` session of a checkout: what a new chat needs to resume.
//!
//! It lives in `.vibe/run/debug/` where the repository has adopted vibe and Git
//! ignores that path. A guest repository gets no file: the session then lives in
//! vibe's state directory, under a hash of the checkout's top level.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::candidate;
use crate::debug::{fail, write};
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;

/// What `note --result` accepts.
pub const RESULTS: [&str; 7] = [
    "ROOT_CAUSE",
    "NEEDS_USER",
    "NOT_FOUND",
    "BLOCKED",
    "DIED",
    "REFUSED",
    "NOT_FIXED",
];

const FAILURES: [&str; 4] = ["NOT_FOUND", "REFUSED", "NOT_FIXED", "DIED"];

const IN_REPO: &str = ".vibe/run/debug";

/// The attempts that failed and the questions put to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub failures: usize,
    pub asks: usize,
}

/// A file that already differed from `HEAD` when the session started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirty {
    /// Named from the top level of the checkout.
    pub path: String,
    /// `None` when the file was not there.
    pub hash: Option<String>,
    pub copy: Option<PathBuf>,
}

/// One open session, as read from its directory.
#[derive(Debug, Clone)]
pub struct Session {
    dir: PathBuf,
    /// The project root, which probe files are named from.
    root: PathBuf,
    id: String,
    state: Value,
}

/// 64-bit FNV-1a.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The output of a `git` command in `root`, `None` when it did not succeed.
fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = candidate::git_command(root).args(args).output().ok()?;
    output.status.success().then_some(output.stdout)
}

/// The top level of the checkout around the project root, else that root.
fn top(paths: &FlowPaths) -> PathBuf {
    let found = git(paths.root(), &["rev-parse", "--show-toplevel"])
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out).trim_end_matches(['\n', '\r'])));
    let top = found.unwrap_or_else(|| paths.root().to_path_buf());
    fs::canonicalize(&top).unwrap_or(top)
}

fn adopted(root: &Path) -> bool {
    let block = fs::read_to_string(root.join("AGENTS.md")).is_ok_and(|text| {
        text.lines()
            .any(|line| line.trim_end() == "<!-- vibe:instructions:start -->")
    });
    block || git(root, &["ls-files", "--", ".vibe"]).is_some_and(|out| !out.is_empty())
}

fn state_dir(paths: &FlowPaths) -> Option<PathBuf> {
    let top = top(paths);
    let hash = fnv(top.as_os_str().as_encoded_bytes());
    let home = paths.state_home()?;
    Some(home.join("debug").join(format!("{hash:016x}")))
}

/// Where a new session goes.
fn home(paths: &FlowPaths) -> Result<PathBuf, String> {
    let root = paths.root();
    let probe = format!("{IN_REPO}/session.json");
    if adopted(root) && git(root, &["check-ignore", "-q", "--", &probe]).is_some() {
        return Ok(root.join(IN_REPO));
    }
    state_dir(paths).ok_or_else(|| {
        "no state directory for the session: set VIBE_STATE to an absolute path".to_string()
    })
}

fn private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| fail(dir, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| fail(dir, e))?;
    }
    Ok(())
}

/// The content of one file of the tree; `None` when there is none.
fn content(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(fail(path, e)),
    };
    if meta.is_symlink() {
        let to = fs::read_link(path).map_err(|e| fail(path, e))?;
        return Ok(Some(to.into_os_string().into_encoded_bytes()));
    }
    if !meta.is_file() {
        return Ok(None);
    }
    fs::read(path).map(Some).map_err(|e| fail(path, e))
}

/// `bytes` as a session records them.
fn hashed(bytes: &[u8]) -> String {
    format!("{:016x}", fnv(bytes))
}

/// The files of the checkout at `top` that differ from `base` or are untracked.
/// `None` without Git.
fn differing(top: &Path, base: Option<&str>) -> Result<Option<Vec<String>>, String> {
    if git(top, &["rev-parse", "--is-inside-work-tree"]).is_none() {
        return Ok(None);
    }
    let changed: &[&str] = match base {
        Some(base) => &["diff", "--name-only", "-z", "--no-renames", base, "--"],
        None => &["ls-files", "-z", "--cached"],
    };
    let mut names = Vec::new();
    for args in [
        changed,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    ] {
        let out = git(top, args).ok_or("git could not list the changed files")?;
        names.extend(
            out.split(|b| *b == 0)
                .filter(|name| !name.is_empty())
                .map(|name| String::from_utf8_lossy(name).into_owned()),
        );
    }
    names.sort();
    names.dedup();
    Ok(Some(names))
}

fn head(top: &Path) -> Option<String> {
    let out = git(top, &["rev-parse", "--verify", "-q", "HEAD"])?;
    Some(String::from_utf8_lossy(&out).trim().to_string())
}

fn load(paths: &FlowPaths, dir: PathBuf) -> Result<Option<Session>, String> {
    let file = dir.join("session.json");
    let text = match fs::read(&file) {
        Ok(text) => text,
        // Below something that is no directory there is no session either.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(fail(&file, e)),
    };
    let state: Value = serde_json::from_slice(&text).map_err(|e| fail(&file, e))?;
    let id = state["id"]
        .as_str()
        .ok_or_else(|| fail(&file, "no session id"))?
        .to_string();
    Ok(Some(Session {
        dir,
        root: paths.root().to_path_buf(),
        id,
        state,
    }))
}

/// The open session of this checkout. Looks in both places, so that a change to
/// the ignore rules cannot hide one. Writes nothing.
pub fn current(paths: &FlowPaths) -> Result<Option<Session>, String> {
    match load(paths, paths.root().join(IN_REPO))? {
        Some(session) => Ok(Some(session)),
        None => match state_dir(paths) {
            Some(dir) => load(paths, dir),
            None => Ok(None),
        },
    }
}

/// Opens the session. Refused while one is open.
pub fn open(paths: &FlowPaths, slug: &str) -> Result<Session, String> {
    let fits = (1..=48).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'));
    if !fits {
        return Err("a slug is 1 to 48 of a-z, 0-9 and '-'".to_string());
    }
    if let Some(open) = current(paths)? {
        return Err(format!(
            "session {} ({}) is already open here. Resume it: vibe debug note\nor close it first: vibe debug end",
            diagnostic_value(open.id()),
            diagnostic_value(open.slug()),
        ));
    }
    let dir = home(paths)?;
    private_dir(&dir)?;
    for name in ["out", "dirty"] {
        private_dir(&dir.join(name))?;
    }
    let top = top(paths);
    let head = head(&top);
    let mut dirty = Vec::new();
    for (at, path) in differing(&top, head.as_deref())?
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let bytes = content(&top.join(path))?;
        let copy = match &bytes {
            Some(bytes) => {
                let name = format!("dirty/{at}");
                write(&dir.join(&name), bytes)?;
                Some(name)
            }
            None => None,
        };
        let hash = bytes.as_deref().map(hashed);
        dirty.push(json!({ "path": path, "hash": hash, "copy": copy }));
    }
    write(&dir.join("events.ndjson"), b"")?;
    write(&dir.join("runs.json"), b"[]\n")?;
    write(&dir.join("notes.md"), b"")?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seed = format!("{now} {} {slug}", std::process::id());
    let id = format!("dbg-{:06x}", fnv(seed.as_bytes()) & 0x00ff_ffff);
    let session = Session {
        dir,
        root: paths.root().to_path_buf(),
        state: json!({
            "id": id, "slug": slug, "head": head,
            "dirty": dirty, "probes": [], "results": [],
        }),
        id,
    };
    session.save()?;
    Ok(session)
}

impl Session {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn slug(&self) -> &str {
        self.state["slug"].as_str().unwrap_or_default()
    }

    /// The commit the session started on.
    pub fn head(&self) -> Option<&str> {
        self.state["head"].as_str()
    }

    fn list(&self, key: &str) -> &[Value] {
        self.state[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn save(&self) -> Result<(), String> {
        let text = format!("{:#}\n", self.state);
        write(&self.dir.join("session.json"), text.as_bytes())
    }

    fn push(&mut self, key: &str, value: Value) -> Result<(), String> {
        self.state[key]
            .as_array_mut()
            .ok_or_else(|| fail(&self.dir.join("session.json"), format!("no {key} list")))?
            .push(value);
        self.save()
    }

    /// Adds one line to the notes; `result` also counts.
    pub fn note(&mut self, result: Option<&str>, text: &str) -> Result<(), String> {
        if let Some(result) = result
            && !RESULTS.contains(&result)
        {
            return Err(format!("a result is one of {}", RESULTS.join(" ")));
        }
        let mut notes = self.notes()?;
        let text = text.replace(['\r', '\n'], " ");
        let line = match result {
            Some(result) => format!("- {result} {text}"),
            None => format!("- {text}"),
        };
        notes.push_str(line.trim_end());
        notes.push('\n');
        write(&self.dir.join("notes.md"), notes.as_bytes())?;
        match result {
            Some(result) => self.push("results", json!(result)),
            None => Ok(()),
        }
    }

    pub fn notes(&self) -> Result<String, String> {
        let file = self.dir.join("notes.md");
        fs::read_to_string(&file).map_err(|e| fail(&file, e))
    }

    fn results(&self) -> impl Iterator<Item = &str> {
        self.list("results").iter().filter_map(Value::as_str)
    }

    pub fn counts(&self) -> Counts {
        Counts {
            failures: self.results().filter(|r| FAILURES.contains(r)).count(),
            asks: self.results().filter(|r| *r == "NEEDS_USER").count(),
        }
    }

    /// The second `NOT_FOUND`, the third failure or the third question.
    pub fn limit_reached(&self) -> bool {
        let counts = self.counts();
        self.results().filter(|r| *r == "NOT_FOUND").count() >= 2
            || counts.failures >= 3
            || counts.asks >= 3
    }

    /// Records `file` as probed and returns the id of the new probe.
    pub fn add_probe(&mut self, file: &Path, hypothesis: &str) -> Result<String, String> {
        let full = fs::canonicalize(file).map_err(|e| fail(file, e))?;
        if !full.is_file() {
            return Err(fail(file, "not a file"));
        }
        let root = fs::canonicalize(&self.root).map_err(|e| fail(&self.root, e))?;
        // A probe only ever names a file of the project: a path that resolves
        // outside it is refused, as `vibe memory` refuses one (`invalid_lookup_path`).
        let name = full
            .strip_prefix(&root)
            .map_err(|_| format!("'{}' is outside the project", full.display()))?;
        let name = name
            .to_str()
            .ok_or_else(|| fail(file, "the name is not UTF-8"))?
            .to_string();
        let probe = format!("p{}", self.list("probes").len() + 1);
        self.push(
            "probes",
            json!({ "id": probe, "file": name, "hypothesis": hypothesis }),
        )?;
        Ok(probe)
    }

    /// The probed files, named from the project root or absolute.
    pub fn probe_files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = self
            .list("probes")
            .iter()
            .filter_map(|probe| probe["file"].as_str())
            .map(PathBuf::from)
            .collect();
        files.sort();
        files.dedup();
        files
    }

    /// The files whose content is not what it was at `start`, named from the
    /// top level of the checkout. `None` without Git.
    pub fn changed(&self, paths: &FlowPaths) -> Result<Option<Vec<String>>, String> {
        let top = top(paths);
        let Some(mut names) = differing(&top, self.head())? else {
            return Ok(None);
        };
        let dirty = self.dirty();
        names.extend(dirty.iter().map(|d| d.path.clone()));
        names.sort();
        names.dedup();
        let mut changed = Vec::new();
        for name in names {
            let file = top.join(&name);
            let same = match dirty.iter().find(|d| d.path == name) {
                Some(before) => {
                    let hash = content(&file)?.as_deref().map(hashed);
                    // A directory has no hash: it counts as changed.
                    hash == before.hash && (hash.is_some() || !file.exists())
                }
                None => false,
            };
            if !same {
                changed.push(name);
            }
        }
        Ok(Some(changed))
    }

    /// What `file` (canonical) held at `start`, where that is known.
    pub fn before(&self, paths: &FlowPaths, file: &Path) -> Option<Vec<u8>> {
        let top = top(paths);
        let name = file.strip_prefix(&top).ok()?.to_str()?;
        if let Some(dirty) = self.dirty().into_iter().find(|d| d.path == name) {
            return fs::read(dirty.copy?).ok();
        }
        let blob = format!("{}:{name}", self.head()?);
        git(&top, &["cat-file", "blob", &blob])
    }

    /// The files that differed from `HEAD` at `start`.
    pub fn dirty(&self) -> Vec<Dirty> {
        self.list("dirty")
            .iter()
            .filter_map(|entry| {
                Some(Dirty {
                    path: entry["path"].as_str()?.to_string(),
                    hash: entry["hash"].as_str().map(str::to_string),
                    copy: entry["copy"].as_str().map(|name| self.dir.join(name)),
                })
            })
            .collect()
    }
}
