//! `vibe debug run`: the reproducer, run by vibe so that the counts do not rest
//! on anyone's word. A batch is one `run` call; `runs.json` holds them all.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::debug::session::Session;
use crate::hook::diagnostic_value;

const TAIL: u64 = 64 * 1024;
const POLL: Duration = Duration::from_millis(10);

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
    /// Seconds before a run counts as a failure.
    #[arg(long, value_name = "S", default_value_t = 120,
          value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: u64,
    /// Record one attempt by the user instead of running a command.
    #[arg(long, value_enum, conflicts_with_all = ["kind", "repeat", "timeout", "command"])]
    pub manual: Option<Manual>,
    /// The reproducer and its arguments, after `--`.
    #[arg(last = true, value_name = "CMD")]
    pub command: Vec<String>,
}

fn fail(path: &Path, why: impl std::fmt::Display) -> String {
    format!("{}: {why}", diagnostic_value(&path.display().to_string()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    vibe_core::fs::write_atomic(path, bytes).map_err(|e| e.to_string())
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

/// The runs of `batch` with this outcome.
pub fn count(batch: &Value, outcome: &str) -> usize {
    batch["runs"].as_array().map_or(0, |runs| {
        runs.iter().filter(|r| r["outcome"] == outcome).count()
    })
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
    let timed_out = batch["runs"].as_array().map_or(0, |runs| {
        runs.iter().filter(|r| r["timeout"] == true).count()
    });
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

/// The command of the last `fails` batch in which a run failed, and how many
/// clean runs prove that it no longer does: 3 where every run of at least 3
/// failed, else `max(20, ceil(3 / fail rate))`.
fn target(all: &[Value]) -> Option<(Vec<String>, usize)> {
    let fails = || all.iter().filter(|b| b["as"] == "fails");
    let command = fails()
        .rev()
        .filter(|b| count(b, "failed") > 0)
        .map(command_of)
        .find(|command| !command.is_empty())?;
    let (mut failed, mut passed) = (0, 0);
    for batch in fails().filter(|b| command_of(b) == command) {
        failed += count(batch, "failed");
        passed += count(batch, "passed");
    }
    let needed = if passed == 0 && failed >= 3 {
        3
    } else {
        (3 * (failed + passed)).div_ceil(failed).max(20)
    };
    Some((command, needed))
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
    let (exit, outcome, timeout) = match start.spawn() {
        Err(e) => {
            write(&log, format!("cannot start: {e}\n").as_bytes())?;
            (None, "none", false)
        }
        Ok(mut child) => match wait(&mut child, limit)? {
            None => (None, "failed", true),
            Some(status) => {
                let outcome = match status.code() {
                    Some(0) => "passed",
                    Some(125..=127) => "none",
                    _ => "failed",
                };
                (status.code(), outcome, false)
            }
        },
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
    if args.kind == Kind::Proof {
        let Some((failing, n)) = target(&all) else {
            return Ok((1, "not proven: no failing run recorded\n".to_string()));
        };
        if !command.is_empty() && command != failing {
            return Err(format!(
                "a proof repeats the failing command: {}",
                shown(&failing)
            ));
        }
        command = failing;
        repeat = args.repeat.map_or(n.min(1000), |n| n as usize);
        needed = Some(n);
    }
    if command.is_empty() && args.manual.is_none() {
        return Err("name the command after --, or record an attempt with --manual".to_string());
    }
    let mut run = all
        .iter()
        .filter_map(|b| b["runs"].as_array())
        .map(Vec::len)
        .sum::<usize>();
    let batch = format!("b{}", all.len() + 1);
    all.push(json!({
        "id": batch, "as": args.kind.name(), "runs": [],
        "cmd": if args.manual.is_some() { Value::Null } else { json!(command) },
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
                let limit = Duration::from_secs(args.timeout);
                once(session, cwd, &command, limit, &id)?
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
