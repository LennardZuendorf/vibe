//! Lessons as typed entries: `lessons.md` and the topic files `lessons/*.md`.
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::api::Execution;
use crate::text::{Fences, lossy, md_files, name_of, trim_space};
use crate::{ContextSelector, Runtime, SpecContext, SpecError, StorageMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// The spec root in the checkout.
    Checkout,
    /// A global-first project's spec root in the store.
    StoreSpec,
    /// A repository without a vibe spec: a folder in the store.
    Guest,
}

/// Where the lessons of the selected code live.
#[derive(Clone, Debug)]
pub struct Home {
    pub dir: PathBuf,
    pub project_root: PathBuf,
    pub place: PlaceKind,
    /// `None` in a guest repository.
    pub context: Option<SpecContext>,
}

/// Resolves the place. It creates no directory.
pub fn home(runtime: &Runtime, selector: &ContextSelector) -> Result<Home, SpecError> {
    let error = match crate::context::resolve(runtime, selector) {
        Ok(context) if context.spec_root.is_dir() => {
            return Ok(Home {
                dir: context.spec_root.clone(),
                project_root: context
                    .checkout
                    .clone()
                    .unwrap_or_else(|| runtime.cwd.clone()),
                place: match context.mode {
                    StorageMode::RepoFirst => PlaceKind::Checkout,
                    StorageMode::GlobalFirst => PlaceKind::StoreSpec,
                },
                context: Some(context),
            });
        }
        Ok(context) => {
            return Err(SpecError::new(
                "spec_root_unavailable",
                format!("{} is not a directory", context.spec_root.display()),
            ));
        }
        Err(error) => error,
    };
    guest(runtime, selector)?.ok_or(error)
}

/// The store folder, when no project is registered here and there is no spec
/// root at all. A spec root that is named but broken is not this case.
fn guest(runtime: &Runtime, selector: &ContextSelector) -> Result<Option<Home>, SpecError> {
    if selector.project.is_some()
        || selector.branch.is_some()
        || crate::context::registered_identity(runtime, selector)?.is_some()
    {
        return Ok(None);
    }
    let location = selector
        .checkout
        .as_ref()
        .map_or_else(|| runtime.cwd.clone(), |p| runtime.cwd.join(p));
    let env_root = Execution::new(runtime).var_os("VIBE_SPEC_ROOT");
    if !matches!(
        crate::root::discover(&location, None, env_root.as_deref()),
        Err(crate::RootMiss::NotFound)
    ) {
        return Ok(None);
    }
    let location = std::fs::canonicalize(&location)
        .map_err(|e| SpecError::new("checkout_unavailable", e.to_string()))?;
    let clean = crate::git::context_runtime(runtime);
    let cx = Execution::new(&clean);
    let project_root = crate::context::checkout_top(&cx, &location)?.unwrap_or(location);
    let key = crate::registry::origin_alias(&cx, &project_root).unwrap_or_else(|| {
        crate::context::common_dir(&cx, &project_root)
            .unwrap_or_else(|| project_root.clone())
            .to_string_lossy()
            .into_owned()
    });
    Ok(Some(Home {
        dir: crate::registry::store_root(runtime)?
            .join("memory")
            .join(folder_name(&key)),
        project_root,
        place: PlaceKind::Guest,
        context: None,
    }))
}

/// The key as one folder name.
fn folder_name(key: &str) -> String {
    let name = key.replace('%', "%25").replace('/', "%2F");
    if cfg!(windows) {
        // A drive or verbatim path holds characters Windows bars from names.
        name.replace('\\', "%5C")
            .replace(':', "%3A")
            .replace('?', "%3F")
    } else {
        name
    }
}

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
