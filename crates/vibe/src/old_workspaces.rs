//! Help for the task folders `vibe task` made. It reads `<store>/workspaces.json` and writes
//! nothing.
//!
//! Remove in the release after the next one.
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The path in single quotes, for a shell.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// The absolute path under `key`.
fn path_at(value: &Value, key: &str) -> Option<PathBuf> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// The list of workspaces in `file`; `Ok(None)` when there is no file.
fn read(file: &Path) -> Result<Option<Vec<Value>>, String> {
    match fs::metadata(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        // Reading a pipe would hang.
        Ok(meta) if !meta.is_file() => return Err("not a regular file".to_string()),
        Ok(_) => {}
    }
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    match value.get("workspaces").and_then(Value::as_array) {
        Some(list) => Ok(Some(list.clone())),
        None => Err("no list of workspaces".to_string()),
    }
}

/// `<main>-<id>`, numbered until nothing is there: `git worktree move` puts the repository inside
/// a folder that exists.
fn free_target(main: &Path, id: &str) -> PathBuf {
    let mut first = main.as_os_str().to_os_string();
    first.push(format!("-{id}"));
    let mut to = PathBuf::from(&first);
    let mut n = 1;
    while to.symlink_metadata().is_ok() {
        n += 1;
        let mut next = first.clone();
        next.push(format!("-{n}"));
        to = PathBuf::from(next);
    }
    to
}

fn folder_lines(entry: &Value) -> Vec<String> {
    let (Some(id), Some(root)) = (
        entry.get("id").and_then(Value::as_str),
        path_at(entry, "root"),
    ) else {
        return Vec::new();
    };
    if !root.is_dir() {
        return Vec::new();
    }
    let moves: Vec<String> = entry
        .get("repos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|repo| {
            let path = path_at(repo, "path").filter(|p| p.is_dir())?;
            let main = path_at(repo, "main_checkout")?;
            Some(format!(
                "    git -C {} worktree move {} {}",
                quoted(&main),
                quoted(&path),
                quoted(&free_target(&main, id))
            ))
        })
        .collect();
    let mut lines = vec![
        format!(
            "old task folder {}: vibe no longer manages it and deleted nothing",
            quoted(&root)
        ),
        "  go on there: vibe flow and vibe spec still work in it".to_string(),
    ];
    if !moves.is_empty() {
        lines.push("  or take a repository out with all its uncommitted files:".to_string());
        lines.extend(moves);
    }
    lines.push(
        "  its design, plan and brief are in no Git repository: copy them before you delete the folder"
            .to_string(),
    );
    lines
}

/// What `vibe doctor` prints for each old task folder that still exists, or one line when the
/// registry cannot be read.
pub fn lines(store: &Path) -> Vec<String> {
    let file = store.join("workspaces.json");
    match read(&file) {
        Ok(list) => list.iter().flatten().flat_map(folder_lines).collect(),
        Err(why) => vec![format!(
            "old task folders: cannot read {}, so none is listed: {why}",
            quoted(&file)
        )],
    }
}
