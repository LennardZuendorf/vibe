//! `vibe flow compound`: the wrap-up of a feature (`feature.compound`) or of quick work
//! (`quick.verify`).
//!
//! Everything that can be checked ahead is, before the first write; a refusal then changes
//! nothing. The lesson and the active rules are written together, then come validate,
//! promote and the cursor. A later failure leaves the lesson in place, and the next run of a
//! feature finds it and goes on. Quick work is finished by `state set idle` instead: what
//! its review receipt saw has changed, and the refusal says so.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use vibe_core::slug::slug;

use crate::cmd::Outcome;
use crate::cursor::{Cursor, read_cursor};
use crate::debug::markers;
use crate::hook::diagnostic_value;
use crate::machine::Requirement;
use crate::paths::FlowPaths;
use crate::review::finding::id_ok;
use crate::review::settings::{base_point, git};
use crate::review::spawn::Answer;
use crate::{active_rules, candidate, ledger, orders, payload, requires, spec_tool};

/// A question about the tree: answered from a few files.
const READ_DEADLINE: Duration = Duration::from_secs(15);
/// `validate` and `promote` read the whole tree and its history.
const WRITE_DEADLINE: Duration = Duration::from_secs(120);
/// The reason given for a design that declares `none`: its approval covers it.
const DECLARED_NONE: &str = "the design declares no shape changes";
/// The fallback layer's documents, as `vibe-spec` names them.
const FALLBACK_DOCS: [&str; 5] = ["product", "tech", "design", "plan", "research"];
/// How `vibe-spec` refuses a close that has nothing to promote and no reason.
const NEEDS_REASON: &str = "promote the durable facts, or pass --no-facts";
/// What the loser of two runs at once is told.
pub(crate) const MOVED_ON: &str =
    "the state changed while this ran; another run may have finished it: run vibe flow status";
const NEXT: &str =
    "next: commit the wrap-up. Push, merge or open a pull request only when asked.\n";

// The command line of one run; `cli.rs` words the command's help.
#[derive(Debug, Default, clap::Args)]
pub struct Args {
    /// The lesson to add: a `### ` block with `**Rule:**` and `**Tags:**`; `-` reads stdin.
    #[arg(
        long,
        value_name = "FILE",
        conflicts_with = "no_lesson",
        required_unless_present = "no_lesson"
    )]
    pub lesson: Option<PathBuf>,
    /// Why there is no lesson.
    #[arg(long, value_name = "REASON")]
    pub no_lesson: Option<String>,
    /// Why there is nothing to promote into the spec.
    #[arg(long, value_name = "REASON")]
    pub no_facts: Option<String>,
    /// Why open plan steps may stay open.
    #[arg(long, value_name = "REASON")]
    pub open_steps: Option<String>,
    /// The base ref of the branch; defaults to the review's.
    #[arg(long, value_name = "REF")]
    pub base: Option<String>,
    /// Print what would happen and change nothing.
    #[arg(long)]
    pub dry_run: bool,
}

struct Lesson {
    heading: String,
    text: String,
}

/// Where the lesson goes, and what that file holds now.
struct Target {
    path: PathBuf,
    old: Option<String>,
    /// A lesson with the same heading is there.
    present: bool,
}

#[derive(Default)]
struct Run {
    out: String,
    err: String,
    /// The move to idle has begun, so a changed cursor may be this run's own.
    closing: bool,
}

impl Run {
    fn say(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn warn(&mut self, text: &str) {
        self.err
            .push_str(&format!("vibe flow compound: WARN — {text}\n"));
    }
}

/// Runs the command: 0 when the work is wrapped up, 1 with the reason otherwise.
pub fn run(paths: &FlowPaths, args: &Args) -> Outcome {
    let mut run = Run::default();
    let start = read_cursor(paths);
    let result = start
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|start| wrap_up(paths, args, start, &mut run));
    match result {
        Ok(()) => Outcome::new(0, run.out, run.err),
        Err(why) => {
            let mut why = why.trim_end().to_string();
            if !run.closing && start.is_ok_and(|start| read_cursor(paths) != Ok(start)) {
                why = format!("{why}\n{MOVED_ON}");
            }
            run.err.push_str(&format!("vibe flow compound: {why}\n"));
            Outcome::new(1, run.out, run.err)
        }
    }
}

fn wrap_up(paths: &FlowPaths, args: &Args, cursor: &Cursor, run: &mut Run) -> Result<(), String> {
    if let Some(why) = markers::refusal(paths, &[]) {
        return Err(why);
    }
    if let Some(warning) = markers::unsearched(paths, &[]) {
        run.warn(warning);
    }
    let feature = match cursor.state.as_str() {
        "feature.compound" => Some(
            cursor
                .feature
                .as_str()
                .filter(|name| id_ok(name) && !name.starts_with('-'))
                .ok_or("the cursor names no feature; pass one: vibe flow state set feature.compound <feature> --confirm")?,
        ),
        "quick.verify" => None,
        other => {
            return Err(format!(
                "runs in feature.compound or quick.verify, not in '{other}'"
            ));
        }
    };
    for (flag, reason) in [
        ("--no-lesson", &args.no_lesson),
        ("--no-facts", &args.no_facts),
        ("--open-steps", &args.open_steps),
    ] {
        if reason.as_ref().is_some_and(|r| r.trim().is_empty()) {
            return Err(format!("{flag} needs a reason"));
        }
    }
    let lesson = args.lesson.as_deref().map(read_lesson).transpose()?;
    let record = json!({
        "lesson": lesson.as_ref().map(|l| &l.heading),
        "no_lesson": args.no_lesson,
        "no_facts": args.no_facts,
        "open_steps": args.open_steps,
    });
    match feature {
        Some(feature) => finish_feature(paths, args, cursor, feature, lesson.as_ref(), record, run),
        None => finish_quick(paths, args, cursor, lesson.as_ref(), &record, run),
    }
}

fn finish_quick(
    paths: &FlowPaths,
    args: &Args,
    start: &Cursor,
    lesson: Option<&Lesson>,
    record: &Value,
    run: &mut Run,
) -> Result<(), String> {
    if args.no_facts.is_some() || args.open_steps.is_some() {
        run.warn("--no-facts and --open-steps apply to a feature only; they are only recorded");
    }
    let spec_root = orders::spec_root(paths);
    if spec_root.is_none() && !orders::spec_less(paths) {
        return Err("the configured spec root cannot be read (.vibe/spec.json)".to_string());
    }
    let receipt = paths.evidence_dir().join("quick.md");
    let target = lesson
        .map(|lesson| {
            let path = spec_root
                .as_ref()
                .map_or_else(|| receipt.clone(), |root| root.join("lessons.md"));
            lesson_target(paths, spec_root.as_deref(), path, lesson)
        })
        .transpose()?;
    // The receipt speaks for the tree as it is, before the lesson and the rules.
    match requires::check(paths, Requirement::Review, "quick.verify", None) {
        Ok(Some(warning)) => run.warn(&warning),
        Ok(None) => {}
        Err(why) => return Err(stopped_run(paths, lesson, target.as_ref()).unwrap_or(why)),
    }
    if lesson.is_some() && spec_root.is_none() && !receipt.is_file() {
        return Err(format!(
            "no spec root and no receipt to keep the lesson in: write {}",
            receipt.display()
        ));
    }
    let added = added(lesson, target.as_ref());
    let rules = match &spec_root {
        Some(_) => rules(paths, added.as_deref(), run)?,
        None => None,
    };
    if args.dry_run {
        plan_lesson(paths, args, lesson, target.as_ref(), run);
        if rules.is_some() {
            run.say("would render the active rules");
        }
        run.say("would move to idle");
        return Ok(());
    }
    prepare(paths)?;
    if spec_root.is_some() {
        mark(paths, lesson, target.as_ref())?;
    }
    record_work(
        paths,
        lesson,
        target,
        added,
        rules,
        spec_root.is_none(),
        run,
    )?;
    close(paths, start, record, run)
}

/// Where a quick wrap-up notes the tree that its review receipt was checked against.
fn mark_path(paths: &FlowPaths) -> PathBuf {
    paths.ledger_path().with_file_name("wrap-up.json")
}

/// The tree without the files that a wrap-up writes. `None` where it has no identity.
fn untouched(paths: &FlowPaths, target: Option<&Target>) -> Option<String> {
    let skip: Vec<String> = target
        .map(|target| target.path.as_path())
        .into_iter()
        .chain([Path::new("AGENTS.md"), Path::new("CLAUDE.md")])
        .map(|path| paths.posix_relative(&paths.root().join(path)))
        .collect();
    candidate::tree_without(paths.root(), &skip).ok()
}

fn mark(paths: &FlowPaths, lesson: Option<&Lesson>, target: Option<&Target>) -> Result<(), String> {
    let Some(rest) = untouched(paths, target) else {
        return Ok(());
    };
    let body = json!({ "lesson": lesson.map(|l| &l.heading), "rest": rest });
    vibe_core::fs::write_atomic(&mark_path(paths), format!("{body}\n").as_bytes())
        .map_err(|err| err.to_string())
}

/// Why the receipt no longer fits, when an earlier run of this command is the reason: it
/// stopped between its writes and the cursor, and nothing else changed since its check.
fn stopped_run(
    paths: &FlowPaths,
    lesson: Option<&Lesson>,
    target: Option<&Target>,
) -> Option<String> {
    let mark = mark_path(paths);
    let body: Value = serde_json::from_slice(&std::fs::read(&mark).ok()?).ok()?;
    let written = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let receipt = written(&paths.evidence_dir().join("quick.md"))?;
    let same = written(&mark)? >= receipt
        && body["lesson"] == json!(lesson.map(|l| &l.heading))
        && target.is_none_or(|t| t.present)
        && body["rest"] == json!(untouched(paths, target)?);
    let what = if lesson.is_some() {
        "the lesson is already recorded"
    } else {
        "the active rules are already written"
    };
    same.then(|| format!("{what}; finish with: vibe flow state set idle"))
}

fn finish_feature(
    paths: &FlowPaths,
    args: &Args,
    start: &Cursor,
    feature: &str,
    lesson: Option<&Lesson>,
    mut record: Value,
    run: &mut Run,
) -> Result<(), String> {
    let tool = Tool::new(paths);
    let Some(spec_root) = orders::spec_root(paths) else {
        // A global-first project keeps its spec root in the store.
        return Err(if tool.global_first() {
            global_store(feature)
        } else {
            "no spec root found; a feature is wrapped up into its spec root".to_string()
        });
    };
    let target = lesson
        .map(|lesson| {
            let path = spec_root.join("lessons.md");
            lesson_target(paths, Some(&spec_root), path, lesson)
        })
        .transpose()?;

    let status = tool.status(&spec_root, feature)?;
    let mut promote = false;
    let mut designs = Vec::new();
    match &status {
        None => {
            if !documents_removed(paths, &spec_root, feature, args.base.as_deref()) {
                return Err(format!(
                    "no documents of '{feature}' exist, and Git shows no document of it removed on this branch; features with documents: {}",
                    tool.features()?
                ));
            }
            run.warn(&format!(
                "no documents of {feature} are left; nothing to remove"
            ));
        }
        Some(status) => {
            if status["store"] != "repo" {
                return Err(global_store(feature));
            }
            check_steps(status, feature, args)?;
            report_loose_boxes(&tool, status, feature, run)?;
            for doc in status["docs"].as_array().into_iter().flatten() {
                let Some(path) = doc["path"].as_str() else {
                    continue;
                };
                promote |= path.starts_with("superpowers/");
                if doc["kind"] == "design" {
                    designs.push(path.to_string());
                }
            }
            if !promote {
                run.warn(&format!(
                    "{feature} has no design or plan under docs/superpowers/; its documents stay"
                ));
            }
        }
    }
    // `promote --done` reads the branch base from Git, and an old task folder has none.
    if promote && git(paths.root(), &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return Err(no_git(feature));
    }
    let declared_none = status.is_some()
        && check_shape_changes(paths, &tool, &spec_root, feature, &designs, args, run)?;
    check_tensions(&spec_root)?;

    let mut close_args = vec!["promote", feature, "--done"];
    if let Some(reason) = &args.no_facts {
        close_args.extend(["--no-facts", reason]);
    }
    if let Some(base) = &args.base {
        close_args.extend(["--base", base]);
    }
    // Asked before the lesson is written: the lesson of this run is no promotion.
    let mut preview = String::new();
    if promote {
        let (mut answer, mut asked) = tool.preview(&close_args)?;
        // Only `vibe-spec` says whether the spec root changed enough.
        if !answer.success()
            && args.no_facts.is_none()
            && declared_none
            && answer.stderr.contains(NEEDS_REASON)
        {
            close_args.extend(["--no-facts", DECLARED_NONE]);
            record["no_facts"] = json!(DECLARED_NONE);
            run.say(&format!("passing --no-facts: {DECLARED_NONE}"));
            (answer, asked) = tool.preview(&close_args)?;
        }
        if !answer.success() {
            if unknown_no_facts(&answer.stderr) {
                return Err(
                    "vibe-spec is older than vibe-flow and does not know --no-facts; update vibe-spec, then run this again"
                        .to_string(),
                );
            }
            let mut why = refusal(&[asked.as_str()], &answer);
            if answer.stderr.contains(NEEDS_REASON) {
                why.push_str(
                    "Here, write the facts, or add the reason to this command: vibe flow compound --no-facts \"<reason>\"",
                );
            }
            return Err(why);
        }
        preview = answer.stdout;
    }
    // Ahead as well as after the writes: a spec that is invalid now takes no lesson.
    tool.accept(&["validate", "--strict"], WRITE_DEADLINE)?;
    let added = added(lesson, target.as_ref());
    let rules = rules(paths, added.as_deref(), run)?;

    if args.dry_run {
        plan_lesson(paths, args, lesson, target.as_ref(), run);
        if rules.is_some() {
            run.say("would render the active rules");
        }
        run.say("would run vibe-spec validate --strict");
        for line in preview.lines() {
            match line.strip_prefix("WOULD DELETE ") {
                Some(path) => run.say(&format!("would delete {path}")),
                None => run.say(line),
            }
        }
        run.say("would move to idle");
        return Ok(());
    }
    prepare(paths)?;
    record_work(paths, lesson, target, added, rules, false, run)?;
    tool.accept(&["validate", "--strict"], WRITE_DEADLINE)?;
    run.say("vibe-spec validate --strict passed");
    if promote {
        let done = tool.accept(&close_args, WRITE_DEADLINE)?;
        run.out.push_str(&done.stdout);
        run.err.push_str(&done.stderr);
    }
    close(paths, start, &record, run)
}

fn global_store(feature: &str) -> String {
    format!(
        "this project keeps a global spec store, which this command does not write. Wrap up by hand:
  1. write the durable facts into the store's spec; each `--expect` takes the revision_token that `vibe spec context` prints at that moment
  2. vibe spec snapshot --expect <revision_token>
  3. vibe spec promote {feature} --done --expect <revision_token>
     (add --no-facts \"<reason>\" when there are no facts to write)
  4. vibe flow state set idle"
    )
}

fn no_git(feature: &str) -> String {
    format!(
        "this folder is no Git repository, so `vibe-spec promote --done` finds no branch base and no command closes {feature} here. Wrap up by hand:
  1. write the durable facts and any lesson into the spec of the repository they concern, and commit them there
  2. vibe flow state set idle
The design and plan stay where they are. Commit your work in its repository."
    )
}

/// How a `vibe-spec` without `--no-facts` refuses it.
fn unknown_no_facts(stderr: &str) -> bool {
    stderr.contains("Unknown option: --no-facts")
        || stderr.contains("unexpected argument '--no-facts'")
}

/// `vibe-spec` at the project root, under this process's environment.
struct Tool<'a> {
    paths: &'a FlowPaths,
    vars: Vec<(String, String)>,
}

impl<'a> Tool<'a> {
    fn new(paths: &'a FlowPaths) -> Tool<'a> {
        let vars = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        Tool { paths, vars }
    }

    fn call(&self, args: &[&str], deadline: Duration) -> Result<Answer, String> {
        spec_tool::call(self.paths.root(), args, &self.vars, deadline)
            .map_err(|why| format!("{}: {why}", named(args)))
    }

    /// A call that must succeed; a refusal is passed on as `vibe-spec` words it.
    fn accept(&self, args: &[&str], deadline: Duration) -> Result<Answer, String> {
        let answer = self.call(args, deadline)?;
        if answer.success() {
            Ok(answer)
        } else {
            Err(refusal(args, &answer))
        }
    }

    fn content(&self, feature: &str, path: &str) -> Result<String, String> {
        let doc = self.json(&["feature", "read", feature, path, "--json"])?;
        doc["content"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("vibe-spec read no content of {path}"))
    }

    fn json(&self, args: &[&str]) -> Result<Value, String> {
        parsed(args, &self.accept(args, READ_DEADLINE)?)
    }

    /// The dry run of `close`, with the command as it was asked.
    fn preview(&self, close: &[&str]) -> Result<(Answer, String), String> {
        let args = [close, &["--dry-run"]].concat();
        let answer = self.call(&args, WRITE_DEADLINE)?;
        Ok((answer, args.join(" ")))
    }

    fn features(&self) -> Result<String, String> {
        let all = self.json(&["feature", "status", "--json"])?;
        let names: Vec<String> = all["features"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["feature"].as_str().map(diagnostic_value))
            .collect();
        Ok(if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        })
    }

    /// Whether the project's spec lives in the store. `false` when `vibe-spec` does not say.
    fn global_first(&self) -> bool {
        self.json(&["context"])
            .is_ok_and(|context| context["mode"] == "global-first")
    }

    /// `feature status`; `None` when no document of the feature is left.
    fn status(&self, spec_root: &Path, feature: &str) -> Result<Option<Value>, String> {
        let args = ["feature", "status", feature, "--json"];
        let answer = self.call(&args, READ_DEADLINE)?;
        if !answer.success() {
            // A forced layer answers `layer_empty` for its own documents only.
            let gone = answer.stderr.starts_with("feature_not_found:")
                || answer.stderr.starts_with("layer_empty:")
                    && !holds_documents(self.paths, spec_root, feature);
            return if gone {
                Ok(None)
            } else {
                Err(refusal(&args, &answer))
            };
        }
        parsed(&args, &answer).map(Some)
    }
}

fn named(args: &[&str]) -> String {
    format!("vibe-spec {}", args.join(" "))
}

fn parsed(args: &[&str], answer: &Answer) -> Result<Value, String> {
    serde_json::from_str(answer.stdout.trim())
        .map_err(|_| format!("{}: vibe-spec printed no JSON", named(args)))
}

fn refusal(args: &[&str], answer: &Answer) -> String {
    format!(
        "{} refused:\n{}{}",
        named(args),
        answer.stdout,
        answer.stderr
    )
}

/// The sum of `key` over the boxes that `vibe-spec` counted for `feature`.
fn steps(status: &Value, feature: &str, key: &str) -> u64 {
    status["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["feature"] == feature)
        .map(|entry| entry[key].as_u64().unwrap_or(0))
        .sum()
}

fn check_steps(status: &Value, feature: &str, args: &Args) -> Result<(), String> {
    let open = steps(status, feature, "total").saturating_sub(steps(status, feature, "done"));
    if open == 0 || args.open_steps.is_some() {
        return Ok(());
    }
    Err(format!(
        "{feature} has {open} open plan steps; finish and tick them, or pass --open-steps \"<reason>\""
    ))
}

/// The folder of the fallback layer's documents of `feature`, from the project root.
fn fallback_dir(paths: &FlowPaths, spec_root: &Path, feature: &str) -> String {
    paths.posix_relative(&spec_root.join("features").join(feature))
}

/// Whether `name`, a path from the project root, is a document of `feature`: a dated design or
/// plan, or one of the documents in `layered`.
fn is_document(name: &str, feature: &str, layered: &str) -> bool {
    let dated = |dir: &str, tail: String| {
        name.strip_prefix(dir)
            .and_then(|file| file.strip_suffix(&tail))
            .is_some_and(|date| {
                date.len() == 10 && date.chars().all(|c| c.is_ascii_digit() || c == '-')
            })
    };
    dated("docs/superpowers/specs/", format!("-{feature}-design.md"))
        || dated("docs/superpowers/plans/", format!("-{feature}.md"))
        || name
            .strip_prefix(layered)
            .and_then(|file| file.strip_prefix('/')?.strip_suffix(".md"))
            .is_some_and(|kind| FALLBACK_DOCS.contains(&kind))
}

/// Whether either layer has a document of `feature` on disk. A folder that cannot be read
/// counts as holding one.
fn holds_documents(paths: &FlowPaths, spec_root: &Path, feature: &str) -> bool {
    let layered = fallback_dir(paths, spec_root, feature);
    ["docs/superpowers/specs", "docs/superpowers/plans", &layered]
        .iter()
        .any(|dir| match std::fs::read_dir(paths.root().join(dir)) {
            Ok(entries) => entries.into_iter().any(|entry| {
                entry.map_or(true, |entry| {
                    let name = format!("{dir}/{}", entry.file_name().to_string_lossy());
                    is_document(&name, feature, &layered)
                })
            }),
            Err(err) => err.kind() != std::io::ErrorKind::NotFound,
        })
}

/// Whether Git holds a document of `feature`, on this branch or at its base, that the tree no
/// longer does.
fn documents_removed(
    paths: &FlowPaths,
    spec_root: &Path,
    feature: &str,
    base: Option<&str>,
) -> bool {
    let root = paths.root();
    let Ok(base) = base_point(root, base) else {
        return false;
    };
    let layered = fallback_dir(paths, spec_root, feature);
    let dirs = ["docs/superpowers", layered.as_str()];
    let range = format!("{base}..HEAD");
    let listings: [&[&str]; 4] = [
        &["ls-tree", "-r", "--name-only", &base, "--"],
        &["ls-tree", "-r", "--name-only", "HEAD", "--"],
        &["ls-files", "--"],
        &[
            "log",
            "--no-renames",
            "--relative",
            "--name-only",
            "--format=",
            &range,
            "--",
        ],
    ];
    listings.iter().any(|listing| {
        let args = [listing, &dirs[..]].concat();
        git(root, &args).is_ok_and(|names| {
            names
                .lines()
                .any(|name| is_document(name, feature, &layered) && !root.join(name).exists())
        })
    })
}

/// Warns of the boxes that `vibe-spec` counts in no task, so no open step shows them.
fn report_loose_boxes(
    tool: &Tool,
    status: &Value,
    feature: &str,
    run: &mut Run,
) -> Result<(), String> {
    let mut boxes = 0;
    for doc in status["docs"].as_array().into_iter().flatten() {
        let Some(path) = doc["path"].as_str().filter(|_| doc["kind"] == "plan") else {
            continue;
        };
        let body = tool.content(feature, path)?;
        boxes += prose(&body)
            .0
            .iter()
            .filter(|(_, line)| {
                let line = line.trim_start();
                ["- [ ]", "- [x]", "- [X]"]
                    .iter()
                    .any(|mark| line.starts_with(mark))
            })
            .count() as u64;
    }
    let loose = boxes.saturating_sub(steps(status, feature, "total"));
    if loose > 0 {
        run.warn(&format!(
            "{loose} checkboxes in the plan belong to no task and were not checked"
        ));
    }
    Ok(())
}

/// The text of `text` outside fenced code and the comments that start a line, as
/// `(byte offset, line)`, and whether a fence or comment is still open at the end.
fn prose(text: &str) -> (Vec<(usize, &str)>, bool) {
    let mut lines = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut comment = false;
    let mut at = 0;
    for raw in text.split_inclusive('\n') {
        let offset = at;
        at += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        let body = line.trim_start();
        if let Some((mark, open)) = fence {
            let run = body.chars().take_while(|c| *c == mark).count();
            if run >= open && body[run..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        comment |= body.starts_with("<!--");
        if comment {
            comment = !line.contains("-->");
            continue;
        }
        if let Some(mark @ ('`' | '~')) = body.chars().next() {
            let run = body.chars().take_while(|c| *c == mark).count();
            if run >= 3 {
                fence = Some((mark, run));
                continue;
            }
        }
        lines.push((offset, line));
    }
    (lines, fence.is_some() || comment)
}

fn read_lesson(from: &Path) -> Result<Lesson, String> {
    let text = if from == Path::new("-") {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map(|_| text)
            .map_err(|err| format!("cannot read the lesson from stdin: {err}"))?
    } else {
        std::fs::read_to_string(from)
            .map_err(|err| format!("cannot read {}: {err}", from.display()))?
    };
    let text = text.replace("\r\n", "\n").trim_end().to_string();
    if !text.starts_with("### ") {
        return Err("the lesson must start with '### ' and its title".to_string());
    }
    let (lines, open) = prose(&text);
    if open {
        return Err("the lesson ends inside an open code fence or comment".to_string());
    }
    if lines.iter().skip(1).any(|(_, l)| heading_line(l)) {
        return Err("pass one lesson: it holds a second heading".to_string());
    }
    for field in ["**Rule:**", "**Tags:**"] {
        if !lines.iter().any(|(_, l)| l.starts_with(field)) {
            return Err(format!("the lesson has no {field} line"));
        }
    }
    let heading = title(text.lines().next().unwrap_or_default())
        .filter(|title| !title.is_empty())
        .ok_or("the lesson heading has no title")?;
    Ok(Lesson { heading, text })
}

fn heading_line(line: &str) -> bool {
    ["# ", "## ", "### "]
        .iter()
        .any(|mark| line.starts_with(mark))
}

/// The title of a `### ` line: runs of spaces joined and a closing `#` run removed.
fn title(line: &str) -> Option<String> {
    let rest = line.strip_prefix("### ")?.trim();
    let open = rest.trim_end_matches('#');
    let rest = if open.is_empty() || open.ends_with([' ', '\t']) {
        open
    } else {
        rest
    };
    Some(rest.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The lines under the heading at byte `at`, up to the next heading, trailing blanks left out.
fn body<'a>(text: &'a str, lines: &[(usize, &str)], at: usize) -> Vec<&'a str> {
    let end = lines
        .iter()
        .find(|(offset, line)| *offset > at && heading_line(line))
        .map_or(text.len(), |(offset, _)| *offset);
    let mut body: Vec<&str> = text[at..end].lines().skip(1).map(str::trim_end).collect();
    while body.last().is_some_and(|line| line.is_empty()) {
        body.pop();
    }
    body
}

/// [`target`] at `path`, unless a topic file of `spec_root` holds the lesson already. Which
/// files hold the title is `vibe-spec`'s to say, as it does for `memory learn`.
fn lesson_target(
    paths: &FlowPaths,
    spec_root: Option<&Path>,
    path: PathBuf,
    lesson: &Lesson,
) -> Result<Target, String> {
    if let Some(root) = spec_root.filter(|root| root.join("lessons").is_dir()) {
        let dir = root.display().to_string();
        let args = ["memory", "titled", "--", &dir, &lesson.heading];
        let found = Tool::new(paths).accept(&args, READ_DEADLINE)?;
        for file in found.stdout.lines().filter(|file| *file != "lessons.md") {
            let topic = target(root.join(file), lesson)?;
            if topic.present {
                return Ok(topic);
            }
        }
    }
    target(path, lesson)
}

/// As `vibe memory learn` counts them: one id is one lesson. A title without an id is
/// compared as it is written.
fn same_lesson(a: &str, b: &str) -> bool {
    let id = slug(a);
    a == b || (!id.is_empty() && id == slug(b))
}

fn target(path: PathBuf, lesson: &Lesson) -> Result<Target, String> {
    let show = path.display().to_string();
    let old = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => Some(
            std::fs::read_to_string(&path).map_err(|err| format!("cannot read {show}: {err}"))?,
        ),
        Ok(_) => {
            return Err(format!(
                "refusing to write {show}: it is not a regular file"
            ));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("cannot inspect {show}: {err}")),
    };
    let text = old.as_deref().unwrap_or("");
    let (lines, open) = prose(text);
    let new = body(&lesson.text, &prose(&lesson.text).0, 0);
    let same: Vec<usize> = lines
        .iter()
        .filter(|(_, line)| title(line).is_some_and(|other| same_lesson(&other, &lesson.heading)))
        .map(|(offset, _)| *offset)
        .collect();
    let present = same.iter().any(|at| body(text, &lines, *at) == new);
    if !present && !same.is_empty() {
        return Err(format!(
            "{show} already has a lesson '{}' with another text; give this one another title",
            lesson.heading
        ));
    }
    if open && !present {
        return Err(format!(
            "{show} ends inside an open code fence or comment, which would hide the lesson"
        ));
    }
    Ok(Target { path, old, present })
}

/// `old` with one blank line and `lesson` at its end, in the line endings of `old`.
fn appended(old: &str, lesson: &str) -> String {
    let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let lesson = lesson.replace('\n', eol);
    let mut kept = old;
    // Trailing blank lines go; the last line with text keeps its bytes.
    while let Some(body) = kept.strip_suffix('\n') {
        let start = body.rfind('\n').map_or(0, |at| at + 1);
        if !body[start..].trim().is_empty() {
            break;
        }
        kept = &kept[..start];
    }
    if kept.is_empty() {
        return format!("{lesson}{eol}");
    }
    let end = if kept.ends_with('\n') { "" } else { eol };
    format!("{kept}{end}{eol}{lesson}{eol}")
}

/// The text of the lesson file once `lesson` is in it; `None` when nothing is to be added.
fn added(lesson: Option<&Lesson>, target: Option<&Target>) -> Option<String> {
    let (lesson, target) = (lesson?, target?);
    (!target.present).then(|| appended(target.old.as_deref().unwrap_or(""), &lesson.text))
}

/// Writes the lesson and the rendered rules together: all of them or none.
fn record_work(
    paths: &FlowPaths,
    lesson: Option<&Lesson>,
    target: Option<Target>,
    added: Option<String>,
    rules: Option<active_rules::Planned>,
    keep_time: bool,
    run: &mut Run,
) -> Result<(), String> {
    let mut writes = Vec::new();
    // A receipt keeps its time: a later one would vouch for later changes.
    let mut kept = None;
    if let (Some(lesson), Some(target)) = (lesson, target) {
        let show = paths.posix_relative(&target.path);
        let heading = &lesson.heading;
        match added {
            None => run.say(&format!("lesson '{heading}' is already in {show}")),
            Some(text) => {
                if keep_time {
                    let written = std::fs::metadata(&target.path)
                        .and_then(|m| m.modified())
                        .map_err(|err| format!("cannot inspect {show}: {err}"))?;
                    kept = Some((target.path.clone(), written));
                }
                run.say(&format!("added the lesson '{heading}' to {show}"));
                writes.push(vibe_core::fs::Write {
                    path: target.path,
                    show,
                    bytes: text.into_bytes(),
                    original: target.old.map(String::into_bytes),
                });
            }
        }
    }
    let rules_out = rules.map(|rules| {
        writes.extend(rules.writes);
        rules.out
    });
    vibe_core::fs::commit(&writes)?;
    run.out.push_str(&rules_out.unwrap_or_default());
    if let Some((path, written)) = kept {
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(written))
            .map_err(|err| format!("cannot keep the time of {}: {err}", path.display()))?;
    }
    Ok(())
}

fn plan_lesson(
    paths: &FlowPaths,
    args: &Args,
    lesson: Option<&Lesson>,
    target: Option<&Target>,
    run: &mut Run,
) {
    if let (Some(lesson), Some(target)) = (lesson, target) {
        let show = paths.posix_relative(&target.path);
        let heading = &lesson.heading;
        run.say(&if target.present {
            format!("lesson '{heading}' is already in {show}")
        } else {
            format!("would add the lesson '{heading}' to {show}")
        });
    } else if let Some(reason) = &args.no_lesson {
        run.say(&format!("no lesson: {}", diagnostic_value(reason)));
    }
}

/// The render of the rules, or `None` without an `AGENTS.md` to render them into.
fn rules(
    paths: &FlowPaths,
    lessons: Option<&str>,
    run: &mut Run,
) -> Result<Option<active_rules::Planned>, String> {
    let planned = active_rules::planned_write(paths, lessons)?;
    if planned.is_none() {
        run.warn("there is no AGENTS.md, so the active rules are not rendered");
    }
    Ok(planned)
}

/// The records of the last move must be writable before anything else is written.
fn prepare(paths: &FlowPaths) -> Result<(), String> {
    ledger::prepare(paths)?;
    payload::prepare(paths)
}

fn close(paths: &FlowPaths, start: &Cursor, record: &Value, run: &mut Run) -> Result<(), String> {
    run.closing = true;
    let moved = crate::cmd::state::finish(paths, start, record);
    run.out.push_str(&moved.stdout);
    run.err.push_str(&moved.stderr);
    if moved.code != 0 {
        return Err("the move to idle failed".to_string());
    }
    run.out.push_str(NEXT);
    Ok(())
}

/// The paths that the `## Shape changes` section of `design` names; `None` without the
/// section. A section that starts with `none` may say anything more, but names no path.
fn declared(design: &str) -> Result<Option<Vec<String>>, String> {
    let (lines, _) = prose(design);
    let mut lines = lines.into_iter();
    if !lines.any(|(_, line)| line.trim_end() == "## Shape changes") {
        return Ok(None);
    }
    let (mut paths, mut none) = (Vec::new(), false);
    let section = lines.take_while(|(_, line)| !line.starts_with("## ") && !line.starts_with("# "));
    for (offset, line) in section {
        // Indented lines describe the item above them.
        if line.trim().is_empty() || line.starts_with([' ', '\t']) {
            continue;
        }
        let item = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| {
                let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
                rest.strip_prefix(". ").filter(|_| rest.len() < line.len())
            });
        let word = item
            .unwrap_or(line)
            .trim()
            .trim_start_matches('`')
            .to_ascii_lowercase();
        if word
            .strip_prefix("none")
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        {
            none = true;
            continue;
        }
        let path = item
            .and_then(|item| item.trim_start().strip_prefix('`'))
            .and_then(|item| item.split_once('`'))
            .map(|(path, _)| path)
            .filter(|path| !path.is_empty());
        match path {
            Some(path) => paths.push(path.to_string()),
            None if none => {}
            None => {
                let number = design[..offset].matches('\n').count() + 1;
                return Err(format!(
                    "'## Shape changes', line {number} of {{design}}: expected '- `<path>`' or 'none', found: {}",
                    diagnostic_value(line)
                ));
            }
        }
    }
    match (none, paths.is_empty()) {
        (true, false) => {
            Err("'## Shape changes' must say 'none' or list paths, and not both".to_string())
        }
        (false, true) => Err(
            "'## Shape changes' is empty: write 'none', or list items that start with a path in backticks"
                .to_string(),
        ),
        _ => Ok(Some(paths)),
    }
}

/// Refuses a path that is not a file name below `root`, links resolved.
fn inside(root: &Path, path: &str) -> Result<(), String> {
    let outside = || {
        format!(
            "'## Shape changes' names '{}', which is outside the spec root; paths are relative to it",
            diagnostic_value(path)
        )
    };
    let rel = Path::new(path);
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    let home = root.canonicalize().map_err(|err| err.to_string())?;
    // The nearest part that exists, a dangling link included.
    let full = root.join(rel);
    let existing = full
        .ancestors()
        .find(|part| std::fs::symlink_metadata(part).is_ok())
        .ok_or_else(outside)?;
    match existing.canonicalize() {
        Ok(real) if real.starts_with(&home) => Ok(()),
        _ => Err(outside()),
    }
}

fn folder(path: &str) -> String {
    format!(
        "'## Shape changes' names the folder '{}': name a file, not a folder",
        diagnostic_value(path)
    )
}

/// Checks the declared shape changes; `true` when the designs declare `none`.
fn check_shape_changes(
    paths: &FlowPaths,
    tool: &Tool,
    spec_root: &Path,
    feature: &str,
    designs: &[String],
    args: &Args,
    run: &mut Run,
) -> Result<bool, String> {
    let mut named = Vec::new();
    let mut sections = 0;
    for design in designs {
        let body = tool.content(feature, design)?;
        if let Some(found) = declared(&body).map_err(|why| why.replace("{design}", design))? {
            sections += 1;
            named.extend(found);
        }
    }
    if sections == 0 {
        run.warn(
            "the design has no '## Shape changes' section, so no declared change can be checked",
        );
        return Ok(false);
    }
    for path in &named {
        inside(spec_root, path)?;
        if spec_root.join(path).is_dir() {
            return Err(folder(path));
        }
    }
    if named.is_empty() {
        // Every design has to say so: a missing section declares nothing.
        return Ok(sections == designs.len());
    }
    if git(paths.root(), &["rev-parse", "--is-inside-work-tree"]).is_err() {
        run.warn("Git does not answer, so the declared shape changes are not checked");
        return Ok(false);
    }
    let base = base_point(spec_root, args.base.as_deref())?;
    let mut same = Vec::new();
    for path in &named {
        let then = git(
            spec_root,
            &["rev-parse", "--verify", "-q", &format!("{base}:./{path}")],
        )
        .ok();
        // A folder that is gone from the tree.
        if git(spec_root, &["cat-file", "-t", &format!("{base}:./{path}")])
            .is_ok_and(|kind| kind.trim() == "tree")
        {
            return Err(folder(path));
        }
        let now = if spec_root.join(path).exists() {
            Some(git(spec_root, &["hash-object", "--", path])?)
        } else {
            None
        };
        if then == now {
            same.push(diagnostic_value(path));
        }
    }
    if same.is_empty() {
        return Ok(false);
    }
    Err(format!(
        "declared in '## Shape changes' but not changed since the branch base: {}; write the change or correct the design",
        same.join(", ")
    ))
}

fn check_tensions(spec_root: &Path) -> Result<(), String> {
    let dir = spec_root.join("questions");
    let cannot = |err: std::io::Error| format!("cannot read {}: {err}", dir.display());
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(cannot(err)),
    };
    let mut open = Vec::new();
    for entry in entries {
        let name = entry.map_err(cannot)?.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("tension-") && name.ends_with(".md") {
            open.push(diagnostic_value(&name));
        }
    }
    if open.is_empty() {
        return Ok(());
    }
    open.sort();
    Err(format!(
        "open tension notes under questions/: {}; resolve each in strategy or move it to the PR body, then delete it",
        open.join(", ")
    ))
}
