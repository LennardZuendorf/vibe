//! The runtime lock, confined and immutable records, the idle seed, and the way out of a
//! repository the removed v2 runtime left behind.
use crate::paths::FlowPaths;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use vibe_core::lock::{Acquired, Lock, STALE, verify_path};

pub(crate) fn confined(paths: &FlowPaths, path: &Path) -> Result<(), String> {
    crate::cursor::constrain_cursor_path(paths.root(), path)
}
pub(crate) struct RuntimeLock {
    _held: Lock,
    path: PathBuf,
}

impl RuntimeLock {
    pub(crate) fn verify(&self) -> Result<(), String> {
        verify_path(&self.path)
    }
}

pub(crate) fn locked(paths: &FlowPaths) -> Result<RuntimeLock, String> {
    let path = paths.cursor_path().with_file_name("runtime.lock");
    confined(paths, &path)?;
    let acquired = Lock::acquire(&path, STALE).map_err(|e| e.to_string())?;
    match acquired {
        Acquired::Got(lock) => Ok(RuntimeLock { _held: lock, path }),
        Acquired::Busy => Err("runtime busy; inspect active holder before recovery".into()),
    }
}
pub(crate) fn immutable(paths: &FlowPaths, path: &Path, bytes: &[u8]) -> Result<(), String> {
    confined(paths, path)?;
    fs::create_dir_all(path.parent().ok_or("missing record parent")?).map_err(|e| e.to_string())?;
    let mut f = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            if meta.is_file()
                && !meta.file_type().is_symlink()
                && fs::read(path).map_err(|e| e.to_string())? == bytes
            {
                return Ok(());
            }
            return Err(format!("conflicting immutable record {}", path.display()));
        }
        Err(e) => return Err(format!("immutable record {}: {e}", path.display())),
    };
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| e.to_string())
}
/// The lock for a cursor write; a leftover v2 cursor is refused after acquisition.
pub(crate) fn write_lock(paths: &FlowPaths) -> Result<RuntimeLock, String> {
    let held = locked(paths)?;
    match crate::cursor::v2_leftover(paths) {
        Some(note) => Err(note),
        None => Ok(held),
    }
}
/// Move what the removed v2 runtime left (its records and its cursor) aside. Nothing is
/// deleted. Returns the folder, or `None` when there was nothing.
pub(crate) fn retire_v2(paths: &FlowPaths, _held: &RuntimeLock) -> Result<Option<PathBuf>, String> {
    let cursor = paths.cursor_path();
    let records = fs::symlink_metadata(cursor.with_file_name("runs")).is_ok();
    if !records && crate::cursor::v2_leftover(paths).is_none() {
        return Ok(None);
    }
    let bytes = if crate::cursor::regular_file_absent(&cursor)? {
        None
    } else {
        Some(fs::read(&cursor).map_err(|e| e.to_string())?)
    };
    let dir = cursor.parent().ok_or("runtime directory missing")?;
    let stamp = crate::cursor::now_utc_seconds().replace(':', "");
    let mut retired = dir.join(format!("retired-{stamp}"));
    let mut n = 1;
    while fs::symlink_metadata(&retired).is_ok() {
        n += 1;
        retired = dir.join(format!("retired-{stamp}-{n}"));
    }
    confined(paths, &retired)?;
    fs::create_dir_all(&retired).map_err(|e| e.to_string())?;
    if let Some(bytes) = bytes {
        immutable(paths, &retired.join("cursor.json"), &bytes)?;
    }
    if records {
        fs::rename(dir.join("runs"), retired.join("runs")).map_err(|e| e.to_string())?;
    }
    Ok(Some(retired))
}
/// The install projection may queue an idle seed only when every authority is absent.
/// The executor must repeat this check while holding the runtime lock.
pub fn can_seed_idle(paths: &FlowPaths) -> Result<bool, String> {
    for path in [
        paths.cursor_path(),
        paths.legacy_cursor_path(),
        paths.root().join(".agents/flow/state.json"),
    ] {
        if fs::symlink_metadata(&path).is_ok() || !crate::cursor::regular_file_absent(&path)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Open inode of the exact seed written by this install.
pub struct IdleSeed {
    file: fs::File,
    bytes: Vec<u8>,
}

pub fn seed_idle(paths: &FlowPaths, bytes: &[u8]) -> Result<Option<IdleSeed>, String> {
    let held = locked(paths)?;
    if !can_seed_idle(paths)? {
        return Ok(None);
    }
    let body = crate::cursor::parse(&paths.cursor_path(), bytes)?;
    if body.state != "idle" || !body.feature.is_null() || !body.updated.is_null() {
        return Err("installer can seed only the initial idle cursor".into());
    }
    crate::cursor::write_locked(paths, &held, bytes)?;
    let file = fs::File::open(paths.cursor_path()).map_err(|e| e.to_string())?;
    Ok(Some(IdleSeed {
        file,
        bytes: bytes.to_vec(),
    }))
}

pub fn undo_idle_seed(paths: &FlowPaths, seed: &IdleSeed) -> Result<(), String> {
    let held = locked(paths)?;
    let path = paths.cursor_path();
    let Ok(current) = fs::symlink_metadata(&path) else {
        return Ok(());
    };
    if !current.is_file() || !same_seed(&current, &seed.file.metadata().map_err(|e| e.to_string())?)
    {
        return Ok(());
    }
    if fs::read(&path).map_err(|e| e.to_string())? == seed.bytes {
        held.verify()?;
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(unix)]
fn same_seed(current: &fs::Metadata, seed: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    current.dev() == seed.dev() && current.ino() == seed.ino()
}

#[cfg(not(unix))]
fn same_seed(_current: &fs::Metadata, _seed: &fs::Metadata) -> bool {
    false
}
