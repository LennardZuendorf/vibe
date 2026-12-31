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

/// The root of the work tree containing `dir`.
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    run(dir, &["rev-parse", "--show-toplevel"]).map(|s| PathBuf::from(s.trim()))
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
    fn toplevel_is_the_root_of_the_work_tree() {
        let s = scratch("vibe", "git-top");
        let repo = s.join("r");
        init_repo(&repo);
        fs::create_dir_all(repo.join("sub")).unwrap();
        assert_eq!(
            fs::canonicalize(toplevel(&repo.join("sub")).unwrap()).unwrap(),
            fs::canonicalize(&repo).unwrap()
        );
        let plain = s.join("plain");
        fs::create_dir_all(&plain).unwrap();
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
    fn a_probe_does_not_fetch_a_promised_object() {
        let s = scratch("vibe", "git-promisor");
        let origin = s.join("origin");
        init_repo(&origin);
        git(&origin, &["config", "uploadpack.allowFilter", "true"]);
        git(
            &origin,
            &["config", "uploadpack.allowAnySHA1InWant", "true"],
        );
        git(&origin, &["switch", "-q", "-c", "unselected"]);
        git(&origin, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let missing = git(&origin, &["rev-parse", "HEAD"]);
        let missing = missing.trim();
        git(&origin, &["switch", "-q", "main"]);
        let code = s.join("code");
        let url = format!("file://{}", origin.display());
        git(
            &origin,
            &[
                "clone",
                "-q",
                "--filter=blob:none",
                "--single-branch",
                "--no-tags",
                &url,
                code.to_str().unwrap(),
            ],
        );
        let packs = || {
            fs::read_dir(code.join(".git/objects/pack"))
                .unwrap()
                .count()
        };
        let before = packs();
        let range = format!("{missing}...HEAD");
        let args = ["rev-list", "--left-right", "--count", range.as_str()];
        run_within(&code, &args, Duration::from_secs(60)).unwrap_err();
        assert_eq!(packs(), before);
        // The fixture discriminates: Git without the guard does fetch.
        git(&code, &args);
        assert_ne!(packs(), before);
    }
}
