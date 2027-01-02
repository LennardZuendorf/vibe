//! Taking the probes out again. A block only added lines, so removing it, from
//! its begin line to its end line, restores the file.

use std::collections::BTreeSet;
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use crate::debug::session::{self, Session};
use crate::debug::{markers, write};
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;

fn fail(paths: &FlowPaths, file: &Path, why: impl std::fmt::Display) -> String {
    format!("{}: {why}", markers::shown(paths, file))
}

/// The lines of each block, from 0; else the line of the first marker that has
/// no partner.
fn blocks(lines: &[&[u8]]) -> Result<Vec<RangeInclusive<usize>>, usize> {
    let mut found = Vec::new();
    let mut open: Option<(usize, String, String)> = None;
    for (at, line) in lines.iter().enumerate() {
        let Some((begin, id, probe)) = markers::parse(&String::from_utf8_lossy(line)) else {
            continue;
        };
        match open.take() {
            None if begin => open = Some((at, id, probe)),
            Some((from, a, b)) if !begin && a == id && b == probe => found.push(from..=at),
            Some((from, ..)) => return Err(from + 1),
            None => return Err(at + 1),
        }
    }
    match open {
        Some((from, ..)) => Err(from + 1),
        None => Ok(found),
    }
}

/// `bytes` without its blocks. `before` is what the file held before the probes,
/// where that is known.
fn without(bytes: &[u8], before: Option<&[u8]>) -> Result<Vec<u8>, usize> {
    let lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    let found = blocks(&lines)?;
    let mut kept: Vec<u8> = lines
        .iter()
        .enumerate()
        .filter(|(at, _)| !found.iter().any(|block| block.contains(at)))
        .flat_map(|(_, line)| line.iter().copied())
        .collect();
    // A block at the end of a file that had no final newline: the newline before
    // the block came with it.
    if found
        .last()
        .is_some_and(|block| *block.end() + 1 == lines.len())
    {
        let ending: &[u8] = if kept.ends_with(b"\r\n") {
            b"\r\n"
        } else if kept.ends_with(b"\n") {
            b"\n"
        } else {
            b""
        };
        let rest = &kept[..kept.len() - ending.len()];
        // What the file held decides; the missing newline is only a guess.
        let cut = if before == Some(rest) {
            true
        } else if before == Some(kept.as_slice()) {
            false
        } else {
            !bytes.ends_with(b"\n")
        };
        if cut {
            kept.truncate(rest.len());
        }
    }
    Ok(kept)
}

fn replace(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let mode = fs::metadata(file).map_err(|e| e.to_string())?.permissions();
    write(file, bytes)?;
    fs::set_permissions(file, mode).map_err(|e| e.to_string())
}

/// Removes every block in the trees the guard covers. Every block is found
/// first: nothing is written unless all of them are whole.
pub fn remove(paths: &FlowPaths) -> Result<String, String> {
    let session = session::current(paths)?;
    let found: BTreeSet<PathBuf> = markers::all(paths, &[], &[])?
        .into_iter()
        .map(|marker| fs::canonicalize(&marker.file).map_err(|e| fail(paths, &marker.file, e)))
        .collect::<Result<_, _>>()?;
    let root = fs::canonicalize(paths.root()).map_err(|e| e.to_string())?;
    // A session written before a probe outside the project was refused can still
    // name such a file, and `markers::all` folds the probed files in. This
    // function writes, so it is the one that must not trust them: a file outside
    // the project is reported, never rewritten.
    let mut files: BTreeSet<PathBuf> = BTreeSet::new();
    let mut outside: Vec<PathBuf> = Vec::new();
    for file in found {
        if file.starts_with(&root) {
            files.insert(file);
        } else {
            outside.push(file);
        }
    }
    let shown = |file: &Path| {
        let file = file.strip_prefix(&root).unwrap_or(file);
        diagnostic_value(&file.display().to_string())
    };
    let mut writes = Vec::new();
    let mut broken = String::new();
    for file in files {
        let bytes = fs::read(&file).map_err(|e| fail(paths, &file, e))?;
        let before = session.as_ref().and_then(|s| s.before(paths, &file));
        match without(&bytes, before.as_deref()) {
            Ok(kept) => writes.push((file, kept)),
            Err(line) => broken.push_str(&format!("\n  {}:{line}", shown(&file))),
        }
    }
    if !broken.is_empty() {
        return Err(format!(
            "nothing was changed: a marker has no partner:{broken}\n  restore its begin or end line, then run this again."
        ));
    }
    let mut out = String::new();
    for (file, kept) in writes {
        replace(&file, &kept).map_err(|e| format!("{}: {e}\n{out}", shown(&file)))?;
        out.push_str(&format!("removed the probes from {}\n", shown(&file)));
    }
    for file in &outside {
        out.push_str(&format!(
            "left {} alone: outside the project\n",
            diagnostic_value(&file.display().to_string())
        ));
    }
    if out.is_empty() {
        out.push_str("no probe block found\n");
    }
    if let Some(note) = markers::unsearched(paths, &[]) {
        out.push_str(&format!("{note}\n"));
    }
    Ok(out)
}

/// Lists the blocks and the files changed since `start`; writes nothing. The
/// exit code is 1 only when a block remains.
pub fn check(paths: &FlowPaths) -> Result<(u8, String), String> {
    let found = markers::all(paths, &[], &[])?;
    let mut out = if found.is_empty() {
        "no probe block found\n".to_string()
    } else {
        format!("probe blocks remain:{}\n", markers::listed(paths, &found))
    };
    if let Some(note) = markers::unsearched(paths, &[]) {
        out.push_str(&format!("{note}\n"));
    }
    match session::current(paths)? {
        None => out.push_str("no session is open: changed files are not listed\n"),
        Some(session) => match session.changed(paths)? {
            None => out.push_str("no Git repository: changed files are not listed\n"),
            Some(names) if names.is_empty() => out.push_str("no file changed since start\n"),
            Some(names) => {
                out.push_str("changed since start:\n");
                for name in names {
                    out.push_str(&format!("  {}\n", diagnostic_value(&name)));
                }
            }
        },
    }
    Ok((u8::from(!found.is_empty()), out))
}

/// Deletes the session; refused while a probe remains.
pub fn end(paths: &FlowPaths, session: &Session) -> Result<(), String> {
    if let Some(refusal) = markers::guard(paths, &[], &[])? {
        return Err(refusal);
    }
    fs::remove_dir_all(session.dir()).map_err(|e| fail(paths, session.dir(), e))
}
