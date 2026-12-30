//! `vibe flow`: the flow tool's argv/stdio adapter, byte-for-byte what `vibe-flow` does.
//!
//! It also remembers the folder of a cursor move for the status screen: `vibe-flow` itself
//! never writes to a per-user directory. A move back to `idle` runs `vibe reflect`.
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use vibe_core::dirs::Env;
use vibe_flow::paths::{FlowPaths, Process};

use crate::board::places;
use crate::paths::Paths;

/// How long the `vibe reflect` after a wrap-up may take.
const REFLECT_LIMIT: Duration = Duration::from_secs(15);

/// Runs the flow tool over `argv` (program name first) and writes its streams.
pub fn run_argv(argv: &[OsString]) -> u8 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mover = mover(&cwd, argv.get(1..).unwrap_or_default(), &Process);
    let was_busy = mover.as_ref().and_then(|m| idle(&m.root)) == Some(false);
    let (code, stdout, stderr) =
        vibe_flow::cli::run_embedded(&cwd, argv, &Process, Some(crate::payload::flow_embedding()));
    let _ = std::io::stdout().write_all(&stdout);
    let _ = std::io::stderr().write_all(&stderr);
    if code == 0
        && let Some(mover) = mover
    {
        if mover.state_set
            && let Ok(paths) = Paths::from_env(&Env::from_process())
        {
            places::note(&paths, &mover.root);
        }
        if was_busy && idle(&mover.root) == Some(true) {
            reflect(&mover.root);
        }
    }
    code
}

/// A command that can move the cursor.
struct Mover {
    root: PathBuf,
    state_set: bool,
}

/// `state set` or `compound`, with the global options in any place that `vibe-flow` accepts.
fn mover(cwd: &Path, args: &[OsString], env: &dyn vibe_flow::paths::Env) -> Option<Mover> {
    let mut root = None;
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => return None,
            Some("--root") => root = args.next().map(PathBuf::from),
            Some("--vibe-dir") => {
                args.next();
            }
            Some("--") => break,
            Some(text) if text.starts_with('-') => {
                if let Some(value) = text.strip_prefix("--root=") {
                    root = Some(PathBuf::from(value));
                }
            }
            _ => words.push(arg),
        }
    }
    let state_set = words.len() >= 2 && words[0] == "state" && words[1] == "set";
    let compound = words.first().is_some_and(|word| *word == "compound");
    (state_set || compound).then(|| Mover {
        root: FlowPaths::resolve(root.as_deref(), None, cwd, env)
            .root()
            .to_path_buf(),
        state_set,
    })
}

/// Whether the cursor of `root` is `idle`; `None` when it cannot be read.
fn idle(root: &Path) -> Option<bool> {
    let paths = FlowPaths::resolve(Some(root), None, root, &Process);
    let cursor = vibe_flow::cursor::read_cursor(&paths).ok()?;
    Some(cursor.state == "idle")
}

/// Runs `vibe reflect` in `root`. The wrap-up is already saved: a failure only warns.
fn reflect(root: &Path) {
    let _ = std::io::stdout().flush();
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("vibe: WARN — cannot locate vibe; run `vibe reflect` yourself");
        return;
    };
    let mut command = Command::new(exe);
    // These would send the child to another checkout than the one that moved.
    command
        .arg("reflect")
        .current_dir(root)
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("VIBE_ROOT");
    // The program name selects the tool, and this one may be running as `vibe-flow`.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::arg0(&mut command, "vibe");
    let ran = run_bounded(command, REFLECT_LIMIT);
    let _ = std::io::stdout().write_all(&ran.stdout);
    let _ = std::io::stderr().write_all(&ran.stderr);
}

/// What a bounded child printed.
pub struct Bounded {
    pub stdout: Vec<u8>,
    /// The child's own when it exits 0, else one warning line.
    pub stderr: Vec<u8>,
}

/// Runs `command` for at most `limit`, reading its output while it runs.
pub fn run_bounded(mut command: Command, limit: Duration) -> Bounded {
    let warn = |stdout: Vec<u8>, why: &str| Bounded {
        stdout,
        stderr: format!(
            "vibe: WARN — `vibe reflect` {why}; the wrap-up is saved, run it yourself\n"
        )
        .into_bytes(),
    };
    let spawned = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => return warn(Vec::new(), &format!("did not start ({e})")),
    };
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => break Err(format!("did not finish in {} s", limit.as_secs_f32())),
            Err(e) => break Err(format!("could not be waited for ({e})")),
        }
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    // A process the child started can hold a pipe open: take what has arrived.
    let grace = Instant::now() + Duration::from_millis(500);
    let collect = |pipe: Option<Drain>| {
        pipe.map_or_else(Vec::new, |(done, bytes)| {
            let _ = done.recv_timeout(grace.saturating_duration_since(Instant::now()));
            std::mem::take(&mut *bytes.lock().unwrap_or_else(PoisonError::into_inner))
        })
    };
    let (stdout, stderr) = (collect(stdout), collect(stderr));
    match status {
        Ok(status) if status.success() => Bounded { stdout, stderr },
        Ok(status) => {
            let said = String::from_utf8_lossy(&stderr);
            let why = match said.lines().rfind(|line| !line.trim().is_empty()) {
                Some(line) => format!("failed ({status}: {line})"),
                None => format!("failed ({status})"),
            };
            warn(stdout, &why)
        }
        Err(why) => warn(stdout, &why),
    }
}

/// A pipe being read: the signal of its end, and the bytes so far.
type Drain = (mpsc::Receiver<()>, Arc<Mutex<Vec<u8>>>);

fn drain(mut pipe: impl Read + Send + 'static) -> Drain {
    let (end, done) = mpsc::channel();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&bytes);
    std::thread::spawn(move || {
        let mut chunk = [0; 8192];
        while let Ok(read @ 1..) = pipe.read(&mut chunk) {
            kept.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(&chunk[..read]);
        }
        let _ = end.send(());
    });
    (done, bytes)
}

/// `vibe flow <args…>`: the tail runs as `vibe-flow <args…>`.
pub fn flow(args: &[OsString]) -> u8 {
    let mut argv = vec![OsString::from("vibe-flow")];
    argv.extend_from_slice(args);
    run_argv(&argv)
}
