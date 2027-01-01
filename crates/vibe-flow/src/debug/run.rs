//! `vibe debug run`: the reproducer, run by vibe so that the counts do not rest
//! on anyone's word. A batch is one `run` call; `runs.json` holds them all.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::debug::session::Session;
use crate::debug::{fail, write};
use crate::hook::diagnostic_value;

const TAIL: u64 = 64 * 1024;
const POLL: Duration = Duration::from_millis(10);
/// Seconds a run may take where nothing else says.
const TIMEOUT: u64 = 120;

/// What a batch is meant to show.
#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fails,
    Contrast,
    Proof,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Fails => "fails",
            Kind::Contrast => "contrast",
            Kind::Proof => "proof",
        }
    }
}

/// What the user saw when they made the attempt.
#[derive(clap::ValueEnum, Debug, Clone, Copy)]
pub enum Manual {
    Failed,
    Clean,
}

#[derive(clap::Args, Debug)]
pub struct Args {
    /// What the batch is meant to show.
    #[arg(long = "as", value_enum, default_value = "fails")]
    pub kind: Kind,
    /// How often to run; a proof takes the number it needs.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=1000))]
    pub repeat: Option<u32>,
    /// Seconds before a run counts as a failure (default 120; a proof: that of
    /// the failing run).
    #[arg(long, value_name = "S", value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: Option<u64>,
    /// Record one attempt by the user instead of running a command.
    #[arg(long, value_enum, conflicts_with_all = ["kind", "repeat", "timeout", "command"])]
    pub manual: Option<Manual>,
    /// The reproducer and its arguments, after `--`.
    #[arg(last = true, value_name = "CMD")]
    pub command: Vec<String>,
}

/// The recorded batches, oldest first.
pub fn batches(session: &Session) -> Result<Vec<Value>, String> {
    let file = session.dir().join("runs.json");
    let text = fs::read(&file).map_err(|e| fail(&file, e))?;
    serde_json::from_slice(&text).map_err(|e| fail(&file, e))
}

/// The command of a batch, as one line.
fn shown(command: &[String]) -> String {
    diagnostic_value(&command.join(" "))
}

/// The command that a batch ran; empty for a manual attempt.
fn command_of(batch: &Value) -> Vec<String> {
    batch["cmd"].as_array().map_or_else(Vec::new, |words| {
        words
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    })
}

/// The runs of one batch.
pub fn runs(batch: &Value) -> &[Value] {
    batch["runs"].as_array().map_or(&[], Vec::as_slice)
}

/// The runs of `batch` with this outcome.
pub fn count(batch: &Value, outcome: &str) -> usize {
    runs(batch)
        .iter()
        .filter(|r| r["outcome"] == outcome)
        .count()
}

/// One line that names a batch and counts its runs.
pub fn line(batch: &Value) -> String {
    let mut line = format!(
        "{} {}: {} failed, {} passed",
        batch["id"].as_str().unwrap_or("?"),
        batch["as"].as_str().unwrap_or("?"),
        count(batch, "failed"),
        count(batch, "passed"),
    );
    let timed_out = runs(batch).iter().filter(|r| r["timeout"] == true).count();
    for (n, what) in [
        (count(batch, "none"), "did not run"),
        (timed_out, "timed out"),
    ] {
        if n > 0 {
            line.push_str(&format!(", {n} {what}"));
        }
    }
    let command = command_of(batch);
    if command.is_empty() {
        line.push_str(" (manual)");
    } else {
        line.push_str(&format!(": {}", shown(&command)));
    }
    line
}

/// What a proof has to repeat.
struct Target {
    command: Vec<String>,
    /// How many clean runs prove that it no longer fails.
    needed: usize,
    /// The seconds each run of the failing batch had.
    timeout: Option<u64>,
    /// Where the failing batch ran; `None` in an older session file.
    cwd: Option<String>,
}

/// The last `fails` batch with a command in which a run failed, or the last such
/// batch of the `named` command where one is named. It needs 3 clean
/// runs where every run of at least 3 failed, else
/// `max(20, ceil(3 / fail rate))`. The rate counts the batches with the same
/// command in the same directory.
fn target(all: &[Value], named: &[String]) -> Option<Target> {
    let fails = || all.iter().filter(|b| b["as"] == "fails");
    let failing = fails().rev().find(|b| {
        let command = command_of(b);
        count(b, "failed") > 0 && !command.is_empty() && (named.is_empty() || command == named)
    })?;
    let command = command_of(failing);
    let (mut failed, mut passed) = (0, 0);
    let same = |b: &&Value| command_of(b) == command && b["cwd"] == failing["cwd"];
    for batch in fails().filter(same) {
        failed += count(batch, "failed");
        passed += count(batch, "passed");
    }
    let needed = if passed == 0 && failed >= 3 {
        3
    } else {
        (3 * (failed + passed)).div_ceil(failed).max(20)
    };
    Some(Target {
        needed,
        timeout: failing["timeout"].as_u64(),
        cwd: failing["cwd"].as_str().map(str::to_string),
        command,
    })
}

/// Keeps the last [`TAIL`] bytes of `file`.
fn trim(file: &Path) -> Result<(), String> {
    let mut open = fs::File::open(file).map_err(|e| fail(file, e))?;
    let size = open.metadata().map_err(|e| fail(file, e))?.len();
    if size <= TAIL {
        return Ok(());
    }
    open.seek(SeekFrom::Start(size - TAIL))
        .map_err(|e| fail(file, e))?;
    let mut tail = Vec::new();
    open.take(TAIL)
        .read_to_end(&mut tail)
        .map_err(|e| fail(file, e))?;
    write(file, &tail)
}

/// Kills `child` with everything in its process group, and no other process.
fn stop(child: &mut Child) {
    // Not reaped yet, so the group id cannot belong to another process.
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Its arguments come from stdin: the reproducer's group, then a line once the
/// run has ended. `dash` takes `--` only after `-s KILL`.
#[cfg(unix)]
const GUARD: &str = "trap '' HUP INT QUIT TERM; echo; read -r group || exit 0; \
                     read -r ended || kill -s KILL -- \"-$group\"";

/// Kills the reproducer's group when vibe ends before the run does. The
/// reproducer has a group of its own, so an interrupt does not reach it. This
/// shell stays in vibe's group, ignores the interrupt and sees its pipe close.
#[cfg(unix)]
struct Guard(Child);

#[cfg(unix)]
impl Guard {
    fn start() -> Result<Guard, String> {
        let failed = |e: std::io::Error| format!("cannot guard the run with /bin/sh: {e}");
        let mut guard = Guard(
            Command::new("/bin/sh")
                .args(["-c", GUARD])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(failed)?,
        );
        // Its line says that it ignores the signals by now.
        if let Some(ready) = guard.0.stdout.as_mut() {
            ready.read_exact(&mut [0]).map_err(failed)?;
        }
        Ok(guard)
    }

    /// Writes one line; a guard that is gone has no use for it.
    fn tell(&mut self, line: &str) {
        if let Some(pipe) = self.0.stdin.as_mut() {
            let _ = writeln!(pipe, "{line}");
        }
    }
}

#[cfg(unix)]
impl Drop for Guard {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// The exit status of `child`; `None` when it ran past `limit` and was killed.
fn wait(child: &mut Child, limit: Duration) -> Result<Option<ExitStatus>, String> {
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Some(status)),
            Ok(None) if began.elapsed() < limit => std::thread::sleep(POLL),
            Ok(None) => {
                stop(child);
                return Ok(None);
            }
            Err(e) => {
                stop(child);
                return Err(e.to_string());
            }
        }
    }
}

/// Runs the command once as run `id`.
fn once(
    session: &Session,
    cwd: &Path,
    command: &[String],
    limit: Duration,
    id: &str,
) -> Result<Value, String> {
    let out = session.dir().join("out");
    let log = out.join(format!("{id}.log"));
    let events = out.join(format!("{id}.ndjson"));
    write(&log, b"")?;
    write(&events, b"")?;
    let sink = fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .map_err(|e| fail(&log, e))?;
    let second = sink.try_clone().map_err(|e| fail(&log, e))?;
    let mut start = Command::new(&command[0]);
    start
        .args(&command[1..])
        .current_dir(cwd)
        .env("VIBE_DEBUG_RUN", id)
        // The program may change its directory before a probe appends.
        .env(
            "VIBE_DEBUG_EVENTS",
            std::path::absolute(&events).map_err(|e| fail(&events, e))?,
        )
        .stdin(Stdio::null())
        .stdout(sink)
        .stderr(second);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut start, 0);
    #[cfg(unix)]
    let mut guard = Guard::start()?;
    let (exit, outcome, timeout) = match start.spawn() {
        Err(e) => {
            write(&log, format!("cannot start: {e}\n").as_bytes())?;
            (None, "none", false)
        }
        Ok(mut child) => {
            #[cfg(unix)]
            guard.tell(&child.id().to_string());
            let status = wait(&mut child, limit)?;
            #[cfg(unix)]
            guard.tell("ended");
            match status {
                None => (None, "failed", true),
                Some(status) => {
                    let outcome = match status.code() {
                        Some(0) => "passed",
                        Some(125..=127) => "none",
                        _ => "failed",
                    };
                    (status.code(), outcome, false)
                }
            }
        }
    };
    // The start holds the log open.
    drop(start);
    trim(&log)?;
    Ok(json!({ "id": id, "exit": exit, "outcome": outcome, "timeout": timeout }))
}

/// Records one batch; returns the exit code and what to print.
pub fn record(session: &Session, cwd: &Path, args: &Args) -> Result<(u8, String), String> {
    let mut all = batches(session)?;
    let mut command = args.command.clone();
    let mut repeat = args.repeat.map_or(1, |n| n as usize);
    let mut needed = None;
    let mut timeout = args.timeout;
    let mut cwd = cwd.to_path_buf();
    if args.kind == Kind::Proof {
        let Some(failing) = target(&all, &command) else {
            if let Some(latest) = target(&all, &[]) {
                return Err(format!(
                    "a proof repeats the failing command: {}",
                    shown(&latest.command)
                ));
            }
            // With no command to repeat, a failure on record was seen by hand.
            let by_hand = all
                .iter()
                .any(|b| b["as"] == "fails" && count(b, "failed") > 0);
            let why = if by_hand {
                "by hand: the failure was recorded with --manual, so there is no command to repeat.\n\
                 The proof is the user repeating the steps, then: vibe debug run --manual clean\n"
            } else {
                "not proven: no failing run recorded\n"
            };
            return Ok((1, why.to_string()));
        };
        command = failing.command;
        repeat = args.repeat.map_or(failing.needed, |n| n as usize);
        needed = Some(failing.needed);
        timeout = timeout.or(failing.timeout);
        // Elsewhere the same command can run another suite.
        if let Some(dir) = failing.cwd {
            if !Path::new(&dir).is_dir() {
                return Err(format!(
                    "the directory of the failing run no longer exists: {}; \
                     record the failure again with vibe debug run",
                    diagnostic_value(&dir)
                ));
            }
            cwd = dir.into();
        }
    }
    let timeout = timeout.unwrap_or(TIMEOUT);
    if command.is_empty() && args.manual.is_none() {
        return Err("name the command after --, or record an attempt with --manual".to_string());
    }
    // A manual attempt ran nowhere.
    let dir = match args.manual {
        Some(_) => None,
        None => {
            let real = fs::canonicalize(&cwd).map_err(|e| fail(&cwd, e))?;
            let text = real.to_str().ok_or_else(|| fail(&real, "not UTF-8"))?;
            Some(text.to_string())
        }
    };
    let mut run = all.iter().map(|b| runs(b).len()).sum::<usize>();
    let batch = format!("b{}", all.len() + 1);
    all.push(json!({
        "id": batch, "as": args.kind.name(), "runs": [],
        "cmd": if args.manual.is_some() { Value::Null } else { json!(command) },
        "timeout": if args.manual.is_some() { Value::Null } else { json!(timeout) },
        "cwd": dir,
    }));
    let at = all.len() - 1;
    let file = session.dir().join("runs.json");
    for _ in 0..repeat {
        run += 1;
        let id = format!("r{run}");
        let done = match args.manual {
            Some(Manual::Failed) => json!({ "id": id, "outcome": "failed" }),
            Some(Manual::Clean) => json!({ "id": id, "outcome": "passed" }),
            None => {
                let limit = Duration::from_secs(timeout);
                once(session, &cwd, &command, limit, &id)?
            }
        };
        let none = done["outcome"] == "none";
        if let Some(runs) = all[at]["runs"].as_array_mut() {
            runs.push(done);
        }
        write(
            &file,
            format!("{:#}\n", Value::Array(all.clone())).as_bytes(),
        )?;
        // What cannot start once will not start the next time.
        if none {
            break;
        }
    }
    let (failed, passed) = (count(&all[at], "failed"), count(&all[at], "passed"));
    let mut out = format!("{}\n", line(&all[at]));
    if args.manual.is_none() {
        let dir = session.dir().join("out").display().to_string();
        out.push_str(&format!("output in {}\n", diagnostic_value(&dir)));
    }
    let mut code = u8::from(failed + passed == 0);
    if let Some(needed) = needed {
        if failed == 0 && passed >= needed {
            out.push_str(&format!("proven: {passed} clean runs, {needed} needed\n"));
        } else {
            code = 1;
            out.push_str(&format!(
                "not proven: {failed} failed, {passed} passed, {needed} needed\n"
            ));
        }
    }
    Ok((code, out))
}
