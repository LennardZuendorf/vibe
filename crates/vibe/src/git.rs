//! Thin wrappers over the `git` command line. Arguments are passed as an argv, never through a shell.
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// How long the status screen waits for one Git call.
pub const PROBE_LIMIT: Duration = Duration::from_secs(5);

/// One uncommitted path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The path relative to the worktree root.
    pub path: String,
    /// True for a file git does not track.
    pub untracked: bool,
}

/// Variables of the caller, besides the ones that name another repository, that change what
/// Git prints or make it write files. `GIT_TRACE*` is removed as a group.
const SIDE_EFFECTS: [&str; 14] = [
    "GIT_ATTR_SOURCE",
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_EXTERNAL_DIFF",
    "GIT_DIFF_OPTS",
    "GIT_REDIRECT_STDIN",
    "GIT_REDIRECT_STDOUT",
    "GIT_REDIRECT_STDERR",
    "GIT_INDEX_VERSION",
    "GIT_FORCE_UNTRACKED_CACHE",
    "GIT_REFLOG_ACTION",
];

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_TRACE") {
            git.env_remove(name);
        }
    }
    for name in SIDE_EFFECTS {
        git.env_remove(name);
    }
    git.arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_NAMESPACE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_CONFIG")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_GRAFT_FILE")
        .env_remove("GIT_SHALLOW_FILE")
        .env_remove("GIT_QUARANTINE_PATH")
        .env_remove("GIT_REPLACE_REF_BASE");
    git
}

/// A probe must neither refresh an index nor fetch missing promisor objects.
fn probe(dir: &Path, args: &[&str]) -> Command {
    let mut git = command(dir, args);
    git.env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1");
    git
}

fn output(dir: &Path, args: &[&str]) -> Result<Output, String> {
    probe(dir, args).output().map_err(|e| format!("git: {e}"))
}

fn failure(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if stderr.is_empty() {
        format!("git exited with {}", out.status)
    } else {
        stderr
    }
}

/// Runs `git -C <dir> <args>`; the error is the trimmed stderr.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = output(dir, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(failure(&out))
    }
}

/// [`run`] that stops Git and fails when there is no complete answer within `limit`.
pub fn run_within(dir: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
    output_within(dir, args, limit).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// [`run_within`] with the bytes that Git printed, for paths that are not UTF-8.
pub(crate) fn output_within(dir: &Path, args: &[&str], limit: Duration) -> Result<Vec<u8>, String> {
    output_by(dir, args, Instant::now() + limit, limit)
}

/// [`output_within`] up to `deadline`, which several calls can share; `limit` is what the error
/// names.
pub(crate) fn output_by(
    dir: &Path,
    args: &[&str],
    deadline: Instant,
    limit: Duration,
) -> Result<Vec<u8>, String> {
    bytes_by(dir, args, deadline, limit, &start_thread)
}

type Job = Box<dyn FnOnce() + Send>;

fn start_thread(job: Job) -> io::Result<()> {
    thread::Builder::new().spawn(job).map(drop)
}

/// The stdout of a successful Git call. `start` runs a job on a thread of its own, or fails.
fn bytes_by(
    dir: &Path,
    args: &[&str],
    deadline: Instant,
    limit: Duration,
    start: &dyn Fn(Job) -> io::Result<()>,
) -> Result<Vec<u8>, String> {
    let late = || format!("git gave no answer within {limit:?}");
    if Instant::now() >= deadline {
        return Err(late());
    }
    let mut git = probe(dir, args);
    // In a group of its own, so that [`stop`] reaches what Git has started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut git, 0);
    let mut child = git
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    let error = match output_before(&mut child, deadline, start) {
        Ok(Some(out)) if out.status.success() => return Ok(out.stdout),
        Ok(Some(out)) => return Err(failure(&out)),
        Ok(None) => late(),
        Err(e) => format!("cannot read the answer of git: {e}"),
    };
    stop(child, start);
    Err(error)
}

/// `None` when the answer is not complete at the deadline. That includes a child of Git that
/// still holds a pipe after Git is gone: it could still write.
fn output_before(
    child: &mut Child,
    deadline: Instant,
    start: &dyn Fn(Job) -> io::Result<()>,
) -> io::Result<Option<Output>> {
    let left = || deadline.saturating_duration_since(Instant::now());
    let stdout = drain(child.stdout.take(), start)?;
    let stderr = drain(child.stderr.take(), start)?;
    let read = |pipe: Receiver<io::Result<Vec<u8>>>| match pipe.recv_timeout(left()) {
        Ok(bytes) => bytes.map(Some),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(e @ RecvTimeoutError::Disconnected) => Err(io::Error::other(e)),
    };
    let (Some(stdout), Some(stderr)) = (read(stdout)?, read(stderr)?) else {
        return Ok(None);
    };
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(Output {
                status,
                stdout,
                stderr,
            }));
        }
        if left().is_zero() {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// Reads `pipe` to its end on a thread of its own, so that the caller can stop waiting.
fn drain(
    pipe: Option<impl Read + Send + 'static>,
    start: &dyn Fn(Job) -> io::Result<()>,
) -> io::Result<Receiver<io::Result<Vec<u8>>>> {
    let (sender, receiver) = mpsc::channel();
    let mut pipe = pipe.ok_or_else(|| io::Error::other("no pipe"))?;
    start(Box::new(move || {
        let mut bytes = Vec::new();
        let _ = sender.send(pipe.read_to_end(&mut bytes).map(|_| bytes));
    }))?;
    Ok(receiver)
}

/// Kills `child` with everything in its process group and reaps it. A process stuck in the kernel dies late, so a thread waits for it;
/// without a thread the caller does.
fn stop(mut child: Child, start: &dyn Fn(Job) -> io::Result<()>) {
    // Not reaped yet, so the group id cannot belong to another process.
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let (sender, receiver) = mpsc::channel::<Child>();
    let reaper = start(Box::new(move || {
        if let Ok(mut child) = receiver.recv() {
            let _ = child.wait();
        }
    }));
    match reaper {
        Ok(()) => {
            if let Err(mpsc::SendError(mut child)) = sender.send(child) {
                let _ = child.wait();
            }
        }
        Err(_) => {
            let _ = child.wait();
        }
    }
}

/// The checkouts of the repository that holds `dir`, its main one included. A bare repository
/// and a worktree whose folder is gone have none.
pub fn worktrees(dir: &Path) -> Result<Vec<PathBuf>, String> {
    worktrees_within(dir, PROBE_LIMIT)
}

/// [`worktrees`] with a limit of the caller.
pub(crate) fn worktrees_within(dir: &Path, limit: Duration) -> Result<Vec<PathBuf>, String> {
    let args = ["worktree", "list", "--porcelain", "-z"];
    let list = output_within(dir, &args, limit)?;
    let fields: Vec<&[u8]> = list.split(|b| *b == 0).collect();
    Ok(fields
        .split(|field| field.is_empty())
        .filter_map(|record| {
            let (first, rest) = record.split_first()?;
            let absent = rest
                .iter()
                .any(|f| *f == b"bare" || *f == b"prunable" || f.starts_with(b"prunable "));
            let path = first.strip_prefix(b"worktree ")?;
            (!absent).then(|| path_from_git(path))
        })
        .collect())
}

pub(crate) fn path_from_git(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

/// Whether `dir` is inside a git work tree.
pub fn is_repo(dir: &Path) -> bool {
    run(dir, &["rev-parse", "--is-inside-work-tree"]).is_ok_and(|s| s.trim() == "true")
}

/// The root of the work tree containing `dir`.
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    run(dir, &["rev-parse", "--show-toplevel"]).map(|s| PathBuf::from(s.trim()))
}

/// The checked-out branch; `None` when `HEAD` is detached.
pub fn head_branch(dir: &Path) -> Result<Option<String>, String> {
    let out = output(dir, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    if out.status.success() {
        return Ok(Some(
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
        ));
    }
    // `-q` exits 1 with no message for a detached `HEAD`; anything else is a real failure.
    if out.status.code() == Some(1) && out.stderr.is_empty() {
        Ok(None)
    } else {
        Err(failure(&out))
    }
}

/// A physical directory can keep its identity even when its locator changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Directory {
    pub path: PathBuf,
    pub device: u64,
    pub inode: u64,
}

impl Directory {
    pub fn read(path: &Path) -> Result<Self, String> {
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let meta = fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !meta.is_dir() {
            return Err(format!("{} is not a directory", path.display()));
        }
        let (device, inode) = directory_key(&meta);
        Ok(Self {
            path,
            device,
            inode,
        })
    }

    pub fn same_object(&self, other: &Self) -> bool {
        self.path == other.path
            || (self.inode != 0 && self.device == other.device && self.inode == other.inode)
    }

    pub fn current(&self) -> bool {
        Self::read(&self.path).is_ok_and(|found| self == &found)
    }
}

pub(super) fn directory_key(meta: &fs::Metadata) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        (0, 0)
    }
}

/// Checkout root, private Git administration directory, and shared repository identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckoutIdentity {
    pub directory: Directory,
    pub git_dir: Directory,
    pub common: Directory,
}

impl CheckoutIdentity {
    pub fn read(path: &Path) -> Result<Self, String> {
        let directory = Directory::read(path)?;
        if !is_repo(&directory.path)
            || toplevel(&directory.path)?.canonicalize().ok().as_ref() != Some(&directory.path)
        {
            return Err(format!(
                "{} is not a Git checkout root",
                directory.path.display()
            ));
        }
        let git_path = run(&directory.path, &["rev-parse", "--absolute-git-dir"])?;
        let git_dir = Directory::read(Path::new(git_path.trim_end_matches('\n')))?;
        let common = common_directory(&directory.path)?;
        let identity = Self {
            directory,
            git_dir,
            common,
        };
        if !identity.still_located() {
            return Err(format!(
                "{} has a mismatched Git worktree locator",
                identity.directory.path.display()
            ));
        }
        let head = fs::read_to_string(identity.git_dir.path.join("HEAD"))
            .map_err(|e| format!("cannot read worktree HEAD: {e}"))?;
        let expected = head.trim_end().strip_prefix("ref: ").map_or_else(
            || "detached".to_owned(),
            |reference| format!("branch {reference}"),
        );
        let list = run(
            &identity.directory.path,
            &["worktree", "list", "--porcelain", "-z"],
        )?;
        if !list.split("\0\0").any(|record| {
            let mut fields = record.split('\0');
            fields
                .next()
                .and_then(|line| line.strip_prefix("worktree "))
                .is_some_and(|path| {
                    Path::new(path).canonicalize().ok().as_ref() == Some(&identity.directory.path)
                })
                && fields.any(|line| line == expected)
        }) {
            return Err(format!(
                "{} does not match its Git worktree registration",
                identity.directory.path.display()
            ));
        }
        Ok(identity)
    }

    /// The current linked checkout locator comes from the same private
    /// admin directory even after Git moves the checkout.
    pub fn linked_checkout(&self) -> Option<PathBuf> {
        if self.git_dir.path == self.common.path || !self.git_dir.current() {
            return None;
        }
        let marker = admin_path(&self.git_dir.path, "gitdir")?;
        let checkout = marker.parent()?;
        if marker != checkout.join(".git")
            || checkout_admin(checkout).as_ref() != Some(&self.git_dir.path)
        {
            return None;
        }
        Some(checkout.to_owned())
    }

    /// Recheck both sides of the Git locator without executing Git under the
    /// registry lock.
    pub fn still_located(&self) -> bool {
        self.directory.current()
            && self.git_dir.current()
            && self.common.current()
            && checkout_admin(&self.directory.path).as_ref() == Some(&self.git_dir.path)
            && (self.git_dir.path == self.common.path
                || (admin_path(&self.git_dir.path, "commondir").as_ref()
                    == Some(&self.common.path)
                    && self.linked_checkout().as_ref() == Some(&self.directory.path)))
    }

    pub fn current(&self, branch: &str) -> bool {
        self.still_located()
            && fs::read_to_string(self.git_dir.path.join("HEAD"))
                .is_ok_and(|head| head.trim_end() == format!("ref: refs/heads/{branch}"))
    }

    /// The private registration for a missing linked checkout still refers
    /// to the same reserved path. Never prune repo-wide to remove this entry.
    pub fn claims_missing_path(&self, path: &Path) -> bool {
        if self.git_dir.path == self.common.path
            || !self.git_dir.current()
            || !self.common.current()
            || !fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return false;
        }
        let Ok(backlink) = fs::read_to_string(self.git_dir.path.join("gitdir")) else {
            return false;
        };
        let marker = self
            .git_dir
            .path
            .join(backlink.trim_end_matches(['\r', '\n']));
        crate::workspace::guard::future_path(path).is_ok_and(|path| {
            self.directory.path == path
                && crate::workspace::guard::future_path(&marker)
                    .is_ok_and(|marker| marker == path.join(".git"))
        }) && admin_path(&self.git_dir.path, "commondir").as_ref() == Some(&self.common.path)
    }

    pub fn same_checkout(&self, other: &Self) -> bool {
        self.directory.same_object(&other.directory)
            || (self.common.same_object(&other.common) && self.git_dir.same_object(&other.git_dir))
    }
}

fn admin_path(git_dir: &Path, name: &str) -> Option<PathBuf> {
    let line = fs::read_to_string(git_dir.join(name)).ok()?;
    git_dir
        .join(line.trim_end_matches(['\r', '\n']))
        .canonicalize()
        .ok()
}

fn checkout_admin(checkout: &Path) -> Option<PathBuf> {
    let marker = checkout.join(".git");
    if marker.is_dir() {
        return marker.canonicalize().ok();
    }
    let text = fs::read_to_string(marker).ok()?;
    let target = text
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("gitdir: ")?;
    checkout.join(target).canonicalize().ok()
}

/// The Git directory that every worktree of the repository of `checkout` shares, read from
/// files alone.
pub(crate) fn common_from_files(checkout: &Path) -> Option<PathBuf> {
    let admin = checkout_admin(checkout)?;
    Some(admin_path(&admin, "commondir").unwrap_or(admin))
}

pub(super) fn common_directory(path: &Path) -> Result<Directory, String> {
    let common = run(
        path,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Directory::read(Path::new(common.trim_end_matches('\n')))
}

pub(super) fn commit_at(path: &Path, reference: &str) -> Result<String, String> {
    let revision = format!("{reference}^{{commit}}");
    run(
        path,
        &["rev-parse", "--verify", "--end-of-options", &revision],
    )
    .map(|s| s.trim().to_owned())
}

fn mutate(dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = command(dir, args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(failure(&out))
    }
}

/// Whether local branch `branch` exists.
pub fn branch_exists(dir: &Path, branch: &str) -> bool {
    let reference = format!("refs/heads/{branch}");
    output(dir, &["show-ref", "--verify", "--quiet", &reference])
        .is_ok_and(|out| out.status.success())
}

/// Adds a worktree at `path` on `branch`, cut from `base` unless the branch already exists.
pub fn worktree_add(main: &Path, path: &Path, branch: &str, base: &str) -> Result<(), String> {
    if branch.starts_with('-') || base.starts_with('-') {
        return Err(format!(
            "invalid ref {:?}",
            if base.starts_with('-') { base } else { branch }
        ));
    }
    let path = path
        .to_str()
        .ok_or_else(|| format!("{}: path is not valid UTF-8", path.display()))?;
    if branch_exists(main, branch) {
        mutate(main, &["worktree", "add", "--", path, branch])?;
    } else {
        mutate(main, &["worktree", "add", "-b", branch, "--", path, base])?;
    }
    Ok(())
}

/// Whether `path` is a worktree of `main` with `branch` checked out.
pub fn worktree_on_branch(main: &Path, path: &Path, branch: &str) -> bool {
    let Ok(list) = run(main, &["worktree", "list", "--porcelain"]) else {
        return false;
    };
    let want = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wanted_ref = format!("refs/heads/{branch}");
    list.split("\n\n").any(|block| {
        let mut dir = None;
        let mut on_branch = false;
        for line in block.lines() {
            if let Some(d) = line.strip_prefix("worktree ") {
                dir = Some(PathBuf::from(d));
            } else if line.strip_prefix("branch ") == Some(wanted_ref.as_str()) {
                on_branch = true;
            }
        }
        on_branch && dir.is_some_and(|d| fs::canonicalize(&d).unwrap_or(d) == want)
    })
}

/// Removes the worktree at `path`, discarding uncommitted files.
pub fn worktree_remove(main: &Path, path: &Path) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or_else(|| format!("{}: path is not valid UTF-8", path.display()))?;
    mutate(main, &["worktree", "remove", "--force", "--", path])
}

/// Drops the registrations of worktrees whose folder is gone (`git worktree prune`).
pub fn worktree_prune(main: &Path) -> Result<(), String> {
    mutate(main, &["worktree", "prune"])
}

/// The harness's own run folder; it is excluded from git and holds no user data.
const RUN_DIR: &str = ".vibe/run/";

/// The spec areas of a worktree for git's pathspec: the superpowers artifacts and the project's
/// spec root, as the caller resolved it from the project's config — never a second literal.
fn spec_areas(root: Option<&str>) -> Vec<String> {
    let mut areas = vec!["docs/superpowers".to_string()];
    if let Some(root) = root
        && !areas.iter().any(|area| area == root)
    {
        areas.push(root.to_string());
    }
    areas
}

/// `git ls-files` for the ignored, untracked paths in `dir`, apart from the harness's own
/// `.vibe/run/` stanza, sorted. `extra` are further arguments (`--directory`, a pathspec).
fn ls_ignored(dir: &Path, extra: &[&str]) -> Result<Vec<String>, String> {
    let mut args = vec![
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "-z",
    ];
    args.extend_from_slice(extra);
    let text = run(dir, &args)?;
    let mut out: Vec<String> = text
        .split('\0')
        .filter(|p| !p.is_empty() && !p.starts_with(RUN_DIR))
        .map(str::to_owned)
        .collect();
    out.sort();
    Ok(out)
}

/// Every git-ignored file under the spec areas of `dir` ([`spec_areas`]), relative to it and
/// sorted. The pathspec keeps git from walking build output elsewhere in the worktree; spec
/// residue is decided per file, so these are never collapsed.
pub fn ignored_spec(dir: &Path, root: Option<&str>) -> Result<Vec<String>, String> {
    let mut extra: Vec<String> = vec!["--".to_string()];
    extra.extend(spec_areas(root));
    let args: Vec<&str> = extra.iter().map(String::as_str).collect();
    ls_ignored(dir, &args)
}

/// Every git-ignored path in `dir` with wholly ignored folders collapsed to one `name/` entry
/// (`target/`, `node_modules/`), relative to it and sorted, apart from the harness's own
/// `.vibe/run/` stanza. `git worktree remove --force` deletes these without a trace, so they
/// are named before removal, but a build folder is one line, not tens of thousands.
pub fn ignored_collapsed(dir: &Path, root: Option<&str>) -> Result<Vec<String>, String> {
    let areas = spec_areas(root);
    let mut out = Vec::new();
    for entry in ls_ignored(dir, &["--directory"])? {
        if must_expand(&entry, &areas) {
            out.extend(ls_ignored(dir, &["--", &entry])?);
        } else {
            out.push(entry);
        }
    }
    out.sort();
    Ok(out)
}

/// Whether a collapsed folder is the harness's run area or a spec area, or holds one: `.vibe/`
/// is collapsed when the run dir is all it holds, `docs/` when only an ignored spec folder is
/// in it. Those are listed file by file, so that only the run dir is left out and spec files
/// stay per file. They are small.
fn must_expand(entry: &str, areas: &[String]) -> bool {
    entry.ends_with('/')
        && (RUN_DIR.starts_with(entry)
            || areas
                .iter()
                .any(|area| format!("{area}/").starts_with(entry)))
}

/// The uncommitted paths in `dir`, untracked files included.
pub fn changes(dir: &Path) -> Result<Vec<Change>, String> {
    let text = run(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut entries = text.split('\0');
    let mut out = Vec::new();
    while let Some(entry) = entries.next() {
        let Some((status, path)) = entry.split_at_checked(3) else {
            continue; // the empty tail after the last NUL
        };
        let status = status.trim_end();
        if status.contains(['R', 'C']) {
            entries.next(); // the rename source follows as its own entry
        }
        out.push(Change {
            path: path.to_string(),
            untracked: status == "??",
        });
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::fs;
    use vibe_core::testscratch::scratch;

    /// Runs git with the user's and the system's config out of the way.
    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    pub(crate) fn init_repo(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", "init"]);
    }

    #[test]
    fn is_repo_and_toplevel() {
        let s = scratch("vibe", "git-top");
        let repo = s.join("r");
        init_repo(&repo);
        fs::create_dir_all(repo.join("sub")).unwrap();
        assert!(is_repo(&repo.join("sub")));
        assert_eq!(
            fs::canonicalize(toplevel(&repo.join("sub")).unwrap()).unwrap(),
            fs::canonicalize(&repo).unwrap()
        );
        let plain = s.join("plain");
        fs::create_dir_all(&plain).unwrap();
        assert!(!is_repo(&plain));
        assert!(toplevel(&plain).is_err());
    }

    #[test]
    fn run_reports_stderr() {
        let s = scratch("vibe", "git-run");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(
            run(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
                .unwrap()
                .trim(),
            "main"
        );
        let err = run(&repo, &["checkout", "no-such-branch"]).unwrap_err();
        assert!(err.contains("no-such-branch"), "{err}");
    }

    #[test]
    fn a_large_answer_is_not_a_hang() {
        let s = scratch("vibe", "git-large");
        let repo = s.join("r");
        init_repo(&repo);
        fs::write(repo.join("big.txt"), "x".repeat(1 << 20)).unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "big"]);
        let text = run_within(&repo, &["show", "HEAD:big.txt"], Duration::from_secs(60)).unwrap();
        assert_eq!(text.len(), 1 << 20);
    }

    /// Git blocks when its config includes a FIFO that nobody writes to.
    #[cfg(unix)]
    pub(crate) fn hang(repo: &Path) {
        let fifo = repo.join(".git/fifo");
        let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        git(repo, &["config", "include.path", fifo.to_str().unwrap()]);
    }

    #[cfg(unix)]
    #[test]
    fn a_call_that_is_given_up_leaves_no_child_behind() {
        let s = scratch("vibe", "git-group");
        let repo = s.join("r");
        init_repo(&repo);
        let marker = format!("47.{}", std::process::id());
        let alias = format!("alias.slow=!sleep {marker}; true");
        let limit = Duration::from_millis(500);
        run_within(&repo, &["-c", &alias, "slow"], limit).unwrap_err();
        let sleeps = || {
            let list = Command::new("ps").args(["-A", "-o", "command="]).output();
            let text = String::from_utf8_lossy(&list.unwrap().stdout).into_owned();
            text.lines().any(|line| line == format!("sleep {marker}"))
        };
        let end = Instant::now() + Duration::from_secs(3);
        while sleeps() && Instant::now() < end {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!sleeps(), "the child of git still runs");
    }

    #[cfg(unix)]
    #[test]
    fn a_call_without_a_thread_is_reaped_and_says_why() {
        use std::cell::Cell;
        let s = scratch("vibe", "git-no-thread");
        let repo = s.join("r");
        init_repo(&repo);
        hang(&repo);
        // The jobs are the reader of stdout, the reader of stderr and the reaper.
        for (allowed, want) in [(0, "no threads"), (1, "no threads"), (2, "no answer")] {
            let started = Cell::new(0);
            let start = |job: Job| {
                if started.get() == allowed {
                    return Err(io::Error::other("no threads"));
                }
                started.set(started.get() + 1);
                start_thread(job)
            };
            let begin = Instant::now();
            let limit = Duration::from_millis(200);
            let err =
                bytes_by(&repo, &["status"], Instant::now() + limit, limit, &start).unwrap_err();
            assert!(err.contains(want), "{allowed}: {err}");
            assert!(begin.elapsed() < Duration::from_secs(5), "{allowed}");
        }
    }

    /// Only Linux file systems accept such a name.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_worktree_path_keeps_its_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let s = scratch("vibe", "git-bytes");
        let repo = s.join("r");
        init_repo(&repo);
        let odd = fs::canonicalize(&*s)
            .unwrap()
            .join(std::ffi::OsStr::from_bytes(b"w\xff\nt"));
        let added = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["worktree", "add", "-q", "-b", "odd"])
            .arg(&odd)
            .status()
            .unwrap();
        assert!(added.success());
        assert!(worktrees(&repo).unwrap().contains(&odd));
    }

    #[test]
    fn a_limited_run_reports_stderr() {
        let s = scratch("vibe", "git-limited-error");
        let repo = s.join("r");
        init_repo(&repo);
        let err =
            run_within(&repo, &["show", "no-such-commit"], Duration::from_secs(60)).unwrap_err();
        assert!(err.contains("no-such-commit"), "{err}");
    }

    #[test]
    fn worktree_add_creates_branch_and_dir() {
        let s = scratch("vibe", "git-wt-add");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/x", "main").unwrap();
        assert!(wt.join("a.txt").is_file());
        assert!(branch_exists(&repo, "task/x"));
        assert_eq!(head_branch(&wt).unwrap().as_deref(), Some("task/x"));
        assert!(worktree_on_branch(&repo, &wt, "task/x"));
        assert!(!worktree_on_branch(&repo, &wt, "main"));
        assert!(!worktree_on_branch(&repo, &s.join("elsewhere"), "task/x"));
    }

    #[test]
    fn worktree_add_is_noop_safe_when_branch_exists() {
        let s = scratch("vibe", "git-wt-exists");
        let repo = s.join("r");
        init_repo(&repo);
        git(&repo, &["branch", "task/y"]);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/y", "main").unwrap();
        assert_eq!(head_branch(&wt).unwrap().as_deref(), Some("task/y"));
        // The same branch cannot be checked out twice: the error comes from git.
        assert!(worktree_add(&repo, &s.join("wt2"), "task/y", "main").is_err());
    }

    #[test]
    fn worktree_add_refuses_an_option_like_ref() {
        let s = scratch("vibe", "git-wt-opt");
        let repo = s.join("r");
        init_repo(&repo);
        assert!(worktree_add(&repo, &s.join("wt"), "task/z", "--detach").is_err());
        assert!(worktree_add(&repo, &s.join("wt"), "-b", "main").is_err());
        assert!(!s.join("wt").exists());
    }

    #[test]
    fn head_branch_none_when_detached() {
        let s = scratch("vibe", "git-detached");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(head_branch(&repo).unwrap().as_deref(), Some("main"));
        git(&repo, &["checkout", "-q", "--detach"]);
        assert_eq!(head_branch(&repo).unwrap(), None);
        assert!(
            head_branch(&s).is_err(),
            "not a repo is an error, not detached"
        );
    }

    #[test]
    fn changes_reports_untracked_and_modified() {
        let s = scratch("vibe", "git-changes");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(changes(&repo).unwrap(), vec![]);
        fs::write(repo.join("a.txt"), "two\n").unwrap();
        fs::create_dir_all(repo.join("spec/deep")).unwrap();
        fs::write(repo.join("spec/deep/new.md"), "x\n").unwrap();
        let mut got = changes(&repo).unwrap();
        got.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(
            got,
            vec![
                Change {
                    path: "a.txt".into(),
                    untracked: false
                },
                Change {
                    path: "spec/deep/new.md".into(),
                    untracked: true
                },
            ]
        );
    }

    #[test]
    fn changes_handles_renames_and_odd_names() {
        let s = scratch("vibe", "git-rename");
        let repo = s.join("r");
        init_repo(&repo);
        git(&repo, &["mv", "a.txt", "b c.txt"]);
        fs::write(repo.join("naïve \"q\".md"), "x\n").unwrap();
        let mut got = changes(&repo).unwrap();
        got.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<_> = got.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["b c.txt", "naïve \"q\".md"], "{got:?}");
        assert!(!got[0].untracked);
        assert!(got[1].untracked);
    }

    #[test]
    fn ignored_collapsed_names_folders_once_and_skips_the_harness_run_dir() {
        let s = scratch("vibe", "git-ignored");
        let repo = s.join("r");
        init_repo(&repo);
        fs::write(repo.join(".gitignore"), ".env\nbuild/\n/.vibe/run/\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "ignore"]);
        assert_eq!(
            ignored_collapsed(&repo, Some("docs/spec")).unwrap(),
            Vec::<String>::new()
        );
        fs::create_dir_all(repo.join("build/deep")).unwrap();
        fs::create_dir_all(repo.join(".vibe/run/flow")).unwrap();
        fs::write(repo.join(".env"), "x\n").unwrap();
        fs::write(repo.join("build/deep/a.bin"), "x\n").unwrap();
        fs::write(repo.join("build/b.bin"), "x\n").unwrap();
        fs::write(repo.join(".vibe/run/flow/state.json"), "{}\n").unwrap();
        fs::write(repo.join("tracked-not-ignored.txt"), "x\n").unwrap();
        assert_eq!(
            ignored_collapsed(&repo, Some("docs/spec")).unwrap(),
            [".env", "build/"]
        );
    }

    #[test]
    fn ignored_spec_lists_spec_files_one_by_one_and_nothing_else() {
        let s = scratch("vibe", "git-ignored-spec");
        let repo = s.join("r");
        init_repo(&repo);
        fs::write(
            repo.join(".gitignore"),
            ".env\nbuild/\ndocs/spec/features/x/\ndocs/superpowers/plans/*.md\n",
        )
        .unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "ignore"]);
        for rel in [
            ".env",
            "build/a.bin",
            "docs/spec/features/x/spec.md",
            "docs/spec/features/x/deep/more.md",
            "docs/superpowers/plans/p.md",
        ] {
            let path = repo.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x\n").unwrap();
        }
        assert_eq!(
            ignored_spec(&repo, Some("docs/spec")).unwrap(),
            [
                "docs/spec/features/x/deep/more.md",
                "docs/spec/features/x/spec.md",
                "docs/superpowers/plans/p.md"
            ]
        );
    }

    #[test]
    fn worktree_prune_drops_a_registration_whose_folder_is_gone() {
        let s = scratch("vibe", "git-wt-prune");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/p", "main").unwrap();
        fs::remove_dir_all(&wt).unwrap();
        assert!(git(&repo, &["worktree", "list", "--porcelain"]).contains("/wt"));
        worktree_prune(&repo).unwrap();
        assert!(!git(&repo, &["worktree", "list", "--porcelain"]).contains("/wt"));
    }

    #[test]
    fn worktree_remove_deletes_dir() {
        let s = scratch("vibe", "git-wt-rm");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/r", "main").unwrap();
        fs::write(wt.join("dirty.txt"), "x\n").unwrap();
        worktree_remove(&repo, &wt).unwrap();
        assert!(!wt.exists());
        let list = git(&repo, &["worktree", "list", "--porcelain"]);
        assert!(!list.lines().any(|l| l.ends_with("/wt")), "{list}");
        assert!(branch_exists(&repo, "task/r"), "the branch is kept");
    }

    #[test]
    fn a_copied_git_locator_is_not_that_checkout() {
        let base = scratch("vibe-git", "copied-locator");
        let main = base.join("main");
        init_repo(&main);
        let (old, other) = (base.join("old"), base.join("other"));
        worktree_add(&main, &old, "old", "HEAD").unwrap();
        worktree_add(&main, &other, "other", "HEAD").unwrap();
        fs::rename(&old, base.join("offline")).unwrap();
        fs::create_dir(&old).unwrap();
        fs::copy(other.join(".git"), old.join(".git")).unwrap();
        assert!(CheckoutIdentity::read(&old).is_err());
        assert!(CheckoutIdentity::read(&other).unwrap().current("other"));
    }
}
