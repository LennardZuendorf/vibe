//! `vibe-flow review [start|fetch|dismiss|pr-section]`: run an independent
//! review, start one in the background, fetch a run's status, dismiss findings,
//! or print a run's diagram as a pull request section.
//!
//! The command parses its own arguments. `cli.rs` answers 1 for every clap
//! usage error because the hook platform reads 2 as BLOCK, but this command's
//! contract is 0 clean, 1 blocking, 2 usage, 3 incomplete.
//!
//! It never changes the flow cursor and never edits the source tree: it reads
//! the cursor to default the feature and to decide where `--record` may write.
use std::cell::Cell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use vibe_core::fs::write_atomic;

use crate::cmd::Outcome;
use crate::cursor::read_cursor;
use crate::paths::{Env, FlowPaths};
use crate::review::brief::shown_path;
use crate::review::finding::id_ok;
use crate::review::pr::{self, Refusal};
use crate::review::report::EvidenceTarget;
use crate::review::run::{Context, Executed, Options, RunError, execute};
use crate::review::store::Store;
use crate::review::summary::{Part, read_parts};
use crate::review::{EXIT_INCOMPLETE, EXIT_USAGE};

const USAGE: &str = "usage: vibe-flow review [start] [--host <id>] [--base <ref>] [--worktree <path>]... [--feature <name>] [--record] [--continue] [--diagram] [--json]\n       vibe-flow review fetch <run_id> [--wait <seconds>]\n       vibe-flow review dismiss <finding_id>... [--feature <name>] [--json]\n       vibe-flow review pr-section <run_id> --head <commit> [--worktree <label>] [--body <file>] [--root <dir>]\n";

/// How long `start` waits for the background run to create its run.
const START_WAIT: Duration = Duration::from_secs(120);
const START_POLL: Duration = Duration::from_millis(25);

/// The global flags that came before `review`.
#[derive(Debug, Default, Clone)]
pub struct Globals {
    pub root: Option<PathBuf>,
    pub vibe_dir: Option<PathBuf>,
    pub json: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Sub {
    #[default]
    Run,
    Start,
    Fetch,
    Dismiss,
    PrSection,
}

impl Sub {
    /// The word that selects it; a blocking run has none.
    fn word(self) -> &'static str {
        match self {
            Sub::Run => "",
            Sub::Start => "start",
            Sub::Fetch => "fetch",
            Sub::Dismiss => "dismiss",
            Sub::PrSection => "pr-section",
        }
    }
}

#[derive(Debug, Default)]
struct Args {
    sub: Sub,
    host: Option<String>,
    base: Option<String>,
    worktrees: Vec<PathBuf>,
    feature: Option<String>,
    record: bool,
    cont: bool,
    diagram: bool,
    head: Option<String>,
    body: Option<PathBuf>,
    json: bool,
    run_id: Option<String>,
    positional: Vec<String>,
    wait: Option<u64>,
    handoff: Option<PathBuf>,
    root: Option<PathBuf>,
    vibe_dir: Option<PathBuf>,
}

enum Parsed {
    Args(Box<Args>),
    Help,
}

fn text(s: &OsString) -> String {
    s.to_string_lossy().into_owned()
}

fn usage(message: &str) -> Outcome {
    Outcome::new(
        EXIT_USAGE,
        String::new(),
        format!("vibe-flow review: {message}\n{USAGE}"),
    )
}

/// Why the known flag `name` may not follow this subcommand.
fn misplaced(sub: Sub, name: &str) -> Option<String> {
    let of_run = matches!(
        name,
        "--host" | "--base" | "--record" | "--continue" | "--diagram" | "--internal-handoff"
    );
    let refused = match sub {
        _ if name == "--wait" => {
            return (sub != Sub::Fetch).then(|| "--wait belongs to `review fetch`".into());
        }
        _ if matches!(name, "--head" | "--body") => {
            return (sub != Sub::PrSection)
                .then(|| format!("{name} belongs to `review pr-section`"));
        }
        Sub::Run | Sub::Start => false,
        Sub::Fetch => of_run || matches!(name, "--worktree" | "--feature"),
        Sub::Dismiss => of_run || name == "--worktree",
        Sub::PrSection => of_run || matches!(name, "--feature" | "--json"),
    };
    refused.then(|| format!("{name} does not apply to `review {}`", sub.word()))
}

/// What the subcommand cannot do without, or takes only once.
fn complete(a: &Args) -> Result<(), String> {
    let missing = match a.sub {
        Sub::Fetch if a.run_id.is_none() => "fetch needs a run id",
        Sub::Dismiss if a.positional.is_empty() => "dismiss needs at least one finding id",
        Sub::PrSection if a.run_id.is_none() => "pr-section needs a run id",
        Sub::PrSection if a.head.is_none() => "pr-section needs --head <commit>",
        Sub::PrSection if a.worktrees.len() > 1 => "pr-section takes one --worktree",
        _ => return Ok(()),
    };
    Err(missing.into())
}

fn parse(raw: &[OsString]) -> Result<Parsed, String> {
    let mut a = Args::default();
    let mut i = 0;
    match raw.first().map(text).as_deref() {
        Some("start") => {
            a.sub = Sub::Start;
            i = 1;
        }
        Some("fetch") => {
            a.sub = Sub::Fetch;
            i = 1;
        }
        Some("dismiss") => {
            a.sub = Sub::Dismiss;
            i = 1;
        }
        Some("pr-section") => {
            a.sub = Sub::PrSection;
            i = 1;
        }
        _ => {}
    }
    while i < raw.len() {
        let token = text(&raw[i]);
        i += 1;
        let (name, inline) = match token.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (token.clone(), None),
        };
        let mut value = |what: &str| -> Result<OsString, String> {
            let v = match &inline {
                Some(v) => OsString::from(v),
                None => {
                    let v = raw.get(i).ok_or_else(|| format!("{what} needs a value"))?;
                    i += 1;
                    v.clone()
                }
            };
            if v.is_empty() {
                return Err(format!("{what} needs a non-empty value"));
            }
            Ok(v)
        };
        if let Some(why) = misplaced(a.sub, &name) {
            return Err(why);
        }
        match name.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "--json" => a.json = true,
            "--root" => a.root = Some(PathBuf::from(value("--root")?)),
            "--vibe-dir" => a.vibe_dir = Some(PathBuf::from(value("--vibe-dir")?)),
            "--wait" => {
                let v = text(&value("--wait")?);
                a.wait =
                    Some(v.parse::<u64>().map_err(|_| {
                        format!("--wait needs a whole number of seconds, got {v:?}")
                    })?);
            }
            "--host" => a.host = Some(text(&value("--host")?)),
            "--base" => a.base = Some(text(&value("--base")?)),
            "--worktree" => a.worktrees.push(PathBuf::from(value("--worktree")?)),
            "--feature" => a.feature = Some(text(&value("--feature")?)),
            "--record" => a.record = true,
            "--continue" => a.cont = true,
            "--diagram" => a.diagram = true,
            "--head" => a.head = Some(text(&value("--head")?)),
            "--body" => a.body = Some(PathBuf::from(value("--body")?)),
            "--internal-handoff" => {
                if a.sub != Sub::Run {
                    return Err("--internal-handoff belongs to the background run".into());
                }
                a.handoff = Some(PathBuf::from(value("--internal-handoff")?));
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("unknown flag {other}"));
            }
            _ if matches!(a.sub, Sub::Fetch | Sub::PrSection) && a.run_id.is_none() => {
                a.run_id = Some(token);
            }
            _ if a.sub == Sub::Dismiss => a.positional.push(token),
            _ => return Err(format!("unexpected argument {token:?}")),
        }
        let switch = matches!(
            name.as_str(),
            "--json" | "--record" | "--continue" | "--diagram"
        );
        if switch && inline.is_some() {
            return Err(format!("{name} takes no value"));
        }
    }
    complete(&a)?;
    Ok(Parsed::Args(Box::new(a)))
}

fn process_vars() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect()
}

fn stderr_error(code: u8, message: &str) -> Outcome {
    Outcome::new(
        code,
        String::new(),
        format!("vibe-flow review: {message}\n"),
    )
}

fn run_error(e: &RunError) -> Outcome {
    match e {
        RunError::Usage(m) => usage(m),
        RunError::Stopped(m) => stderr_error(EXIT_INCOMPLETE, &format!("stopped: {m}")),
        RunError::Failed(m) => stderr_error(EXIT_INCOMPLETE, &format!("ERROR: {m}")),
    }
}

/// The cursor's state and feature, when it can be read.
fn cursor_view(paths: &FlowPaths) -> Result<(String, Option<String>), String> {
    let c = read_cursor(paths)?;
    let feature = c
        .feature
        .as_str()
        .filter(|f| !f.is_empty())
        .map(str::to_string);
    Ok((c.state, feature))
}

/// Where `--record` may write, or why it may not.
fn record_target(paths: &FlowPaths, feature_flag: Option<&str>) -> Result<EvidenceTarget, String> {
    let (state, feature) = cursor_view(paths)
        .map_err(|e| format!("--record needs a readable cursor in a verify state: {e}"))?;
    match state.as_str() {
        "feature.verify" => {
            let Some(active) = feature else {
                return Err("--record needs a feature on the cursor in feature.verify".into());
            };
            if let Some(f) = feature_flag
                && f != active
            {
                return Err(format!(
                    "--record writes evidence for the active feature {active}, not {f}"
                ));
            }
            Ok(EvidenceTarget::Feature(active))
        }
        "quick.verify" => Ok(EvidenceTarget::Quick),
        other => Err(format!(
            "--record needs the cursor in feature.verify or quick.verify (current: {other})"
        )),
    }
}

/// What the reviewers said the change does, one line per worktree that said it.
/// `several` names the worktree even when only one of them said anything.
fn did(result: &Value, several: bool) -> String {
    let parts = read_parts(result);
    let line = |p: &Part| {
        if several || parts.len() > 1 {
            format!("did ({}): {}\n", shown_path(&p.worktree), p.summary.did)
        } else {
            format!("did: {}\n", p.summary.did)
        }
    };
    parts.iter().map(line).collect()
}

fn summary(e: &Executed, several: bool) -> String {
    let verdict = e
        .verdict
        .map_or_else(|| e.state.clone(), |v| v.as_str().to_string());
    let mut out = format!("review: {verdict}\n");
    let note = if e.existing {
        " (reused run for this candidate; no agent started; pass --continue to run a fresh review)"
    } else {
        ""
    };
    out.push_str(&format!("run: {}{note}\n", e.run_id));
    if let Some(reason) = &e.reason {
        out.push_str(&format!("reason: {reason}\n"));
    }
    if let Some(stages) = e.result["stages"].as_array() {
        let parts: Vec<String> = stages
            .iter()
            .map(|s| {
                let id = s["id"].as_str().unwrap_or("?");
                let outcome = s["outcome"].as_str().unwrap_or("?");
                match s["reason"].as_str() {
                    Some(r) => format!("{id} {outcome} ({r})"),
                    None => format!("{id} {outcome}"),
                }
            })
            .collect();
        out.push_str(&format!("stages: {}\n", parts.join(", ")));
    }
    if let Some(findings) = e.result["findings"].as_array() {
        let n = |v: &str| findings.iter().filter(|f| f["verdict"] == v).count();
        let rejected = e.result["rejected"].as_array().map_or(0, Vec::len);
        out.push_str(&format!(
            "findings: {} ({} confirmed, {} disputed, {rejected} rejected)\n",
            findings.len(),
            n("confirmed"),
            n("disputed"),
        ));
    }
    out.push_str(&did(&e.result, several));
    if let Some(report) = &e.report {
        out.push_str(&format!("report: {report}\n"));
    }
    out
}

fn json_out(e: &Executed) -> String {
    let mut v = e.result.clone();
    if let (Some(m), Some(r)) = (v.as_object_mut(), &e.report) {
        m.insert("report".into(), json!(r));
    }
    format!("{v}\n")
}

fn write_handoff(path: &Path, doc: &Value) {
    let mut text = doc.to_string();
    text.push('\n');
    let _ = write_atomic(path, text.as_bytes());
}

/// A refusal before any run exists. As the detached child it also goes to the
/// handoff file, so `start` relays the reason instead of "ended before creating a run".
fn refuse(handoff: Option<&Path>, message: &str) -> Outcome {
    if let Some(h) = handoff {
        write_handoff(h, &json!({"error": message, "exit": EXIT_USAGE}));
    }
    usage(message)
}

fn run_blocking(
    paths: &FlowPaths,
    cwd: &Path,
    env: &dyn Env,
    a: &Args,
    json: bool,
    cursor_feature: Option<String>,
) -> Outcome {
    let worktrees: Vec<PathBuf> = a
        .worktrees
        .iter()
        .map(|w| {
            let full = if w.is_absolute() {
                w.clone()
            } else {
                cwd.join(w)
            };
            std::fs::canonicalize(&full).unwrap_or(full)
        })
        .collect();
    let feature = a.feature.clone().or(cursor_feature);
    let record = if a.record {
        match record_target(paths, a.feature.as_deref()) {
            Ok(t) => Some(t),
            Err(m) => return refuse(a.handoff.as_deref(), &m),
        }
    } else {
        None
    };
    let cx = Context {
        paths,
        env,
        vars: process_vars(),
    };
    let announced = Cell::new(false);
    let handoff = a.handoff.clone();
    let on_run = |id: &str, existing: bool| {
        announced.set(true);
        if let Some(h) = &handoff {
            write_handoff(h, &json!({"run_id": id, "existing": existing}));
        }
    };
    let result = execute(
        &cx,
        &Options {
            host: a.host.as_deref(),
            base: a.base.as_deref(),
            worktrees: &worktrees,
            feature: feature.as_deref(),
            record: record.as_ref(),
            explicit: a.cont,
            diagram: a.diagram,
        },
        &on_run,
    );
    match result {
        Ok(done) => {
            if handoff.is_some() {
                return Outcome::new(done.exit, String::new(), String::new());
            }
            let out = if json {
                json_out(&done)
            } else {
                summary(&done, worktrees.len() > 1)
            };
            Outcome::new(done.exit, out, String::new())
        }
        Err(e) => {
            if let (Some(h), false) = (&handoff, announced.get()) {
                let code = run_error(&e).code;
                write_handoff(h, &json!({"error": e.message(), "exit": code}));
            }
            run_error(&e)
        }
    }
}

fn start(paths: &FlowPaths, cwd: &Path, a: &Args) -> Outcome {
    let reviews = paths.reviews_dir();
    if let Err(e) = std::fs::create_dir_all(&reviews) {
        return stderr_error(
            EXIT_INCOMPLETE,
            &format!("ERROR: {}: {e}", reviews.display()),
        );
    }
    if let Err(e) = crate::runtime::confined(paths, &reviews) {
        return stderr_error(EXIT_INCOMPLETE, &format!("ERROR: {e}"));
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let handoff = reviews.join(format!("handoff-{}-{nanos}.json", std::process::id()));
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return stderr_error(EXIT_INCOMPLETE, &format!("ERROR: current executable: {e}")),
    };
    let mut argv: Vec<OsString> = vec!["--root".into(), paths.root().into(), "review".into()];
    for (flag, v) in [
        ("--host", a.host.as_ref()),
        ("--base", a.base.as_ref()),
        ("--feature", a.feature.as_ref()),
    ] {
        if let Some(v) = v {
            argv.push(flag.into());
            argv.push(v.into());
        }
    }
    for w in &a.worktrees {
        argv.push("--worktree".into());
        argv.push(w.into());
    }
    if a.record {
        argv.push("--record".into());
    }
    if a.cont {
        argv.push("--continue".into());
    }
    if a.diagram {
        argv.push("--diagram".into());
    }
    argv.push("--internal-handoff".into());
    argv.push(handoff.clone().into());
    let mut command = Command::new(exe);
    // The child is the same binary. `current_exe` resolves an installed `vibe-flow` link to
    // `vibe`, which picks its tool from argv[0].
    std::os::unix::process::CommandExt::arg0(&mut command, "vibe-flow");
    command.args(&argv).current_dir(cwd);
    await_handoff(command, &handoff)
}

/// The last bytes of what the child wrote to stderr, for a child that died without a handoff.
fn stderr_tail(path: &Path) -> String {
    const MAX: usize = 4096;
    let bytes = std::fs::read(path).unwrap_or_default();
    let tail = bytes
        .get(bytes.len().saturating_sub(MAX)..)
        .unwrap_or_default();
    String::from_utf8_lossy(tail).trim().to_string()
}

/// Starts `command` in its own process group and waits until it writes `handoff`. Its stderr
/// goes to a file beside the handoff: a pipe would break once this process exits.
fn await_handoff(mut command: Command, handoff: &Path) -> Outcome {
    let errors = handoff.with_extension("stderr");
    let sink = match std::fs::File::create(&errors) {
        Ok(f) => f,
        Err(e) => {
            return stderr_error(
                EXIT_INCOMPLETE,
                &format!("ERROR: {}: {e}", errors.display()),
            );
        }
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(sink);
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let out = wait_for_handoff(&mut command, handoff, &errors);
    // A child that is still running keeps writing to the unlinked file.
    let _ = std::fs::remove_file(&errors);
    out
}

fn wait_for_handoff(command: &mut Command, handoff: &Path, errors: &Path) -> Outcome {
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            return stderr_error(
                EXIT_INCOMPLETE,
                &format!("ERROR: cannot start the review: {e}"),
            );
        }
    };
    let began = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(handoff) {
            let _ = std::fs::remove_file(handoff);
            let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                return stderr_error(EXIT_INCOMPLETE, "ERROR: the review handoff was unreadable");
            };
            if let Some(id) = doc["run_id"].as_str() {
                return Outcome::new(0, format!("{}\n", json!({"run_id": id})), String::new());
            }
            let code = doc["exit"]
                .as_u64()
                .and_then(|c| u8::try_from(c).ok())
                .unwrap_or(EXIT_INCOMPLETE);
            let message = doc["error"].as_str().unwrap_or("the review did not start");
            return Outcome::new(
                code,
                String::new(),
                format!("vibe-flow review: {message}\n"),
            );
        }
        if let Ok(Some(status)) = child.try_wait() {
            // The child may have written its handoff just before exiting.
            if !handoff.exists() {
                let said = stderr_tail(errors);
                let detail = if said.is_empty() {
                    String::new()
                } else {
                    format!("\n{said}")
                };
                return stderr_error(
                    EXIT_INCOMPLETE,
                    &format!(
                        "ERROR: the review process ended ({status}) before creating a run{detail}"
                    ),
                );
            }
            continue;
        }
        if began.elapsed() >= START_WAIT {
            return stderr_error(
                EXIT_INCOMPLETE,
                "ERROR: the review did not create a run within 120s",
            );
        }
        std::thread::sleep(START_POLL);
    }
}

fn fetch(paths: &FlowPaths, a: &Args) -> Outcome {
    let Some(id) = a.run_id.as_deref() else {
        return usage("fetch needs a run id");
    };
    let wait = Duration::from_secs(a.wait.unwrap_or(0));
    match Store::new(paths).fetch(id, wait) {
        Ok(status) => {
            let text = serde_json::to_string_pretty(&status).unwrap_or_default();
            Outcome::new(0, format!("{text}\n"), String::new())
        }
        Err(e) => usage(&format!("no such run: {e}")),
    }
}

/// `review pr-section`: what may go on the pull request, or why nothing may.
/// The reason comes without the usage text, which would bury it.
fn pr_section(paths: &FlowPaths, cwd: &Path, a: &Args) -> Outcome {
    let (Some(id), Some(head)) = (a.run_id.as_deref(), a.head.as_deref()) else {
        return usage("pr-section needs a run id and --head <commit>");
    };
    let body = a.body.as_ref().map(|file| {
        let file = cwd.join(file);
        std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))
    });
    let body = match body.transpose() {
        Ok(body) => body,
        Err(e) => return stderr_error(EXIT_USAGE, &e),
    };
    let label = a.worktrees.first().map(|w| w.to_string_lossy());
    match pr::render(paths, id, head, label.as_deref(), body.as_deref()) {
        Ok(out) => Outcome::new(0, out, String::new()),
        Err(Refusal::Refused(why)) => stderr_error(EXIT_USAGE, &why),
        Err(Refusal::Broken(why)) => stderr_error(EXIT_INCOMPLETE, &format!("ERROR: {why}")),
    }
}

/// `review dismiss`: record finding ids as dismissed for a feature. Every
/// positional is a finding id; the feature is `--feature`, else the cursor's.
/// A positional is never read as the feature, so ids cannot be misfiled.
fn dismiss(paths: &FlowPaths, a: &Args, json: bool, cursor_feature: Option<String>) -> Outcome {
    let words = a.positional.as_slice();
    let feature = match (&a.feature, cursor_feature) {
        (Some(f), _) => f.clone(),
        (None, Some(f)) => f,
        (None, None) => {
            return usage("dismiss needs a feature: pass --feature or have one on the cursor");
        }
    };
    if !id_ok(&feature) || feature.starts_with('-') {
        return usage(&format!("{feature:?} is not a usable feature name"));
    }
    if let Some(bad) = words.iter().find(|w| !id_ok(w)) {
        return usage(&format!("{bad:?} is not a finding id"));
    }
    let store = Store::new(paths);
    let mut ids: Vec<&str> = Vec::new();
    for w in words {
        if !ids.contains(&w.as_str()) {
            ids.push(w);
        }
    }
    for id in &ids {
        if let Err(e) = store.dismiss(&feature, id) {
            return stderr_error(EXIT_INCOMPLETE, &format!("ERROR: {e}"));
        }
    }
    let text = if json {
        format!("{}\n", json!({"feature": feature, "dismissed": ids}))
    } else {
        format!("dismissed for {feature}: {}\n", ids.join(", "))
    };
    Outcome::new(0, text, String::new())
}

/// Run `vibe-flow review` for the arguments that followed the word `review`.
pub fn run(cwd: &Path, globals: &Globals, raw: &[OsString], env: &dyn Env) -> Outcome {
    let args = match parse(raw) {
        Ok(Parsed::Help) => return Outcome::new(0, USAGE.to_string(), String::new()),
        Ok(Parsed::Args(a)) => a,
        Err(m) => return usage(&m),
    };
    let root = args.root.as_deref().or(globals.root.as_deref());
    let vibe_dir = args.vibe_dir.as_deref().or(globals.vibe_dir.as_deref());
    let paths = FlowPaths::resolve(root, vibe_dir, cwd, env);
    let json = args.json || globals.json;
    match args.sub {
        Sub::Fetch => fetch(&paths, &args),
        Sub::PrSection => pr_section(&paths, cwd, &args),
        Sub::Start => start(&paths, cwd, &args),
        Sub::Dismiss => {
            let cursor_feature = cursor_view(&paths).ok().and_then(|(_, f)| f);
            dismiss(&paths, &args, json, cursor_feature)
        }
        Sub::Run => {
            let cursor_feature = cursor_view(&paths).ok().and_then(|(_, f)| f);
            run_blocking(&paths, cwd, env, &args, json, cursor_feature)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_child_that_dies_before_its_run_shows_what_it_said() {
        let dir = vibe_core::testscratch::scratch("vibe-flow", "review-child-stderr");
        let mut command = Command::new("sh");
        command.args(["-c", "echo boom-from-child >&2; exit 2"]);
        let out = await_handoff(command, &dir.join("handoff-1.json"));
        assert!(
            out.stderr.contains("before creating a run"),
            "{}",
            out.stderr
        );
        assert!(out.stderr.contains("boom-from-child"), "{}", out.stderr);
        assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 0, "no file left");
    }
}
