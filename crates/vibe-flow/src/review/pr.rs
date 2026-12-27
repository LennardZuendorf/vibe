//! A stored run's diagram as a pull request section.
//!
//! The output goes to a public page, over text a person wrote: every doubt
//! about what may be shown, or what may be replaced, is a refusal.
use std::fs;
use std::io::ErrorKind;
use std::ops::Range;
use std::time::Duration;

use serde_json::Value;

use super::brief::shown_path;
use super::store::{Store, run_id_ok};
use super::summary::{Diagram, DiagramEntry, mermaid, read_diagrams};
use crate::candidate::tracked_engine_state;
use crate::paths::FlowPaths;
use crate::runtime::confined;

pub const START_MARKER: &str = "<!-- vibe-review:start -->";
pub const END_MARKER: &str = "<!-- vibe-review:end -->";

const SUMMARY_OPENS: &str = "<details><summary>How it flows (at `";
const SUMMARY_CLOSES: &str = "`)</summary>";
const DIAGRAM_OPENS: [&str; 3] = ["", "```mermaid", "sequenceDiagram"];
const NOTICE: &str = "Drawn by a reviewer agent, not verified.";
const DIAGRAM_CLOSES: [&str; 5] = ["```", "", NOTICE, "", "</details>"];

/// Why nothing was printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The request cannot be met: exit 2.
    Refused(String),
    /// The run or the repository cannot be read: exit 3.
    Broken(String),
}

fn refused(why: impl Into<String>) -> Refusal {
    Refusal::Refused(why.into())
}

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// Fixed text around the diagram: nothing else of a run may be public.
pub fn section(diagram: &Diagram, commit: &str) -> String {
    format!(
        "{START_MARKER}\n{SUMMARY_OPENS}{}{SUMMARY_CLOSES}\n\n```mermaid\n{}```\n\n\
         {NOTICE}\n\n</details>\n{END_MARKER}",
        short(commit),
        mermaid(diagram),
    )
}

/// One line of a description, without its ending.
struct Line<'a> {
    text: &'a str,
    /// Where `text` lies in the description.
    span: Range<usize>,
    /// Inside a code fence, or one of its two fence lines.
    fenced: bool,
}

/// The character and length of the fence that `text` starts with, and the rest.
fn run_of(text: &str) -> Option<(char, usize, &str)> {
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = text.trim_start_matches(mark);
    let length = text.len() - rest.len();
    (length >= 3).then_some((mark, length, rest))
}

/// `text` after at most 3 spaces; more make it the author's code.
fn unindented(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(' ');
    (text.len() - rest.len() <= 3).then_some(rest)
}

/// The character, length and indent of an open fence.
type Fence = Option<(char, usize, usize)>;

fn indent(text: &str) -> usize {
    text.len() - text.trim_start_matches(' ').len()
}

/// Whether `text` belongs to a fence, moving `open` past it.
fn fenced(open: &mut Fence, text: &str) -> bool {
    match (*open, unindented(text).and_then(run_of)) {
        (Some((mark, length, _)), Some((c, n, rest))) => {
            if c == mark && n >= length && rest.trim_matches([' ', '\t']).is_empty() {
                *open = None;
            }
            true
        }
        (Some(_), None) => true,
        (None, Some((c, n, info))) if c == '~' || !info.contains('`') => {
            *open = Some((c, n, indent(text)));
            true
        }
        (None, _) => false,
    }
}

struct Walked<'a> {
    lines: Vec<Line<'a>>,
    /// A fence is still open after the last line.
    open: bool,
    /// A non-blank line after a fence's opener, up to and including its closer,
    /// is indented less than the opener.
    dedented: bool,
}

fn walk(body: &str) -> Walked<'_> {
    let mut open: Fence = None;
    let mut dedented = false;
    let mut lines = Vec::new();
    let mut at = 0;
    for raw in body.split_inclusive('\n') {
        let mut text = raw.strip_suffix('\n').unwrap_or(raw);
        text = text.strip_suffix('\r').unwrap_or(text);
        let end = at + text.len();
        if at == 0 {
            text = text.strip_prefix('\u{feff}').unwrap_or(text);
        }
        let opener = open;
        lines.push(Line {
            text,
            span: end - text.len()..end,
            fenced: fenced(&mut open, text),
        });
        let blank = text.trim_matches([' ', '\t']).is_empty();
        dedented |= !blank && opener.is_some_and(|(_, _, by)| indent(text) < by);
        at += raw.len();
    }
    Walked {
        lines,
        open: open.is_some(),
        dedented,
    }
}

/// `Some(true)` for a start marker line, `Some(false)` for an end marker line.
fn marker(text: &str) -> Option<bool> {
    match unindented(text)?.trim_end_matches([' ', '\t']) {
        START_MARKER => Some(true),
        END_MARKER => Some(false),
        _ => None,
    }
}

/// `text` without the list markers it follows.
fn after_list_markers(text: &str) -> &str {
    let blank = [' ', '\t'];
    let mut rest = text.trim_start_matches(blank);
    loop {
        let number = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let item = if number.len() < rest.len() {
            number.strip_prefix(['.', ')'])
        } else {
            rest.strip_prefix(['-', '*', '+'])
        };
        match item.filter(|after| after.starts_with(blank)) {
            Some(after) => rest = after.trim_start_matches(blank),
            None => return rest,
        }
    }
}

/// A fence that may belong to a list, where `walk` cannot tell an opening from
/// a closing one.
fn doubtful_fence(text: &str) -> bool {
    let rest = after_list_markers(text);
    rest.len() < text.len() && run_of(rest).is_some()
}

fn by_hand(why: &str) -> String {
    format!("the description has {why}; fix it by hand")
}

/// `text` after a participant id, `P<n>`.
fn after_id(text: &str) -> Option<&str> {
    let number = text.strip_prefix('P')?;
    let rest = number.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < number.len()).then_some(rest)
}

/// A participant or a message, the two lines `mermaid` writes.
fn diagram_line(text: &str) -> bool {
    let said = match text.strip_prefix("  participant ") {
        Some(rest) => after_id(rest).and_then(|r| r.strip_prefix(" as ")),
        None => text
            .strip_prefix("  ")
            .and_then(after_id)
            .and_then(|r| after_id(r.strip_prefix("->>")?))
            .and_then(|r| r.strip_prefix(": ")),
    };
    said.is_some_and(|said| !said.is_empty())
}

/// Whether the lines between two markers are a section as vibe writes it.
fn as_written(inner: &[Line]) -> bool {
    let mut texts = inner.iter().map(|l| l.text);
    let summary = texts.next().is_some_and(|summary| {
        summary.starts_with(SUMMARY_OPENS) && summary.ends_with(SUMMARY_CLOSES)
    });
    if !summary || !DIAGRAM_OPENS.iter().all(|&want| texts.next() == Some(want)) {
        return false;
    }
    let rest: Vec<&str> = texts.collect();
    let lines = rest.iter().take_while(|text| diagram_line(text)).count();
    lines > 0 && rest[lines..] == DIAGRAM_CLOSES
}

/// The first and last line of the one section, or `None` without marker lines.
fn found(lines: &[Line]) -> Result<Option<(usize, usize)>, String> {
    let lone = || by_hand("a vibe-review marker line without its partner or its <details> lines");
    let mut sections = Vec::new();
    let mut start = None;
    for (at, line) in lines.iter().enumerate() {
        match (marker(line.text), start) {
            (None, _) => {}
            (Some(true), None) => start = Some(at),
            (Some(false), Some(first)) => {
                if !as_written(&lines[first + 1..at]) {
                    return Err(by_hand(
                        "a vibe-review section with lines vibe did not write",
                    ));
                }
                sections.push((first, at));
                start = None;
            }
            _ => return Err(lone()),
        }
    }
    match (start, sections.as_slice()) {
        (Some(_), _) => Err(lone()),
        (None, []) => Ok(None),
        (None, [one]) => Ok(Some(*one)),
        (None, _) => Err(by_hand("more than one vibe-review section")),
    }
}

/// `body` with its section replaced, or with `section` appended. Every byte
/// outside the old section stays.
pub fn splice(body: &str, section: &str) -> Result<String, String> {
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let section = section.replace('\n', nl);
    let Walked {
        lines,
        open,
        dedented,
    } = walk(body);
    let fence =
        || by_hand("a vibe-review marker line in a code fence, or ends inside an open fence");
    if open || lines.iter().any(|l| l.fenced && marker(l.text).is_some()) {
        return Err(fence());
    }
    let Some((first, last)) = found(&lines)? else {
        if dedented {
            return Err(by_hand(
                "a code fence with a line indented less than its opening, so it may still be open",
            ));
        }
        return Ok(appended(body, &section, nl));
    };
    // Markdown ends a line there and the walk does not, so it may miss a fence.
    if body.replace("\r\n", "").contains('\r') {
        return Err(by_hand(
            "a carriage return without a line feed, so the old section cannot be found safely; remove the old section",
        ));
    }
    let mut outside = lines[..first].iter().chain(&lines[last + 1..]);
    if outside.any(|l| doubtful_fence(l.text)) {
        return Err(by_hand(
            "a code fence in a list or indented, so the old section cannot be found safely; remove the old section",
        ));
    }
    let (from, to) = (lines[first].span.start, lines[last].span.end);
    Ok(format!("{}{section}{}", &body[..from], &body[to..]))
}

/// One blank line between the description and the section.
fn appended(body: &str, section: &str, nl: &str) -> String {
    let gap = match body.strip_suffix('\n') {
        _ if body.is_empty() => 0,
        None => 2,
        Some(rest) if rest.strip_suffix('\r').unwrap_or(rest).ends_with('\n') => 0,
        Some(_) => 1,
    };
    format!("{body}{}{section}{nl}", nl.repeat(gap))
}

fn full_id(head: &str) -> bool {
    matches!(head.len(), 40 | 64) && head.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The status of a run. Only a run that is not there is a refusal: one that
/// is there and cannot be read is broken.
fn status_of(paths: &FlowPaths, id: &str) -> Result<Value, Refusal> {
    let absent = || refused(format!("no such run: {id:?}"));
    // Checked before the id becomes part of a path.
    if !run_id_ok(id) {
        return Err(absent());
    }
    let dir = paths.reviews_dir().join(id);
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(absent()),
        Ok(found) if found.is_file() => return Err(absent()),
        _ => {}
    }
    let status = Store::new(paths)
        .fetch(id, Duration::ZERO)
        .map_err(Refusal::Broken)?;
    if !status["state"].is_string() {
        let path = dir.join("status.json");
        return Err(Refusal::Broken(format!("{}: no state", path.display())));
    }
    Ok(status)
}

/// The diagrams of a finished run.
fn stored(paths: &FlowPaths, id: &str) -> Result<Vec<DiagramEntry>, Refusal> {
    let status = status_of(paths, id)?;
    if status["state"] != "done" {
        let state = shown_path(status["state"].as_str().unwrap_or("unknown"));
        return Err(refused(format!("{id} is not finished (state: {state})")));
    }
    let path = paths.reviews_dir().join(id).join("latest.json");
    confined(paths, &path).map_err(Refusal::Broken)?;
    let broken = |e: String| Refusal::Broken(format!("{}: {e}", path.display()));
    let text = fs::read_to_string(&path).map_err(|e| broken(e.to_string()))?;
    let result: Value = serde_json::from_str(&text).map_err(|e| broken(e.to_string()))?;
    match read_diagrams(&result) {
        Some(entries) if !entries.is_empty() => Ok(entries),
        _ => Err(refused(format!(
            "{id} has no diagram: it was not run with --diagram"
        ))),
    }
}

/// The one entry that `worktree` names. Labels are untrusted, so quoted.
fn chosen<'a>(
    id: &str,
    entries: &'a [DiagramEntry],
    worktree: Option<&str>,
) -> Result<&'a DiagramEntry, Refusal> {
    let labels = || {
        let quoted = entries.iter().map(|e| format!("{:?}", e.worktree));
        quoted.collect::<Vec<_>>().join(", ")
    };
    let Some(label) = worktree else {
        return match entries {
            [one] => Ok(one),
            _ => Err(refused(format!(
                "{id} has several diagrams ({}); pass --worktree <label>",
                labels()
            ))),
        };
    };
    let mut named = entries.iter().filter(|e| e.worktree == label);
    match (named.next(), named.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => Err(refused(format!(
            "{id} has no diagram for {label:?}; labels: {}",
            labels()
        ))),
        _ => Err(refused(format!(
            "{id} has more than one diagram labelled {label:?}; review worktrees with different directory names"
        ))),
    }
}

/// The section for an entry that shows exactly the commit `head`.
fn section_at(id: &str, entry: &DiagramEntry, head: &str) -> Result<String, Refusal> {
    let diagram = entry.drawing.as_ref().map_err(|note| {
        refused(format!(
            "{id} has no diagram: {note}; run `vibe flow review --diagram --continue` to ask again"
        ))
    })?;
    let Some(commit) = entry.commit.as_deref() else {
        return Err(refused(
            "the diagram has no commit: the worktree had uncommitted or untracked files (commit, then run `vibe flow review --diagram --continue`), or it is a sparse checkout, from which a diagram cannot be posted",
        ));
    };
    if commit != head {
        return Err(refused(format!(
            "the diagram shows {}, not --head {}; run `vibe flow review --diagram --continue` on that commit",
            short(commit),
            short(head)
        )));
    }
    Ok(section(diagram, commit))
}

/// The exact standard output of `pr-section`.
pub fn render(
    paths: &FlowPaths,
    run_id: &str,
    head: &str,
    worktree: Option<&str>,
    body: Option<&str>,
) -> Result<String, Refusal> {
    if !full_id(head) {
        return Err(refused("--head needs the pull request's full commit id"));
    }
    if let Some(path) = tracked_engine_state(paths.root(), None).map_err(Refusal::Broken)? {
        return Err(refused(format!(
            "Git tracks {}, under .vibe/run/flow, so the stored run may be forged",
            shown_path(&path)
        )));
    }
    let entries = stored(paths, run_id)?;
    let entry = chosen(run_id, &entries, worktree)?;
    let section = section_at(run_id, entry, head)?;
    let Some(body) = body else {
        return Ok(format!("{section}\n"));
    };
    if body.trim_start_matches('\u{feff}').trim().is_empty() {
        return Err(refused(
            "the --body file is empty; for a pull request without a description, leave --body out",
        ));
    }
    splice(body, &section).map_err(Refusal::Refused)
}
