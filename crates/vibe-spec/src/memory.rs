//! Lessons as typed entries: `lessons.md` and the topic files `lessons/*.md`.
use std::ops::Range;
use std::path::{Path, PathBuf};
use vibe_core::slug::slug;

use vibe_core::scope::{Rank, covers};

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
    /// The folder `applies` paths are relative to; it may lie below the Git top level.
    pub project_root: PathBuf,
    pub place: PlaceKind,
    /// `None` in a guest repository.
    pub context: Option<SpecContext>,
    runtime: Runtime,
    selector: ContextSelector,
}

/// Resolves the place. It creates no directory.
pub fn home(runtime: &Runtime, selector: &ContextSelector) -> Result<Home, SpecError> {
    let error = match crate::context::resolve(runtime, selector) {
        Ok(context) if context.spec_root.is_dir() => {
            return Ok(Home {
                dir: context.spec_root.clone(),
                project_root: context
                    .owner_dir()
                    .or_else(|| context.checkout.clone())
                    .unwrap_or_else(|| runtime.cwd.clone()),
                place: match context.mode {
                    StorageMode::RepoFirst => PlaceKind::Checkout,
                    StorageMode::GlobalFirst => PlaceKind::StoreSpec,
                },
                context: Some(context),
                runtime: runtime.clone(),
                selector: selector.clone(),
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
        runtime: runtime.clone(),
        selector: selector.clone(),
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

/// `lessons.md`, then the topic files by name, as paths under `dir`. The
/// first need not exist.
pub(crate) fn lesson_names(dir: &Path) -> impl Iterator<Item = String> {
    let topics = topic_files(dir)
        .into_iter()
        .map(|p| format!("lessons/{}", name_of(&p)));
    std::iter::once("lessons.md".to_owned()).chain(topics)
}

/// Every lesson under `dir`, in [`lesson_names`] order.
pub fn read_dir(dir: &Path) -> Vec<Entry> {
    lesson_names(dir)
        .filter_map(|file| Some(parse(&file, &std::fs::read(dir.join(&file)).ok()?)))
        .flatten()
        .collect()
}

/// The files under `dir` with a lesson that [`learn`] would count as `title`.
pub fn titled(dir: &Path, title: &str) -> Vec<String> {
    let id = slug(title);
    let mut files: Vec<String> = read_dir(dir)
        .into_iter()
        .filter(|e| e.id == id)
        .map(|e| e.file)
        .collect();
    files.dedup();
    files
}

const MAX_RULE: usize = 300;
const MAX_TITLE: usize = 60;
pub(crate) const MAX_TOPICS: usize = 8;

/// A lesson to save.
#[derive(Clone, Debug, Default)]
pub struct Note {
    pub text: String,
    /// The topic file; `None` is `lessons.md`.
    pub topic: Option<String>,
    /// Used when the topic file is new; the topic's name without it.
    pub description: Option<String>,
    pub applies: Vec<String>,
    /// Start relative `applies` at the runtime's cwd, not the project root.
    pub from_cwd: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub id: String,
    /// `lessons.md` or `lessons/<topic>.md`, under [`Home::dir`].
    pub file: String,
    /// Why a lookup by path cannot return it.
    pub warning: Option<String>,
}

fn invalid(message: impl Into<String>) -> SpecError {
    SpecError::new("invalid_lesson", message)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first line, cut at a word within the title limit.
fn title_of(text: &str) -> String {
    let line = one_line(text.trim().lines().next().unwrap_or_default());
    let Some((end, next)) = line.char_indices().nth(MAX_TITLE) else {
        return line;
    };
    let head = line.get(..end).unwrap_or_default();
    match head.rsplit_once(' ') {
        Some((words, _)) if next != ' ' => words.to_owned(),
        _ => head.trim_end().to_owned(),
    }
}

/// The topic file that `topic` names; `None` for `lessons.md`, which the name
/// `lessons` means too.
fn named(topic: Option<&str>) -> Option<&str> {
    topic.filter(|t| *t != "lessons")
}

fn topic_file(topic: Option<&str>) -> Result<String, SpecError> {
    let Some(topic) = named(topic) else {
        return Ok("lessons.md".into());
    };
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    if !topic.starts_with(plain) || !topic.chars().all(|c| plain(c) || c == '-') {
        return Err(invalid(format!(
            "topic {topic:?} must match [a-z0-9][a-z0-9-]*"
        )));
    }
    Ok(format!("lessons/{topic}.md"))
}

/// Refuses one more topic file than [`MAX_TOPICS`].
fn room_for_topic(dir: &Path) -> Result<(), SpecError> {
    if topic_files(dir).len() >= MAX_TOPICS {
        return Err(invalid(format!(
            "there are {MAX_TOPICS} topic files already; use one of them"
        )));
    }
    Ok(())
}

/// What a lessons file holds before its first lesson.
fn new_file(topic: Option<&str>, description: Option<&str>) -> String {
    match topic {
        Some(topic) => format!(
            "---\ntype: lessons\ndescription: {}\nupdated: {}\n---\n",
            one_line(description.unwrap_or(topic)),
            crate::text::today_utc()
        ),
        None => "# Lessons\n".into(),
    }
}

/// The frontmatter's `updated:` line set to `today`; other text is kept.
fn touched(text: String, today: &str) -> String {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return text;
    };
    let Some(end) = rest.find("\n---") else {
        return text;
    };
    let (front, body) = text.split_at(text.len() - rest.len() + end);
    let front: Vec<String> = front
        .split('\n')
        .map(|line| {
            if line.starts_with("updated:") {
                let cr = if line.ends_with('\r') { "\r" } else { "" };
                format!("updated: {today}{cr}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    front.join("\n") + body
}

impl Saved {
    pub(crate) fn value(&self) -> serde_json::Value {
        let mut value = serde_json::json!({"v": 1, "id": self.id, "file": self.file});
        if let Some(warning) = &self.warning {
            value["warning"] = warning.as_str().into();
        }
        value
    }
}

/// The warning for a lesson that is in `file` with these effective paths.
fn unfindable(file: &str, paths: &[String]) -> Option<String> {
    (file != "lessons.md" && paths.is_empty()).then(|| {
        format!(
            "no path finds this lesson: give it an `**Applies:**` line (`learn --applies`) or {file} an `applies` list"
        )
    })
}

/// Holds a guest folder for one read and write; `None` elsewhere, where the
/// transaction locks.
fn guest_lock(home: &Home) -> Result<Option<vibe_core::lock::Lock>, SpecError> {
    if home.context.is_some() {
        return Ok(None);
    }
    let path = home.dir.join("memory.lock");
    crate::registry::lock_controlled(&home.dir, &path, None)
        .map(Some)
        .map_err(|e| SpecError::new(&e.code, format!("{}: {}", path.display(), e.message)))
}

/// `applies` relative to the project root, as [`queried`] reads the paths of a
/// lookup. A leading `**` names any depth, so it has no folder to start from.
fn rooted(home: &Home, applies: &[String], from_cwd: bool) -> Result<String, SpecError> {
    let project = crate::lookup::physical(&home.project_root);
    let base = if from_cwd {
        crate::lookup::base(&home.runtime.cwd, &project)
    } else {
        project.clone()
    };
    let entries = applies
        .iter()
        .flat_map(|value| list(value))
        .map(|entry| {
            if entry.starts_with("**") {
                Ok(entry)
            } else {
                crate::lookup::relative(&base, &project, &entry)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(one_line(&entries.join(", ")))
}

/// Appends one lesson. Nothing is written when it is refused.
pub fn learn(home: &Home, note: &Note) -> Result<Saved, SpecError> {
    let rule = one_line(&note.text);
    if rule.is_empty() {
        return Err(invalid("the lesson has no text"));
    }
    if rule.chars().count() > MAX_RULE {
        return Err(invalid(format!(
            "the rule is over {MAX_RULE} characters; say it shorter"
        )));
    }
    let title = title_of(&note.text);
    let applies = rooted(home, &note.applies, note.from_cwd)?;
    if [&rule, &title, &applies]
        .iter()
        .any(|v| in_comment(v, false))
    {
        return Err(invalid("an open `<!--` would hide the lessons below it"));
    }
    let id = slug(&title);
    if id.is_empty() {
        return Err(invalid("the first line needs a letter or a digit"));
    }
    let topic = named(note.topic.as_deref());
    let file = topic_file(topic)?;
    let path = home.dir.join(&file);
    let _lock = guest_lock(home)?;
    let new = !path.is_file();
    if new && topic.is_some() {
        room_for_topic(&home.dir)?;
    }
    if let Some(old) = read_dir(&home.dir).into_iter().find(|e| e.id == id) {
        return Err(SpecError::new(
            "duplicate_lesson",
            format!("lesson {id} is in {} already", old.file),
        ));
    }
    let today = crate::text::today_utc();
    let mut text = if new {
        new_file(topic, note.description.as_deref())
    } else {
        let old = std::fs::read_to_string(&path).map_err(|e| unwritable(&path, &e))?;
        match topic {
            Some(_) => touched(old, &today),
            None => old,
        }
    };
    let before = parse(&file, text.as_bytes()).len();
    let mut entry = format!("### {title}\n**Rule:** {rule}\n");
    if !applies.is_empty() {
        entry.push_str(&format!("**Applies:** {applies}\n"));
    }
    if let Some(topic) = topic {
        entry.push_str(&format!("**Tags:** {topic}\n"));
    }
    entry.push_str(&format!("**Date:** {today}\n"));
    let eol = if eol_of(text.as_bytes()) == b"\r\n" {
        entry = entry.replace('\n', "\r\n");
        "\r\n"
    } else {
        "\n"
    };
    if !text.is_empty() {
        if !text.ends_with('\n') {
            text.push_str(eol);
        }
        text.push_str(eol);
    }
    text.push_str(&entry);
    let after = parse(&file, text.as_bytes());
    if after.len() != before + 1 || after.last().is_none_or(|e| e.id != id) {
        return Err(hidden(&file));
    }
    let paths = after.last().map(|e| effective(&home.dir, e));
    write(home, &file, text.into_bytes())?;
    Ok(Saved {
        warning: unfindable(&file, &paths.unwrap_or_default()),
        id,
        file,
    })
}

fn hidden(files: &str) -> SpecError {
    invalid(format!(
        "a lesson would be lost from view; close any open comment or code fence in {files}"
    ))
}

fn unwritable(path: &Path, error: &std::io::Error) -> SpecError {
    SpecError::new("io_error", format!("{}: {error}", path.display()))
}

/// A spec place is written as any spec document is; a guest folder has no
/// context, so a temporary file is renamed over the old one.
fn write(home: &Home, file: &str, content: Vec<u8>) -> Result<(), SpecError> {
    if let Some(context) = &home.context {
        crate::transaction::apply(
            &crate::SpecApi::new(home.runtime.clone())?,
            &home.selector,
            &context.revision_token,
            vec![crate::documents::Change {
                path: format!("spec/{file}"),
                content: Some(content),
            }],
        )?;
        return Ok(());
    }
    replace(&home.dir.join(file), &content, "lesson")
}

/// Writes a temporary file and renames it over `path`.
fn replace(path: &Path, content: &[u8], kind: &str) -> Result<(), SpecError> {
    let dir = path.parent().unwrap_or(path);
    let temp = dir.join(format!(".{kind}.{}.tmp", std::process::id()));
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&temp, content))
        .and_then(|()| std::fs::rename(&temp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            unwritable(path, &e)
        })
}

const MAX_LESSONS: usize = 5;
const MAX_CHARS: usize = 1500;

/// What a lookup is about. A field left out does not filter.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// Relative to the project root, or absolute. They need not exist.
    pub paths: Vec<String>,
    /// A feature and a task number: adds the paths of its `**Files:**` block.
    pub task: Option<(String, u32)>,
    pub state: Option<String>,
    pub agent: Option<String>,
    pub topic: Option<String>,
    /// Start relative paths at the runtime's cwd, not the project root.
    pub from_cwd: bool,
}

fn among<'a>(values: impl IntoIterator<Item = &'a str>, wanted: &str) -> bool {
    values
        .into_iter()
        .any(|v| v.trim().eq_ignore_ascii_case(wanted))
}

fn selected(entry: &Entry, query: &Query) -> bool {
    query.state.as_deref().is_none_or(|state| {
        let when = entry.when.as_deref().unwrap_or_default().split(',');
        among(when.chain(entry.tags.iter().map(String::as_str)), state)
    }) && query.agent.as_deref().is_none_or(|agent| {
        entry.agents.is_empty() || among(entry.agents.iter().map(String::as_str), agent)
    }) && query
        .topic
        .as_deref()
        .is_none_or(|topic| match named(Some(topic)) {
            Some(topic) => entry.file == format!("lessons/{topic}.md"),
            None => entry.file == "lessons.md",
        })
}

/// The backticked paths of the `**Files:**` block of a task section, with
/// `{a,b}` spelled out and `:line` suffixes removed.
fn files_block(section: &[&str]) -> Vec<String> {
    section
        .iter()
        .map(|line| line.trim_end())
        .skip_while(|line| !line.starts_with("**Files:**"))
        .enumerate()
        .take_while(|(n, line)| {
            *n == 0 || line.is_empty() || line.starts_with([' ', '\t']) || line.starts_with("- ")
        })
        .filter(|(_, line)| !line.trim_start().starts_with("- ["))
        .flat_map(|(_, line)| line.split('`').skip(1).step_by(2))
        .filter(|path| !path.contains(char::is_whitespace))
        .flat_map(braces)
        .map(|path| match path.split_once(':') {
            Some((file, lines)) if lines.starts_with(|c: char| c.is_ascii_digit()) => {
                file.to_owned()
            }
            _ => path,
        })
        .collect()
}

/// `a/{b,c}.rs` as `a/b.rs` and `a/c.rs`. Braces do not nest.
fn braces(path: &str) -> Vec<String> {
    let parts = path.split_once('{').and_then(|(head, rest)| {
        let (names, tail) = rest.split_once('}')?;
        Some((head, names, tail))
    });
    let Some((head, names, tail)) = parts else {
        return vec![path.to_owned()];
    };
    // `[id]` and `{id}` in a route are names, not a choice.
    if !names.contains(',') {
        return vec![path.to_owned()];
    }
    names
        .split(',')
        .flat_map(|name| braces(&format!("{head}{}{tail}", name.trim())))
        .collect()
}

/// The paths task `number` of `feature` lists, from its plan.
fn task_paths(home: &Home, feature: &str, number: u32) -> Result<Vec<String>, SpecError> {
    if !crate::query::valid_name(feature) {
        return Err(SpecError::new(
            "invalid_feature",
            "expected lowercase-kebab feature name",
        ));
    }
    let superpowers = home.context.as_ref().map_or_else(
        || home.project_root.join("docs/superpowers"),
        |c| c.artifact_root.clone(),
    );
    let fallback = home.dir.join("features").join(feature).join("plan.md");
    let (plan, heading) = match crate::query::newest(&superpowers.join("plans"), feature, ".md") {
        Some(plan) => (plan, format!("### Task {number}")),
        // A guest folder holds lessons only.
        None if home.context.is_some() && fallback.is_file() => {
            (fallback, format!("### {feature}/{number}"))
        }
        None => {
            return Err(SpecError::new(
                "plan_not_found",
                format!("no plan for {feature}"),
            ));
        }
    };
    let text = lossy(&std::fs::read(&plan).map_err(|e| unwritable(&plan, &e))?);
    let mut fences = Fences::new();
    let mut section = Vec::new();
    let mut open = false;
    let mut found = false;
    for line in text.lines() {
        if fences.skip(line.as_bytes()) {
            continue;
        }
        if line.starts_with("## ") || line.starts_with("### ") {
            open = line
                .trim_end()
                .strip_prefix(&heading)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()));
            found |= open;
        } else if open {
            section.push(line);
        }
    }
    if !found {
        return Err(SpecError::new(
            "task_not_found",
            format!("{feature} has no task {number}"),
        ));
    }
    Ok(files_block(&section))
}

/// The paths of a query relative to the project root; `None` when the query
/// names neither paths nor a task.
fn queried(home: &Home, query: &Query) -> Result<Option<Vec<String>>, SpecError> {
    if query.paths.is_empty() && query.task.is_none() {
        return Ok(None);
    }
    let project = crate::lookup::physical(&home.project_root);
    let base = if query.from_cwd {
        crate::lookup::base(&home.runtime.cwd, &project)
    } else {
        project.clone()
    };
    let mut paths = query
        .paths
        .iter()
        .map(|path| crate::lookup::relative(&base, &project, path))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some((feature, number)) = &query.task {
        // A plan may name files of another repository; those match nothing.
        paths.extend(
            task_paths(home, feature, *number)?
                .iter()
                .filter_map(|path| crate::lookup::relative(&project, &project, path).ok()),
        );
    }
    Ok(Some(paths))
}

/// The `applies` of a topic file, for its entries without their own.
fn file_applies(dir: &Path, file: &str) -> Vec<String> {
    if file == "lessons.md" {
        return Vec::new();
    }
    std::fs::read(dir.join(file))
        .ok()
        .and_then(|text| crate::frontmatter::parse(&text))
        .map_or_else(Vec::new, |fm| fm.paths("applies"))
}

/// The entry's own paths, else its topic's. Empty in `lessons.md`: everywhere.
fn effective(dir: &Path, entry: &Entry) -> Vec<String> {
    if entry.applies.is_empty() {
        file_applies(dir, &entry.file)
    } else {
        entry.applies.clone()
    }
}

/// Whether an entry applies to the paths, and how closely: `None` drops it,
/// `Some(None)` is a lesson of `lessons.md` that applies everywhere.
fn matched(dir: &Path, entry: &Entry, paths: &[String]) -> Option<Option<Rank>> {
    let applies = effective(dir, entry);
    if applies.is_empty() {
        return (entry.file == "lessons.md").then_some(None);
    }
    applies
        .iter()
        .flat_map(|a| paths.iter().filter_map(move |p| covers(a, p)))
        .min()
        .map(Some)
}

/// The lessons for a query: `must` first, then the closest path entry, newest,
/// id. At most
/// [`MAX_LESSONS`] and [`MAX_CHARS`] of title and rule; a `must` is never cut.
pub fn lookup(home: &Home, query: &Query) -> Result<Vec<Entry>, SpecError> {
    let paths = queried(home, query)?;
    let mut entries: Vec<(Option<Rank>, Entry)> = read_dir(&home.dir)
        .into_iter()
        .filter(|e| selected(e, query))
        .filter_map(|e| match &paths {
            Some(paths) => matched(&home.dir, &e, paths).map(|rank| (rank, e)),
            None => Some((None, e)),
        })
        .collect();
    entries.sort_by(|(near_a, a), (near_b, b)| {
        (b.level == Level::Must)
            .cmp(&(a.level == Level::Must))
            .then_with(|| near_a.is_none().cmp(&near_b.is_none()))
            .then_with(|| near_a.cmp(near_b))
            .then_with(|| b.date.cmp(&a.date))
            .then_with(|| a.id.cmp(&b.id))
    });
    let (mut count, mut chars) = (0, 0);
    Ok(entries
        .into_iter()
        .map(|(_, e)| e)
        .take_while(|e| {
            count += 1;
            chars += e.title.chars().count() + e.rule.as_deref().map_or(0, |r| r.chars().count());
            e.level == Level::Must || (count <= MAX_LESSONS && chars <= MAX_CHARS)
        })
        .collect())
}

/// The `--json` answer of `for`.
pub(crate) fn found_value(found: &[Entry]) -> serde_json::Value {
    let lessons: Vec<_> = found
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "title": e.title,
                "rule": e.rule,
                "level": e.level.as_str(),
                "file": e.file,
            })
        })
        .collect();
    serde_json::json!({"v": 1, "lessons": lessons})
}

/// One thing `tidy` would change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub kind: Kind,
    pub ids: Vec<String>,
    /// `lessons.md` or `lessons/<topic>.md`, under [`Home::dir`].
    pub file: String,
    pub detail: String,
}

/// In the order `tidy` reports them for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Duplicate,
    DeadGlob,
    LongRule,
    NoMatch,
    SmallTopic,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Duplicate => "duplicate",
            Kind::DeadGlob => "dead_glob",
            Kind::LongRule => "long_rule",
            Kind::NoMatch => "no_match",
            Kind::SmallTopic => "small_topic",
        }
    }
}

/// The tracked files of the project; `None` outside Git.
fn tracked(home: &Home) -> Option<Vec<String>> {
    let out = git_in(home, &home.project_root, &["ls-files", "-z"])?;
    Some(
        out.split(|&b| b == 0)
            .filter(|p| !p.is_empty())
            .map(lossy)
            .collect(),
    )
}

/// Entries that share a key, one finding for each group.
fn duplicates(
    entries: &[Entry],
    what: &str,
    key: impl Fn(&Entry) -> Option<String>,
    out: &mut Vec<Finding>,
) {
    let mut groups: Vec<(String, Vec<&Entry>)> = Vec::new();
    for entry in entries {
        let Some(key) = key(entry) else {
            continue;
        };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, group)) => group.push(entry),
            None => groups.push((key, vec![entry])),
        }
    }
    for (_, group) in groups {
        let ids: Vec<String> = group.iter().map(|e| e.id.clone()).collect();
        let Some(first) = group.first().filter(|_| group.len() > 1) else {
            continue;
        };
        if out.iter().any(|f| f.ids == ids) {
            continue;
        }
        let files: Vec<&str> = group.iter().map(|e| e.file.as_str()).collect();
        out.push(Finding {
            kind: Kind::Duplicate,
            ids,
            file: first.file.clone(),
            detail: format!("same {what} in {}", files.join(", ")),
        });
    }
}

/// What is stale among the lessons. It reads only.
pub fn tidy(home: &Home) -> Vec<Finding> {
    let entries = read_dir(&home.dir);
    let mut out = Vec::new();
    duplicates(&entries, "id", |e| Some(e.id.clone()), &mut out);
    duplicates(
        &entries,
        "rule",
        |e| e.rule.as_deref().map(|r| one_line(r).to_lowercase()),
        &mut out,
    );
    let tracked = tracked(home);
    let dead = |applies: &[String], ids: Vec<String>, file: &str, out: &mut Vec<Finding>| {
        let Some(tracked) = &tracked else {
            return;
        };
        for glob in applies {
            if !tracked.iter().any(|path| covers(glob, path).is_some()) {
                out.push(Finding {
                    kind: Kind::DeadGlob,
                    ids: ids.clone(),
                    file: file.to_owned(),
                    detail: format!("{glob} matches no tracked file"),
                });
            }
        }
    };
    for entry in &entries {
        let one = |kind, detail: String| Finding {
            kind,
            ids: vec![entry.id.clone()],
            file: entry.file.clone(),
            detail,
        };
        dead(
            &entry.applies,
            vec![entry.id.clone()],
            &entry.file,
            &mut out,
        );
        let chars = entry.rule.as_deref().map_or(0, |r| r.chars().count());
        if chars > MAX_RULE {
            out.push(one(
                Kind::LongRule,
                format!("the rule has {chars} characters, over {MAX_RULE}"),
            ));
        }
        if entry.file != "lessons.md" && effective(&home.dir, entry).is_empty() {
            out.push(one(
                Kind::NoMatch,
                "no Applies on the entry or its topic, so no path finds it".into(),
            ));
        }
    }
    for path in topic_files(&home.dir) {
        let file = format!("lessons/{}", name_of(&path));
        dead(&file_applies(&home.dir, &file), Vec::new(), &file, &mut out);
        let ids: Vec<String> = entries
            .iter()
            .filter(|e| e.file == file)
            .map(|e| e.id.clone())
            .collect();
        if ids.len() < 2 {
            out.push(Finding {
                kind: Kind::SmallTopic,
                detail: format!("{} of at least 2 lessons", ids.len()),
                ids,
                file,
            });
        }
    }
    out.sort_by(|a, b| (&a.file, a.kind).cmp(&(&b.file, b.kind)));
    out
}

/// A change to one lessons file; `old` is `None` for a new one.
struct Edit {
    file: String,
    old: Option<Vec<u8>>,
    new: Vec<u8>,
}

/// The lessons files with their bytes, `lessons.md` first. A file that cannot
/// be read is an error: a cleanup must see every lesson.
fn load(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, SpecError> {
    let mut out = Vec::new();
    for name in lesson_names(dir) {
        if let Some(text) = read_if_any(&dir.join(&name))? {
            out.push((name, text));
        }
    }
    Ok(out)
}

fn read_if_any(path: &Path) -> Result<Option<Vec<u8>>, SpecError> {
    match std::fs::read(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unwritable(path, &e)),
    }
}

/// The one lesson with this id, and the bytes of its file.
fn only<'a>(files: &'a [(String, Vec<u8>)], id: &str) -> Result<(Entry, &'a [u8]), SpecError> {
    let mut found: Vec<(Entry, &[u8])> = files
        .iter()
        .flat_map(|(file, text)| {
            parse(file, text)
                .into_iter()
                .filter(|e| e.id == id)
                .map(move |e| (e, text.as_slice()))
        })
        .collect();
    if found.len() > 1 {
        let files: Vec<&str> = found.iter().map(|(e, _)| e.file.as_str()).collect();
        return Err(SpecError::new(
            "ambiguous_lesson",
            format!(
                "lesson {id} is in {}; rename one first",
                files.join(" and ")
            ),
        ));
    }
    found
        .pop()
        .ok_or_else(|| SpecError::new("lesson_not_found", format!("there is no lesson {id}")))
}

/// `text` with the bytes of `block` replaced by `with`.
fn splice(text: &[u8], block: &Range<usize>, with: &[u8]) -> Vec<u8> {
    let head = text.get(..block.start).unwrap_or_default();
    let tail = text.get(block.end..).unwrap_or_default();
    [head, with, tail].concat()
}

fn eol_of(text: &[u8]) -> &'static [u8] {
    if text.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    }
}

/// `text` with every line ending as CRLF.
fn to_crlf(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for &byte in text {
        if byte == b'\n' && !out.ends_with(b"\r") {
            out.push(b'\r');
        }
        out.push(byte);
    }
    out
}

/// `block` after `text`, with one blank line between them.
fn appended(mut text: Vec<u8>, block: &[u8], eol: &[u8]) -> Vec<u8> {
    let end = block
        .iter()
        .rposition(|c| !matches!(c, b'\r' | b'\n'))
        .map_or(0, |at| at + 1);
    if !text.is_empty() {
        if !text.ends_with(b"\n") {
            text.extend_from_slice(eol);
        }
        if !text.ends_with(b"\n\n") && !text.ends_with(b"\n\r\n") {
            text.extend_from_slice(eol);
        }
    }
    text.extend_from_slice(block.get(..end).unwrap_or_default());
    text.extend_from_slice(eol);
    text
}

/// `block` with `**name:** value`: the line [`parse`] reads is replaced, else
/// one is added after the last field.
fn with_field(block: &[u8], name: &str, value: &str, eol: &[u8]) -> Vec<u8> {
    let mark = format!("**{name}:**");
    let mut fences = Fences::new();
    let mut comment = false;
    let (mut own, mut after, mut at) = (None, 0, 0);
    for (n, raw) in block.split_inclusive(|&c| c == b'\n').enumerate() {
        let start = at;
        at += raw.len();
        let line = trim_space(raw);
        if !comment && fences.skip(line) {
            continue;
        }
        let line = lossy(line);
        let was_comment = comment;
        comment = in_comment(&line, comment);
        if was_comment {
            continue;
        }
        if line.starts_with(&mark) {
            own = Some(start..at);
        }
        if n == 0 || (line.starts_with("**") && line.contains(":**")) {
            after = at;
        }
    }
    let mut line = format!("{mark} {value}").into_bytes();
    if let Some(range) = own {
        if block.get(range.clone()).is_some_and(|l| l.ends_with(b"\n")) {
            line.extend_from_slice(eol);
        }
        return splice(block, &range, &line);
    }
    line.extend_from_slice(eol);
    if !block.get(..after).is_some_and(|b| b.ends_with(b"\n")) {
        line.splice(0..0, eol.iter().copied());
    }
    splice(block, &(after..after), &line)
}

/// Sets `updated:` in a topic file that changed.
fn dated(file: &str, text: Vec<u8>) -> Vec<u8> {
    if file == "lessons.md" {
        return text;
    }
    match String::from_utf8(text) {
        Ok(text) => touched(text, &crate::text::today_utc()).into_bytes(),
        Err(error) => error.into_bytes(),
    }
}

/// Refuses edits that would leave a lesson hidden, say behind an open comment
/// or fence: all but `gone` must still be read, as often as before.
fn keeps_all(edits: &[Edit], gone: Option<&str>) -> Result<(), SpecError> {
    let lessons = |text: &[u8], file: &str| {
        parse(file, text)
            .into_iter()
            .map(|e| (e.id, e.rule, e.level.as_str()))
            .collect::<Vec<_>>()
    };
    let mut before = Vec::new();
    let mut after = Vec::new();
    for edit in edits {
        before.extend(lessons(edit.old.as_deref().unwrap_or_default(), &edit.file));
        after.extend(lessons(&edit.new, &edit.file));
    }
    if let Some(at) = before.iter().position(|(id, ..)| gone == Some(id.as_str())) {
        before.remove(at);
    }
    before.sort();
    after.sort();
    if before != after {
        let files: Vec<&str> = edits.iter().map(|e| e.file.as_str()).collect();
        return Err(hidden(&files.join(" and ")));
    }
    Ok(())
}

/// In a checkout Git is the undo, so the tree must be clean.
fn clean_tree(home: &Home) -> Result<(), SpecError> {
    let status = git_in(
        home,
        &home.project_root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--ignore-submodules=none",
        ],
    );
    match status {
        Some(out) if out.is_empty() => Ok(()),
        Some(_) => Err(SpecError::new(
            "dirty_tree",
            "commit your changes first, so that Git can undo this",
        )),
        None => Err(SpecError::new(
            "dirty_tree",
            "Git cannot tell whether the tree is clean, so it could not undo this",
        )),
    }
}

fn git_in(home: &Home, dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let clean = crate::git::context_runtime(&home.runtime);
    crate::git::git(&Execution::new(&clean), dir, args)
}

/// A clean status says nothing about a file Git ignores or does not watch.
fn undoable(home: &Home, edits: &[Edit]) -> Result<(), SpecError> {
    for edit in edits {
        let file = edit.file.as_str();
        let kept = if edit.old.is_some() {
            git_in(home, &home.dir, &["ls-files", "-v", "--", file])
                .is_some_and(|out| out.starts_with(b"H "))
        } else {
            git_in(home, &home.dir, &["check-ignore", "-q", "--", file]).is_none()
        };
        if !kept {
            return Err(SpecError::new(
                "dirty_tree",
                format!("Git does not track changes to {file}, so it could not undo this"),
            ));
        }
    }
    Ok(())
}

/// Keeps what each changed file held, next to it.
fn back_up(dir: &Path, edits: &[Edit]) -> Result<(), SpecError> {
    for edit in edits {
        if let Some(old) = &edit.old {
            replace(&dir.join(format!("{}.bak", edit.file)), old, "bak")?;
        }
    }
    Ok(())
}

/// Plans and writes one cleanup step. `plan` lists the file that gains a lesson
/// first, so that a step which stops half way leaves it twice and not nowhere.
fn change(
    home: &Home,
    gone: Option<&str>,
    plan: impl FnOnce() -> Result<Vec<Edit>, SpecError>,
) -> Result<(), SpecError> {
    let planned = || {
        let edits = plan()?;
        keeps_all(&edits, gone)?;
        match home.place {
            PlaceKind::Checkout => undoable(home, &edits)?,
            PlaceKind::StoreSpec | PlaceKind::Guest => back_up(&home.dir, &edits)?,
        }
        Ok::<_, SpecError>(edits)
    };
    if home.context.is_none() {
        let _lock = guest_lock(home)?;
        for edit in planned()? {
            replace(&home.dir.join(&edit.file), &edit.new, "lesson")?;
        }
        return Ok(());
    }
    if home.place == PlaceKind::Checkout {
        // Before the lock, whose own files would count as changes.
        clean_tree(home)?;
    }
    crate::transaction::apply_checked_planned(
        &crate::SpecApi::new(home.runtime.clone())?,
        &home.selector,
        |_| {
            let changes = planned()?
                .into_iter()
                .map(|edit| crate::documents::Change {
                    path: format!("spec/{}", edit.file),
                    content: Some(edit.new),
                })
                .collect();
            Ok((changes, crate::transaction::PlannedResponse::Receipt))
        },
    )?;
    Ok(())
}

/// Moves a lesson into a topic file; `lessons` is `lessons.md`. The paths it
/// had from its old topic go with it.
pub fn relocate(
    home: &Home,
    id: &str,
    topic: &str,
    description: Option<&str>,
) -> Result<Saved, SpecError> {
    let target = topic_file(Some(topic))?;
    let mut warning = None;
    change(home, None, || {
        let files = load(&home.dir)?;
        let (entry, source) = only(&files, id)?;
        // Some file systems fold case, so these would be one file.
        if entry.file.eq_ignore_ascii_case(&target) {
            return Err(invalid(format!("lesson {id} is in {target} already")));
        }
        let old = read_if_any(&home.dir.join(&target))?;
        let new_topic = named(Some(topic));
        if old.is_none() && new_topic.is_some() {
            room_for_topic(&home.dir)?;
        }
        let block = source.get(entry.block.clone()).unwrap_or_default();
        // A CRLF target decides; otherwise the entry keeps its own endings.
        let eol = match &old {
            Some(text) if eol_of(text) == b"\r\n" => b"\r\n",
            _ if block.contains(&b'\n') => eol_of(block),
            _ => eol_of(source),
        };
        let crlf = |text: &[u8]| {
            if eol == b"\r\n" {
                to_crlf(text)
            } else {
                text.to_vec()
            }
        };
        let block = crlf(block);
        let paths = effective(&home.dir, &entry);
        let there = file_applies(&home.dir, &target);
        let block = if entry.applies.is_empty() && !paths.is_empty() && paths != there {
            with_field(&block, "Applies", &paths.join(", "), eol)
        } else {
            block
        };
        warning = unfindable(&target, if paths.is_empty() { &there } else { &paths });
        let text = old
            .clone()
            .unwrap_or_else(|| crlf(new_file(new_topic, description).as_bytes()));
        Ok(vec![
            Edit {
                new: dated(&target, appended(text, &block, eol)),
                file: target.clone(),
                old,
            },
            Edit {
                new: dated(&entry.file, splice(source, &entry.block, b"")),
                old: Some(source.to_vec()),
                file: entry.file,
            },
        ])
    })?;
    Ok(Saved {
        id: id.to_owned(),
        file: target,
        warning,
    })
}

/// Removes one lesson.
pub fn retire(home: &Home, id: &str) -> Result<(), SpecError> {
    change(home, Some(id), || {
        let files = load(&home.dir)?;
        let (entry, text) = only(&files, id)?;
        Ok(vec![Edit {
            new: dated(&entry.file, splice(text, &entry.block, b"")),
            old: Some(text.to_vec()),
            file: entry.file,
        }])
    })
}

fn union(mut all: Vec<String>, more: &[String]) -> Vec<String> {
    for value in more {
        if !all.contains(value) {
            all.push(value.clone());
        }
    }
    all
}

/// Removes lesson `id` and adds its tags and paths to `into`, whose text stays.
pub fn merge(home: &Home, id: &str, into: &str) -> Result<(), SpecError> {
    if id == into {
        return Err(invalid("a lesson cannot be merged into itself"));
    }
    change(home, Some(id), || {
        let files = load(&home.dir)?;
        let (gone, gone_text) = only(&files, id)?;
        let (kept, kept_text) = only(&files, into)?;
        let mut block = kept_text
            .get(kept.block.clone())
            .unwrap_or_default()
            .to_vec();
        let eol = eol_of(kept_text);
        let paths = effective(&home.dir, &kept);
        let more = effective(&home.dir, &gone);
        // A lesson that applies everywhere must not be narrowed.
        let everywhere = |e: &Entry, paths: &[String]| e.file == "lessons.md" && paths.is_empty();
        if !everywhere(&kept, &paths) {
            if everywhere(&gone, &more) {
                return Err(invalid(format!(
                    "lesson {id} applies everywhere and {into} does not; merge {into} into {id} instead"
                )));
            }
            let all = union(paths.clone(), &more);
            if all != paths {
                block = with_field(&block, "Applies", &all.join(", "), eol);
            }
        }
        let tags = union(kept.tags.clone(), &gone.tags);
        if tags != kept.tags {
            block = with_field(&block, "Tags", &tags.join(", "), eol);
        }
        let new = if kept.file == gone.file {
            // The later block first, so that the earlier range still holds.
            if kept.block.start > gone.block.start {
                splice(&splice(kept_text, &kept.block, &block), &gone.block, b"")
            } else {
                splice(&splice(kept_text, &gone.block, b""), &kept.block, &block)
            }
        } else {
            splice(kept_text, &kept.block, &block)
        };
        let mut edits = vec![Edit {
            new: dated(&kept.file, new),
            old: Some(kept_text.to_vec()),
            file: kept.file.clone(),
        }];
        if kept.file != gone.file {
            edits.push(Edit {
                new: dated(&gone.file, splice(gone_text, &gone.block, b"")),
                old: Some(gone_text.to_vec()),
                file: gone.file,
            });
        }
        Ok(edits)
    })
}
