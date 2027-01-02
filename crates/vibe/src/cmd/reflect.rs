//! `vibe reflect`: finds the sessions of a piece of work, checks them and saves the report.
//! It writes under the state directory only, never in a repository.
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;
use vibe_core::dirs::{Env, Kind};
use vibe_core::exit;
use vibe_flow::paths::{FlowPaths, Process};

use crate::reflect::checks::{self, Opened, Span};
use crate::reflect::report::{self, Report};
use crate::reflect::transcript::{self, Session, ToolOutcome};

/// The longest encoded folder name Claude Code writes in full.
const PROJECT_NAME: usize = 200;

pub enum Request {
    /// The latest piece of work in this repository's ledger.
    Latest {
        json: bool,
    },
    /// The whole of the session this command runs in.
    Current {
        json: bool,
    },
    Transcript {
        file: PathBuf,
        json: bool,
    },
    Recent {
        count: usize,
        json: bool,
    },
    Answer {
        report: PathBuf,
        file: PathBuf,
        self_graded: bool,
    },
}

enum Failure {
    Usage(String),
    Failed(String),
}

/// Runs `vibe reflect`. The outcomes of the checks never change the exit code.
pub fn reflect(request: Request, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (code, message) = match run(request, env, out) {
        Ok(()) => return 0,
        Err(Failure::Usage(message)) => (exit::USAGE, message),
        Err(Failure::Failed(message)) => (exit::FINDINGS, message),
    };
    let _ = writeln!(err, "vibe reflect: {message}");
    code
}

fn run(request: Request, env: &Env, out: &mut dyn Write) -> Result<(), Failure> {
    match request {
        Request::Answer {
            report,
            file,
            self_graded,
        } => answer(&report, &file, self_graded, out),
        Request::Transcript { file, json } => {
            if !file.is_file() {
                return Err(Failure::Usage(format!("{}: not a file", file.display())));
            }
            let session = transcript::read_file(&file);
            let repo = session.cwd.as_deref().and_then(repository);
            let adopted = repo.as_deref().and_then(adopted);
            let (value, text) = check(env, &[session], &Span::default(), adopted)?;
            print(out, json, &value, &text)
        }
        Request::Latest { json } => {
            let root = root()?;
            let (sessions, span) = latest(env, &root)?;
            let (value, text) = check(env, &sessions, &span, adopted(&root))?;
            print(out, json, &value, &text)
        }
        Request::Current { json } => {
            let session = match current_id(env) {
                Some(id) => transcript::read(&config_dir(env)?, &id),
                None => unknown("the current session is not known"),
            };
            let adopted = adopted(&root()?);
            let (value, text) = check(env, &[session], &Span::default(), adopted)?;
            print(out, json, &value, &text)
        }
        Request::Recent { count, json } => {
            let root = root()?;
            let adopted = adopted(&root);
            let mut reports = Vec::new();
            let mut texts = String::new();
            for session in recent(&config_dir(env)?, &root, count) {
                let (value, text) = check(env, &[session], &Span::default(), adopted)?;
                reports.push(value);
                texts += &text;
            }
            if reports.is_empty() {
                texts = "reflect: no session of this repository was found\n".to_owned();
            }
            print(out, json, &Value::Array(reports), &texts)
        }
    }
}

fn print(out: &mut dyn Write, json: bool, value: &Value, text: &str) -> Result<(), Failure> {
    let written = if json {
        writeln!(out, "{value:#}")
    } else {
        write!(out, "{text}")
    };
    written.map_err(|e| Failure::Failed(e.to_string()))
}

/// Checks `sessions` and saves the report: its JSON with the path, and its screen text.
fn check(
    env: &Env,
    sessions: &[Session],
    span: &Span,
    adopted: Option<bool>,
) -> Result<(Value, String), Failure> {
    let checks = checks::all().map_err(Failure::Failed)?;
    let report = Report::new(checks, sessions, span, adopted);
    let mut value = report.json();
    let dir = env
        .app_dir("VIBE_STATE", Kind::State, "vibe")
        .map_err(|e| Failure::Failed(e.to_string()))?
        .join("reflect");
    let stamp = vibe_flow::cursor::utc_seconds(SystemTime::now()).replace(['-', ':'], "");
    let path = report::save(&dir, &stamp, &value)
        .map_err(|e| Failure::Failed(format!("cannot save the report: {e}")))?;
    let text = report.text(&path);
    value["report"] = Value::String(path.display().to_string());
    Ok((value, text))
}

fn answer(path: &Path, file: &Path, self_graded: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let read = |path: &Path| -> Result<Value, Failure> {
        let text = fs::read_to_string(path)
            .map_err(|e| Failure::Usage(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&text)
            .map_err(|e| Failure::Usage(format!("{}: not JSON: {e}", path.display())))
    };
    let mut saved = read(path)?;
    report::answer(&mut saved, &read(file)?, self_graded).map_err(Failure::Usage)?;
    vibe_core::fs::write_atomic(path, format!("{saved:#}\n").as_bytes())
        .map_err(|e| Failure::Failed(format!("cannot save the report: {e}")))?;
    let mut text = String::new();
    for check in saved["checks"].as_array().into_iter().flatten() {
        let field = |key: &str| check[key].as_str().unwrap_or("");
        text += &format!(
            "{} {}: {}\n",
            field("outcome"),
            field("id"),
            field("reason")
        );
    }
    write!(out, "{text}").map_err(|e| Failure::Failed(e.to_string()))
}

fn config_dir(env: &Env) -> Result<PathBuf, Failure> {
    match env.var("CLAUDE_CONFIG_DIR") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => env
            .home()
            .map(|home| home.join(".claude"))
            .map_err(|e| Failure::Failed(e.to_string())),
    }
}

fn root() -> Result<PathBuf, Failure> {
    let cwd =
        std::env::current_dir().map_err(|e| Failure::Failed(format!("current directory: {e}")))?;
    Ok(FlowPaths::resolve(None, None, &cwd, &Process)
        .root()
        .to_path_buf())
}

/// The repository `dir` is in.
fn repository(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(".vibe").exists() || d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// Whether `root` is a vibe repository; `None` when that cannot be told.
fn adopted(root: &Path) -> Option<bool> {
    if !root.is_dir() {
        return None;
    }
    if root.join(".vibe").is_dir() {
        return Some(true);
    }
    match fs::read_to_string(root.join("AGENTS.md")) {
        Ok(text) => Some(text.contains(crate::repoinit::START)),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

struct Work {
    span: Span,
    sessions: Vec<String>,
    opening: Option<Opening>,
}

/// The move that left `idle`, as the ledger tells it.
struct Opening {
    session: String,
    state: String,
    /// The last return to `idle` before it.
    after: Option<String>,
}

/// The ledger's lines, the rotated file first. A line that is not JSON stays, as `null`, so
/// that its place is known.
fn ledger_lines(ledger: &Path) -> Result<Vec<Value>, String> {
    let mut lines = Vec::new();
    for path in [
        vibe_flow::ledger::rotated_path(ledger),
        ledger.to_path_buf(),
    ] {
        match fs::metadata(&path) {
            Ok(meta) if !meta.is_file() => return Err("the ledger is not a file".to_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            _ => {}
        }
        let bytes =
            fs::read(&path).map_err(|e| format!("the ledger cannot be read: {}", e.kind()))?;
        lines.extend(
            String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| serde_json::from_str(line).unwrap_or(Value::Null)),
        );
    }
    Ok(lines)
}

/// The latest piece of work: from the line that leaves `idle` to the line that returns there.
fn work(lines: &[Value]) -> Option<Work> {
    let to_idle = |line: &Value| line["to"] == "idle";
    let leaves = |line: &Value| line["from"] == "idle" && line["to"].is_string() && !to_idle(line);
    let start = lines.iter().rposition(leaves);
    let first = start.unwrap_or(0);
    let end = lines
        .iter()
        .enumerate()
        .skip(first)
        .find(|(_, line)| to_idle(line) && line["from"] != "idle")
        .map(|(n, _)| n);
    // Without its first line the work is only known if it has returned.
    if start.is_none() && end.is_none() {
        return None;
    }
    let lines_of_work = &lines[first..=end.unwrap_or(lines.len() - 1)];
    let ts = |n: usize| lines[n]["ts"].as_str().map(str::to_owned);
    let mut sessions: Vec<String> = Vec::new();
    for id in lines_of_work.iter().filter_map(|l| l["session"].as_str()) {
        if transcript::safe_id(id) && !sessions.iter().any(|s| s == id) {
            sessions.push(id.to_owned());
        }
    }
    let opening = start.and_then(|n| {
        Some(Opening {
            session: lines[n]["session"].as_str()?.to_owned(),
            state: lines[n]["to"].as_str()?.to_owned(),
            after: lines[..n]
                .iter()
                .rfind(|line| to_idle(line))
                .and_then(|line| line["ts"].as_str())
                .map(str::to_owned),
        })
    });
    Some(Work {
        span: Span {
            from: start.and_then(ts),
            to: end.and_then(ts),
            opening: opening.as_ref().map(|o| Opened {
                session: o.session.clone(),
                after: o.after.clone(),
            }),
        },
        opening,
        sessions,
    })
}

fn within(session: &Session, span: &Span) -> bool {
    session.events.iter().any(|e| span.holds(&e.at))
}

fn unknown(why: &str) -> Session {
    Session {
        id: String::new(),
        host_version: None,
        cwd: None,
        events: Vec::new(),
        unclear: Some(why.to_owned()),
    }
}

/// A timestamp cut to whole seconds, as the ledger writes it.
fn second(at: &str) -> String {
    checks::time(at).chars().take(19).collect()
}

/// The time of the call that left `idle`. The ledger is stamped when the move is made, which can
/// be seconds after the transcript stamped the call.
fn opening_call<'a>(session: &'a mut Session, opening: &Opening, stamp: &str) -> Option<&'a str> {
    let after = opening.after.as_deref().map(second);
    let event = session
        .events
        .iter_mut()
        .filter(|e| {
            let at = second(&e.at);
            at <= second(stamp)
                && after.as_ref().is_none_or(|after| at >= *after)
                && checks::sets_state(e, &opening.state)
        })
        .max_by_key(|e| checks::time(&e.at))?;
    // The ledger itself observed the opening even if the host omitted the call's result.
    if let Some(call) = &mut event.call {
        call.outcome = ToolOutcome::Succeeded;
        call.completed_at = None;
    }
    Some(&event.at)
}

/// The time of the call that is returning the flow to `idle`, when it is the last thing any
/// transcript holds and the current session made it. A reflect that it starts sees no more than
/// that, while the ledger, cut to seconds, is stamped when the move is made.
fn running_wrap_up(env: &Env, sessions: &[Session], span: &Span) -> Option<String> {
    let current = env.var("CLAUDE_CODE_SESSION_ID")?;
    let (session, last) = sessions
        .iter()
        .flat_map(|s| s.events.iter().map(move |e| (s, e)))
        .max_by_key(|(_, e)| checks::time(&e.at))?;
    let at = checks::time(&last.at);
    let during = span.from.as_deref().is_none_or(|f| at >= checks::time(f))
        && span
            .to
            .as_deref()
            .is_some_and(|to| second(&last.at) <= second(to));
    (session.id == current && during && checks::wraps_up(last)).then(|| last.at.clone())
}

fn current_id(env: &Env) -> Option<String> {
    env.var("CLAUDE_CODE_SESSION_ID")
        .filter(|id| transcript::safe_id(id))
        .map(str::to_owned)
}

/// Whether a line that cannot be read may belong to the latest work: it is not before it.
fn lost_line(lines: &[Value]) -> bool {
    let start = lines
        .iter()
        .rposition(|l| l["from"] == "idle" && l["to"].is_string() && l["to"] != "idle");
    lines[start.unwrap_or(0)..].iter().any(Value::is_null)
}

/// The sessions and the time span of the latest work in the ledger of `root`.
fn latest(env: &Env, root: &Path) -> Result<(Vec<Session>, Span), Failure> {
    let ledger = FlowPaths::resolve(Some(root), None, root, &Process).ledger_path();
    let (work, problem) = match ledger_lines(&ledger) {
        Ok(lines) => {
            let lost = lost_line(&lines).then(|| {
                "a line of the ledger cannot be read, so the work may be incomplete".to_owned()
            });
            (work(&lines), lost)
        }
        Err(problem) => (None, Some(problem)),
    };
    let Work {
        mut span,
        sessions: mut ids,
        opening,
    } = work.unwrap_or(Work {
        span: Span::default(),
        sessions: Vec::new(),
        opening: None,
    });
    let from_ledger = !ids.is_empty();
    if !from_ledger && let Some(id) = current_id(env) {
        ids.push(id);
    }
    let config = config_dir(env)?;
    let mut sessions: Vec<Session> = ids.iter().map(|id| transcript::read(&config, id)).collect();
    if let (Some(opening), Some(stamp)) = (&opening, span.from.as_deref())
        && let Some(session) = sessions.iter_mut().find(|s| s.id == opening.session)
        && let Some(at) = opening_call(session, opening, stamp)
    {
        span.from = Some(at.to_owned());
    }
    if let Some(at) = running_wrap_up(env, &sessions, &span) {
        span.to = Some(at);
    }
    // The current session may have had nothing to do with the work in the ledger. One that only
    // ends before that work may be cut short: the span stays, so nothing missing can fail.
    let cut_short = span.to.as_deref().is_some_and(|to| {
        sessions
            .iter()
            .flat_map(|s| &s.events)
            .all(|e| checks::time(&e.at) < checks::time(to))
    });
    if !from_ledger && !cut_short && sessions.iter().all(|s| !within(s, &span)) {
        span = Span::default();
    }
    if let Some(problem) = problem {
        sessions.push(unknown(&problem));
    }
    if sessions.is_empty() {
        sessions.push(unknown("no session is known for the work"));
    }
    Ok((sessions, span))
}

/// The `count` sessions last written whose working directory is in `root`, newest first.
fn recent(config: &Path, root: &Path, count: usize) -> Vec<Session> {
    let real = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let names: Vec<String> = [root, real.as_path()]
        .iter()
        .map(|path| {
            path.to_string_lossy()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .take(PROJECT_NAME)
                .collect()
        })
        .collect();
    let entries = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten();
    let mut files: Vec<(SystemTime, PathBuf, bool)> = Vec::new();
    for project in entries(&config.join("projects")) {
        let name = project.file_name().to_string_lossy().into_owned();
        // A folder of a subdirectory starts with the name of the repository; so can another one.
        if !names.iter().any(|n| name.starts_with(n.as_str())) {
            continue;
        }
        let exact = names.contains(&name);
        for entry in entries(&project.path()) {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "jsonl")
                && let Ok(meta) = entry.metadata()
                && meta.is_file()
                && let Ok(modified) = meta.modified()
            {
                files.push((modified, path, exact));
            }
        }
    }
    files.sort_by(|a, b| b.cmp(a));
    files
        .into_iter()
        .filter_map(|(_, path, exact)| {
            let session = transcript::read_file(&path);
            let here = match &session.cwd {
                Some(cwd) => cwd.starts_with(root) || cwd.starts_with(&real),
                None => exact,
            };
            here.then_some(session)
        })
        .take(count)
        .collect()
}
