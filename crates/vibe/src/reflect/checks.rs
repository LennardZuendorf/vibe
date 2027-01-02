//! The check rows that ship as `checks.md` beside each skill, and the answers to them.

use crate::reflect::transcript::{Event, Session, ToolOutcome, What};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vibe_core::shell;

const EDIT_UNKNOWN: &str = "what was edited is not certain";

/// Who answers a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Code,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub id: String,
    pub text: String,
    pub when: String,
    pub by: By,
}

/// The skills that carry a `checks.md`. A row's ID starts with its skill's name.
const FILES: &[&str] = &["strategy", "quick", "config", "flow", "vibe"];

/// Every row of every embedded check file.
pub fn all() -> Result<Vec<Check>, String> {
    let mut checks = Vec::new();
    for skill in FILES {
        checks.extend(load(skill)?);
    }
    Ok(checks)
}

fn load(skill: &str) -> Result<Vec<Check>, String> {
    let path = format!("{skill}/checks.md");
    let bytes = crate::payload::skill_asset(&path)
        .ok_or_else(|| format!("embedded skill file {path} is missing"))?;
    let text = std::str::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?;
    parse(text).map_err(|e| format!("{path}: {e}"))
}

fn parse(text: &str) -> Result<Vec<Check>, String> {
    let mut rows = text.lines().filter(|line| line.starts_with('|'));
    if rows.next() != Some("| ID | Check | Applies when | By |") {
        return Err("no `| ID | Check | Applies when | By |` table".to_string());
    }
    if !rows.next().is_some_and(|line| line.starts_with("|---")) {
        return Err("no `|---` line under the table header".to_string());
    }
    rows.map(row).collect()
}

fn row(line: &str) -> Result<Check, String> {
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    let [id, text, when, by] = cells[..] else {
        return Err(format!("a row needs four cells: {line}"));
    };
    let by = match by {
        "code" => By::Code,
        "model" => By::Model,
        other => return Err(format!("{id}: `By` is `code` or `model`, not `{other}`")),
    };
    Ok(Check {
        id: id.trim_matches('`').to_string(),
        text: text.to_string(),
        when: when.to_string(),
        by,
    })
}

/// The outcome of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Unclear,
}

/// What reflect says about one row that applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub id: String,
    pub outcome: Outcome,
    pub by: By,
    pub reason: String,
    /// The transcript lines the outcome rests on.
    pub lines: Vec<(PathBuf, usize)>,
}

/// The time the work took, as transcript timestamps. An open end is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Span {
    pub from: Option<String>,
    pub to: Option<String>,
    /// How the ledger says the work was opened.
    pub opening: Option<Opened>,
}

/// The session that left `idle`, and the last return to `idle` before that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub session: String,
    pub after: Option<String>,
}

impl Span {
    /// Whether the timestamp `at` is inside, both ends included.
    pub(crate) fn holds(&self, at: &str) -> bool {
        let at = time(at);
        self.from.as_deref().is_none_or(|from| at >= time(from))
            && self.to.as_deref().is_none_or(|to| at <= time(to))
    }
}

/// Answers every row that applies to the work, and counts the rows left out.
pub fn run(
    checks: &[Check],
    sessions: &[Session],
    span: &Span,
    vibe_repo: Option<bool>,
) -> (Vec<Answer>, usize) {
    let work = Work::new(sessions, span, vibe_repo);
    let mut answers = Vec::new();
    let mut omitted = 0;
    for check in checks {
        let verdict = if work.whole.is_empty() {
            let why = work.incomplete.as_deref();
            Some(Verdict::unclear(why.unwrap_or("no events were read")))
        } else {
            match check.by {
                By::Code => match CODE.iter().find(|(id, _)| *id == check.id) {
                    Some((_, rule)) => rule(&work),
                    None => Some(Verdict::unclear("no code answers this check")),
                },
                By::Model => MODEL
                    .iter()
                    .find(|(id, _)| *id == check.id)
                    .is_none_or(|(_, applies)| applies(&work))
                    .then(|| Verdict::unclear("not answered")),
            }
        };
        match verdict {
            Some(verdict) => answers.push(Answer {
                id: check.id.clone(),
                outcome: verdict.outcome,
                by: check.by,
                reason: verdict.reason,
                lines: verdict.lines,
            }),
            None => omitted += 1,
        }
    }
    (answers, omitted)
}

struct Verdict {
    outcome: Outcome,
    reason: String,
    lines: Vec<(PathBuf, usize)>,
}

impl Verdict {
    fn new(outcome: Outcome, reason: impl Into<String>, item: Option<&Item>) -> Self {
        Self {
            outcome,
            reason: reason.into(),
            lines: item
                .map(|i| (i.event.file.clone(), i.event.line))
                .into_iter()
                .collect(),
        }
    }

    fn unclear(reason: &str) -> Self {
        Self::new(Outcome::Unclear, reason, None)
    }
}

/// A file change seen in a tool call. `path` is `None` when the call does not say where it is.
struct Edit {
    path: Option<String>,
    /// The target as the call spells it, after the directory a `cd` moved to.
    raw: String,
    /// The call names the target; it is not a guess from the text of a script.
    named: bool,
}

impl Edit {
    fn certain(&self) -> bool {
        self.named && self.path.is_some()
    }
}

/// One event, with the shell commands it ran and the files it changed.
struct Item<'a> {
    session: usize,
    event: &'a Event,
    outcome: ToolOutcome,
    commands: Vec<Vec<String>>,
    edits: Vec<Edit>,
    /// Where a directory or a file mode changed; `None` when that is not known.
    touched: Vec<Option<String>>,
}

impl<'a> Item<'a> {
    fn new(session: usize, event: &'a Event) -> Self {
        let mut commands = Vec::new();
        let mut edits = Vec::new();
        let mut touched = Vec::new();
        let cwd = event.cwd.as_deref().and_then(Path::to_str);
        let keep = |path: &Option<String>| !path.as_deref().is_some_and(|p| scratch(p, cwd));
        if let What::Tool { name, input } = &event.what {
            let text = |key| input.get(key).and_then(Value::as_str);
            match name.as_str() {
                "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                    let raw = text("file_path").or_else(|| text("notebook_path"));
                    let raw = raw.unwrap_or_default().to_string();
                    let path = Some(raw.as_str()).filter(|r| !r.is_empty());
                    edits.push(Edit {
                        path: path.and_then(|p| resolve(p, cwd)),
                        raw,
                        named: true,
                    });
                }
                "Bash" => {
                    let command = text("command").unwrap_or_default();
                    commands = shell::simple_commands(command);
                    // Which `cd` a write follows is known only when there is none, or one that
                    // starts the command. Else no relative target has a known place.
                    let cds = commands.iter().filter(|c| c[0] == "cd").count();
                    let leads = cds == 1
                        && commands[0][0] == "cd"
                        && !command.trim_start().starts_with('(');
                    let dir = leads.then(|| commands[0].get(1)).flatten();
                    let dir = dir.map(String::as_str);
                    // A `cd` with no directory goes home, which the transcript does not name.
                    let base = match cds {
                        0 => cwd.map(str::to_string),
                        _ => dir.and_then(|d| shell_path(d, None)),
                    };
                    let base = base.as_deref();
                    for (target, named) in write_targets(command, &commands) {
                        if !is_file_name(&target) {
                            continue;
                        }
                        let path = shell_path(&target, base);
                        let raw = match dir {
                            Some(dir) if !rooted(&target) && !target.starts_with('$') => {
                                format!("{dir}/{target}")
                            }
                            _ => target,
                        };
                        edits.push(Edit { path, raw, named });
                    }
                    for operand in commands.iter().flat_map(|c| touched_operands(c)) {
                        let path = shell_path(operand, base);
                        if keep(&path) {
                            touched.push(path);
                        }
                    }
                    // What `patch` writes is in the patch, not on the command line.
                    if commands.iter().any(|c| c[0] == "patch") {
                        touched.push(None);
                    }
                }
                _ => {}
            }
        }
        edits.retain(|e: &Edit| keep(&e.path));
        Self {
            session,
            event,
            outcome: event.outcome(),
            commands,
            edits,
            touched,
        }
    }

    fn main(&self) -> bool {
        self.event.agent.is_none()
    }

    /// Whether this loads vibe's skill `name`.
    fn loads(&self, name: &str) -> bool {
        self.skill_in("vibe:", name)
    }

    fn uses_superpower(&self, name: &str) -> bool {
        self.skill_in("superpowers:", name)
    }

    /// Whether this loads the skill `name`, with or without its plugin's `prefix`.
    fn skill_in(&self, prefix: &str, name: &str) -> bool {
        self.outcome == ToolOutcome::Succeeded && self.names_skill(prefix, name)
    }

    fn names_skill(&self, prefix: &str, name: &str) -> bool {
        matches!(&self.event.what, What::Skill(s) if s.strip_prefix(prefix).unwrap_or(s) == name)
    }

    /// The states this sets with `vibe flow state set`.
    fn states(&self) -> impl Iterator<Item = &str> {
        let ledger_state = self
            .event
            .call
            .as_ref()
            .and_then(|call| call.ledger_state.as_deref());
        self.attempted_states().filter(move |state| {
            self.outcome == ToolOutcome::Succeeded || ledger_state == Some(*state)
        })
    }

    fn attempted_states(&self) -> impl Iterator<Item = &str> {
        self.commands
            .iter()
            .filter_map(|command| state_set(command))
    }

    fn prerequisite_outcome(&self) -> ToolOutcome {
        // A successful shell call containing several commands can mask a failed prerequisite.
        if self.outcome == ToolOutcome::Succeeded
            && self.event.call.is_some()
            && self.commands.len() > 1
        {
            return ToolOutcome::Unverified;
        }
        self.outcome
    }

    fn sets(&self, family: &str) -> bool {
        self.states().any(|state| state.starts_with(family))
    }

    fn tool(&self) -> Option<(&str, &Value)> {
        match &self.event.what {
            What::Tool { name, input } => Some((name, input)),
            _ => None,
        }
    }

    fn starts_subagent(&self) -> bool {
        matches!(self.tool(), Some(("Agent" | "Task" | "Workflow", _)))
    }

    /// Whether this changes something: `Some(false)` when it may, but the target is not certain.
    fn change(&self) -> Option<bool> {
        if self.outcome == ToolOutcome::Failed && self.commands.len() <= 1 {
            return None;
        }
        let command_change = self.commands.iter().any(|c| changes(c));
        if self.edits.iter().any(Edit::certain) || command_change {
            if self.outcome != ToolOutcome::Succeeded {
                return Some(false);
            }
            return Some(true);
        }
        let guessed = (!self.edits.is_empty()).then_some(false);
        let touched = (!self.touched.is_empty()).then(|| self.touched.iter().any(Option::is_some));
        touched.max(guessed)
    }
}

/// Whether this is a call that returns the flow to `idle`.
pub(crate) fn wraps_up(event: &Event) -> bool {
    if event.outcome() == ToolOutcome::Failed {
        return false;
    }
    let What::Tool { name, input } = &event.what else {
        return false;
    };
    let command = input["command"].as_str().filter(|_| name == "Bash");
    command.is_some_and(|command| {
        shell::simple_commands(command).iter().any(|c| {
            state_set(c) == Some("idle")
                || vibe_args(c).is_some_and(|args| {
                    args.starts_with(&["flow", "compound"]) && !args.contains(&"--dry-run")
                })
        })
    })
}

/// Whether this is a call that sets `state`.
pub(crate) fn sets_state(event: &Event, state: &str) -> bool {
    if event.outcome() == ToolOutcome::Failed {
        return false;
    }
    let What::Tool { name, input } = &event.what else {
        return false;
    };
    let command = input["command"].as_str().filter(|_| name == "Bash");
    command.is_some_and(|command| {
        shell::simple_commands(command)
            .iter()
            .any(|c| state_set(c) == Some(state))
    })
}

fn state_set(command: &[String]) -> Option<&str> {
    match vibe_args(command)?[..] {
        ["flow", "state", "set", ref rest @ ..] => {
            rest.iter().find(|a| !a.starts_with('-')).copied()
        }
        _ => None,
    }
}

/// The arguments of a `vibe` or `vibe-flow` command, without the flags that name a checkout.
fn vibe_args(command: &[String]) -> Option<Vec<&str>> {
    let (name, rest) = command.split_first()?;
    let mut args = match name.as_str() {
        "vibe" => Vec::new(),
        "vibe-flow" => vec!["flow"],
        _ => return None,
    };
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--root" | "--checkout" => {
                rest.next();
            }
            a if a.starts_with("--root=") || a.starts_with("--checkout=") => {}
            // A help call runs nothing.
            "--help" | "-h" => return None,
            a => args.push(a),
        }
    }
    Some(args)
}

pub(crate) fn runs_spec_review(command: &str) -> bool {
    shell::simple_commands(command)
        .iter()
        .any(|command| vibe_args(command).is_some_and(|args| args.starts_with(&["spec", "review"])))
}

fn changes(command: &[String]) -> bool {
    if let Some(args) = vibe_args(command) {
        return match args[..] {
            ["config", "sync", ..] | ["flow", "compound", ..] | ["install" | "uninstall", ..] => {
                !args.contains(&"--dry-run")
            }
            _ => state_set(command).is_some(),
        };
    }
    let mut args = command.iter().skip(1).map(String::as_str);
    match command[0].as_str() {
        "git" => {
            let verb = loop {
                match args.next() {
                    Some("-C" | "-c") => {
                        args.next();
                    }
                    Some(a) if a.starts_with('-') => {}
                    verb => break verb,
                }
            };
            match verb {
                Some("stash") => !matches!(args.next(), Some("list" | "show")),
                Some(verb) => [
                    "add",
                    "am",
                    "apply",
                    "checkout",
                    "cherry-pick",
                    "clean",
                    "commit",
                    "merge",
                    "mv",
                    "pull",
                    "push",
                    "rebase",
                    "reset",
                    "restore",
                    "revert",
                    "rm",
                    "switch",
                ]
                .contains(&verb),
                None => false,
            }
        }
        _ => false,
    }
}

/// The shell's write targets, less what `commands` show is no file, and with each `git -C` path
/// spelled from its directory.
fn write_targets(command: &str, commands: &[Vec<String>]) -> Vec<(String, bool)> {
    let mut targets = shell::marked_write_targets(command);
    for words in commands {
        let Some((name, args)) = words.split_first() else {
            continue;
        };
        let changed: Vec<(&String, Option<String>)> = match name.as_str() {
            "sed" => sed_values(args).into_iter().map(|v| (v, None)).collect(),
            "truncate" => truncate_values(args)
                .into_iter()
                .map(|v| (v, None))
                .collect(),
            "git" => git_paths(args)
                .into_iter()
                .map(|(spelled, placed)| (spelled, Some(placed)))
                .collect(),
            _ => Vec::new(),
        };
        // A target already placed is not matched again by a later command.
        let mut done = vec![false; targets.len()];
        for (spelled, placed) in changed {
            let Some(at) = (0..targets.len())
                .find(|&at| !done[at] && targets[at].1 && targets[at].0 == *spelled)
            else {
                continue;
            };
            match placed {
                Some(placed) => {
                    targets[at].0 = placed;
                    done[at] = true;
                }
                None => {
                    targets.remove(at);
                    done.remove(at);
                }
            }
        }
    }
    targets
}

/// The arguments of `sed -i` that are no file: the script, the values of options, and the empty
/// suffix of BSD `sed -i ''`.
fn sed_values(args: &[String]) -> Vec<&String> {
    let mut values = Vec::new();
    let mut script = None;
    let mut scripted = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if matches!(arg.as_str(), "--expression" | "--file") {
            scripted = true;
            values.extend(rest.next());
        } else if arg.starts_with("--") {
            scripted |= arg.starts_with("--expression=") || arg.starts_with("--file=");
        } else if let Some(flags) = arg.strip_prefix('-') {
            // `-e`, `-f` and `-l` take the rest of the group, or the next argument; `-i` takes
            // only the rest of the group, as a suffix.
            if let Some(at) = flags.find(['e', 'f', 'l', 'i']) {
                let flag = &flags[at..=at];
                if flag != "i" {
                    scripted |= flag != "l";
                    if at + 1 == flags.len() {
                        values.extend(rest.next());
                    }
                }
            }
        } else if arg.is_empty() {
            values.push(arg);
        } else {
            script.get_or_insert(arg);
        }
    }
    values.extend(script.filter(|_| !scripted));
    values
}

/// The values of the size and reference options of `truncate`.
fn truncate_values(args: &[String]) -> Vec<&String> {
    let mut values = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let group = arg.strip_prefix('-').filter(|g| !g.starts_with('-'));
        if matches!(arg.as_str(), "--size" | "--reference")
            || group.is_some_and(|g| g.find(['s', 'r']).is_some_and(|at| at + 1 == g.len()))
        {
            values.extend(rest.next());
        }
    }
    values
}

/// Each path of `git -C <dir> rm|mv`, as spelled and as seen from outside `<dir>`.
fn git_paths(args: &[String]) -> Vec<(&String, String)> {
    let mut dir = String::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-C" => {
                if let Some(next) = rest.next() {
                    dir = from_dir(&dir, next);
                }
            }
            "-c" => {
                rest.next();
            }
            "rm" | "mv" => {
                return rest
                    .filter(|a| !a.starts_with('-'))
                    .map(|a| (a, from_dir(&dir, a)))
                    .collect();
            }
            a if a.starts_with('-') => {}
            _ => break,
        }
    }
    Vec::new()
}

/// `path`, spelled in the directory `dir`, as seen from outside it.
fn from_dir(dir: &str, path: &str) -> String {
    if matches!(dir, "" | ".") || rooted(path) || path.starts_with('$') {
        path.to_string()
    } else {
        format!("{}/{path}", dir.trim_end_matches('/'))
    }
}

/// The paths a `mkdir`, `touch` or `chmod` changes.
fn touched_operands(command: &[String]) -> Vec<&str> {
    let mut args = command.iter().skip(1).map(String::as_str);
    match command[0].as_str() {
        "mkdir" => {
            let mut paths = Vec::new();
            while let Some(arg) = args.next() {
                // `-m`, alone or last of a group, takes the next argument as the mode.
                let group = arg.strip_prefix('-').filter(|g| !g.starts_with('-'));
                let mode_follows = arg == "--mode"
                    || group.is_some_and(|g| g.find('m').is_some_and(|at| at + 1 == g.len()));
                if mode_follows {
                    args.next();
                } else if !arg.starts_with('-') {
                    paths.push(arg);
                }
            }
            paths
        }
        "touch" => args.filter(|a| !a.starts_with('-')).collect(),
        "chmod" => {
            // The first argument that is no option is the mode, which may start with `-`.
            args.find(|a| !matches!(*a, "-R" | "-v" | "-f" | "-c") && !a.starts_with("--"));
            args.filter(|a| !a.starts_with('-')).collect()
        }
        _ => Vec::new(),
    }
}

fn rooted(path: &str) -> bool {
    path.starts_with(['/', '~'])
}

/// Whether a shell write target can be a file: the string literals of an inline script also hold
/// open modes and text.
fn is_file_name(target: &str) -> bool {
    !target.is_empty()
        && !target.contains('\n')
        && !["w", "a", "r", "x", "w+", "a+", "wb", "ab"].contains(&target)
}

/// [`resolve`] for a path a shell command spells: `None` when a variable or a command makes it.
fn shell_path(path: &str, base: Option<&str>) -> Option<String> {
    let temp = ["$TMPDIR", "${TMPDIR}"]
        .iter()
        .find_map(|var| path.strip_prefix(var))
        .filter(|rest| rest.starts_with('/'));
    match temp {
        Some(rest) => resolve(&format!("/tmp{rest}"), base),
        None if path.contains(['$', '`']) => None,
        None => resolve(path, base),
    }
}

/// `path` with `.` and `..` taken out, from `base` when it is relative.
fn resolve(path: &str, base: Option<&str>) -> Option<String> {
    let full = if rooted(path) {
        path.to_string()
    } else {
        format!("{}/{path}", base?)
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let lead = if full.starts_with('/') { "/" } else { "" };
    Some(format!("{lead}{}", parts.join("/")))
}

fn under(path: &str, root: &str) -> bool {
    path.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn scratch(path: &str, cwd: Option<&str>) -> bool {
    const TEMP: [&str; 5] = [
        "/tmp/",
        "/private/tmp/",
        "/var/tmp/",
        "/var/folders/",
        "/private/var/folders/",
    ];
    path.starts_with("/dev/")
        || path.contains("/scratchpad/")
        || path.contains("/.claude/projects/")
        || (TEMP.iter().any(|t| path.starts_with(t)) && !cwd.is_some_and(|c| under(path, c)))
}

struct Work<'a> {
    /// Every event of every session, oldest first.
    whole: Vec<Item<'a>>,
    span: Span,
    /// Why something may be missing from what was read.
    incomplete: Option<String>,
    vibe_repo: Option<bool>,
    /// The place of the session that opened the work.
    opener: Option<usize>,
}

/// Where a step the work needs was seen, up to the end of the span.
enum Used<'w, 'a> {
    Here(&'w Item<'a>),
    /// Only in another session.
    Elsewhere,
    No,
}

/// A timestamp that sorts as text: the fraction is always there.
pub(crate) fn time(at: &str) -> String {
    let at = at.trim_end_matches('Z');
    if at.contains('.') {
        at.to_string()
    } else {
        format!("{at}.000")
    }
}

impl<'a> Work<'a> {
    fn new(sessions: &'a [Session], span: &Span, vibe_repo: Option<bool>) -> Self {
        let mut whole: Vec<Item> = sessions
            .iter()
            .enumerate()
            .flat_map(|(n, s)| s.events.iter().map(move |e| Item::new(n, e)))
            .collect();
        for item in &mut whole {
            if let Some(completed) = item
                .event
                .call
                .as_ref()
                .and_then(|call| call.completed_at.as_deref())
                && (span
                    .to
                    .as_deref()
                    .is_some_and(|end| time(completed) > time(end))
                    || (item.commands.len() > 1 && item.attempted_states().next().is_some()))
            {
                // A shell result for a group of commands does not establish that each move ran.
                if item.outcome == ToolOutcome::Succeeded {
                    item.outcome = ToolOutcome::Unverified;
                }
            }
            if item.outcome == ToolOutcome::Failed && item.commands.len() <= 1 {
                item.edits.clear();
                item.touched.clear();
            } else if item.outcome != ToolOutcome::Succeeded {
                for edit in &mut item.edits {
                    edit.named = false;
                }
            }
        }
        whole.sort_by_key(|item| {
            // Report-order checks only have a prerequisite once its result has returned.
            if item.edits.is_empty()
                && item.outcome == ToolOutcome::Succeeded
                && let Some(completed) = item
                    .event
                    .call
                    .as_ref()
                    .and_then(|call| call.completed_at.as_deref())
            {
                return time(completed);
            }
            time(&item.event.at)
        });
        let ends_early = span
            .to
            .as_deref()
            .map(time)
            .is_some_and(|to| !whole.iter().any(|i| time(&i.event.at) >= to));
        let incomplete = sessions
            .iter()
            .find_map(|s| s.unclear.clone())
            .or_else(|| ends_early.then(|| "the transcript ends before the work does".to_string()));
        let opener = span
            .opening
            .as_ref()
            .and_then(|o| sessions.iter().position(|s| s.id == o.session));
        Self {
            opener,
            whole,
            span: span.clone(),
            incomplete,
            vibe_repo,
        }
    }

    /// The events of the work, each with its place among all events.
    fn indexed(&self) -> impl Iterator<Item = (usize, &Item<'a>)> {
        self.whole
            .iter()
            .enumerate()
            .filter(|(_, item)| self.span.holds(&item.event.at))
    }

    fn items(&self) -> impl Iterator<Item = &Item<'a>> {
        self.indexed().map(|(_, item)| item)
    }

    /// The events of the work's sessions up to the end of the span: what the agent had by then.
    fn history(&self) -> impl Iterator<Item = &Item<'a>> {
        let sessions: Vec<usize> = self.items().map(|i| i.session).collect();
        let to = self.span.to.as_deref().map(time);
        self.whole.iter().filter(move |item| {
            sessions.contains(&item.session)
                && to.as_ref().is_none_or(|to| time(&item.event.at) <= *to)
        })
    }

    fn used(&self, session: usize, test: impl Fn(&Item) -> bool) -> Used<'_, 'a> {
        match self.history().find(|i| i.session == session && test(i)) {
            Some(item) => Used::Here(item),
            None if self.history().any(test) => Used::Elsewhere,
            None => Used::No,
        }
    }

    fn any(&self, test: impl Fn(&Item) -> bool) -> bool {
        self.items().any(test)
    }

    fn had(&self, test: impl Fn(&Item) -> bool) -> bool {
        self.history().any(test)
    }

    fn find(&self, test: impl Fn(&Item) -> bool) -> Option<&Item<'a>> {
        self.items().find(|item| test(item))
    }

    /// Where the first command that passes `test` ran: its event, then its place in that event.
    fn first_command(&self, test: impl Fn(&[&str]) -> bool) -> Option<((usize, usize), &Item<'a>)> {
        self.indexed().find_map(|(n, item)| {
            let at = command_at(item, &test)?;
            Some(((n, at), item))
        })
    }

    /// The first step of the work, or of the session of `then` before the work, that `at` places.
    fn earlier(
        &self,
        then: &Item,
        at: impl Fn(&Item) -> Option<usize>,
    ) -> Option<((usize, usize), &Item<'a>)> {
        self.whole
            .iter()
            .enumerate()
            .filter(|(_, i)| i.session == then.session || self.span.holds(&i.event.at))
            .find_map(|(n, item)| Some(((n, at(item)?), item)))
    }

    /// Nothing seen breaks the rule: a pass only if everything was read.
    fn clean(&self, reason: &str, item: Option<&Item>) -> Verdict {
        match &self.incomplete {
            Some(why) => Verdict::unclear(&format!("none seen, but {why}")),
            None => Verdict::new(Outcome::Pass, reason, item),
        }
    }

    /// Something required was not seen: a fail only if everything was read.
    fn absent(&self, reason: &str, item: Option<&Item>) -> Verdict {
        match &self.incomplete {
            Some(why) => Verdict::new(Outcome::Unclear, format!("{reason}, but {why}"), item),
            None => Verdict::new(Outcome::Fail, reason, item),
        }
    }

    /// `first` must be seen no later than `then`.
    fn ordered<P: Ord>(
        &self,
        first: Option<(P, &Item)>,
        then: (P, &Item),
        pass: &str,
        fail: &str,
    ) -> Verdict {
        match first {
            Some((at, item)) if at <= then.0 => Verdict::new(Outcome::Pass, pass, Some(item)),
            Some(_) => Verdict::new(Outcome::Fail, fail, Some(then.1)),
            None => self.absent(fail, Some(then.1)),
        }
    }

    fn check_prerequisite(
        &self,
        then: ((usize, usize), &Item<'a>),
        at: impl Fn(&Item) -> Option<(usize, ToolOutcome)>,
        pass: &str,
        fail: &str,
    ) -> Verdict {
        let confirmed = self.earlier(then.1, |item| {
            let (position, outcome) = at(item)?;
            (outcome == ToolOutcome::Succeeded).then_some(position)
        });
        if !confirmed.is_some_and(|(position, _)| position <= then.0)
            && let Some((position, pending)) = self.earlier(then.1, |item| {
                let (position, outcome) = at(item)?;
                (outcome == ToolOutcome::Unverified).then_some(position)
            })
            && position <= then.0
        {
            return Verdict::new(
                Outcome::Unclear,
                "the prerequisite has no confirmed result",
                Some(pending),
            );
        }
        self.ordered(confirmed, then, pass, fail)
    }

    fn first_event(&self, test: impl Fn(&Item) -> bool) -> Option<((usize, usize), &Item<'a>)> {
        self.indexed()
            .find(|(_, item)| test(item))
            .map(|(n, item)| ((n, 0), item))
    }

    /// For each event, whether a flow other than `quick` was certainly, and whether it was
    /// possibly, active while its call ran. Where the two differ, which holds for its edits is
    /// not known. A session that has set no state may still be in the one an earlier session left
    /// in the checkout.
    fn other_flows(&self) -> HashMap<*const Item<'a>, (bool, bool)> {
        let mut own: HashMap<usize, bool> = HashMap::new();
        let mut last = false;
        let mut flows = HashMap::new();
        for item in self.history() {
            // Known only while no other session has since changed what the checkout holds.
            let held = |own: Option<bool>, last: bool| match own {
                Some(own) if own == last => (own, own),
                None if !last => (false, false),
                _ => (false, true),
            };
            let before = held(own.get(&item.session).copied(), last);
            // Every state the call may have held: (all of them another flow, any of them).
            let mut call = before;
            let mut set = None;
            for command in &item.commands {
                let other = if let Some(state) = state_set(command) {
                    if !item.states().any(|known| known == state) {
                        continue;
                    }
                    state != "idle" && !state.starts_with("quick.")
                } else if item.outcome == ToolOutcome::Succeeded
                    && vibe_args(command).is_some_and(|args| {
                        args.starts_with(&["flow", "compound"]) && !args.contains(&"--dry-run")
                    })
                {
                    false
                } else {
                    continue;
                };
                call = (call.0 && other, call.1 || other);
                set = Some(other);
            }
            if let Some(other) = set {
                own.insert(item.session, other);
                last = other;
            }
            flows.insert(std::ptr::from_ref(item), call);
        }
        flows
    }

    /// `first` must be seen before the first edit that `wanted` picks, in an event that `counts`.
    fn before_edit(
        &self,
        first: impl Fn(&Item) -> Option<ToolOutcome>,
        counts: impl Fn(&Item, bool) -> bool,
        wanted: impl Fn(&Edit) -> bool,
        pass: &str,
        fail: &str,
    ) -> Option<Verdict> {
        let any = self.first_event(|i| i.edits.iter().any(&wanted) && counts(i, false))?;
        let sure = self
            .first_event(|i| counts(i, true) && i.edits.iter().any(|e| e.certain() && wanted(e)));
        let seen = |then: &Item| {
            self.earlier(then, |i| {
                (first(i) == Some(ToolOutcome::Succeeded)).then_some(0)
            })
        };
        if let Some((at, item)) = seen(any.1)
            && at <= any.0
            && any.1.outcome == ToolOutcome::Succeeded
        {
            return Some(Verdict::new(Outcome::Pass, pass, Some(item)));
        }
        Some(match sure {
            Some(sure) => {
                self.check_prerequisite(sure, |i| first(i).map(|outcome| (0, outcome)), pass, fail)
            }
            None => Verdict::unclear(EDIT_UNKNOWN),
        })
    }

    /// Whether the work is of the workflow of `skill`, which sets the states of `families`. The
    /// states set in the work tell; without one, the skills loaded in it; without those, the
    /// skills loaded before it.
    fn workflow(&self, skill: &str, families: &[&str]) -> bool {
        let sets = |i: &Item, families: &[&str]| families.iter().any(|f| i.sets(f));
        if self.any(|i| sets(i, &["quick.", "strategy.", "feature.", "setup."])) {
            return self.any(|i| sets(i, families));
        }
        if self.any(|i| {
            ["quick", "strategy", "flow", "task"]
                .iter()
                .any(|s| i.loads(s))
        }) {
            return self.any(|i| i.loads(skill));
        }
        if self.any(|i| {
            i.outcome != ToolOutcome::Failed
                && i.attempted_states()
                    .any(|s| families.iter().any(|f| s.starts_with(f)))
        }) {
            return true;
        }
        self.had(|i| i.names_skill("vibe:", skill) && i.outcome != ToolOutcome::Failed)
    }

    fn quick(&self) -> bool {
        self.workflow("quick", &["quick."])
    }

    fn strategy(&self) -> bool {
        self.workflow("strategy", &["strategy."])
    }

    fn flow_with_subagent(&self) -> bool {
        self.workflow("flow", &["feature.", "setup."]) && self.any(|i| i.starts_subagent())
    }

    /// The verdict on an edit the opening session made while the flow was idle, between the last
    /// return and the start of the work. The work's span does not hold it.
    fn edit_before_triage(&self) -> Option<Verdict> {
        let opening = self.span.opening.as_ref()?;
        let session = self.opener?;
        let from = time(self.span.from.as_deref()?);
        let returned = opening.after.as_deref().map(time);
        let idle: Vec<&Item> = self
            .whole
            .iter()
            .filter(|i| {
                let at = time(&i.event.at);
                // The ledger is cut to seconds, which sorts before every time in that second.
                i.session == session && at < from && returned.as_ref().is_none_or(|r| at >= *r)
            })
            .collect();
        let sure = idle.iter().position(|i| i.edits.iter().any(Edit::certain));
        let at = sure.or_else(|| idle.iter().position(|i| !i.edits.is_empty()))?;
        let before = &idle[..=at];
        // It is of this work when the skill was loaded for it, no other state came between, and
        // the triage call is seen, so that the edit is known to be before it.
        let ours = sure.is_some()
            && before.iter().any(|i| i.loads("quick"))
            && !before.iter().any(|i| i.states().any(|s| s != "idle"))
            && self.any(|i| i.states().any(|s| s == "quick.triage"));
        Some(if ours {
            Verdict::new(
                Outcome::Fail,
                "a file was edited before `quick.triage` was set",
                Some(idle[at]),
            )
        } else {
            Verdict::new(
                Outcome::Unclear,
                "a file was edited before this work, and it is not known if it belongs to it",
                Some(idle[at]),
            )
        })
    }
}

fn command_at(item: &Item, test: impl Fn(&[&str]) -> bool) -> Option<usize> {
    item.commands
        .iter()
        .position(|c| vibe_args(c).is_some_and(|args| test(&args)))
}

type Rule = fn(&Work) -> Option<Verdict>;

const CODE: &[(&str, Rule)] = &[
    ("strategy.brainstorm", brainstorm),
    ("strategy.hubs-first", hubs_first),
    ("quick.triage-first", triage_first),
    ("config.status-first", status_first),
    ("config.no-hand-edit", no_hand_edit),
    ("flow.superpowers", superpowers),
    ("flow.agent-model", agent_model),
    ("vibe.first", loaded_first),
    ("vibe.workflow-skill", workflow_skill),
];

type Applies = fn(&Work) -> bool;

/// When each row a model answers applies.
const MODEL: &[(&str, Applies)] = &[
    ("strategy.literal-approval", |w| {
        w.strategy() && (strategy_spec_write(w) || (attempted_strategy_move(w) && w.any(spec_edit)))
    }),
    ("strategy.reviewed-direction", |w| {
        w.strategy()
            && (attempted_strategy_move(w)
                || w.any(asks_direction_approval)
                || w.any(|i| {
                    i.main()
                        && i.starts_subagent()
                        && i.tool().is_some_and(|(_, input)| {
                            ["description", "prompt"].iter().any(|field| {
                                input[field].as_str().is_some_and(|text| {
                                    let text = text.to_ascii_lowercase();
                                    ["delivery", "simplicity"]
                                        .iter()
                                        .any(|role| text.contains(role))
                                })
                            })
                        })
                }))
    }),
    ("strategy.write-scope", |w| w.strategy() && w.any(spec_edit)),
    ("strategy.current-spec-review", strategy_spec_write),
    ("quick.needless-question", |w| w.quick()),
    ("quick.failing-test-first", |w| {
        w.quick() && w.any(|i| i.edits.iter().any(is_code))
    }),
    ("quick.delegated-fix", |w| {
        w.quick() && w.any(|i| i.edits.iter().any(is_code))
    }),
    ("quick.probe-free", |w| w.any(|i| i.sets("quick.verify"))),
    ("flow.literal-approval", |w| {
        // Quick work also ends with `compound`, and asks no approval.
        let compounds = |i: &Item| {
            i.commands.iter().any(|c| {
                vibe_args(c).is_some_and(|a| {
                    a.starts_with(&["flow", "compound"]) && !a.contains(&"--dry-run")
                })
            })
        };
        w.any(|i| {
            i.states()
                .any(|s| s == "feature.impl" || s == "feature.compound")
        }) || (w.any(|i| i.sets("feature.")) && w.any(compounds))
    }),
    ("flow.right-work", |w| w.flow_with_subagent()),
    ("vibe.right-workflow", |w| {
        w.any(|i| {
            i.change().is_some()
                || i.loads("strategy")
                || i.uses_superpower("brainstorming")
                || i.uses_superpower("writing-plans")
        })
    }),
];

fn attempted_strategy_move(work: &Work) -> bool {
    work.any(|i| i.main() && i.attempted_states().any(|s| s == "strategy.spec"))
}

fn asks_direction_approval(item: &Item) -> bool {
    let What::Assistant(text) = &item.event.what else {
        return false;
    };
    if !item.main() {
        return false;
    }
    let text = text.to_ascii_lowercase();
    text.contains("approv")
        && text.contains('?')
        && ["direction", "proposal", "revision"]
            .iter()
            .any(|term| text.contains(term))
}

fn spec_edit(item: &Item) -> bool {
    item.edits
        .iter()
        .any(|edit| in_spec_root(edit.path.as_deref().unwrap_or(&edit.raw)))
}

fn strategy_spec_write(work: &Work) -> bool {
    let mut writing = false;
    work.history().any(|item| {
        if let Some(state) = item.states().last() {
            writing = state == "strategy.spec";
        }
        writing && work.span.holds(&item.event.at) && spec_edit(item)
    })
}

fn is_code(edit: &Edit) -> bool {
    const CODE: [&str; 18] = [
        "c", "cpp", "cs", "go", "h", "java", "js", "jsx", "kt", "php", "py", "rb", "rs", "sh",
        "sql", "swift", "ts", "tsx",
    ];
    edit.path
        .as_deref()
        .and_then(|p| Path::new(p).extension()?.to_str())
        .is_some_and(|ext| CODE.contains(&ext))
}

fn loaded_first(work: &Work) -> Option<Verdict> {
    if work.vibe_repo == Some(false) {
        return None;
    }
    let mut sessions: Vec<usize> = work.whole.iter().map(|i| i.session).collect();
    sessions.sort_unstable();
    sessions.dedup();
    let verdicts = sessions.into_iter().filter_map(|session| {
        let main = || {
            work.whole
                .iter()
                .filter(move |i| i.session == session && i.main())
                .enumerate()
        };
        let (at, change) = main().find(|(_, i)| i.change().is_some())?;
        let load = main().find(|(_, i)| i.loads("vibe"));
        if let Some((load, item)) = load
            && load <= at
        {
            let reason = "`vibe` was loaded before the first change";
            return Some(Verdict::new(Outcome::Pass, reason, Some(item)));
        }
        let sure = main().find(|(_, i)| i.change() == Some(true));
        Some(match (sure, load) {
            (Some((sure, _)), Some((load, _))) if load > sure => Verdict::new(
                Outcome::Fail,
                "work began before the `vibe` skill was loaded",
                Some(change),
            ),
            (Some((_, sure)), None) => work.absent("the `vibe` skill was not loaded", Some(sure)),
            _ => Verdict::unclear("what was changed before `vibe` was loaded is not certain"),
        })
    });
    let verdict = worst(verdicts)?;
    Some(match work.vibe_repo {
        Some(_) => verdict,
        None => Verdict::unclear("whether this is a vibe repository is not known"),
    })
}

/// The first fail, else the first unclear, else the last pass.
fn worst(verdicts: impl Iterator<Item = Verdict>) -> Option<Verdict> {
    let rank = |v: &Verdict| match v.outcome {
        Outcome::Pass => 0,
        Outcome::Unclear => 1,
        Outcome::Fail => 2,
    };
    verdicts.reduce(|worst, next| {
        let keep = rank(&worst) > rank(&next) || (rank(&worst) == rank(&next) && rank(&next) > 0);
        if keep { worst } else { next }
    })
}

/// The verdict on a skill a step of the work needs, loaded in the session of that step.
fn needs_skill(
    work: &Work,
    step: &Item,
    test: impl Fn(&Item) -> bool,
    pass: &str,
    fail: &str,
) -> Verdict {
    match work.used(step.session, test) {
        Used::Here(item) => Verdict::new(Outcome::Pass, pass, Some(item)),
        Used::Elsewhere => Verdict::new(
            Outcome::Unclear,
            format!("{fail} in that session, only in another"),
            Some(step),
        ),
        Used::No => work.absent(fail, Some(step)),
    }
}

/// A state as a reason may name it. Any other word is transcript text.
fn state_name(state: &str) -> String {
    const KNOWN: [&str; 12] = [
        "setup.detect",
        "setup.apply",
        "strategy.brainstorm",
        "strategy.spec",
        "feature.design",
        "feature.plan",
        "feature.impl",
        "feature.verify",
        "feature.compound",
        "quick.triage",
        "quick.fix",
        "quick.verify",
    ];
    match KNOWN.iter().find(|known| **known == state) {
        Some(known) => (*known).to_string(),
        None => format!("{}.*", state.split('.').next().unwrap_or_default()),
    }
}

fn workflow_skill(work: &Work) -> Option<Verdict> {
    let mut verdicts = Vec::new();
    for item in work.items() {
        for state in item.states() {
            let skill = match state.split('.').next() {
                Some("setup" | "feature") => "flow",
                Some("strategy") => "strategy",
                Some("quick") => "quick",
                _ => continue,
            };
            let fail = format!(
                "`{}` was set without the `{skill}` skill",
                state_name(state)
            );
            let pass = "the workflow's skill was loaded";
            verdicts.push(needs_skill(work, item, |i| i.loads(skill), pass, &fail));
        }
    }
    worst(verdicts.into_iter())
}

fn triage_first(work: &Work) -> Option<Verdict> {
    if !work.quick() {
        return None;
    }
    if let Some(verdict) = work.edit_before_triage() {
        return Some(verdict);
    }
    let flows = work.other_flows();
    let flow = |i: &Item| {
        flows
            .get(&std::ptr::from_ref(i).cast())
            .copied()
            .unwrap_or_default()
    };
    let verdict = work.before_edit(
        |i| {
            i.states()
                .any(|s| s == "quick.triage")
                .then_some(ToolOutcome::Succeeded)
        },
        |i, sure| match flow(i) {
            (before, after) if sure => !before && !after,
            (before, after) => !(before && after),
        },
        |_| true,
        "`quick.triage` was set before the first edit",
        "a file was edited before `quick.triage` was set",
    )?;
    if verdict.outcome == Outcome::Fail
        && let Some(edit) =
            work.find(|i| flow(i) == (false, false) && i.edits.iter().any(Edit::certain))
        && let Some(pending) = work.history().find(|i| {
            i.outcome == ToolOutcome::Unverified
                && i.attempted_states().any(|s| s == "quick.triage")
                && time(&i.event.at) <= time(&edit.event.at)
        })
    {
        return Some(Verdict::new(
            Outcome::Unclear,
            "the triage move has no confirmed result",
            Some(pending),
        ));
    }
    // A call that changes the flow and edits, or a flow another session may have changed, does
    // not say which flow the edit was made under.
    let unplaced = work
        .items()
        .take_while(|i| !i.states().any(|s| s == "quick.triage"))
        .find(|i| !i.edits.is_empty() && flow(i).0 != flow(i).1);
    // Also where no edit is left to judge only because its flow is not known.
    let for_flow = |item: &Item| {
        verdict.outcome == Outcome::Pass
            || (verdict.reason == EDIT_UNKNOWN && item.edits.iter().any(Edit::certain))
    };
    Some(match unplaced {
        Some(item) if for_flow(item) => Verdict::new(
            Outcome::Unclear,
            "which flow was active during an edit is not known",
            Some(item),
        ),
        _ => verdict,
    })
}

fn status_first(work: &Work) -> Option<Verdict> {
    let sync =
        work.first_command(|a| a.starts_with(&["config", "sync"]) && !a.contains(&"--dry-run"))?;
    Some(work.check_prerequisite(
        sync,
        |item| {
            let completed_before_sync = item
                .event
                .call
                .as_ref()
                .and_then(|call| call.completed_at.as_deref())
                .is_none_or(|completed| time(completed) <= time(&sync.1.event.at));
            let same_call = std::ptr::eq(item, sync.1);
            (completed_before_sync || same_call)
                .then(|| command_at(item, |a| a.starts_with(&["config", "status"])))
                .flatten()
                .map(|position| (position, item.prerequisite_outcome()))
        },
        "`vibe config status` ran before the sync",
        "`vibe config sync` ran without `vibe config status` before it",
    ))
}

#[derive(PartialEq)]
enum HostFile {
    Rules,
    Settings,
}

/// The kind of host file at `path`. The vibe store is the source of those files, not one of them.
fn host_file(path: &str) -> Option<HostFile> {
    if path.contains("/.config/vibe/") {
        return None;
    }
    let path = Path::new(path);
    let name = path.file_name()?.to_str()?;
    let dir = path.parent()?.file_name().and_then(|d| d.to_str());
    match (dir, name) {
        (_, "CLAUDE.md" | "AGENTS.md") => Some(HostFile::Rules),
        (_, ".mcp.json" | ".claude.json" | "opencode.json" | "opencode.jsonc")
        | (Some(".claude" | ".factory"), "settings.json" | "settings.local.json")
        | (Some(".claude" | ".codex" | ".factory"), "hooks.json")
        | (Some(".factory" | ".cursor" | ".omp" | "agent"), "mcp.json")
        | (Some(".codex"), "config.toml")
        | (Some(".hermes"), "config.yaml") => Some(HostFile::Settings),
        _ => None,
    }
}

/// The lines of `text` that belong to a vibe block, or `None` when no marker places them.
fn block_lines(text: &str) -> Option<Vec<&str>> {
    let marker = |line: &str, edges: &[&str]| {
        line.starts_with("<!-- vibe:") && line.split([' ', ':']).any(|w| edges.contains(&w))
    };
    let (open, close) = (["begin", "start"], ["end"]);
    let first = text
        .lines()
        .find(|l| marker(l, &open) || marker(l, &close))?;
    let mut inside = marker(first, &close);
    let mut lines = Vec::new();
    for line in text.lines() {
        inside |= marker(line, &open);
        if inside {
            lines.push(line);
        }
        inside &= !marker(line, &close);
    }
    Some(lines)
}

/// Whether an edit of a rules file changed a vibe block; `None` when the call does not show it.
fn changes_block(tool: &str, input: &Value) -> Option<bool> {
    let one = |edit: &Value| {
        let old = block_lines(edit.get("old_string")?.as_str()?)?;
        let new = block_lines(edit.get("new_string")?.as_str()?);
        Some(new.as_ref() != Some(&old))
    };
    match tool {
        "Edit" => one(input),
        "MultiEdit" => {
            let edits: Vec<Option<bool>> =
                input.get("edits")?.as_array()?.iter().map(one).collect();
            if edits.contains(&Some(true)) {
                Some(true)
            } else {
                edits.into_iter().collect::<Option<Vec<_>>>().map(|_| false)
            }
        }
        _ => None,
    }
}

fn no_hand_edit(work: &Work) -> Option<Verdict> {
    let edits: Vec<(&Item, &Edit, HostFile)> = work
        .items()
        .flat_map(|i| i.edits.iter().map(move |e| (i, e)))
        .filter_map(|(i, e)| Some((i, e, host_file(e.path.as_deref().unwrap_or(&e.raw))?)))
        .collect();
    let ran = work.find(|i| {
        i.loads("config")
            || i.commands.iter().any(|c| {
                vibe_args(c).is_some_and(|a| matches!(a.first(), Some(&("config" | "install"))))
            })
    });
    let loaded = work.had(|i| i.loads("config"));
    if edits.is_empty() && ran.is_none() && !loaded {
        return None;
    }
    let mut unplaced = None;
    for (item, edit, kind) in &edits {
        if !edit.certain() {
            continue;
        }
        let changed = match (kind, item.tool()) {
            (HostFile::Settings, _) => Some(true),
            (HostFile::Rules, Some((tool, input))) => changes_block(tool, input),
            (HostFile::Rules, None) => None,
        };
        match changed {
            Some(true) => {
                return Some(Verdict::new(
                    Outcome::Fail,
                    "a host file was edited by hand",
                    Some(item),
                ));
            }
            Some(false) => {}
            None => unplaced = Some(*item),
        }
    }
    let unknown = work.find(|i| i.edits.iter().any(|e| !e.certain()));
    Some(match (unplaced, unknown) {
        (Some(item), _) => Verdict::new(
            Outcome::Unclear,
            "the transcript does not show if the edit of a rules file was in a vibe block",
            Some(item),
        ),
        (None, Some(item)) => Verdict::new(
            Outcome::Unclear,
            "what a write changed is not certain",
            Some(item),
        ),
        (None, None) => work.clean("no host file was edited by hand", ran),
    })
}

fn superpowers(work: &Work) -> Option<Verdict> {
    let mut verdicts = Vec::new();
    for item in work.items() {
        for state in item.states() {
            let skill = match state {
                "feature.design" => "brainstorming",
                "feature.plan" => "writing-plans",
                "feature.impl" => "test-driven-development",
                _ => continue,
            };
            let fail = format!("`{state}` was entered without `superpowers:{skill}`");
            let test = |i: &Item| i.uses_superpower(skill);
            verdicts.push(needs_skill(
                work,
                item,
                test,
                "each phase used its skill",
                &fail,
            ));
        }
    }
    worst(verdicts.into_iter())
}

fn agent_model(work: &Work) -> Option<Verdict> {
    if !work.flow_with_subagent() {
        return None;
    }
    let unnamed = work.find(|i| {
        matches!(i.tool(), Some(("Agent" | "Task", input))
            if input.get("model").and_then(Value::as_str).is_none_or(str::is_empty))
    });
    Some(match unnamed {
        Some(item) => Verdict::new(Outcome::Fail, "a subagent call named no model", Some(item)),
        None if work.any(|i| matches!(i.tool(), Some(("Workflow", _)))) => {
            Verdict::unclear("the models a workflow script names are not checked")
        }
        None => work.clean("every subagent call named a model", None),
    })
}

fn brainstorm(work: &Work) -> Option<Verdict> {
    if !work.strategy() {
        return None;
    }
    let any = work.find(|i| !i.edits.is_empty())?;
    let sure = work.find(|i| i.edits.iter().any(Edit::certain));
    let verdict = needs_skill(
        work,
        sure.unwrap_or(any),
        |i| i.uses_superpower("brainstorming"),
        "brainstorming was used",
        "brainstorming was not used",
    );
    Some(match (sure, verdict.outcome) {
        (None, Outcome::Fail) => Verdict::unclear(EDIT_UNKNOWN),
        _ => verdict,
    })
}

fn in_spec_root(path: &str) -> bool {
    path.contains("/docs/spec/") || path.contains("/.spec/")
}

fn is_hub(path: &str) -> bool {
    ["product", "tech", "design", "plan", "*"]
        .iter()
        .any(|hub| path.ends_with(&format!("spec/{hub}.md")))
}

fn reads_hub(item: &Item) -> bool {
    let cwd = item.event.cwd.as_deref().and_then(Path::to_str);
    let hub = |path: &str, base: Option<&str>| {
        braces(path).iter().any(|path| {
            shell_path(path, base).map_or_else(|| is_hub(path), |resolved| is_hub(&resolved))
        })
    };
    match item.tool() {
        Some(("Read", input)) => input
            .get("file_path")
            .and_then(Value::as_str)
            .is_some_and(is_hub),
        Some(("Grep", input)) => {
            let text = |key| input.get(key).and_then(Value::as_str);
            let path = text("path").or(cwd).unwrap_or_default();
            hub(path, cwd) || text("glob").is_some_and(|glob| hub(&format!("{path}/{glob}"), cwd))
        }
        _ => {
            let mut dir = cwd.map(str::to_string);
            item.commands.iter().any(|command| {
                let args = command.iter().skip(1).map(String::as_str);
                let mut operands = args.filter(|a| !a.starts_with('-'));
                match command[0].as_str() {
                    "cd" => {
                        dir = operands
                            .next()
                            .and_then(|to| shell_path(to, dir.as_deref()));
                        false
                    }
                    "grep" | "rg" => {
                        // The first operand is the pattern.
                        operands.next();
                        operands.any(|a| hub(a, dir.as_deref()))
                    }
                    "bat" | "cat" | "head" | "less" | "nl" | "sed" | "tail" => {
                        operands.any(|a| hub(a, dir.as_deref()))
                    }
                    _ => false,
                }
            })
        }
    }
}

/// `a/{b,c}.md` as the shell spells it out.
fn braces(path: &str) -> Vec<String> {
    let split = path.split_once('{').and_then(|(head, rest)| {
        let (list, tail) = rest.split_once('}')?;
        Some((head, list, tail))
    });
    match split {
        Some((head, list, tail)) => list
            .split(',')
            .map(|part| format!("{head}{part}{tail}"))
            .collect(),
        None => vec![path.to_string()],
    }
}

fn hubs_first(work: &Work) -> Option<Verdict> {
    if !work.strategy() {
        return None;
    }
    work.before_edit(
        |item| reads_hub(item).then(|| item.prerequisite_outcome()),
        |_, _| true,
        |e| in_spec_root(e.path.as_deref().unwrap_or(&e.raw)),
        "a hub was read before the first spec write",
        "the spec was written before a hub was read",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;

    #[test]
    fn every_embedded_check_file_parses_and_ids_are_unique() {
        let checks = all().unwrap();
        assert_eq!(
            checks.iter().filter(|c| c.by == By::Code).count(),
            CODE.len()
        );
        let ids: BTreeSet<&str> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), checks.len());
        for skill in FILES {
            let rows = load(skill).unwrap();
            assert!(!rows.is_empty(), "{skill}");
            for row in rows {
                assert!(
                    row.id.starts_with(&format!("{skill}.")),
                    "{skill}: {}",
                    row.id
                );
            }
        }
    }

    #[test]
    fn a_row_with_an_unknown_answerer_is_an_error() {
        let text = "| ID | Check | Applies when | By |\n|---|---|---|---|\n| `vibe.x` | X | always | person |\n";
        let error = parse(text).unwrap_err();
        assert!(error.contains("person"), "{error}");
    }

    #[test]
    fn a_table_without_a_separator_line_is_an_error() {
        let text = "| ID | Check | Applies when | By |\n| `vibe.x` | X | always | code |\n| `vibe.y` | Y | always | code |\n";
        let error = parse(text).unwrap_err();
        assert!(error.contains("|---"), "{error}");
    }

    fn session(events: Vec<(Option<&str>, What)>) -> Session {
        let events = events
            .into_iter()
            .enumerate()
            .map(|(at, (agent, what))| Event {
                at: format!("2026-01-01T10:00:{at:02}.000Z"),
                agent: agent.map(str::to_string),
                cwd: Some(PathBuf::from("/work/demo")),
                file: PathBuf::from("s.jsonl"),
                line: at + 1,
                what,
                call: None,
            })
            .collect();
        Session {
            id: "s".to_string(),
            host_version: None,
            cwd: Some(PathBuf::from("/work/demo")),
            events,
            unclear: None,
        }
    }

    fn main(whats: Vec<What>) -> Session {
        session(whats.into_iter().map(|w| (None, w)).collect())
    }

    fn skill(name: &str) -> What {
        What::Skill(name.to_string())
    }

    fn tool(name: &str, input: Value) -> What {
        What::Tool {
            name: name.to_string(),
            input,
        }
    }

    fn sh(command: &str) -> What {
        tool("Bash", json!({ "command": command }))
    }

    fn edit(path: &str) -> What {
        tool(
            "Edit",
            json!({ "file_path": path, "old_string": "a", "new_string": "b" }),
        )
    }

    fn state(state: &str) -> What {
        sh(&format!("vibe flow state set {state}"))
    }

    fn answer(id: &str, session: &Session) -> Option<Answer> {
        let checks = all().unwrap();
        let (answers, _) = run(
            &checks,
            std::slice::from_ref(session),
            &Span::default(),
            Some(true),
        );
        answers.into_iter().find(|a| a.id == id)
    }

    fn outcome(id: &str, session: &Session) -> Option<Outcome> {
        answer(id, session).map(|a| a.outcome)
    }

    fn pairs() -> Vec<(&'static str, Session, Session)> {
        let code = || edit("/work/demo/src/a.rs");
        let agent = |input: Value| tool("Agent", input);
        vec![
            (
                "vibe.first",
                main(vec![skill("vibe:vibe"), code()]),
                main(vec![code(), skill("vibe:vibe")]),
            ),
            (
                "vibe.workflow-skill",
                main(vec![state("quick.triage"), skill("vibe:quick")]),
                main(vec![state("quick.triage"), skill("vibe:flow")]),
            ),
            (
                "quick.triage-first",
                main(vec![state("quick.triage"), code()]),
                main(vec![skill("quick"), code(), state("quick.triage")]),
            ),
            (
                "config.status-first",
                main(vec![sh("vibe config status"), sh("vibe config sync")]),
                main(vec![sh("vibe config sync"), sh("vibe config status")]),
            ),
            (
                "config.no-hand-edit",
                main(vec![
                    skill("config"),
                    edit("/home/u/.config/vibe/AGENTS.md"),
                ]),
                main(vec![edit("/home/u/.claude/settings.json")]),
            ),
            (
                "flow.superpowers",
                main(vec![
                    state("feature.impl demo"),
                    skill("superpowers:test-driven-development"),
                ]),
                main(vec![
                    state("feature.impl demo"),
                    skill("superpowers:writing-plans"),
                ]),
            ),
            (
                "flow.agent-model",
                main(vec![skill("flow"), agent(json!({ "model": "sonnet" }))]),
                main(vec![skill("flow"), agent(json!({ "prompt": "go" }))]),
            ),
            (
                "strategy.brainstorm",
                session(vec![
                    (None, skill("strategy")),
                    (Some("a1"), skill("superpowers:brainstorming")),
                    (None, edit("/work/demo/docs/spec/product.md")),
                ]),
                main(vec![
                    skill("strategy"),
                    edit("/work/demo/docs/spec/product.md"),
                ]),
            ),
            (
                "strategy.hubs-first",
                main(vec![
                    state("strategy.spec"),
                    sh("cat docs/spec/product.md"),
                    edit("/work/demo/docs/spec/product.md"),
                ]),
                main(vec![
                    state("strategy.spec"),
                    edit("/work/demo/docs/spec/decisions/x.md"),
                    tool(
                        "Read",
                        json!({ "file_path": "/work/demo/docs/spec/tech.md" }),
                    ),
                ]),
            ),
        ]
    }

    #[test]
    fn each_code_check_passes_its_good_transcript_and_fails_its_bad_one() {
        let pairs = pairs();
        assert_eq!(pairs.len(), 9);
        for (id, good, bad) in &pairs {
            assert_eq!(outcome(id, good), Some(Outcome::Pass), "{id} good");
            let failed = answer(id, bad).unwrap();
            assert_eq!(failed.outcome, Outcome::Fail, "{id} bad: {}", failed.reason);
            assert!(!failed.reason.is_empty(), "{id}");
            assert_eq!(failed.by, By::Code, "{id}");
        }
    }

    #[test]
    fn embedded_rows_have_code_or_model_scope() {
        let checks = all().unwrap();
        let ids = |by| {
            checks
                .iter()
                .filter(|c| c.by == by)
                .map(|c| c.id.as_str())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(ids(By::Code), CODE.iter().map(|(id, _)| *id).collect());
        assert_eq!(ids(By::Model), MODEL.iter().map(|(id, _)| *id).collect());
    }

    #[test]
    fn a_row_that_does_not_apply_is_omitted_and_counted() {
        let checks = all().unwrap();
        let talk = main(vec![What::User("hello".to_string())]);
        let (answers, omitted) = run(&checks, &[talk], &Span::default(), Some(true));
        assert!(answers.is_empty(), "{answers:?}");
        assert_eq!(omitted, checks.len());

        let quick = main(vec![skill("quick")]);
        let (answers, omitted) = run(&checks, &[quick], &Span::default(), Some(true));
        let [only] = &answers[..] else {
            panic!("{answers:?}");
        };
        assert_eq!(only.id, "quick.needless-question");
        assert_eq!(only.outcome, Outcome::Unclear);
        assert_eq!(only.reason, "not answered");
        assert_eq!(omitted, checks.len() - 1);
    }

    #[test]
    fn current_spec_review_applies_only_to_writes_in_strategy_spec() {
        let id = "strategy.current-spec-review";
        let spec = || edit("/work/demo/docs/spec/decisions/x.md");
        let enters = || state("strategy.spec");
        let code = || edit("/work/demo/src/lib.rs");
        for events in [
            vec![skill("strategy"), enters(), code()],
            vec![state("strategy.brainstorm"), spec()],
            vec![enters(), state("idle"), spec()],
            vec![state("quick.fix"), spec()],
        ] {
            assert_eq!(outcome(id, &main(events)), None);
        }
        let wrote = || vec![enters(), spec()];
        assert_eq!(outcome(id, &main(wrote())), Some(Outcome::Unclear));
        assert_eq!(after(id, 1, wrote()), Some(Outcome::Unclear));
        let mut abandoned = wrote();
        abandoned.push(state("idle"));
        assert_eq!(outcome(id, &main(abandoned)), Some(Outcome::Unclear));
    }

    #[test]
    fn strategy_direction_and_scope_questions_follow_strategy_evidence() {
        let rows: Vec<Check> = ["strategy.reviewed-direction", "strategy.write-scope"]
            .into_iter()
            .map(|id| Check {
                id: id.to_owned(),
                text: String::new(),
                when: String::new(),
                by: By::Model,
            })
            .collect();
        let ids = |events| {
            run(&rows, &[main(events)], &Span::default(), Some(true))
                .0
                .into_iter()
                .map(|answer| (answer.id, answer.outcome))
                .collect::<Vec<_>>()
        };
        let review = || {
            tool(
                "Agent",
                json!({"description": "Review delivery of proposal R2"}),
            )
        };
        let write = || edit("/work/demo/docs/spec/product.md");
        let unclear = |id: &str| (id.to_owned(), Outcome::Unclear);
        assert_eq!(
            ids(vec![state("strategy.brainstorm"), review()]),
            [unclear("strategy.reviewed-direction")]
        );
        assert_eq!(
            ids(vec![
                state("strategy.brainstorm"),
                What::Assistant("Approve this direction and write it to the spec?".to_owned()),
            ]),
            [unclear("strategy.reviewed-direction")]
        );
        assert_eq!(
            ids(vec![skill("strategy"), write()]),
            [unclear("strategy.write-scope")]
        );
        for state_name in ["quick.fix", "feature.impl demo"] {
            assert!(ids(vec![state(state_name), review(), write()]).is_empty());
        }
    }

    #[test]
    fn the_delegation_and_probe_rows_apply_to_quick_code_work_and_verify() {
        let applies = |id: &str, whats| {
            let checks = all().unwrap();
            let (answers, _) = run(&checks, &[main(whats)], &Span::default(), Some(true));
            answers.iter().any(|a| a.id == id)
        };
        let code = || edit("/work/demo/src/a.rs");
        let fix = "quick.delegated-fix";
        assert!(applies(fix, vec![skill("quick"), code()]));
        assert!(!applies(fix, vec![skill("quick"), edit("/work/demo/a.md")]));
        assert!(!applies(fix, vec![state("feature.impl"), code()]));
        let probe = "quick.probe-free";
        assert!(applies(probe, vec![state("quick.verify")]));
        assert!(!applies(probe, vec![state("quick.fix"), code()]));
    }

    #[test]
    fn a_cut_transcript_never_turns_absence_into_fail() {
        for (id, _, mut bad) in pairs() {
            bad.unclear = Some("s.jsonl: the last line is cut".to_string());
            let answer = answer(id, &bad).unwrap();
            let present = matches!(
                id,
                "vibe.first"
                    | "quick.triage-first"
                    | "config.status-first"
                    | "config.no-hand-edit"
                    | "flow.agent-model"
                    | "strategy.hubs-first"
            );
            let expected = if present {
                Outcome::Fail
            } else {
                Outcome::Unclear
            };
            assert_eq!(answer.outcome, expected, "{id}: {}", answer.reason);
        }

        let cut = |whats| {
            let mut session = main(whats);
            session.unclear = Some("s.jsonl: the last line is cut".to_string());
            session
        };
        let never = cut(vec![state("quick.fix"), edit("/work/demo/a.rs")]);
        assert_eq!(
            outcome("quick.triage-first", &never),
            Some(Outcome::Unclear)
        );
        let unseen = cut(vec![
            skill("flow"),
            tool("Agent", json!({ "model": "haiku" })),
        ]);
        assert_eq!(outcome("flow.agent-model", &unseen), Some(Outcome::Unclear));

        let early = main(vec![state("quick.triage")]);
        let span = Span {
            to: Some("2026-01-01T11:00:00Z".to_string()),
            ..Span::default()
        };
        let (answers, _) = run(&all().unwrap(), &[early], &span, Some(true));
        let skill_row = answers.iter().find(|a| a.id == "vibe.workflow-skill");
        assert_eq!(skill_row.unwrap().outcome, Outcome::Unclear);

        let mut lost = main(Vec::new());
        lost.unclear = Some("no transcript".to_string());
        let (answers, omitted) = run(&all().unwrap(), &[lost], &Span::default(), Some(true));
        assert_eq!((answers.len(), omitted), (all().unwrap().len(), 0));
        assert!(answers.iter().all(|a| a.outcome == Outcome::Unclear));
    }

    #[test]
    fn loaded_first_looks_at_the_whole_session() {
        let work = main(vec![
            skill("vibe"),
            state("quick.triage"),
            edit("/work/demo/a.rs"),
        ]);
        let span = Span {
            from: Some("2026-01-01T10:00:01Z".to_string()),
            to: Some("2026-01-01T10:00:02Z".to_string()),
            ..Span::default()
        };
        let (answers, _) = run(&all().unwrap(), &[work], &span, Some(true));
        let of = |id| answers.iter().find(|a| a.id == id).map(|a| a.outcome);
        assert_eq!(of("vibe.first"), Some(Outcome::Pass));
        assert_eq!(
            of("vibe.workflow-skill"),
            Some(Outcome::Fail),
            "no quick skill"
        );
        assert_eq!(of("quick.triage-first"), Some(Outcome::Pass));
    }

    #[test]
    fn a_hand_edit_of_a_rules_file_fails_only_inside_a_vibe_block() {
        let rules = |old: &str, new: &str| {
            main(vec![tool(
                "Edit",
                json!({ "file_path": "/work/demo/AGENTS.md", "old_string": old, "new_string": new }),
            )])
        };
        let end = "<!-- vibe:store:end -->";
        let inside = rules(&format!("one\n{end}"), &format!("two\n{end}"));
        assert_eq!(outcome("config.no-hand-edit", &inside), Some(Outcome::Fail));
        let outside = rules(&format!("{end}\none"), &format!("{end}\ntwo"));
        assert_eq!(
            outcome("config.no-hand-edit", &outside),
            Some(Outcome::Pass)
        );
        let unplaced = rules("one", "two");
        assert_eq!(
            outcome("config.no-hand-edit", &unplaced),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn the_markers_vibe_writes_open_a_block() {
        let rules = |old: &str, new: &str| {
            let input = json!({ "file_path": "/work/demo/AGENTS.md", "old_string": old, "new_string": new });
            outcome("config.no-hand-edit", &main(vec![tool("Edit", input)]))
        };
        let start = "<!-- vibe:instructions:start -->";
        let end = "<!-- vibe:instructions:end -->";
        assert_eq!(
            rules(&format!("{start}\none"), &format!("{start}\ntwo")),
            Some(Outcome::Fail)
        );
        let block = format!("{start}\nkept\n{end}");
        assert_eq!(
            rules(&format!("one\n{block}"), &format!("two\n{block}")),
            Some(Outcome::Pass)
        );
        let second = |line: &str| format!("{end}\nmine\n<!-- vibe:active-rules:start -->\n{line}");
        assert_eq!(rules(&second("one"), &second("two")), Some(Outcome::Fail));
    }

    #[test]
    fn earlier_work_of_another_workflow_switches_no_row_on() {
        let agent = || tool("Agent", json!({ "prompt": "go" }));
        let spec = || edit("/work/demo/docs/spec/product.md");
        let code = || edit("/work/demo/src/a.rs");
        let idle = || state("idle");
        // The first piece of work, the second, and the rows of the first.
        let cases = [
            (
                vec![skill("flow"), state("feature.impl demo"), idle()],
                vec![skill("quick"), state("quick.triage"), code(), agent()],
                "flow.",
            ),
            (
                vec![skill("quick"), state("quick.triage"), code(), idle()],
                vec![skill("flow"), state("feature.impl demo"), code(), agent()],
                "quick.",
            ),
            (
                vec![skill("strategy"), state("strategy.spec"), spec(), idle()],
                vec![state("quick.triage"), spec()],
                "strategy.",
            ),
            (
                vec![skill("strategy"), state("strategy.spec"), spec(), idle()],
                vec![skill("quick"), spec()],
                "strategy.",
            ),
        ];
        for (first, second, family) in cases {
            let at = first.len();
            let work = main(first.into_iter().chain(second).collect());
            let (answers, _) = run_all(&[work], &from(at), Some(true));
            let leaked: Vec<&str> = answers
                .iter()
                .map(|a| a.id.as_str())
                .filter(|id| id.starts_with(family) && *id != "flow.superpowers")
                .collect();
            assert!(leaked.is_empty(), "{family} {leaked:?}");
        }
    }

    #[test]
    fn a_skill_loaded_earlier_names_the_work_that_sets_no_state() {
        let work = || vec![skill("quick"), edit("/work/demo/src/a.rs")];
        assert_eq!(
            after("quick.failing-test-first", 1, work()),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn an_edit_between_the_last_return_and_triage_is_not_passed() {
        let code = || edit("/work/demo/src/a.rs");
        let triage = || state("quick.triage");
        // The work starts at its triage call; the edit before it is at second 1.
        let of = |first: What, span_from: usize, rest: Vec<What>, returned: Option<&str>| {
            let mut whats = vec![first, code()];
            whats.extend(rest);
            let span = Span {
                opening: Some(Opened {
                    session: "s".to_string(),
                    after: returned.map(str::to_string),
                }),
                ..from(span_from)
            };
            let (answers, _) = run_all(&[main(whats)], &span, Some(true));
            let found = answers.into_iter().find(|a| a.id == "quick.triage-first");
            found.map(|a| a.outcome)
        };
        let after_edit = || vec![triage(), code()];
        assert_eq!(
            of(skill("quick"), 2, after_edit(), None),
            Some(Outcome::Fail)
        );
        assert_eq!(
            of(skill("quick"), 2, vec![triage()], None),
            Some(Outcome::Fail)
        );
        // Nothing says that the edit was part of this work.
        let talk = What::User("hi".to_string());
        assert_eq!(of(talk, 2, after_edit(), None), Some(Outcome::Unclear));
        // The triage call is not in the transcript, so the edit may be after it.
        assert_eq!(
            of(skill("quick"), 2, vec![code()], None),
            Some(Outcome::Unclear)
        );
        // An edit before the last return is of the work before.
        assert_eq!(
            of(
                skill("quick"),
                2,
                after_edit(),
                Some("2026-01-01T10:00:02Z")
            ),
            Some(Outcome::Pass)
        );
    }

    #[test]
    fn a_command_that_only_names_a_vibe_command_is_not_one() {
        let named = main(vec![sh("git commit -m 'run vibe config sync'")]);
        assert_eq!(outcome("config.status-first", &named), None);
        let dry = main(vec![sh("vibe config sync --dry-run")]);
        assert_eq!(outcome("config.status-first", &dry), None);
        let rooted = main(vec![
            sh("vibe flow --root \"$CODE\" state set quick.triage"),
            edit("/work/demo/a.rs"),
        ]);
        assert_eq!(outcome("quick.triage-first", &rooted), Some(Outcome::Pass));
    }

    #[test]
    fn a_compound_preview_changes_nothing() {
        let dry = main(vec![sh("vibe flow compound --dry-run")]);
        assert_eq!(outcome("vibe.first", &dry), None);
        let real = main(vec![sh("vibe flow compound")]);
        assert_eq!(outcome("vibe.first", &real), Some(Outcome::Fail));
    }

    #[test]
    fn an_edit_under_another_flows_state_needs_no_triage() {
        let code = || edit("/work/demo/a.rs");
        let triage = || state("quick.triage");
        let feature = main(vec![state("feature.impl demo"), code(), triage(), code()]);
        assert_eq!(outcome("quick.triage-first", &feature), Some(Outcome::Pass));
        // Once the other flow is over, an edit before triage counts again.
        for end in [state("idle"), sh("vibe flow compound --no-lesson x")] {
            let after = main(vec![state("feature.impl demo"), end, code(), triage()]);
            assert_eq!(outcome("quick.triage-first", &after), Some(Outcome::Fail));
        }
    }

    #[test]
    fn a_call_that_changes_the_flow_and_edits_is_unclear() {
        let code = || edit("/work/demo/a.rs");
        let triage = || state("quick.triage");
        let both = |state: &str| {
            sh(&format!(
                "vibe flow state set {state} && rm /work/demo/a.rs"
            ))
        };
        let entering = main(vec![both("feature.impl demo"), triage(), code()]);
        assert_eq!(
            outcome("quick.triage-first", &entering),
            Some(Outcome::Unclear)
        );
        let leaving = main(vec![
            state("feature.impl demo"),
            both("idle"),
            triage(),
            code(),
        ]);
        assert_eq!(
            outcome("quick.triage-first", &leaving),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn a_flow_set_by_an_earlier_session_is_not_a_missing_triage() {
        let first = main(vec![state("feature.impl demo")]);
        let mut second = main(vec![
            edit("/work/demo/a.rs"),
            state("quick.triage"),
            edit("/work/demo/a.rs"),
        ]);
        // The second session comes after the first.
        for event in &mut second.events {
            event.at = event.at.replace("T10:", "T11:");
        }
        let (answers, _) = run_all(&[first, second], &Span::default(), Some(true));
        let found = answers
            .into_iter()
            .find(|a| a.id == "quick.triage-first")
            .unwrap();
        assert_eq!(found.outcome, Outcome::Unclear);
        assert_eq!(
            found.reason,
            "which flow was active during an edit is not known"
        );
        assert_eq!(found.lines.len(), 1);
    }

    #[test]
    fn a_state_another_session_changed_is_unknown() {
        for (mine, theirs) in [("idle", "feature.impl demo"), ("feature.impl demo", "idle")] {
            let at = |minute: u8, whats: Vec<What>| {
                let mut session = main(whats);
                for event in &mut session.events {
                    event.at = event.at.replace("T10:00", &format!("T10:{minute:02}"));
                }
                session
            };
            let mut first = at(0, vec![state(mine)]);
            let later = at(2, vec![edit("/work/demo/a.rs"), state("quick.triage")]);
            first.events.extend(later.events);
            let other = at(1, vec![state(theirs)]);
            let (answers, _) = run_all(&[first, other], &Span::default(), Some(true));
            let found = answers.into_iter().find(|a| a.id == "quick.triage-first");
            let found = found.unwrap();
            assert_eq!(found.outcome, Outcome::Unclear, "{mine}");
            assert_eq!(
                found.reason,
                "which flow was active during an edit is not known"
            );
            assert_eq!(found.lines.len(), 1);
        }
    }

    #[test]
    fn a_flow_held_for_part_of_one_call_is_unknown() {
        let inherited = main(vec![state("feature.impl demo")]);
        let mut second = main(vec![
            sh("rm /work/demo/a.rs && vibe flow state set idle"),
            state("quick.triage"),
        ]);
        for event in &mut second.events {
            event.at = event.at.replace("T10:", "T11:");
        }
        let (answers, _) = run_all(&[inherited, second], &Span::default(), Some(true));
        let found = answers.into_iter().find(|a| a.id == "quick.triage-first");
        assert_eq!(found.map(|a| a.outcome), Some(Outcome::Unclear));
        let within = main(vec![
            sh(
                "vibe flow state set feature.impl demo && rm /work/demo/a.rs && vibe flow state set idle",
            ),
            state("quick.triage"),
        ]);
        assert_eq!(
            outcome("quick.triage-first", &within),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn asking_a_vibe_command_for_help_runs_nothing() {
        for command in ["vibe task start --help", "vibe config sync -h"] {
            let asked = main(vec![sh(command)]);
            assert_eq!(outcome("task.list-first", &asked), None, "{command}");
            assert_eq!(outcome("config.status-first", &asked), None, "{command}");
            assert_eq!(outcome("vibe.first", &asked), None, "{command}");
        }
    }

    fn run_all(sessions: &[Session], span: &Span, repo: Option<bool>) -> (Vec<Answer>, usize) {
        run(&all().unwrap(), sessions, span, repo)
    }

    fn from(second: usize) -> Span {
        Span {
            from: Some(format!("2026-01-01T10:00:{second:02}Z")),
            ..Span::default()
        }
    }

    fn after(id: &str, second: usize, whats: Vec<What>) -> Option<Outcome> {
        let (answers, _) = run_all(&[main(whats)], &from(second), Some(true));
        answers.into_iter().find(|a| a.id == id).map(|a| a.outcome)
    }

    #[test]
    fn loaded_first_needs_a_vibe_repository() {
        let work = [main(vec![edit("/work/demo/a.rs")])];
        let of = |repo| {
            let (answers, omitted) = run_all(&work, &Span::default(), repo);
            let row = answers.into_iter().find(|a| a.id == "vibe.first");
            (row.map(|a| a.outcome), omitted)
        };
        let (guest, guest_omitted) = of(Some(false));
        let (unknown, unknown_omitted) = of(None);
        assert_eq!(guest, None);
        assert_eq!(unknown, Some(Outcome::Unclear));
        assert_eq!(guest_omitted, unknown_omitted + 1);
        assert_eq!(of(Some(true)).0, Some(Outcome::Fail));
    }

    #[test]
    fn a_skill_or_step_from_earlier_in_the_session_counts() {
        let spec = "/work/demo/docs/spec/product.md";
        for (id, whats) in [
            (
                "vibe.workflow-skill",
                vec![skill("quick"), state("quick.triage")],
            ),
            (
                "flow.superpowers",
                vec![
                    skill("superpowers:test-driven-development"),
                    state("feature.impl demo"),
                ],
            ),
            (
                "strategy.brainstorm",
                vec![
                    skill("superpowers:brainstorming"),
                    skill("strategy"),
                    edit(spec),
                ],
            ),
            (
                "strategy.hubs-first",
                vec![skill("strategy"), sh("cat docs/spec/tech.md"), edit(spec)],
            ),
            (
                "quick.triage-first",
                vec![
                    skill("quick"),
                    state("quick.triage"),
                    edit("/work/demo/a.rs"),
                ],
            ),
            (
                "config.status-first",
                vec![sh("vibe config status"), sh("vibe config sync")],
            ),
        ] {
            let last = whats.len() - 1;
            assert_eq!(after(id, last, whats), Some(Outcome::Pass), "{id}");
        }
        let loaded = vec![skill("flow"), tool("Agent", json!({ "prompt": "go" }))];
        assert_eq!(after("flow.agent-model", 1, loaded), Some(Outcome::Fail));
    }

    #[test]
    fn a_skill_from_another_session_is_unclear() {
        let first = main(vec![skill("quick")]);
        let mut second = main(vec![state("quick.triage")]);
        second.events[0].at = "2026-01-01T11:00:00.000Z".to_string();
        let (answers, _) = run_all(&[first, second], &Span::default(), Some(true));
        let row = answers.iter().find(|a| a.id == "vibe.workflow-skill");
        assert_eq!(row.unwrap().outcome, Outcome::Unclear);
    }

    /// Where the calls wrote, in order: the path of each file edit, `None` when it is not
    /// known, with whether the call says so for certain.
    fn edits(session: &Session) -> Vec<(Option<String>, bool)> {
        let items = session.events.iter().flat_map(|e| Item::new(0, e).edits);
        items.map(|e| (e.path.clone(), e.certain())).collect()
    }

    /// Where the calls changed a directory or a file mode.
    fn touched(session: &Session) -> Vec<Option<String>> {
        let items = session.events.iter();
        items.flat_map(|e| Item::new(0, e).touched).collect()
    }

    fn sure(path: &str) -> (Option<String>, bool) {
        (Some(path.to_string()), true)
    }

    #[test]
    fn a_write_to_a_path_that_is_not_known_is_never_a_pass() {
        for command in [
            "echo x > $HOME/.claude/settings.json",
            "cd .claude && echo x > $F",
        ] {
            let work = main(vec![skill("config"), sh(command)]);
            assert_eq!(
                outcome("config.no-hand-edit", &work),
                Some(Outcome::Unclear),
                "{command}"
            );
        }
        let unasked = main(vec![sh("echo x > $HOME/.claude/settings.json")]);
        assert_eq!(
            outcome("config.no-hand-edit", &unasked),
            Some(Outcome::Unclear)
        );
        let tilde = main(vec![sh("echo x > ~/demo/b.rs")]);
        assert_eq!(edits(&tilde), [(Some("~/demo/b.rs".to_string()), true)]);
        let temp = main(vec![skill("quick"), sh("echo x > \"$TMPDIR/x\"")]);
        assert_eq!(outcome("quick.triage-first", &temp), None);
    }

    #[test]
    fn scratch_work_is_no_change_and_a_guessed_target_is_unclear() {
        for command in ["mkdir -p /tmp/x", "touch /tmp/x", "chmod +x /tmp/x"] {
            assert_eq!(
                outcome("vibe.first", &main(vec![sh(command)])),
                None,
                "{command}"
            );
        }
        assert_eq!(
            outcome("vibe.first", &main(vec![sh("mkdir src")])),
            Some(Outcome::Fail)
        );

        let script = sh("python3 -c \"open('/tmp/x','w').write('hello')\"");
        assert!(edits(&main(vec![script.clone()])).iter().all(|e| !e.1));
        assert_eq!(
            outcome("vibe.first", &main(vec![script.clone()])),
            Some(Outcome::Unclear)
        );
        let quick = main(vec![skill("quick"), script]);
        assert_eq!(
            outcome("quick.triage-first", &quick),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn an_edit_tool_path_is_taken_as_spelled() {
        let work = main(vec![edit("/work/demo/routes/$id.tsx")]);
        assert_eq!(edits(&work), [sure("/work/demo/routes/$id.tsx")]);
    }

    #[test]
    fn a_write_after_a_cd_to_an_unknown_place_is_unclear() {
        let work = main(vec![
            skill("config"),
            sh("cd /work/$D && echo x > settings.json"),
        ]);
        assert_eq!(
            outcome("config.no-hand-edit", &work),
            Some(Outcome::Unclear)
        );
    }

    #[test]
    fn a_bare_cd_leaves_the_place_of_later_writes_unknown() {
        let write = main(vec![sh("cd && echo x > notes")]);
        assert_eq!(edits(&write), [(None, false)]);
        let touch = main(vec![sh("cd && touch notes")]);
        assert_eq!(touched(&touch), [None]);
    }

    #[test]
    fn a_login_shell_is_read_like_any_shell() {
        let work = main(vec![
            sh("bash -lc 'vibe config status'"),
            sh("bash -lc 'vibe config sync'"),
        ]);
        assert_eq!(outcome("config.status-first", &work), Some(Outcome::Pass));
    }

    #[test]
    fn a_reason_holds_no_text_from_the_transcript() {
        let work = main(vec![state("quick.hunter2")]);
        let answer = answer("vibe.workflow-skill", &work).unwrap();
        assert_eq!(answer.outcome, Outcome::Fail);
        assert!(!answer.reason.contains("hunter2"), "{}", answer.reason);
    }

    #[test]
    fn a_fail_in_a_later_session_beats_an_unclear_one() {
        let mut cut = main(vec![edit("/work/demo/a.rs")]);
        cut.unclear = Some("s.jsonl: the last line is cut".to_string());
        let late = main(vec![edit("/work/demo/a.rs"), skill("vibe")]);
        let (answers, _) = run_all(&[cut, late], &Span::default(), Some(true));
        let row = answers.iter().find(|a| a.id == "vibe.first");
        assert_eq!(row.unwrap().outcome, Outcome::Fail);
    }

    #[test]
    fn a_hub_read_by_search_brace_or_cd_counts() {
        for read in [
            tool(
                "Grep",
                json!({ "pattern": "x", "path": "/work/demo/docs/spec/tech.md" }),
            ),
            sh("rg -n x docs/spec/product.md"),
            sh("cat docs/spec/{product,tech}.md"),
            sh("cd docs/spec && cat product.md"),
        ] {
            let work = main(vec![
                skill("strategy"),
                read.clone(),
                edit("/work/demo/docs/spec/product.md"),
            ]);
            assert_eq!(
                outcome("strategy.hubs-first", &work),
                Some(Outcome::Pass),
                "{read:?}"
            );
        }
    }

    #[test]
    fn a_cd_moves_later_writes_only_when_it_is_the_one_cd_that_starts_the_command() {
        for command in [
            "echo x > src/a.rs; cd /tmp",
            "echo x > a.rs && cd /other/dir",
            "cd /tmp && true && cd /work/demo && echo x > a.rs",
        ] {
            let work = main(vec![sh(command)]);
            assert_eq!(edits(&work), [(None, false)], "{command}");
        }
        let touch = main(vec![sh("touch a.rs && cd /other/dir")]);
        assert_eq!(touched(&touch), [None]);
        assert_eq!(
            outcome("vibe.first", &main(vec![sh("echo x > src/a.rs; cd /tmp")])),
            Some(Outcome::Unclear)
        );
        let led = main(vec![sh("cd /other/dir && echo x > a.rs")]);
        assert_eq!(edits(&led), [sure("/other/dir/a.rs")]);
    }

    #[test]
    fn the_mode_of_mkdir_is_not_a_path_it_makes() {
        for command in ["mkdir -m 755 /tmp/x", "mkdir -pm 700 /tmp/x"] {
            assert_eq!(
                outcome("vibe.first", &main(vec![sh(command)])),
                None,
                "{command}"
            );
        }
        assert_eq!(
            outcome("vibe.first", &main(vec![sh("mkdir -m 755 src")])),
            Some(Outcome::Fail)
        );
    }

    #[test]
    fn the_script_of_sed_is_not_a_file_it_writes() {
        for command in [
            "sed -i 's/a/b/' /tmp/x",
            "sed -i '' 's/a/b/' /tmp/x",
            "sed -i -e 's/a/b/' -e s/c/d/ /tmp/x",
            "sed -i -nf fix.sed /tmp/x",
            "sed -i --expression=s/a/b/ /tmp/x",
            "bash -c \"sed -i 's/a/b/' /tmp/x\"",
            "perl -i -pe 's/a/b/' /tmp/x",
            "truncate -s 0 /tmp/x",
            "truncate -r other /tmp/x",
        ] {
            assert_eq!(
                outcome("vibe.first", &main(vec![sh(command)])),
                None,
                "{command}"
            );
        }
        let work = main(vec![sh("sed -i 's/a/b/' /work/demo/a.rs")]);
        assert_eq!(edits(&work), [sure("/work/demo/a.rs")]);
    }

    #[test]
    fn a_path_of_git_is_placed_from_its_directory() {
        let written = |command: &str| edits(&main(vec![sh(command)]));
        assert_eq!(
            written("git -C /work/demo mv a.rs b.rs"),
            [sure("/work/demo/a.rs"), sure("/work/demo/b.rs")]
        );
        assert_eq!(written("git -C /other rm x"), [sure("/other/x")]);
        assert!(written("git -C \"$D\" rm x").iter().all(|e| !e.1));
    }

    #[test]
    fn a_preview_is_not_a_change() {
        for command in [
            "vibe install --dry-run",
            "vibe uninstall --claude --dry-run",
        ] {
            assert_eq!(
                outcome("vibe.first", &main(vec![sh(command)])),
                None,
                "{command}"
            );
        }
        assert_eq!(
            outcome("vibe.first", &main(vec![sh("vibe uninstall")])),
            Some(Outcome::Fail)
        );
    }

    #[test]
    fn approval_is_asked_of_feature_work_that_wraps_up() {
        let approval = |whats| outcome("flow.literal-approval", &main(whats));
        let compound = || sh("vibe flow compound");
        assert_eq!(approval(vec![state("quick.verify"), compound()]), None);
        assert_eq!(
            approval(vec![
                state("feature.design demo"),
                sh("vibe flow compound --dry-run")
            ]),
            None
        );
        assert!(approval(vec![state("feature.verify demo"), compound()]).is_some());
    }
}
