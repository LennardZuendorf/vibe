//! Pure listing and ticking of the `- [ ]` / `- [x]` boxes of a plan.
//!
//! A task is a `### Task <n>[: title]` heading (`Form::Task`) or a
//! `### <feature>/<n>` heading (`Form::Unit`); its section runs to the next
//! `## `/`### ` line. Boxes outside fenced code are counted and statuses are
//! derived with the readers `plan` uses (`query::{task_heading, unit_heading,
//! count_box, close}`), so the two cannot diverge. Ticking flips one marker
//! byte and nothing else, so line endings and every other byte survive.
use crate::query::{self, count_box, task_heading, unit_heading};
use crate::text::{Fences, lines, trim_space, trim_start_space};

/// The heading form a plan uses for its tasks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// `### Task <n>[: title]`.
    Task,
    /// `### <feature>/<n>[ - title]`.
    Unit,
}

/// One task heading with its box counts and derived status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskInfo {
    pub id: String,
    pub title: Option<String>,
    /// The text of the section's first `Notes:` line.
    pub notes: Option<String>,
    /// `todo`, `in-progress` or `done`, exactly as `plan` derives it.
    pub status: &'static str,
    pub done: usize,
    pub total: usize,
}

/// One checkbox of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    /// 1-based, as `tick` counts it.
    pub step: usize,
    pub text: String,
    pub done: bool,
}

/// A task with its checkboxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskSteps {
    pub info: TaskInfo,
    pub steps: Vec<Step>,
}

/// Why a tick is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TickError {
    TaskNotFound,
    TaskAmbiguous,
    StepRequired,
    StepNotFound,
    AlreadySet,
}

/// One task section: its heading and the byte offset of each box marker.
struct Section {
    id: String,
    title: Option<String>,
    /// Set by the first `Notes:` line, even an empty one.
    notes: Option<String>,
    boxes: Vec<Marker>,
}

struct Marker {
    /// Offset of the byte between `[` and `]`.
    at: usize,
    done: bool,
    text: String,
}

/// The checkbox of `line`: the marker's offset in it and whether it is ticked.
fn marker(line: &[u8]) -> Option<(usize, bool)> {
    let (mut done, mut todo) = (0, 0);
    count_box(line, &mut done, &mut todo);
    let indent = line.len() - trim_start_space(line).len();
    (done + todo > 0).then_some((indent + 3, done > 0))
}

/// The text after a leading `Notes:` or `**Notes:**`.
fn notes(line: &[u8]) -> Option<String> {
    let line = trim_space(line);
    let rest = line
        .strip_prefix(b"**Notes:**")
        .or_else(|| line.strip_prefix(b"Notes:"))?;
    Some(String::from_utf8_lossy(trim_space(rest)).into_owned())
}

fn heading(form: Form, feature: &str, line: &[u8]) -> Option<(String, Option<String>)> {
    match form {
        Form::Task => task_heading(line),
        Form::Unit => unit_heading(line, feature),
    }
}

/// Task sections of `text`, scanned like `query::task_rows`/`heading_rows`
/// (fenced code skipped, any `## `/`### ` line closes a section).
fn sections(text: &[u8], form: Form, feature: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut open = false;
    let mut fences = Fences::new();
    let mut at = 0;
    for line in lines(text) {
        let start = at;
        at += line.len() + 1;
        if fences.skip(line) {
            continue;
        }
        if line.starts_with(b"## ") || line.starts_with(b"### ") {
            open = false;
            if let Some((id, title)) = heading(form, feature, line) {
                out.push(Section {
                    id,
                    title,
                    notes: None,
                    boxes: Vec::new(),
                });
                open = true;
            }
            continue;
        }
        let Some(section) = out.last_mut().filter(|_| open) else {
            continue;
        };
        if section.notes.is_none() {
            section.notes = notes(line);
        }
        if let Some((at, done)) = marker(line) {
            let rest = line.get(at + 2..).unwrap_or_default();
            let rest = rest.strip_suffix(b"\r").unwrap_or(rest);
            section.boxes.push(Marker {
                at: start + at,
                done,
                text: String::from_utf8_lossy(trim_space(rest)).replace("**", ""),
            });
        }
    }
    out
}

/// The task headings of `text` with box counts and derived status.
pub(crate) fn tasks(text: &[u8], form: Form, feature: &str) -> Vec<TaskInfo> {
    task_steps(text, form, feature)
        .into_iter()
        .map(|t| t.info)
        .collect()
}

/// `tasks` with each task's checkboxes.
pub(crate) fn task_steps(text: &[u8], form: Form, feature: &str) -> Vec<TaskSteps> {
    sections(text, form, feature)
        .into_iter()
        .map(|s| {
            let done = s.boxes.iter().filter(|b| b.done).count();
            let total = s.boxes.len();
            let steps = s
                .boxes
                .into_iter()
                .enumerate()
                .map(|(i, b)| Step {
                    step: i + 1,
                    text: b.text,
                    done: b.done,
                })
                .collect();
            TaskSteps {
                info: TaskInfo {
                    id: s.id,
                    title: s.title,
                    notes: s.notes.filter(|n| !n.is_empty()),
                    status: query::status(done, total - done),
                    done,
                    total,
                },
                steps,
            }
        })
        .collect()
}

/// Checkboxes outside code fences, wherever they stand.
pub(crate) fn loose_boxes(text: &[u8]) -> usize {
    let mut fences = Fences::new();
    lines(text)
        .into_iter()
        .filter(|line| !fences.skip(line) && marker(line).is_some())
        .count()
}

/// `text` with box `step` (1-based, over every box) of task `id` set to
/// `done`. One marker byte changes; the output has the input's length.
pub(crate) fn tick(
    text: &[u8],
    form: Form,
    feature: &str,
    id: &str,
    step: Option<usize>,
    done: bool,
) -> Result<Vec<u8>, TickError> {
    let mut hits = sections(text, form, feature)
        .into_iter()
        .filter(|s| s.id == id);
    let section = hits.next().ok_or(TickError::TaskNotFound)?;
    if hits.next().is_some() {
        return Err(TickError::TaskAmbiguous);
    }
    if section.boxes.is_empty() {
        return Err(TickError::StepNotFound);
    }
    let step = step.ok_or(TickError::StepRequired)?;
    let &Marker {
        at, done: ticked, ..
    } = step
        .checked_sub(1)
        .and_then(|k| section.boxes.get(k))
        .ok_or(TickError::StepNotFound)?;
    if ticked == done {
        return Err(TickError::AlreadySet);
    }
    let mut out = text.to_vec();
    out[at] = if done { b'x' } else { b' ' };
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PLAN: &str =
        "# Plan\n\n### Task 1: One\n\n- [ ] a\n- [ ] b\n\n### Task 2: Two\n\n- [x] c\n";

    fn tick_task(
        text: &str,
        id: &str,
        step: Option<usize>,
        done: bool,
    ) -> Result<Vec<u8>, TickError> {
        tick(text.as_bytes(), Form::Task, "f", id, step, done)
    }

    #[test]
    fn ticks_exactly_one_byte() {
        let out = tick_task(PLAN, "Task 1", Some(2), true).unwrap();
        assert_eq!(out.len(), PLAN.len());
        let diff: Vec<usize> = (0..out.len())
            .filter(|&i| out[i] != PLAN.as_bytes()[i])
            .collect();
        assert_eq!(diff.len(), 1);
        assert_eq!(PLAN.as_bytes()[diff[0]], b' ');
        assert_eq!(out[diff[0]], b'x');
        assert_eq!(
            String::from_utf8(out).unwrap(),
            PLAN.replace("- [ ] b", "- [x] b")
        );
    }

    #[test]
    fn unticks() {
        let out = tick_task(PLAN, "Task 2", Some(1), false).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            PLAN.replace("- [x] c", "- [ ] c")
        );
        let upper = PLAN.replace("- [x] c", "- [X] c");
        let out = tick_task(&upper, "Task 2", Some(1), false).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            PLAN.replace("- [x] c", "- [ ] c")
        );
    }

    #[test]
    fn crlf_is_preserved() {
        let crlf = PLAN.replace('\n', "\r\n");
        let out = tick_task(&crlf, "Task 1", Some(1), true).unwrap();
        assert_eq!(out.len(), crlf.len());
        let diff = (0..out.len())
            .filter(|&i| out[i] != crlf.as_bytes()[i])
            .count();
        assert_eq!(diff, 1);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            crlf.replace("- [ ] a", "- [x] a")
        );
    }

    #[test]
    fn fenced_boxes_are_not_counted() {
        let text = "### Task 1: One\n\n```\n- [ ] fake\n```\n\n- [ ] real\n";
        let info = tasks(text.as_bytes(), Form::Task, "f");
        assert_eq!(info.len(), 1);
        assert_eq!((info[0].done, info[0].total), (0, 1));
        let out = tick_task(text, "Task 1", Some(1), true).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            text.replace("- [ ] real", "- [x] real")
        );
        assert_eq!(
            tick_task(text, "Task 1", Some(2), true),
            Err(TickError::StepNotFound)
        );
    }

    #[test]
    fn duplicate_task_headings_are_ambiguous() {
        let text = "### Task 1: A\n- [ ] a\n\n### Task 1: B\n- [ ] b\n";
        assert_eq!(
            tick_task(text, "Task 1", Some(1), true),
            Err(TickError::TaskAmbiguous)
        );
        assert_eq!(
            tick_task(PLAN, "Task 9", Some(1), true),
            Err(TickError::TaskNotFound)
        );
    }

    #[test]
    fn step_required_when_task_has_boxes() {
        assert_eq!(
            tick_task(PLAN, "Task 1", None, true),
            Err(TickError::StepRequired)
        );
    }

    #[test]
    fn zero_box_task_is_step_not_found() {
        let text = "### Task 1: Empty\n\nprose\n\n### Task 2: Next\n- [ ] x\n";
        assert_eq!(
            tick_task(text, "Task 1", Some(1), true),
            Err(TickError::StepNotFound)
        );
        assert_eq!(
            tick_task(text, "Task 1", None, true),
            Err(TickError::StepNotFound)
        );
        assert_eq!(
            tick_task(PLAN, "Task 1", Some(0), true),
            Err(TickError::StepNotFound)
        );
        assert_eq!(
            tick_task(PLAN, "Task 1", Some(3), true),
            Err(TickError::StepNotFound)
        );
        let info = tasks(text.as_bytes(), Form::Task, "f");
        assert_eq!((info[0].status, info[0].total), ("todo", 0));
    }

    #[test]
    fn already_set_is_refused() {
        assert_eq!(
            tick_task(PLAN, "Task 2", Some(1), true),
            Err(TickError::AlreadySet)
        );
        assert_eq!(
            tick_task(PLAN, "Task 1", Some(1), false),
            Err(TickError::AlreadySet)
        );
    }

    #[test]
    fn status_is_derived() {
        let text = "### Task 1: A\n- [ ] a\n- [ ] b\n### Task 2: B\n- [x] a\n- [ ] b\n### Task 3\n- [x] a\n";
        let info = tasks(text.as_bytes(), Form::Task, "f");
        let got: Vec<_> = info
            .iter()
            .map(|t| (t.id.as_str(), t.status, t.done, t.total))
            .collect();
        assert_eq!(
            got,
            [
                ("Task 1", "todo", 0, 2),
                ("Task 2", "in-progress", 1, 2),
                ("Task 3", "done", 1, 1)
            ]
        );
        assert_eq!(info[0].title.as_deref(), Some("A"));
        assert_eq!(info[2].title, None);
    }

    #[test]
    fn unit_form_ticks_like_task_form() {
        let text = "## Units\n\n### f/1 — First\n- [ ] a\n- [ ] b\n\n### f/2\n- [x] c\n";
        let info = tasks(text.as_bytes(), Form::Unit, "f");
        assert_eq!(info.len(), 2);
        assert_eq!((info[0].id.as_str(), info[0].status), ("f/1", "todo"));
        assert_eq!(info[0].title.as_deref(), Some("First"));
        let out = tick(text.as_bytes(), Form::Unit, "f", "f/1", Some(2), true).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            text.replace("- [ ] b", "- [x] b")
        );
        assert_eq!(
            tick(text.as_bytes(), Form::Unit, "f", "Task 1", Some(1), true),
            Err(TickError::TaskNotFound)
        );
    }

    #[test]
    fn ticks_an_indented_box() {
        let text = "### Task 1: One\n  - [ ] x\n";
        let out = tick_task(text, "Task 1", Some(1), true).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "### Task 1: One\n  - [x] x\n"
        );
    }

    #[test]
    fn ticks_a_plan_without_a_trailing_newline() {
        let text = "### Task 1: One\n- [ ] a\n- [ ] b";
        let out = tick_task(text, "Task 1", Some(2), true).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "### Task 1: One\n- [ ] a\n- [x] b"
        );
        let out = tick_task("### Task 1: One\n- [ ] a", "Task 1", Some(1), true).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "### Task 1: One\n- [x] a");
    }

    #[test]
    fn matches_the_plan_readers() {
        let text = "## H\n### Task 1: A\n  - [x] a\n```\n- [ ] no\n```\n- [ ] b\n#### sub\n- [ ] c\n### Task 2\n### Task x\n- [x] z\n### Task 3: C\n- [X] d\n";
        let want = crate::query::task_rows(text.as_bytes());
        let got = tasks(text.as_bytes(), Form::Task, "f");
        let pairs: Vec<_> = want
            .iter()
            .map(|r| (&r.id, r.status.as_str(), &r.title))
            .collect();
        let have: Vec<_> = got.iter().map(|t| (&t.id, t.status, &t.title)).collect();
        assert_eq!(pairs, have);
        let units = text.replace("### Task ", "### f/");
        let want = crate::query::heading_rows(units.as_bytes(), "f");
        let got = tasks(units.as_bytes(), Form::Unit, "f");
        let pairs: Vec<_> = want
            .iter()
            .map(|r| (&r.id, r.status.as_str(), &r.title))
            .collect();
        let have: Vec<_> = got.iter().map(|t| (&t.id, t.status, &t.title)).collect();
        assert_eq!(pairs, have);
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn steps_carry_their_text_and_number() {
        let text = "### Task 1: One\n\n- [ ] **Step 1: Write the test**\n  - [x]   run it   \n\n### Task 2\n";
        let got = task_steps(text.as_bytes(), Form::Task, "f");
        assert_eq!(got.len(), 2);
        let steps: Vec<_> = got[0]
            .steps
            .iter()
            .map(|s| (s.step, s.text.as_str(), s.done))
            .collect();
        assert_eq!(
            steps,
            [(1, "Step 1: Write the test", false), (2, "run it", true)]
        );
        assert!(got[1].steps.is_empty());
    }

    #[test]
    fn a_fenced_box_is_no_step() {
        let text = "### Task 1: One\n```\n- [ ] fake\n```\n- [ ] real\n";
        let got = task_steps(text.as_bytes(), Form::Task, "f");
        assert_eq!(got[0].steps.len(), 1);
        assert_eq!(got[0].steps[0].text, "real");
        assert_eq!(loose_boxes(text.as_bytes()), 1);
        assert_eq!(loose_boxes(b"# P\n- [x] a\n## S\n- [ ] b\n"), 2);
    }

    #[test]
    fn crlf_is_not_part_of_the_text() {
        let text = "### Task 1: One\r\n- [ ] **a**\r\n- [x] b\r\n";
        let got = task_steps(text.as_bytes(), Form::Task, "f");
        let texts: Vec<_> = got[0].steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["a", "b"]);
    }

    #[test]
    fn steps_and_counts_agree() {
        let text = "### Task 1: A\n- [x] a\n- [ ] b\n```\n- [ ] no\n```\n#### sub\n- [X] c\n### Task 2\n## End\n- [ ] out\n";
        let got = task_steps(text.as_bytes(), Form::Task, "f");
        assert_eq!(got.len(), 2);
        for task in &got {
            assert_eq!(task.steps.len(), task.info.total, "{}", task.info.id);
            assert_eq!(task.steps.iter().filter(|s| s.done).count(), task.info.done);
        }
        let infos: Vec<_> = got.into_iter().map(|t| t.info).collect();
        assert_eq!(infos, tasks(text.as_bytes(), Form::Task, "f"));
    }
}
