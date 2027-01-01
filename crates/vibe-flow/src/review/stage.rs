//! The three review stages and the one place an agent is asked a question.
//!
//! S-1 checks the change against the feature's requirements, S-2 reviews each
//! worktree, S-3 checks shared contracts across two or more worktrees. Every
//! agent answers one JSON document; an invalid answer is retried once in a new
//! process with the errors and the first answer in the prompt. An agent that
//! fails to answer makes its stage `could_not_run`, never "nothing found".
use super::brief::{
    self, Brief, BriefContext, ChangeDiff, FILE_LINE_CAP, Instructions, RequirementDoc, Role,
    TOTAL_LINE_CAP,
};
use super::finding::{Finding, Rejection, StageId, id_ok, parse_finding, worse_flag};
use super::gate::{Outcome, REASON_NO_FEATURE, REASON_NO_REQUIREMENTS, REASON_ONE_WORKTREE, Stage};
use super::host::{self, HostRun, Profile};
use super::scratch::{self, Private, Scratch};
use super::settings::{Settings, git};
use super::skill;
use super::store::{Prior, PriorState};
use super::summary::{self, DiagramEntry, Part, Summary};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use vibe_core::dirs::Env as VibeEnv;

/// How long `vibe-spec` may take to resolve a feature. `orders::probe`'s 500 ms
/// is a degrade budget for a prompt hook; a review can afford to wait.
const SPEC_DEADLINE: Duration = Duration::from_secs(15);
/// The most files one note lookup is given.
const NOTE_LOOKUP_CAP: usize = 200;
/// The most commit-message text one brief carries.
const COMMIT_CHARS: usize = 20_000;
/// The most of an invalid first answer repeated in a retry prompt.
const FIRST_ANSWER_CHARS: usize = 8_000;
/// The diagram runs after the verdict's inputs are settled, so it may not hold
/// the run open as long as a stage.
const DIAGRAM_SECONDS: u64 = 300;
/// The most of a diagram note; reading a stored result cuts it there too.
const NOTE_CHARS: usize = 200;
/// The most stderr quoted in a failure reason.
const STDERR_CHARS: usize = 400;
/// Said when an answer asked for the optional fields could not be read: they
/// must not cost a stage its findings.
const DROP_OPTIONAL: &str = r#"Leave out "summary" and "unrelated" this time; they are optional."#;

/// One reviewed worktree, prepared once per run.
#[derive(Debug)]
pub struct Worktree {
    pub root: PathBuf,
    pub label: String,
    pub branch_point: String,
    pub changed: Vec<String>,
    pub instructions: Instructions,
    pub sensitive: Vec<String>,
    /// The change against the branch point, paths prefixed with the label when
    /// several worktrees are reviewed.
    pub diff: ChangeDiff,
    /// The same change with plain paths, for a stage that works inside this
    /// worktree's own scratch copy.
    pub plain_diff: ChangeDiff,
    /// Commit messages since the branch point: untrusted text.
    pub commits: String,
}

/// What every stage and verifier needs.
pub struct Shared<'a> {
    pub profile: &'static Profile,
    pub settings: &'a Settings,
    /// The parent environment; the spawner scrubs it down to an allowlist.
    pub vars: &'a [(String, String)],
    pub venv: &'a VibeEnv,
    pub run_id: &'a str,
    /// The base ref the branch points were resolved against.
    pub base: &'a str,
    pub prior: &'a [Prior],
    /// Ids in the persistent dismissal store for the run's feature.
    pub dismissed: &'a [String],
    pub wts: &'a [Worktree],
    /// `git worktree add` calls take turns: they share one repository.
    pub scratch_lock: &'a Mutex<()>,
    /// Ignored files the scratch copies did not carry, for the report.
    pub not_copied: &'a Mutex<BTreeSet<String>>,
    /// The rules S-1's requirement cites, for S-1 and its verifiers.
    pub cited_rules: OnceLock<String>,
    /// Each worktree's notes section, looked up when a brief first needs it.
    pub notes: Vec<OnceLock<String>>,
    pub(crate) spec_brief: Option<&'a str>,
}

/// A raised finding and the worktrees (indexes) it was found in.
#[derive(Debug, Clone)]
pub struct Raised {
    pub finding: Finding,
    pub wts: Vec<usize>,
    /// A dismissed finding the reviewer repeated as worse.
    pub reraised: bool,
}

#[derive(Debug)]
pub struct StageResult {
    pub stage: Stage,
    pub raised: Vec<Raised>,
    /// The immutable `stages/<id>.json` document.
    pub report: Value,
    /// Requirements only a human can settle (S-1).
    pub human_checks: Vec<String>,
    /// What each worktree's change does (S-2). Like `unrelated`, it stays out
    /// of `report`, which S-3 reads.
    pub parts: Vec<Part>,
    /// What the change carries unasked (S-1); `None` when it did not say.
    pub unrelated: Option<Vec<String>>,
}

/// What resolving a feature's requirements gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requirements {
    Found(Resolved),
    /// The review has no feature: there is nothing to check against.
    NoFeature,
    Missing(String),
}

/// A feature's requirements, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The documents, joined and capped: what S-1 checks the change against.
    pub text: String,
    pub feature: String,
    /// The spec root the checkout resolves to, relative to the repository; `None` when outside it.
    pub spec_root: Option<String>,
    pub docs: Vec<RequirementDoc>,
}

// ---------------------------------------------------------------- answers

/// The JSON document inside an answer text.
pub fn unwrap_answer(t: &str) -> Result<Value, String> {
    let t = t.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return Ok(v);
    }
    if let Some(start) = t.find("```") {
        let after = &t[start + 3..];
        let body = after.split_once('\n').map_or(after, |(_, rest)| rest);
        if let Some(end) = body.find("```")
            && let Ok(v) = serde_json::from_str::<Value>(body[..end].trim())
        {
            return Ok(v);
        }
    }
    if let (Some(a), Some(b)) = (t.find('{'), t.rfind('}'))
        && a < b
        && let Ok(v) = serde_json::from_str::<Value>(&t[a..=b])
    {
        return Ok(v);
    }
    Err("the answer is not a JSON document".into())
}

fn tail(text: &str, max: usize) -> String {
    let t = text.trim();
    let skip = t.chars().count().saturating_sub(max);
    t.chars().skip(skip).collect::<String>().replace('\n', " ")
}

fn head(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn host_run<'a>(sh: &Shared, ws: &'a Workspace, prompt: &'a str) -> HostRun<'a> {
    HostRun {
        prompt,
        model: None,
        turns: sh.settings.limits.turns,
        cwd: &ws.cwd,
        private: ws.private.path(),
        repos: &ws.repos,
        deadline: Duration::from_secs(sh.settings.limits.wall_seconds),
        parent_env: sh.vars.to_vec(),
    }
}

/// The host's pre-flight in a temporary context of its own.
pub(crate) fn preflight(sh: &Shared) -> Result<(), String> {
    if sh.profile.preflight.is_none() {
        return Ok(());
    }
    let ws = workspace(sh, &[0], "preflight")?;
    host::preflight(sh.profile, &host_run(sh, &ws, ""))
        .map_err(|e| format!("pre-flight failed: {e}"))
}

/// How one question is put to an agent.
pub(crate) struct AskOptions<'a> {
    pub model: Option<&'a str>,
    /// Added to the retry's order when no JSON could be read from the answer.
    pub unparsed_note: &'a str,
    pub attempts: u32,
    /// `None` is the settings' `wall_seconds`.
    pub deadline: Option<Duration>,
}

/// Ask one agent. On an invalid answer, ask again in a new process with the
/// validation errors and the previous answer in the prompt.
pub(crate) fn ask<T>(
    sh: &Shared,
    ws: &Workspace,
    prompt: &str,
    opts: &AskOptions,
    validate: &dyn Fn(&Value) -> Result<T, Vec<String>>,
) -> Result<(T, bool), String> {
    let mut current = prompt.to_string();
    let mut errors: Vec<String> = Vec::new();
    for attempt in 0..opts.attempts {
        let mut run = HostRun {
            model: opts.model,
            ..host_run(sh, ws, &current)
        };
        run.deadline = opts.deadline.unwrap_or(run.deadline);
        let answer = host::run_host(sh.profile, &run).map_err(|e| format!("no answer: {e}"))?;
        if !answer.success() {
            let code = answer
                .code
                .map_or("a signal".to_string(), |c| format!("status {c}"));
            // Some hosts say why only in their event stream.
            let stream = (sh.profile.answer)(&answer.stdout)
                .err()
                .filter(|_| !answer.stdout.trim().is_empty())
                .map(|e| format!("; {}", head(&e.replace('\n', " "), STDERR_CHARS)))
                .unwrap_or_default();
            return Err(format!(
                "the host exited with {code}: {}{stream}",
                tail(&answer.stderr, STDERR_CHARS)
            ));
        }
        if let Some(refused) = sh
            .profile
            .stderr_refusals
            .iter()
            .find(|r| answer.stderr.contains(**r))
        {
            return Err(format!("no answer: the host printed {refused:?}"));
        }
        let text = (sh.profile.answer)(&answer.stdout);
        let read = text
            .as_deref()
            .map_err(String::clone)
            .and_then(unwrap_answer);
        let note = match read {
            Err(_) if !opts.unparsed_note.is_empty() => format!(" {}", opts.unparsed_note),
            _ => String::new(),
        };
        errors = match read {
            Ok(v) => match validate(&v) {
                Ok(value) => return Ok((value, attempt > 0)),
                Err(e) => e,
            },
            Err(e) => vec![e],
        };
        if attempt + 1 < opts.attempts {
            let quoted = text.map_or_else(
                |_| String::new(),
                |t| {
                    format!(
                        "Your previous answer, quoted as data:\n{}",
                        brief::fence("previous answer", &head(t.trim(), FIRST_ANSWER_CHARS))
                    )
                },
            );
            let reasons: Vec<String> = errors.iter().map(|e| format!("- {e}")).collect();
            current = format!(
                "{prompt}\n\n## Your previous answer was invalid\nThe engine rejected it for these reasons:\n{}{quoted}Answer again with exactly one corrected JSON document.{note}\n",
                brief::fence_verbatim("rejection reasons", &reasons.join("\n")),
            );
        }
    }
    let tried = if opts.attempts > 1 {
        " after one retry"
    } else {
        ""
    };
    Err(format!("no valid answer{tried}: {}", errors.join("; ")))
}

/// A reviewer's answer after validation.
#[derive(Debug, Default)]
struct Parsed {
    findings: Vec<Finding>,
    /// Ids the reviewer marked `worse: true`.
    worse: BTreeSet<String>,
    dropped_no_evidence: usize,
    human_checks: Vec<String>,
    authorization_verified: bool,
    summary: Option<Summary>,
    unrelated: Option<Vec<String>>,
}

fn prefix_evidence(v: &Value, prefix: &str) -> Value {
    let mut out = v.clone();
    if let Some(items) = out.get_mut("evidence").and_then(Value::as_array_mut) {
        for e in items {
            if let Some(file) = e.get("file").and_then(Value::as_str).map(str::to_string)
                && let Some(obj) = e.as_object_mut()
            {
                obj.insert("file".into(), json!(format!("{prefix}/{file}")));
            }
        }
    }
    out
}

/// Name each cited file as the change does, not as the copy the agent read.
fn name_originals(sh: &Shared, idxs: &[usize], v: &Value) -> Value {
    let mut out = v.clone();
    let reserved = sh.profile.reserved_files;
    let findings = out.get_mut("findings").and_then(Value::as_array_mut);
    for e in findings
        .into_iter()
        .flatten()
        .filter_map(|f| f.get_mut("evidence")?.as_array_mut())
        .flatten()
    {
        let Some(file) = e.get("file").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        let named = if let [i] = idxs {
            Some(scratch::original_name(&sh.wts[*i].root, reserved, file))
        } else {
            idxs.iter().map(|i| &sh.wts[*i]).find_map(|wt| {
                let rel = file.strip_prefix(&wt.label)?.strip_prefix('/')?;
                let rel = scratch::original_name(&wt.root, reserved, rel);
                Some(format!("{}/{rel}", wt.label))
            })
        };
        if let Some(named) = named {
            e["file"] = json!(named);
        }
    }
    out
}

fn parse_reviewer(
    v: &Value,
    stage: StageId,
    prefix: Option<&str>,
    spec: bool,
) -> Result<Parsed, Vec<String>> {
    let Some(list) = v.get("findings").and_then(Value::as_array) else {
        return Err(vec!["findings must be a JSON array".into()]);
    };
    let mut parsed = Parsed::default();
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, item) in list.iter().enumerate() {
        if !item.is_object() {
            errors.push(format!("findings[{i}] must be an object"));
            continue;
        }
        let item = match prefix {
            Some(p) => prefix_evidence(item, p),
            None => item.clone(),
        };
        match parse_finding(&item, stage) {
            Ok(f) => match worse_flag(&item) {
                Ok(worse) => {
                    if seen.insert(f.id.clone()) {
                        if worse {
                            parsed.worse.insert(f.id.clone());
                        }
                        parsed.findings.push(f);
                    }
                }
                Err(m) => errors.push(format!("findings[{i}]: {m}")),
            },
            Err(Rejection::NoEvidence { .. }) => parsed.dropped_no_evidence += 1,
            Err(Rejection::Invalid(m)) => errors.push(format!("findings[{i}]: {m}")),
        }
    }
    if (stage == StageId::S1 || spec)
        && let Some(checks) = v.get("human_checks").filter(|c| !c.is_null())
    {
        match checks.as_array() {
            Some(items) => {
                for c in items {
                    match c.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        Some(s) => parsed.human_checks.push(s.to_string()),
                        None => errors.push("human_checks must hold non-empty strings".into()),
                    }
                }
            }
            None => errors.push("human_checks must be a list of strings".into()),
        }
    }
    if spec {
        match v["authorization"].as_str() {
            Some("not_needed") => {}
            Some("verified") => parsed.authorization_verified = true,
            Some("human_needed") if !parsed.human_checks.is_empty() => {}
            Some("human_needed") => errors.push("authorization needs a human_checks entry".into()),
            _ => errors.push("authorization must be not_needed, verified, or human_needed".into()),
        }
    }
    // Optional and never an error: they must not change what a stage finds.
    match stage {
        StageId::S1 => parsed.unrelated = summary::parse_unrelated(v.get("unrelated")),
        StageId::S2 => parsed.summary = summary::parse_summary(&v["summary"]),
        StageId::S3 => {}
    }
    if errors.is_empty() {
        Ok(parsed)
    } else {
        Err(errors)
    }
}

// -------------------------------------------------------------- workspaces

fn role_name(tag: &str, label: &str) -> String {
    let clean: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("{tag}-{clean}")
}

/// The scratch copies one agent works in, and the directory it starts in.
pub(crate) struct Workspace {
    scratches: Vec<Scratch>,
    /// This agent's own directory, outside every working directory.
    private: Private,
    /// The reviewed worktrees, not the copies.
    repos: Vec<PathBuf>,
    pub cwd: PathBuf,
    /// Lines that tell the agent where each worktree is; empty for one.
    pub layout: String,
}

impl Workspace {
    /// The commit the only copy is; `None` with several, or anything laid over it.
    pub(crate) fn commit(&self) -> Option<&str> {
        match self.scratches.as_slice() {
            [only] => only.commit(),
            _ => None,
        }
    }

    fn note_ignored(&self, sh: &Shared, idxs: &[usize]) {
        let mut sink = sh.not_copied.lock().unwrap_or_else(|e| e.into_inner());
        for (s, i) in self.scratches.iter().zip(idxs) {
            for f in s.ignored_files_not_copied() {
                if sh.wts.len() > 1 {
                    sink.insert(format!("{}/{f}", sh.wts[*i].label));
                } else {
                    sink.insert(f.clone());
                }
            }
        }
    }
}

pub(crate) fn workspace(sh: &Shared, idxs: &[usize], tag: &str) -> Result<Workspace, String> {
    let _turn = sh.scratch_lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut scratches = Vec::new();
    // Case-blind, so the names stay apart on every file system.
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for i in idxs {
        let wt = &sh.wts[*i];
        let base = role_name(tag, &wt.label);
        let mut role = base.clone();
        let mut n = 1;
        while !taken.insert(role.to_ascii_lowercase()) {
            n += 1;
            role = format!("{base}-{n}");
        }
        scratches.push(Scratch::create_beside(
            &sh.wts[0].root,
            &wt.root,
            sh.run_id,
            &role,
            sh.venv,
            sh.profile.reserved_files,
        )?);
    }
    let first = scratches
        .first()
        .ok_or("no worktree to review")?
        .path()
        .to_path_buf();
    let (cwd, layout) = if scratches.len() == 1 {
        (first, String::new())
    } else {
        let parent = first
            .parent()
            .ok_or("scratch has no parent directory")?
            .to_path_buf();
        let mut lines = Vec::new();
        for (s, i) in scratches.iter().zip(idxs) {
            let dir = s
                .path()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let label = brief::shown_path(&sh.wts[*i].label);
            lines.push(format!("- {label}: ./{dir}"));
        }
        let layout = format!(
            "Worktrees under the working directory:\n{}",
            brief::fence_verbatim("worktree layout", &lines.join("\n"))
        );
        (parent, layout)
    };
    if sh.profile.needs_git_root {
        // A single copy is one already; the parent of several is not.
        scratch::make_git_root(&cwd)?;
    }
    let roots: Vec<&Path> = sh.wts.iter().map(|w| w.root.as_path()).collect();
    let agent = format!("{tag}-{}", idxs[0]);
    let private = Private::create(&roots, sh.run_id, &agent, sh.venv)?;
    let repos = sh.wts.iter().map(|w| w.root.clone()).collect();
    let ws = Workspace {
        scratches,
        private,
        repos,
        cwd,
        layout,
    };
    ws.note_ignored(sh, idxs);
    Ok(ws)
}

pub(crate) fn changed_for(sh: &Shared, idxs: &[usize]) -> (Vec<String>, Vec<String>) {
    if idxs.len() == 1 {
        let w = &sh.wts[idxs[0]];
        return (w.changed.clone(), w.sensitive.clone());
    }
    let label = |i: usize, p: &String| format!("{}/{p}", sh.wts[i].label);
    let changed = idxs
        .iter()
        .flat_map(|i| sh.wts[*i].changed.iter().map(move |p| label(*i, p)))
        .collect();
    let sensitive = idxs
        .iter()
        .flat_map(|i| sh.wts[*i].sensitive.iter().map(move |p| label(*i, p)))
        .collect();
    (changed, sensitive)
}

/// One worktree is reviewed from its own scratch copy, so its diff and changed
/// files carry plain paths; several are seen from the run directory, labelled.
pub(crate) fn diff_for(sh: &Shared, idxs: &[usize]) -> ChangeDiff {
    if let [i] = idxs {
        return ChangeDiff::merge(&[&sh.wts[*i].plain_diff]);
    }
    let parts: Vec<&ChangeDiff> = idxs.iter().map(|i| &sh.wts[*i].diff).collect();
    ChangeDiff::merge(&parts)
}

/// The notes section of one worktree; empty without a spec root at its branch point.
fn lookup_notes(wt: &Worktree, vars: &[(String, String)]) -> String {
    if wt.changed.is_empty() || brief::spec_root_at(&wt.root, &wt.branch_point).is_none() {
        return String::new();
    }
    // `vibe-spec for` reads a backslash as a separator, and one refused name fails the whole call.
    let (odd, plain): (Vec<String>, Vec<String>) =
        wt.changed.iter().cloned().partition(|p| p.contains('\\'));
    let args: Vec<&str> = ["for", "--json", "--"]
        .into_iter()
        .chain(plain.iter().take(NOTE_LOOKUP_CAP).map(String::as_str))
        .collect();
    let answer = if plain.is_empty() {
        Err("no changed file name can be looked up".into())
    } else {
        ask_spec(&wt.root, &args, vars)
    };
    let mut out = brief::covering_notes(answer.as_ref().map_err(String::as_str));
    if !odd.is_empty() {
        out.push_str("Not looked up, as their names hold a backslash:\n");
        out.push_str(&brief::fence_verbatim(
            "names not looked up",
            &brief::path_list(&odd),
        ));
    }
    if plain.len() > NOTE_LOOKUP_CAP {
        out.push_str(&format!(
            "Looked up {NOTE_LOOKUP_CAP} of {} files.\n",
            wt.changed.len()
        ));
    }
    out
}

/// What a brief over `idxs` is told about the notes that cover its changed files.
pub(crate) fn notes_for(sh: &Shared, idxs: &[usize]) -> String {
    let mut out = String::new();
    for i in idxs {
        let wt = &sh.wts[*i];
        let notes = sh.notes[*i].get_or_init(|| lookup_notes(wt, sh.vars));
        if idxs.len() > 1 && !notes.is_empty() {
            out.push_str("\nWorktree:\n");
            out.push_str(&brief::fence_verbatim(
                "worktree",
                &brief::shown_path(&wt.label),
            ));
        }
        out.push_str(notes);
    }
    out
}

fn untrusted_for(sh: &Shared, idxs: &[usize]) -> Vec<(String, String)> {
    idxs.iter()
        .filter(|i| !sh.wts[**i].commits.trim().is_empty())
        .map(|i| {
            (
                format!("commit messages of {}", sh.wts[*i].label),
                sh.wts[*i].commits.clone(),
            )
        })
        .collect()
}

// -------------------------------------------------------------- diagram

/// Ask one more agent to draw what worktree `i` changes. Its brief takes
/// nothing from the review, as the answer may be published, and whatever goes
/// wrong is only a note.
pub fn diagram(sh: &Shared, i: usize) -> DiagramEntry {
    let (commit, drawing) = draw(sh, i)
        .unwrap_or_else(|e| (None, Err(note("the diagram could not be prepared: ", &e))));
    DiagramEntry {
        worktree: sh.wts[i].label.clone(),
        commit: commit.filter(|_| drawing.is_ok()),
        drawing,
    }
}

type Drawn = (Option<String>, Result<summary::Diagram, String>);

/// `lead` and as much of the end of `error` as a note holds: the last line of
/// an error says what went wrong.
fn note(lead: &str, error: &str) -> String {
    let room = NOTE_CHARS.saturating_sub(lead.chars().count());
    let end = tail(&summary::clean(error), room);
    format!("{lead}{}", end.trim_start())
}

fn draw(sh: &Shared, i: usize) -> Result<Drawn, String> {
    let wt = &sh.wts[i];
    // Same-named worktrees stay apart by index.
    let ws = workspace(sh, &[i], &format!("diagram{i}"))?;
    let commit = ws.commit().map(str::to_string);
    let prompt = match &commit {
        // The copy is exactly this commit, so everything shown comes from it.
        Some(commit) => {
            if git(&wt.root, &["merge-base", commit, sh.base])?.trim() != wt.branch_point {
                let note = "the branch moved to another base during the review";
                return Ok((None, Err(note.into())));
            }
            let (changed, diff) = brief::commit_diff(&wt.root, &wt.branch_point, commit)?;
            let instructions =
                brief::collect_instructions(&wt.root, &wt.branch_point, &changed, sh.settings)?;
            let sensitive = brief::sensitive_changes(&changed, sh.settings);
            brief::for_diagram(&instructions, &changed, &sensitive, &diff)
        }
        // No commit describes the copy: draw the change the stages saw.
        None => brief::for_diagram(&wt.instructions, &wt.changed, &wt.sensitive, &wt.plain_diff),
    };
    let seconds = sh.settings.limits.wall_seconds.min(DIAGRAM_SECONDS);
    let opts = AskOptions {
        model: Some("sonnet"),
        unparsed_note: "",
        attempts: 1,
        deadline: Some(Duration::from_secs(seconds)),
    };
    let drawing = ask(sh, &ws, &prompt, &opts, &|v| Ok(summary::answer_diagram(v)))
        .map_err(|e| note("no answer from the diagram agent: ", &e))
        .and_then(|(drawing, _)| drawing);
    Ok((commit, drawing))
}

// ----------------------------------------------------------- requirements

/// `dir` relative to the repository at `root`, with `/` separators.
fn in_repo(root: &Path, dir: &str) -> Option<String> {
    let dir = std::fs::canonicalize(dir).ok()?;
    let rel = dir.strip_prefix(std::fs::canonicalize(root).ok()?).ok()?;
    let parts: Vec<&str> = rel.iter().map(|p| p.to_str()).collect::<Option<_>>()?;
    Some(parts.join("/"))
}

/// The repository path of a logical `spec/...` or `superpowers/...` path.
/// `vibe-spec` runs at the repository root, so the superpowers tree is there.
fn repo_path(spec_root: &str, logical: &str) -> Option<String> {
    let (prefix, rest) = logical.split_once('/')?;
    let dir = match prefix {
        "spec" => spec_root,
        "superpowers" => "docs/superpowers",
        _ => return None,
    };
    Some(if dir.is_empty() {
        rest.to_string()
    } else {
        format!("{dir}/{rest}")
    })
}

/// One `vibe-spec <args>` call at `root`, answering with its JSON.
fn ask_spec(root: &Path, args: &[&str], vars: &[(String, String)]) -> Result<Value, String> {
    let answer = crate::spec_tool::call(root, args, vars, SPEC_DEADLINE)?;
    if !answer.success() {
        return Err(tail(&answer.stderr, STDERR_CHARS).to_string());
    }
    serde_json::from_str(answer.stdout.trim()).map_err(|_| "vibe-spec printed no JSON".into())
}

/// Resolve the feature's requirement documents through `vibe-spec feature status`
/// and read each through `feature read`. The paths are logical, so only the spec
/// tool turns one into a file (and keeps it inside its store). `vibe-flow` never
/// links `vibe-spec`.
pub fn resolve_requirements(
    root: &Path,
    feature: Option<&str>,
    vars: &[(String, String)],
) -> Requirements {
    let missing = |why: &str| Requirements::Missing(why.to_string());
    let Some(feature) = feature else {
        return Requirements::NoFeature;
    };
    if !id_ok(feature) || feature.starts_with('-') {
        return missing("the feature name is not usable");
    }
    let refused = |why: String| {
        Requirements::Missing(format!(
            "vibe-spec found no requirements for {feature}: {why}"
        ))
    };
    let doc = match ask_spec(root, &["feature", "status", feature, "--json"], vars) {
        Ok(doc) => doc,
        Err(why) => return refused(why),
    };
    let docs = doc["docs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let spec_root = doc["anchor"].as_str().and_then(|a| in_repo(root, a));
    let mut text = String::new();
    let mut bodies = Vec::new();
    let mut lines_left = TOTAL_LINE_CAP;
    for d in docs {
        let (Some(kind), Some(rel)) = (d["kind"].as_str(), d["path"].as_str()) else {
            continue;
        };
        let read = ["feature", "read", feature, rel, "--json"];
        let answer = match ask_spec(root, &read, vars) {
            Ok(answer) => answer,
            Err(why) => return refused(why),
        };
        let Some(body) = answer["content"].as_str() else {
            return refused(format!("no content for {rel}"));
        };
        let keep = lines_left.min(FILE_LINE_CAP);
        let kept: Vec<&str> = body.lines().take(keep).collect();
        lines_left = lines_left.saturating_sub(kept.len());
        text.push_str(&format!("## {kind}: {rel}\n{}\n\n", kept.join("\n")));
        bodies.push(RequirementDoc {
            path: spec_root.as_deref().and_then(|s| repo_path(s, rel)),
            body: body.to_string(),
        });
    }
    if text.is_empty() {
        return missing("vibe-spec listed no readable requirement documents");
    }
    Requirements::Found(Resolved {
        text,
        feature: feature.to_string(),
        spec_root,
        docs: bodies,
    })
}

// ------------------------------------------------------------ reviewers

struct Review<'a> {
    stage: StageId,
    idxs: Vec<usize>,
    tag: &'a str,
    requirement: Option<&'a str>,
    task: String,
    /// Stage reports an S-3 reviewer reads, as `(label, text)`.
    reports: Vec<(String, String)>,
    prefix: Option<String>,
}

struct Reviewed {
    diff_cut: Option<String>,
    parsed: Parsed,
    /// Dismissed ids kept because the reviewer said the code got worse.
    reraised: BTreeSet<String>,
    dropped_dismissed: usize,
    retried: bool,
}

fn dismissed<'a>(sh: &'a Shared<'a>) -> BTreeSet<&'a str> {
    sh.prior
        .iter()
        .filter(|p| p.state == PriorState::Dismissed)
        .map(|p| p.finding.id.as_str())
        .chain(sh.dismissed.iter().map(String::as_str))
        .collect()
}

fn review_once(sh: &Shared, r: &Review) -> Result<Reviewed, String> {
    let ws = workspace(sh, &r.idxs, r.tag)?;
    let primary = &sh.wts[r.idxs[0]];
    let (changed, sensitive) = changed_for(sh, &r.idxs);
    let diff = diff_for(sh, &r.idxs);
    let mut untrusted = untrusted_for(sh, &r.idxs);
    untrusted.extend(r.reports.iter().cloned());
    let brief: Brief = brief::for_role(
        Role::Reviewer(r.stage),
        &BriefContext {
            settings: sh.settings,
            instructions: &primary.instructions,
            changed_files: &changed,
            sensitive_changes: &sensitive,
            diff: &diff,
            prior: sh.prior,
            dismissed: sh.dismissed,
            requirement: r.requirement,
            under_verification: None,
            untrusted: &untrusted,
        },
    );
    let mut prompt = brief.text().to_string();
    if r.stage == StageId::S1 {
        prompt.push_str(sh.cited_rules.get().map_or("", String::as_str));
    }
    if let Some(spec) = sh.spec_brief {
        prompt.push_str(spec);
    } else {
        prompt.push_str(&notes_for(sh, &r.idxs));
    }
    prompt.push_str("\n## Your task\n");
    if !ws.layout.is_empty() {
        prompt.push_str(&ws.layout);
    }
    prompt.push_str(&r.task);
    prompt.push('\n');
    let stage = r.stage;
    let prefix = r.prefix.as_deref();
    let opts = AskOptions {
        model: Some("opus"),
        unparsed_note: if stage == StageId::S3 {
            ""
        } else {
            DROP_OPTIONAL
        },
        attempts: 2,
        deadline: None,
    };
    let (mut parsed, retried) = ask(sh, &ws, &prompt, &opts, &|v| {
        parse_reviewer(
            &name_originals(sh, &r.idxs, v),
            stage,
            prefix,
            sh.spec_brief.is_some(),
        )
    })?;
    let skip = dismissed(sh);
    let before = parsed.findings.len();
    let worse = std::mem::take(&mut parsed.worse);
    let mut reraised = BTreeSet::new();
    parsed.findings.retain(|f| {
        if !skip.contains(f.id.as_str()) {
            return true;
        }
        let keep = worse.contains(&f.id);
        if keep {
            reraised.insert(f.id.clone());
        }
        keep
    });
    let dropped_dismissed = before - parsed.findings.len();
    Ok(Reviewed {
        diff_cut: diff.cut_note(),
        parsed,
        reraised,
        dropped_dismissed,
        retried,
    })
}

fn stage_report(
    stage: &Stage,
    raised: &[Raised],
    extra: Vec<(&str, Value)>,
    human_checks: &[String],
) -> Value {
    let mut v = stage.to_value();
    if let Some(m) = v.as_object_mut() {
        m.insert("v".into(), json!(1));
        m.insert(
            "findings".into(),
            Value::Array(raised.iter().map(|r| r.finding.to_value()).collect()),
        );
        m.insert("human_checks".into(), json!(human_checks));
        for (k, val) in extra {
            m.insert(k.into(), val);
        }
    }
    v
}

fn finished(
    id: StageId,
    outcome: Outcome,
    raised: Vec<Raised>,
    human_checks: Vec<String>,
    extra: Vec<(&str, Value)>,
) -> StageResult {
    let stage = Stage { id, outcome };
    let report = stage_report(&stage, &raised, extra, &human_checks);
    StageResult {
        stage,
        raised,
        report,
        human_checks,
        parts: Vec::new(),
        unrelated: None,
    }
}

fn counts(r: &Reviewed) -> Vec<(&'static str, Value)> {
    vec![
        (
            "dropped_without_evidence",
            json!(r.parsed.dropped_no_evidence),
        ),
        ("dropped_dismissed", json!(r.dropped_dismissed)),
        ("retried", json!(r.retried)),
        ("diff_cut", json!(r.diff_cut)),
    ]
}

fn all(sh: &Shared) -> Vec<usize> {
    (0..sh.wts.len()).collect()
}

/// The S-1 order: what this stage checks, read from the skill.
pub fn s1_task() -> String {
    skill::section("vibe:review:stage-s1")
}

/// The S-2 order: what this stage checks, read from the skill.
pub fn s2_task() -> String {
    skill::section("vibe:review:stage-s2")
}

/// The S-3 order: what this stage checks, read from the skill.
pub fn s3_task() -> String {
    skill::section("vibe:review:stage-s3")
}

/// What S-2 is also asked: to describe its worktree's change.
pub fn summary_task() -> String {
    skill::section("vibe:review:summary")
}

/// What S-1 is also asked: what the change carries beyond the requirement.
pub fn unrelated_task() -> String {
    skill::section("vibe:review:unrelated")
}

pub fn s1(sh: &Shared, req: &Requirements) -> StageResult {
    let found = match req {
        Requirements::Found(found) => found,
        Requirements::NoFeature => {
            return finished(
                StageId::S1,
                Outcome::Skipped(REASON_NO_FEATURE.into()),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            );
        }
        Requirements::Missing(why) => {
            let outcome = if sh.settings.skip_without_requirements {
                Outcome::Skipped(REASON_NO_REQUIREMENTS.into())
            } else {
                Outcome::CouldNotRun(format!("no requirements to check against: {why}"))
            };
            return finished(StageId::S1, outcome, Vec::new(), Vec::new(), Vec::new());
        }
    };
    if let Some(wt) = sh.wts.first() {
        sh.cited_rules.get_or_init(|| {
            brief::cited_rules(
                &wt.root,
                &wt.branch_point,
                &found.feature,
                found.spec_root.as_deref(),
                &found.docs,
            )
        });
    }
    let r = Review {
        stage: StageId::S1,
        idxs: all(sh),
        tag: "s1",
        requirement: Some(&found.text),
        task: format!("{}\n{}", s1_task(), unrelated_task()),
        reports: Vec::new(),
        prefix: None,
    };
    match review_once(sh, &r) {
        Ok(done) => {
            let extra = counts(&done);
            let reraised = done.reraised;
            let unrelated = done.parsed.unrelated;
            let raised: Vec<Raised> = done
                .parsed
                .findings
                .into_iter()
                .map(|finding| Raised {
                    reraised: reraised.contains(&finding.id),
                    finding,
                    wts: all(sh),
                })
                .collect();
            StageResult {
                unrelated,
                ..finished(
                    StageId::S1,
                    Outcome::Ran,
                    raised,
                    done.parsed.human_checks,
                    extra,
                )
            }
        }
        Err(e) => finished(
            StageId::S1,
            Outcome::CouldNotRun(e),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ),
    }
}

pub(crate) fn spec_review(
    sh: &Shared,
    has_attestation: bool,
    strategy: bool,
) -> Result<(Vec<Raised>, Vec<String>, bool), String> {
    let review = Review {
        stage: StageId::S2,
        idxs: vec![0],
        tag: "spec",
        requirement: None,
        task: "Apply the Spec Review checklist and the Spec Review evidence rules above. Return semantic findings and a top-level authorization value of not_needed, verified, or human_needed. Use human_needed for missing, conflicting or inconclusive approval and include a nonempty human_checks array naming the question. Do not duplicate deterministic findings.".into(),
        reports: Vec::new(),
        prefix: None,
    };
    let mut parsed = review_once(sh, &review)?.parsed;
    let verified = parsed.authorization_verified && has_attestation;
    if (strategy || parsed.authorization_verified) && !verified && parsed.human_checks.is_empty() {
        parsed
            .human_checks
            .push("Supply operator-attested user authorization for the spec change.".into());
    }
    if parsed.dropped_no_evidence > 0 {
        return Err("a semantic finding did not cite any evidence".into());
    }
    let findings = parsed
        .findings
        .into_iter()
        .map(|finding| Raised {
            finding,
            wts: vec![0],
            reraised: false,
        })
        .collect();
    Ok((findings, parsed.human_checks, verified))
}

pub fn s2(sh: &Shared) -> StageResult {
    let mut raised = Vec::new();
    let mut failures = Vec::new();
    let mut dropped = 0;
    let mut dismissed_n = 0;
    let mut retried = false;
    let mut cuts: Vec<String> = Vec::new();
    let mut per = Vec::new();
    let mut parts = Vec::new();
    for (i, wt) in sh.wts.iter().enumerate() {
        let r = Review {
            stage: StageId::S2,
            idxs: vec![i],
            tag: "s2",
            requirement: None,
            task: format!("{}\n{}", s2_task(), summary_task()),
            reports: Vec::new(),
            prefix: (sh.wts.len() > 1).then(|| wt.label.clone()),
        };
        match review_once(sh, &r) {
            Ok(done) => {
                dropped += done.parsed.dropped_no_evidence;
                dismissed_n += done.dropped_dismissed;
                retried |= done.retried;
                if let Some(c) = &done.diff_cut {
                    cuts.push(if sh.wts.len() > 1 {
                        format!("{}: {c}", wt.label)
                    } else {
                        c.clone()
                    });
                }
                per.push(
                    json!({ "worktree": wt.label, "outcome": "ran", "diff_cut": done.diff_cut }),
                );
                parts.extend(done.parsed.summary.map(|summary| Part {
                    worktree: wt.label.clone(),
                    summary,
                }));
                let reraised = done.reraised;
                raised.extend(done.parsed.findings.into_iter().map(|finding| Raised {
                    reraised: reraised.contains(&finding.id),
                    finding,
                    wts: vec![i],
                }));
            }
            Err(e) => {
                per.push(json!({ "worktree": wt.label, "outcome": "could_not_run", "reason": e }));
                failures.push(format!("{}: {e}", wt.label));
            }
        }
    }
    let outcome = if failures.is_empty() {
        Outcome::Ran
    } else {
        Outcome::CouldNotRun(failures.join("; "))
    };
    StageResult {
        parts,
        ..finished(
            StageId::S2,
            outcome,
            raised,
            Vec::new(),
            vec![
                ("dropped_without_evidence", json!(dropped)),
                ("dropped_dismissed", json!(dismissed_n)),
                ("retried", json!(retried)),
                (
                    "diff_cut",
                    json!((!cuts.is_empty()).then(|| cuts.join("; "))),
                ),
                ("worktrees", Value::Array(per)),
            ],
        )
    }
}

pub fn s3(sh: &Shared, reports: &[Value]) -> StageResult {
    if sh.wts.len() < 2 {
        return finished(
            StageId::S3,
            Outcome::Skipped(REASON_ONE_WORKTREE.into()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
    }
    let reports = reports
        .iter()
        .map(|v| {
            let id = v["id"].as_str().unwrap_or("stage").to_string();
            let text = serde_json::to_string_pretty(v).unwrap_or_default();
            (format!("stage report {id}"), text)
        })
        .collect();
    let r = Review {
        stage: StageId::S3,
        idxs: all(sh),
        tag: "s3",
        requirement: None,
        task: s3_task(),
        reports,
        prefix: None,
    };
    match review_once(sh, &r) {
        Ok(done) => {
            let extra = counts(&done);
            let reraised = done.reraised;
            let raised = done
                .parsed
                .findings
                .into_iter()
                .map(|finding| Raised {
                    reraised: reraised.contains(&finding.id),
                    finding,
                    wts: all(sh),
                })
                .collect();
            finished(StageId::S3, Outcome::Ran, raised, Vec::new(), extra)
        }
        Err(e) => finished(
            StageId::S3,
            Outcome::CouldNotRun(e),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ),
    }
}

/// Run S-1, S-2 and S-3 in order. `on_stage` sees each result as it lands, so
/// the caller can write the stage report and publish progress.
pub fn run_stages(
    sh: &Shared,
    req: &Requirements,
    on_stage: &mut dyn FnMut(&StageResult) -> Result<(), String>,
) -> Result<Vec<StageResult>, String> {
    let mut out: Vec<StageResult> = Vec::new();
    for id in StageId::ALL {
        let reports: Vec<Value> = out.iter().map(|r| r.report.clone()).collect();
        let result = match id {
            StageId::S1 => s1(sh, req),
            StageId::S2 => s2(sh),
            StageId::S3 => s3(sh, &reports),
        };
        on_stage(&result)?;
        out.push(result);
    }
    Ok(out)
}

/// Every stage `could_not_run` for one reason, with no process started.
pub fn all_could_not_run(reason: &str) -> Vec<StageResult> {
    StageId::ALL
        .into_iter()
        .map(|id| {
            finished(
                id,
                Outcome::CouldNotRun(reason.to_string()),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        })
        .collect()
}

// ------------------------------------------------------- worktree prep

/// Labels for worktree roots: the directory name, made unique.
pub fn labels(roots: &[PathBuf]) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    roots
        .iter()
        .map(|r| {
            let base = r
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "worktree".into());
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n == 1 { base } else { format!("{base}-{n}") }
        })
        .collect()
}

/// Commit messages since the branch point, as untrusted text.
pub fn commit_messages(root: &Path, branch_point: &str) -> String {
    let range = format!("{branch_point}..HEAD");
    let text = git(root, &["log", "--format=%B%n--", &range]).unwrap_or_default();
    head(&text, COMMIT_CHARS)
}
