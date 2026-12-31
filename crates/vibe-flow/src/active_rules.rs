//! `vibe-flow render active-rules [--write|--check]`: the capped digest of the spec root's
//! `lessons.md` and `lessons/*.md`, held between the `vibe:active-rules` markers of `AGENTS.md`.
//!
//! The digest is generated output. `lessons.md` stays the source: pinned lessons
//! (`**Pinned-by:**`) first, then the newest `**Date:**`, five at most. `--write` changes only
//! the text between the markers, or appends the block when there is none, and keeps the file's
//! mode. A `CLAUDE.md` of its own is updated too when it already carries the block. A link is
//! written through; one that dangles or leaves the repository is refused.

use std::cmp::Reverse;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::agents_md::Mode;
use crate::cmd::Outcome;
use crate::paths::FlowPaths;

const START: &str = "<!-- vibe:active-rules:start -->";
const END: &str = "<!-- vibe:active-rules:end -->";
const CAP: usize = 5;
const EMPTY: &str = "_No lessons recorded yet._";

#[derive(Default)]
struct Lesson {
    title: String,
    rule: String,
    date: String,
    pinned: bool,
}

/// The lessons of `text`. A comment that starts a line is skipped, so the format template at
/// the end of the file is no lesson; one inside a rule is text.
fn lessons(text: &str) -> Vec<Lesson> {
    let mut found: Vec<Lesson> = Vec::new();
    let mut comment = false;
    for line in text.lines() {
        comment |= line.trim_start().starts_with("<!--");
        if comment {
            comment = !line.contains("-->");
            continue;
        }
        if let Some(title) = line.strip_prefix("### ") {
            found.push(Lesson {
                title: title.to_string(),
                ..Lesson::default()
            });
        } else if let Some(lesson) = found.last_mut() {
            if let Some(rule) = line.strip_prefix("**Rule:**") {
                lesson.rule = rule.trim_start_matches(' ').to_string();
            } else if let Some(date) = line.strip_prefix("**Date:**") {
                lesson.date = date.trim_start_matches(' ').to_string();
            } else if line.starts_with("**Pinned-by:**") {
                lesson.pinned = true;
            }
        }
    }
    found
}

fn digest(text: &str) -> String {
    let mut found = lessons(text);
    found.sort_by(|a, b| {
        (Reverse(a.pinned), Reverse(&a.date), &a.title).cmp(&(
            Reverse(b.pinned),
            Reverse(&b.date),
            &b.title,
        ))
    });
    if found.is_empty() {
        return EMPTY.to_string();
    }
    found
        .iter()
        .take(CAP)
        .map(|lesson| {
            let pin = if lesson.pinned { "📌 " } else { "" };
            format!("- {pin}**{}** — {}", lesson.title, lesson.rule)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of the spec root's `lessons.md`; empty without one.
fn lessons_text(paths: &FlowPaths) -> Result<String, String> {
    Ok(match crate::orders::spec_root(paths) {
        None => String::new(),
        Some(root) => read(&root.join("lessons.md"))?,
    })
}

/// `lessons`, then the topic files of the spec root by name.
fn with_topics(paths: &FlowPaths, mut lessons: String) -> Result<String, String> {
    let Some(root) = crate::orders::spec_root(paths) else {
        return Ok(lessons);
    };
    let dir = root.join("lessons");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(lessons),
        Err(err) => return Err(format!("cannot read {}: {err}", dir.display())),
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    for file in files {
        lessons.push('\n');
        lessons.push_str(&read(&file)?);
    }
    Ok(lessons)
}

fn read(file: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(format!("cannot read {}: {err}", file.display())),
    }
}

/// The whole block, markers included, without a trailing newline.
fn block(lessons: &str) -> String {
    format!(
        "{START}\n\
         <!-- Generated from the spec lessons.md by `vibe flow render active-rules --write`. Do not edit\n\
         \x20    by hand; edit lessons.md and re-run during compound. Top {CAP}, pinned first. -->\n\n\
         ### Active Rules\n\n{}\n{END}",
        digest(lessons)
    )
}

/// The byte range from the start marker line to the end marker, `None` when there is no
/// marker at all. Half a pair, or a pair out of order, is an error.
fn find(text: &str) -> Result<Option<Range<usize>>, String> {
    let at = |marker: &str| {
        let mut offset = 0;
        text.split_inclusive('\n').find_map(|line| {
            let start = offset;
            offset += line.len();
            (line.trim_end() == marker).then_some(start)
        })
    };
    match (at(START), at(END)) {
        (None, None) => Ok(None),
        (Some(start), Some(end)) if start < end => Ok(Some(start..end + END.len())),
        _ => Err("the vibe:active-rules markers are malformed".to_string()),
    }
}

/// `text` with `block` in place.
fn placed(text: &str, block: &str) -> Result<String, String> {
    Ok(match find(text)? {
        Some(at) => format!("{}{block}{}", &text[..at.start], &text[at.end..]),
        None => {
            let gap = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            format!("{text}{gap}\n{block}\n")
        }
    })
}

/// The files to render into, links resolved: `AGENTS.md`, and a separate `CLAUDE.md` that
/// already carries the block.
fn targets(root: &Path) -> Result<Vec<PathBuf>, String> {
    let home = root
        .canonicalize()
        .map_err(|err| format!("cannot read {}: {err}", root.display()))?;
    let resolve = |name: &str| -> Result<Option<PathBuf>, String> {
        let path = root.join(name);
        if std::fs::symlink_metadata(&path).is_err() {
            return Ok(None);
        }
        match path.canonicalize() {
            Ok(real) if real.starts_with(&home) => Ok(Some(real)),
            _ => Err(format!(
                "refusing {}: the link dangles or leaves {}",
                path.display(),
                root.display()
            )),
        }
    };
    let agents = resolve("AGENTS.md")?;
    let claude = resolve("CLAUDE.md")?.filter(|path| {
        Some(path) != agents.as_ref()
            && std::fs::read_to_string(path).is_ok_and(|text| !matches!(find(&text), Ok(None)))
    });
    Ok(agents.into_iter().chain(claude).collect())
}

/// Runs the requested mode.
pub fn run(paths: &FlowPaths, mode: Mode) -> Outcome {
    match render(paths, mode) {
        Ok(outcome) => outcome,
        Err(err) => Outcome::new(1, String::new(), format!("render: ERROR — {err}\n")),
    }
}

fn render(paths: &FlowPaths, mode: Mode) -> Result<Outcome, String> {
    let block = block(&with_topics(paths, lessons_text(paths)?)?);
    if mode == Mode::Print {
        return Ok(Outcome::new(0, format!("{block}\n"), String::new()));
    }
    let files = targets(paths.root())?;
    if files.is_empty() {
        return Err(format!("{} has no AGENTS.md", paths.root().display()));
    }
    let planned = plan(files, &block, mode)?;
    vibe_core::fs::commit(&planned.writes)?;
    let code = u8::from(!planned.stale.is_empty());
    Ok(Outcome::new(code, planned.out, planned.stale))
}

/// What a render does: the files to write and the lines it reports.
pub(crate) struct Planned {
    pub(crate) writes: Vec<vibe_core::fs::Write>,
    pub(crate) out: String,
    stale: String,
}

/// `--write` without the writing, for `lessons` when `lessons.md` is about to change.
/// `None` when there is no `AGENTS.md`.
pub(crate) fn planned_write(
    paths: &FlowPaths,
    lessons: Option<&str>,
) -> Result<Option<Planned>, String> {
    let files = targets(paths.root())?;
    if files.is_empty() {
        return Ok(None);
    }
    let lessons = match lessons {
        Some(lessons) => lessons.to_owned(),
        None => lessons_text(paths)?,
    };
    let block = block(&with_topics(paths, lessons)?);
    plan(files, &block, Mode::Write).map(Some)
}

fn plan(files: Vec<PathBuf>, block: &str, mode: Mode) -> Result<Planned, String> {
    let (mut out, mut stale) = (String::new(), String::new());
    let mut writes = Vec::new();
    for path in files {
        let show = path.display().to_string();
        let text =
            std::fs::read_to_string(&path).map_err(|err| format!("cannot read {show}: {err}"))?;
        let next = placed(&text, block).map_err(|err| format!("{show}: {err}"))?;
        if next == text {
            out.push_str(&format!(
                "render: ok — the active rules in {show} are current\n"
            ));
        } else if mode == Mode::Check {
            stale.push_str(&format!(
                "render: drift — the active rules in {show} are stale; run vibe flow render active-rules --write\n"
            ));
        } else {
            out.push_str(&format!("render: wrote the active rules in {show}\n"));
            writes.push(vibe_core::fs::Write {
                path,
                show,
                bytes: next.into_bytes(),
                original: Some(text.into_bytes()),
            });
        }
    }
    Ok(Planned { writes, out, stale })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{Mode, run};
    use crate::paths::{Env, FlowPaths};
    use std::fs;
    use std::path::Path;
    use vibe_core::testscratch::Scratch;

    struct NoEnv;

    impl Env for NoEnv {
        fn get(&self, _key: &str) -> Option<String> {
            None
        }
    }

    const LESSONS: &str = "# Lessons\n\n\
        ### Old\n**Pattern:** p\n**Rule:** Old rule.\n**Tags:** a\n**Date:** 2026-01-01\n\n\
        ### Pinned\n**Rule:** Keep <!-- this --> text.\n**Date:** 2025-01-01\n**Pinned-by:** a test\n\n\
        ### B same day\n**Rule:** b.\n**Date:** 2026-03-01\n\n\
        ### A same day\n**Rule:** a.\n**Date:** 2026-03-01\n\n\
        ### Undated\n**Rule:** u.\n\n\
        ### New\n**Rule:** n.\n**Date:** 2026-04-01\n\n\
        <!-- template\n### Not a lesson\n**Rule:** x\n-->\n";

    const BLOCK: &str = "<!-- vibe:active-rules:start -->\n\
        <!-- Generated from the spec lessons.md by `vibe flow render active-rules --write`. Do not edit\n     by hand; edit lessons.md and re-run during compound. Top 5, pinned first. -->\n\n\
        ### Active Rules\n\n\
        - 📌 **Pinned** — Keep <!-- this --> text.\n\
        - **New** — n.\n\
        - **A same day** — a.\n\
        - **B same day** — b.\n\
        - **Old** — Old rule.\n\
        <!-- vibe:active-rules:end -->";

    const OLD: &str = "<!-- vibe:active-rules:start -->\nold\n<!-- vibe:active-rules:end -->";

    /// The source repository's shape: a `vibe/` skill folder beside the spec root.
    fn repo(agents: &str) -> Scratch {
        let root = vibe_core::testscratch::scratch("vibe-flow", "active-rules");
        for dir in [".git", "vibe", "docs/spec"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("vibe/SKILL.md"), "x\n").unwrap();
        fs::write(root.join("docs/spec/lessons.md"), LESSONS).unwrap();
        fs::write(root.join("AGENTS.md"), agents).unwrap();
        root
    }

    fn render(root: &Path, mode: Mode) -> (u8, String, String) {
        let out = run(&FlowPaths::resolve(Some(root), None, root, &NoEnv), mode);
        (out.code, out.stdout, out.stderr)
    }

    fn agents(root: &Path) -> String {
        fs::read_to_string(root.join("AGENTS.md")).unwrap()
    }

    #[test]
    fn write_replaces_only_the_block_and_check_follows() {
        let root = repo(&format!("# Mine\n\n{OLD}\n\nmore\n"));
        let (code, _, err) = render(&root, Mode::Check);
        assert_eq!(code, 1);
        assert!(err.contains("are stale; run vibe flow render active-rules --write"));
        assert!(agents(&root).contains("old"), "check writes nothing");
        assert_eq!(render(&root, Mode::Write).0, 0);
        assert_eq!(agents(&root), format!("# Mine\n\n{BLOCK}\n\nmore\n"));
        assert_eq!(render(&root, Mode::Check).0, 0);
        assert_eq!(
            render(&root, Mode::Print),
            (0, format!("{BLOCK}\n"), String::new())
        );
    }

    #[test]
    fn write_appends_a_missing_block_and_an_empty_file_of_lessons_says_so() {
        let root = repo("# Mine");
        fs::remove_file(root.join("docs/spec/lessons.md")).unwrap();
        assert_eq!(render(&root, Mode::Write).0, 0);
        let text = agents(&root);
        assert!(
            text.starts_with("# Mine\n\n<!-- vibe:active-rules:start -->\n"),
            "{text}"
        );
        assert!(
            text.ends_with("\n_No lessons recorded yet._\n<!-- vibe:active-rules:end -->\n"),
            "{text}"
        );
    }

    #[test]
    fn half_a_marker_pair_is_refused() {
        let text = "a\n<!-- vibe:active-rules:end -->\n";
        let root = repo(text);
        let (code, _, err) = render(&root, Mode::Write);
        assert_eq!(code, 1);
        assert!(err.contains("markers are malformed"), "{err}");
        assert_eq!(agents(&root), text);
    }

    #[cfg(unix)]
    #[test]
    fn write_keeps_the_mode_and_writes_through_a_link() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = repo(OLD);
        let mode = |name: &str| fs::metadata(root.join(name)).unwrap().permissions().mode() & 0o777;
        fs::set_permissions(root.join("AGENTS.md"), fs::Permissions::from_mode(0o644)).unwrap();
        symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();
        assert_eq!(render(&root, Mode::Write).0, 0);
        assert_eq!(mode("AGENTS.md"), 0o644);
        assert!(root.join("CLAUDE.md").is_symlink());
        // A CLAUDE.md of its own is ours to change only when it carries the block.
        for (own, want) in [("mine\n", "mine\n"), (OLD, BLOCK)] {
            fs::remove_file(root.join("CLAUDE.md")).unwrap();
            fs::write(root.join("CLAUDE.md"), own).unwrap();
            assert_eq!(render(&root, Mode::Write).0, 0);
            assert_eq!(fs::read_to_string(root.join("CLAUDE.md")).unwrap(), want);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_repository_is_refused() {
        let root = repo(OLD);
        let outside = repo(OLD);
        fs::remove_file(root.join("AGENTS.md")).unwrap();
        std::os::unix::fs::symlink(outside.join("AGENTS.md"), root.join("AGENTS.md")).unwrap();
        let (code, _, err) = render(&root, Mode::Write);
        assert_eq!(code, 1);
        assert!(err.contains("leaves"), "{err}");
        assert_eq!(agents(&outside), OLD);
    }
}
