//! Lessons as typed entries: `lessons.md` and the topic files `lessons/*.md`.
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::text::{Fences, lossy, md_files, name_of, trim_space};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Hint,
    Must,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Hint => "hint",
            Level::Must => "must",
        }
    }
}

/// One `### ` lesson. `applies` holds the entry's own field only.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub rule: Option<String>,
    pub applies: Vec<String>,
    pub when: Option<String>,
    pub agents: Vec<String>,
    pub level: Level,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub date: Option<String>,
    /// Field names nothing here reads.
    pub unknown: Vec<String>,
    /// `lessons.md` or `lessons/<topic>.md`.
    pub file: String,
    /// The bytes of the entry in that file.
    pub block: Range<usize>,
}

/// The heading as an id: lower case, one `-` for each run of other characters.
fn slug(title: &str) -> String {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether an HTML comment is still open after this line. Code spans do not open one.
fn in_comment(line: &str, mut open: bool) -> bool {
    let plain: String = line.split('`').step_by(2).collect();
    let mut rest = plain.as_str();
    loop {
        let mark = if open { "-->" } else { "<!--" };
        let Some(at) = rest.find(mark) else {
            return open;
        };
        rest = rest.get(at + mark.len()..).unwrap_or_default();
        open = !open;
    }
}

fn field(entry: &mut Entry, line: &str) {
    let Some((name, value)) = line
        .strip_prefix("**")
        .and_then(|rest| rest.split_once(":**"))
    else {
        return;
    };
    let value = value.trim();
    let text = || Some(value.to_owned()).filter(|v| !v.is_empty());
    match name {
        "Rule" => entry.rule = text(),
        "Applies" => entry.applies = list(value),
        "When" => entry.when = text(),
        "Agents" => entry.agents = list(value),
        "Level" if value.eq_ignore_ascii_case("must") => entry.level = Level::Must,
        "Tags" => entry.tags = list(value),
        "Date" => entry.date = text(),
        "Pinned-by" => entry.pinned = true,
        "Level" | "Source" | "Pattern" => {}
        _ => entry.unknown.push(name.to_owned()),
    }
}

/// The lessons of one file; `file` is `lessons.md` or `lessons/<topic>.md`.
pub fn parse(file: &str, text: &[u8]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut current: Option<Entry> = None;
    let mut fences = Fences::new();
    let mut comment = false;
    let mut frontmatter = false;
    let mut at = 0;
    for (n, raw) in text.split_inclusive(|&c| c == b'\n').enumerate() {
        let start = at;
        at += raw.len();
        let line = trim_space(raw);
        if (n == 0 || frontmatter) && line == b"---" {
            frontmatter = n == 0;
            continue;
        }
        if frontmatter {
            continue;
        }
        if !comment && fences.skip(line) {
            continue;
        }
        let line = lossy(line);
        let was_comment = comment;
        comment = in_comment(&line, comment);
        if was_comment || line.starts_with("<!--") {
            continue;
        }
        let level = line.bytes().take_while(|&c| c == b'#').count();
        if (1..=3).contains(&level) && line.get(level..).is_some_and(|r| r.starts_with(' ')) {
            if let Some(mut entry) = current.take() {
                entry.block.end = start;
                out.push(entry);
            }
            if level == 3 {
                let title = line.get(level..).unwrap_or_default().trim().to_owned();
                current = Some(Entry {
                    id: slug(&title),
                    title,
                    file: file.to_owned(),
                    block: start..start,
                    ..Entry::default()
                });
            }
        } else if let Some(entry) = current.as_mut() {
            field(entry, &line);
        }
    }
    if let Some(mut entry) = current {
        entry.block.end = at;
        out.push(entry);
    }
    out
}

/// The topic files under `dir/lessons`, by name.
pub(crate) fn topic_files(dir: &Path) -> Vec<PathBuf> {
    md_files(&dir.join("lessons"))
}

/// Every lesson under `dir`: `lessons.md`, then the topic files by name.
pub fn read_dir(dir: &Path) -> Vec<Entry> {
    std::iter::once(("lessons.md".to_owned(), dir.join("lessons.md")))
        .chain(
            topic_files(dir)
                .into_iter()
                .map(|p| (format!("lessons/{}", name_of(&p)), p)),
        )
        .filter_map(|(file, path)| Some(parse(&file, &std::fs::read(path).ok()?)))
        .flatten()
        .collect()
}
