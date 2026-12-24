//! Bounded child processes: null stdin (or a caller-supplied text piped on a
//! separate thread), captured stdout and stderr, a hard
//! deadline that kills, and an environment built from an allowlist.
//!
//! The child never inherits the parent environment. Only `PATH`, `HOME`, the
//! caller's named auth variables and `VIBE_*` cross over, so a GitHub or cloud
//! token in the parent cannot reach an agent.
//!
//! The child stays in our process group, so when vibe runs in the foreground a
//! terminal Ctrl-C reaches it too (the detached review run has a group of its
//! own). A group per child would need signal forwarding, which the workspace
//! cannot do without `unsafe`. A step cap or deadline kills its descendants one by one.
use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Names that never cross over, even when a caller lists them as auth.
const DENIED_PREFIXES: [&str; 2] = ["GITHUB_", "GH_"];
/// How long to wait for the pipes to drain after the child is gone.
const DRAIN_GRACE: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(10);
/// Bound on re-reading the process table for descendants that appeared mid-kill.
const SCANS: usize = 8;

pub struct SpawnRequest {
    /// A bare name resolved against `PATH` from `parent_env`, or a path.
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub deadline: Duration,
    /// The parent's environment; only allowlisted entries reach the child.
    pub parent_env: Vec<(String, String)>,
    /// Extra variable names to pass through, such as a host's auth keys.
    pub auth_env: Vec<String>,
    /// Text piped to the child's stdin, then closed. `None` gives a null
    /// stdin; the parent's stdin is never inherited.
    pub stdin_text: Option<String>,
    /// Variables the caller sets outright; they override inherited ones. The
    /// denied prefixes still apply.
    pub set_env: Vec<(String, String)>,
    pub step_cap: Option<StepCap>,
}

/// What one stdout line counts towards the step cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    No,
    /// A step of its own.
    Each,
    /// A step counted once however many lines carry this identity, for a
    /// stream that reports a step when it starts, when it ends, or both.
    Once(String),
}

/// Stop the child once stdout holds more than `max` steps.
#[derive(Debug, Clone, Copy)]
pub struct StepCap {
    pub max: u64,
    pub is_step: fn(&str) -> Step,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub stdout: String,
    pub stderr: String,
    /// The exit code; `None` when a signal ended the child.
    pub code: Option<i32>,
}

impl Answer {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug)]
pub enum SpawnError {
    NotFound(String),
    Io(String),
    Timeout(Duration),
    /// The child printed more than this many steps.
    StepLimit(u64),
}

impl std::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(p) => write!(f, "{p}: not found on PATH"),
            Self::Io(m) => write!(f, "{m}"),
            Self::Timeout(d) => write!(f, "timed out after {}s", d.as_secs_f64()),
            Self::StepLimit(n) => write!(f, "turn limit reached: stopped after {n} steps"),
        }
    }
}

impl std::error::Error for SpawnError {}

fn denied(name: &str) -> bool {
    DENIED_PREFIXES.iter().any(|p| name.starts_with(p))
}

fn allowed(name: &str, auth_env: &[String]) -> bool {
    if denied(name) {
        return false;
    }
    name == "PATH"
        || name == "HOME"
        || name.starts_with("VIBE_")
        || auth_env.iter().any(|a| a == name)
}

/// The child's whole environment: the parent's entries that pass the allowlist.
pub fn scrubbed(parent: &[(String, String)], auth_env: &[String]) -> Vec<(String, String)> {
    parent
        .iter()
        .filter(|(k, _)| allowed(k, auth_env))
        .cloned()
        .collect()
}

fn child_env(req: &SpawnRequest) -> Vec<(String, String)> {
    let mut env = scrubbed(&req.parent_env, &req.auth_env);
    for (k, v) in &req.set_env {
        if !denied(k) {
            env.retain(|(name, _)| name != k);
            env.push((k.clone(), v.clone()));
        }
    }
    env
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Resolve `program` against the `PATH` entry of `env`.
pub fn resolve_program(program: &str, env: &[(String, String)]) -> Option<PathBuf> {
    if program.contains('/') {
        let p = PathBuf::from(program);
        return is_executable(&p).then_some(p);
    }
    let path = env.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v)?;
    path.split(':')
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join(program))
        .find(|c| is_executable(c))
}

type Pipe = (Arc<Mutex<Vec<u8>>>, JoinHandle<()>);

#[derive(Default)]
struct Steps {
    seen: HashSet<String>,
    each: u64,
}

impl Steps {
    fn add(&mut self, text: &str, is_step: fn(&str) -> Step) {
        for line in text.lines() {
            match is_step(line) {
                Step::No => {}
                Step::Each => self.each += 1,
                Step::Once(id) => {
                    self.seen.insert(id);
                }
            }
        }
    }

    fn total(&self) -> u64 {
        self.each + self.seen.len() as u64
    }
}

/// Counts the complete lines seen so far, so a running child can be capped.
struct LineCounter {
    is_step: fn(&str) -> Step,
    counted: Steps,
    steps: Arc<AtomicU64>,
    partial: Vec<u8>,
}

impl LineCounter {
    fn feed(&mut self, chunk: &[u8]) {
        for piece in chunk.split_inclusive(|b| *b == b'\n') {
            self.partial.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                let line = String::from_utf8_lossy(&self.partial);
                self.counted.add(&line, self.is_step);
                self.steps.store(self.counted.total(), Ordering::Relaxed);
                self.partial.clear();
            }
        }
    }
}

fn drain<R: Read + Send + 'static>(mut r: R, mut counter: Option<LineCounter>) -> Pipe {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&buf);
    let handle = std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    sink.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend_from_slice(&chunk[..n]);
                    if let Some(c) = counter.as_mut() {
                        c.feed(&chunk[..n]);
                    }
                }
            }
        }
    });
    (buf, handle)
}

fn collect(pipe: Option<&Pipe>) -> String {
    let Some((buf, handle)) = pipe else {
        return String::new();
    };
    let until = Instant::now() + DRAIN_GRACE;
    while !handle.is_finished() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = buf.lock().unwrap_or_else(|e| e.into_inner()).clone();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The pids below `root` in `ps -o pid=,ppid=` output.
fn descendants(root: u32, table: &str) -> Vec<u32> {
    let pairs: Vec<(u32, u32)> = table
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace().map(str::parse);
            Some((f.next()?.ok()?, f.next()?.ok()?))
        })
        .collect();
    let mut found = vec![root];
    let mut next = 0;
    while let Some(&parent) = found.get(next) {
        next += 1;
        for &(pid, ppid) in &pairs {
            if ppid == parent && pid > 1 && !found.contains(&pid) {
                found.push(pid);
            }
        }
    }
    found.split_off(1)
}

/// A `ps` or `kill` call with nothing in its environment but `PATH`.
/// Where the engine's own tools live. They run outside every sandbox, so they
/// are never taken from `PATH`, which may lead into the change.
const SYSTEM_BINS: [&str; 3] = ["/bin", "/usr/bin", "/run/current-system/sw/bin"];

/// `ps`, `kill` or `bash` from a system directory.
pub(crate) fn system_tool(name: &str) -> Option<PathBuf> {
    SYSTEM_BINS
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| is_executable(p))
}

fn helper(name: &str, args: &[String], env: &[(String, String)]) -> Option<String> {
    let program = system_tool(name)?;
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .envs(env.iter().filter(|(k, _)| k == "PATH").cloned())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// False only when `kill` itself did not run.
fn signal(sig: &str, pids: &[u32], env: &[(String, String)]) -> bool {
    if pids.is_empty() {
        return true;
    }
    let mut args = vec![format!("-{sig}")];
    args.extend(pids.iter().map(u32::to_string));
    helper("kill", &args, env).is_some()
}

/// Kill an unreaped child and everything below it. Each process is stopped
/// before the next scan, so it can neither fork nor exit and orphan its own
/// children out of reach. Without `ps` or `kill`, only the child dies.
///
/// Limits: a fatal signal to vibe mid-kill can leave a stopped process behind,
/// and a pid freed and reused between a scan and its signal would be hit.
fn kill_tree(child: &mut Child, env: &[(String, String)]) {
    let root = child.id();
    signal("STOP", &[root], env);
    let ps = ["-A", "-o", "pid=,ppid="].map(String::from);
    let mut found: Vec<u32> = Vec::new();
    for _ in 0..SCANS {
        let Some(table) = helper("ps", &ps, env) else {
            break;
        };
        let new: Vec<u32> = descendants(root, &table)
            .into_iter()
            .filter(|p| !found.contains(p))
            .collect();
        if new.is_empty() {
            break;
        }
        signal("STOP", &new, env);
        found.extend(new);
    }
    if !signal("KILL", &found, env) {
        signal("KILL", &found, env);
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn spawn(req: &SpawnRequest) -> Result<Answer, SpawnError> {
    let env = child_env(req);
    let program = resolve_program(&req.program, &env)
        .ok_or_else(|| SpawnError::NotFound(req.program.clone()))?;
    // ETXTBSY (os error 26): another thread's fork briefly holds a write handle
    // to a just-written binary. It clears within milliseconds; retry a bounded
    // number of times instead of failing the stage.
    let mut attempt = 0u64;
    let mut child = loop {
        let spawned = Command::new(&program)
            .args(&req.args)
            .current_dir(&req.cwd)
            .env_clear()
            .envs(env.clone())
            .stdin(if req.stdin_text.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match spawned {
            Err(e) if e.raw_os_error() == Some(26) && attempt < 8 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(10 * attempt));
            }
            other => {
                break other.map_err(|e| SpawnError::Io(format!("{}: {e}", program.display())))?;
            }
        }
    };
    // Written off-thread: a child that never reads stdin must not block us.
    // A broken pipe (child exited or closed stdin) is not an error.
    if let (Some(text), Some(mut pipe)) = (req.stdin_text.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let steps = Arc::new(AtomicU64::new(0));
    let out = child.stdout.take().map(|pipe| {
        let counter = req.step_cap.map(|cap| LineCounter {
            is_step: cap.is_step,
            counted: Steps::default(),
            steps: Arc::clone(&steps),
            partial: Vec::new(),
        });
        drain(pipe, counter)
    });
    let err = child.stderr.take().map(|pipe| drain(pipe, None));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let over = req
                    .step_cap
                    .filter(|cap| steps.load(Ordering::Relaxed) > cap.max);
                if let Some(cap) = over {
                    kill_tree(&mut child, &req.parent_env);
                    return Err(SpawnError::StepLimit(cap.max));
                }
                if started.elapsed() >= req.deadline {
                    kill_tree(&mut child, &req.parent_env);
                    return Err(SpawnError::Timeout(req.deadline));
                }
                std::thread::sleep(POLL);
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SpawnError::Io(e.to_string()));
            }
        }
    };
    let stdout = collect(out.as_ref());
    // Recounted whole: the child may have exited before the loop saw the excess,
    // and a last line without a newline counts too.
    if let Some(cap) = req.step_cap {
        let mut counted = Steps::default();
        counted.add(&stdout, cap.is_step);
        if counted.total() > cap.max {
            return Err(SpawnError::StepLimit(cap.max));
        }
    }
    Ok(Answer {
        stdout,
        stderr: collect(err.as_ref()),
        code: status.code(),
    })
}

#[cfg(test)]
mod tests {
    use super::descendants;

    #[test]
    fn review_providers_1_descendants_never_include_strangers() {
        let table =
            "    1     0\n  10     1\n  11    10\n  12    11\n  20     1\n  21    20\nbad line\n";
        assert_eq!(descendants(10, table), vec![11, 12]);
        assert!(descendants(99, table).is_empty());
    }
}
