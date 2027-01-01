//! Byte-preserving spec edits. Planning does not acquire a storage lock or recover anything.
use crate::{
    ContextSelector, Runtime, SpecApi, SpecContext, SpecError, SpecWritePolicy, StorageMode,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) struct Edit<'a> {
    pub fix: bool,
    pub dry_run: bool,
    pub json: bool,
    pub paths: &'a [PathBuf],
}

struct Note {
    path: PathBuf,
    bytes: Vec<u8>,
    identity: Metadata,
    limit: Option<usize>,
}

fn error(message: impl Into<String>) -> SpecError {
    SpecError::new("edit_refused", message)
}

fn note_path(runtime: &Runtime, input: &Path) -> PathBuf {
    runtime.cwd.join(input).components().collect()
}

fn inspect(root: &Path, path: &Path) -> Result<Note, String> {
    use crate::layered::{Place, place};
    let rel = path
        .strip_prefix(root)
        .map_err(|_| "path is outside the spec root")?;
    let parts: Vec<_> = rel.iter().filter_map(|s| s.to_str()).collect();
    if parts.len() != rel.components().count()
        || parts
            .iter()
            .any(|s| s.starts_with('.') || *s == "AGENTS.md")
        || path.extension().and_then(|s| s.to_str()) != Some("md")
    {
        return Err("unsupported authored Markdown path".into());
    }
    let limit = match place(&parts) {
        Place::Hub | Place::Readme | Place::PartHub => Some(150),
        Place::Note(_) | Place::Feature => Some(200),
        Place::Lessons => None,
        Place::Other
            if parts.len() == 1
                && crate::layered::detect(root) == crate::layered::Layout::Flat
                && ["product-", "tech-", "plan-"]
                    .iter()
                    .any(|prefix| parts[0].starts_with(prefix)) =>
        {
            Some(200)
        }
        _ => return Err("unsupported authored Markdown path".into()),
    };
    let (bytes, identity) = read_regular(root, path)?;
    let limit =
        if crate::frontmatter::parse(&bytes).is_some_and(|f| f.scalar("type") == Some("hub")) {
            Some(150)
        } else {
            limit
        };
    Ok(Note {
        path: path.into(),
        bytes,
        identity,
        limit,
    })
}

pub(crate) fn read_regular(root: &Path, path: &Path) -> Result<(Vec<u8>, Metadata), String> {
    crate::registry::confined(root, path).map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    let before = fs::symlink_metadata(path).map_err(io)?;
    if !before.is_file() || before.len() > MAX_BYTES {
        return Err("expected an existing regular Markdown file within the size limit".into());
    }
    let file = File::open(path).map_err(io)?;
    let opened = file.metadata().map_err(io)?;
    if !same_identity(&before, &opened) {
        return Err("file identity changed while opening".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    crate::registry::confined(root, path).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES
        || !same_identity(&before, &fs::symlink_metadata(path).map_err(io)?)
    {
        return Err("file changed while reading".into());
    }
    Ok((bytes, before))
}

fn same_identity(a: &Metadata, b: &Metadata) -> bool {
    if !b.is_file()
        || a.len() != b.len()
        || a.modified().ok() != b.modified().ok()
        || a.permissions().readonly() != b.permissions().readonly()
    {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev()
            && a.ino() == b.ino()
            && a.mode() == b.mode()
            && a.ctime() == b.ctime()
            && a.ctime_nsec() == b.ctime_nsec()
    }
    #[cfg(not(unix))]
    {
        a.created().ok() == b.created().ok()
    }
}

pub(crate) fn native(text: &[u8]) -> Result<(&str, &str), String> {
    if text.starts_with(b"\xef\xbb\xbf") || text.contains(&0) {
        return Err("BOM or binary content".into());
    }
    let s = std::str::from_utf8(text).map_err(|_| "not UTF-8")?;
    let mut lf = 0;
    let mut crlf = 0;
    for (i, b) in text.iter().enumerate() {
        match b {
            b'\r' if text.get(i + 1) != Some(&b'\n') => return Err("bare CR".into()),
            b'\n' if i > 0 && text[i - 1] == b'\r' => crlf += 1,
            b'\n' => lf += 1,
            _ => {}
        }
    }
    if lf > 0 && crlf > 0 {
        return Err("mixed line endings".into());
    }
    Ok((s, if crlf > 0 { "\r\n" } else { "\n" }))
}

pub(crate) fn frontmatter_end(text: &str, eol: &str) -> Result<usize, String> {
    use saphyr_parser::{Event, Parser};
    let mut lines = text.split_inclusive(eol);
    let Some(open) = lines.next().filter(|l| l.trim_end_matches(eol) == "---") else {
        if text.lines().next().is_some_and(|l| l.trim() == "---") {
            return Err("ambiguous frontmatter delimiter".into());
        }
        return Ok(0);
    };
    let mut offset = open.len();
    for line in lines {
        if line.trim_end_matches(eol) == "---" {
            let yaml = &text[open.len()..offset];
            let events = Parser::new_from_str(yaml)
                .map(|event| event.map(|(event, _)| event))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "invalid frontmatter")?;
            if !matches!(
                events.as_slice(),
                [
                    Event::StreamStart,
                    Event::DocumentStart(_),
                    Event::MappingStart(..),
                    ..,
                    Event::MappingEnd,
                    Event::DocumentEnd,
                    Event::StreamEnd
                ]
            ) || events
                .iter()
                .filter(|e| matches!(e, Event::DocumentStart(_)))
                .count()
                != 1
            {
                return Err("frontmatter must be one YAML mapping".into());
            }
            check_frontmatter_keys(&events[3..events.len() - 3])?;
            return Ok(offset + line.len());
        }
        offset += line.len();
    }
    Err("unclosed frontmatter".into())
}

fn check_frontmatter_keys(events: &[saphyr_parser::Event]) -> Result<(), String> {
    use saphyr_parser::Event;
    let mut keys = BTreeSet::new();
    let mut depth = 0usize;
    let mut need_key = true;
    for event in events {
        if matches!(event, Event::MappingEnd | Event::SequenceEnd) {
            depth -= 1;
            continue;
        }
        if depth == 0 {
            if need_key {
                let Event::Scalar(key, ..) = event else {
                    return Err("frontmatter key is not a scalar".into());
                };
                if !keys.insert(key) {
                    return Err("duplicate frontmatter key".into());
                }
            }
            need_key = !need_key;
        }
        if matches!(event, Event::MappingStart(..) | Event::SequenceStart(..)) {
            depth += 1;
        }
    }
    Ok(())
}

pub(crate) fn protected_content(bytes: &[u8]) -> bool {
    crate::literal::file_exempt(bytes)
        || crate::frontmatter::parse(bytes).is_some_and(|f| f.scalar("generated") == Some("true"))
        || bytes.split(|&b| b == b'\n').any(|line| {
            let line = String::from_utf8_lossy(line);
            let line = line.trim_start().to_ascii_lowercase();
            line.starts_with("<!-- vibe:")
                || line.starts_with("<!-- vibe-spec:")
                || line.starts_with("<!-- generated")
                || line.starts_with("<!-- auto-generated")
                || line.starts_with("<!-- automatically generated")
        })
}

fn format_bytes(bytes: &[u8], limit: Option<usize>) -> Result<Vec<u8>, String> {
    let (text, eol) = native(bytes)?;
    if text.trim().is_empty() {
        return Err("empty or ambiguous Markdown".into());
    }
    let body = frontmatter_end(text, eol)?;
    let mut candidate = text.to_owned();
    if body != 0 {
        let trailing = &text[body..];
        let gap: usize = trailing
            .split_inclusive(eol)
            .take_while(|line| {
                line.strip_suffix(eol)
                    .is_some_and(|line| line.bytes().all(|b| matches!(b, b' ' | b'\t')))
            })
            .map(str::len)
            .sum();
        let content = &trailing[gap..];
        let line = content.split(eol).next().unwrap_or("");
        if line.strip_prefix("# ").is_some_and(|heading| {
            !heading.trim().is_empty() && !heading.starts_with([' ', '#', '\t'])
        }) {
            candidate.replace_range(body..body + gap, eol);
        }
    }
    let ending = candidate.trim_end_matches(eol).len();
    if candidate.len() - ending != eol.len() {
        let mut fences = crate::text::Fences::new();
        let body_text = &text[body..];
        for line in body_text.lines() {
            fences.skip(line.as_bytes());
        }
        let open_comment = body_text
            .rfind("<!--")
            .is_some_and(|start| !body_text[start..].contains("-->"));
        let last = candidate[..ending].lines().last().unwrap_or_default();
        if fences.is_open()
            || open_comment
            || last.ends_with([' ', '\t'])
            || (last.starts_with("    ") || last.starts_with('\t'))
            || body_text.trim().is_empty()
        {
            return Err("final newline is ambiguous in this Markdown".into());
        }
        candidate.truncate(ending);
        candidate.push_str(eol);
    }
    if candidate != text && limit.is_some_and(|max| candidate.lines().count() > max) {
        return Err("format would leave the document over its line budget".into());
    }
    Ok(candidate.into_bytes())
}

struct Planned {
    row: usize,
    note: Note,
    after: Vec<u8>,
}

fn row(input: &Path, status: &str, message: impl Into<String>) -> Value {
    json!({"path": input.to_string_lossy(), "status": status, "message": message.into()})
}

struct Run<'a> {
    runtime: &'a Runtime,
    selector: &'a ContextSelector,
    edit: Edit<'a>,
    policy: Option<&'a SpecWritePolicy>,
    rows: Vec<Value>,
    validation: Option<Value>,
}

pub(crate) fn run(
    runtime: &Runtime,
    selector: &ContextSelector,
    edit: Edit<'_>,
    policy: Option<&SpecWritePolicy>,
) -> crate::CommandOutput {
    let mut run = Run {
        runtime,
        selector,
        edit,
        policy,
        rows: Vec::new(),
        validation: None,
    };
    let result = run.execute();
    if let Err(ref err) = result {
        for item in &mut run.rows {
            if item["status"] == "pending" || (run.edit.dry_run && item["status"] == "changed") {
                item["status"] = json!("refused");
                item["message"] = json!(err.to_string());
            }
        }
        for input in &run.edit.paths[run.rows.len()..] {
            run.rows.push(row(input, "refused", err.to_string()));
        }
    }
    let command = if run.edit.fix { "fix" } else { "format" };
    let failed = result.is_err()
        || run
            .rows
            .iter()
            .any(|v| matches!(v["status"].as_str(), Some("refused" | "skipped")));
    let stdout = if run.edit.json {
        format!(
            "{}\n",
            json!({"v":1, "command": command, "dry_run":run.edit.dry_run,
            "paths":run.rows, "validation":run.validation})
        )
        .into_bytes()
    } else {
        let mut output = String::new();
        use std::fmt::Write as _;
        for item in &run.rows {
            let _ = writeln!(
                output,
                "{}\t{}\t{}",
                item["status"].as_str().unwrap_or(""),
                item["path"].as_str().unwrap_or(""),
                item["message"].as_str().unwrap_or("")
            );
        }
        if let Some(validation) = run.validation {
            let _ = writeln!(
                output,
                "validate\t{} errors\t{} warnings",
                validation["errors"], validation["warnings"]
            );
        }
        output.into_bytes()
    };
    crate::CommandOutput {
        exit: u8::from(failed),
        stdout,
        stderr: result
            .err()
            .map(|e| format!("vibe spec {command}: {e}\n").into_bytes())
            .unwrap_or_default(),
    }
}

impl Run<'_> {
    fn execute(&mut self) -> Result<(), SpecError> {
        if !self.edit.dry_run && self.policy.is_none() {
            return Err(error(
                "use unified vibe spec for writes; standalone supports --dry-run",
            ));
        }
        let initial = crate::context::resolve_locked(self.runtime, self.selector)?;
        if !self.edit.dry_run && initial.mode == StorageMode::GlobalFirst {
            return Err(error("global-first supports --dry-run only"));
        }
        let plans = self.plan(&initial);
        initial.ensure_current(self.runtime, self.selector)?;
        if self.edit.dry_run || plans.is_empty() {
            return Ok(());
        }
        if self
            .rows
            .iter()
            .any(|v| matches!(v["status"].as_str(), Some("refused" | "skipped")))
        {
            for plan in plans {
                self.rows[plan.row]["status"] = json!("skipped");
                self.rows[plan.row]["message"] = json!("selection precheck did not pass");
            }
            return Ok(());
        }
        let api = SpecApi::new(self.runtime.clone())?;
        crate::transaction::quality_write(&api, self.selector, &initial, |current| {
            self.publish(current, &plans)
        })
    }

    fn plan(&mut self, context: &SpecContext) -> Vec<Planned> {
        let mut paths_seen = BTreeSet::new();
        let mut plans = Vec::new();
        for input in self.edit.paths {
            let path = note_path(self.runtime, input);
            if input
                .components()
                .any(|c| matches!(c, Component::ParentDir))
                || !paths_seen.insert(path.clone())
            {
                self.rows.push(row(
                    input,
                    "refused",
                    "parent traversal or duplicate input path",
                ));
                continue;
            }
            let note = match inspect(&context.spec_root, &path) {
                Ok(note) => note,
                Err(err) => {
                    self.rows.push(row(input, "refused", err));
                    continue;
                }
            };
            let after = if protected_content(&note.bytes) {
                Err("literal or generated Markdown".into())
            } else if self.edit.fix {
                crate::repair::plan(self.runtime, context, &path, &note.bytes)
            } else {
                format_bytes(&note.bytes, note.limit)
            };
            match after {
                Ok(after) if note.bytes == after => self.rows.push(row(input, "unchanged", "")),
                Ok(after) => {
                    let policy = if self.edit.dry_run {
                        Ok(None)
                    } else {
                        self.check_policy(context, &note.path)
                    };
                    match policy {
                        Ok(warn) => {
                            plans.push(Planned {
                                row: self.rows.len(),
                                note,
                                after,
                            });
                            self.rows.push(row(
                                input,
                                if self.edit.dry_run {
                                    "changed"
                                } else {
                                    "pending"
                                },
                                warn.unwrap_or_else(|| {
                                    if self.edit.dry_run {
                                        "would change".into()
                                    } else {
                                        String::new()
                                    }
                                }),
                            ));
                        }
                        Err(err) => self.rows.push(row(input, "refused", err)),
                    }
                }
                Err(reason) => self.rows.push(row(input, "skipped", reason)),
            }
        }
        plans
    }

    fn check_policy(&self, context: &SpecContext, path: &Path) -> Result<Option<String>, String> {
        let root = context.require_code().map_err(|e| e.to_string())?;
        let relative = path
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .ok_or("write target is outside the Flow checkout or not UTF-8")?;
        self.policy.ok_or("no Flow policy adapter")?(root, &relative.replace('\\', "/"))
    }

    fn publish(&mut self, context: &SpecContext, plans: &[Planned]) -> Result<(), SpecError> {
        for plan in plans {
            if self.edit.fix {
                context.ensure_current(self.runtime, self.selector)?;
            }
            crate::registry::confined(&context.spec_root, &plan.note.path)?;
            let result = replace(plan, || {
                let fresh = crate::context::resolve_for_routing(self.runtime, self.selector)
                    .map_err(|e| e.to_string())?;
                crate::transaction::same_selection(context, &fresh).map_err(|e| e.to_string())?;
                if context.code_head != fresh.code_head {
                    return Err("selected code or spec changed".into());
                }
                let warn = self.check_policy(&fresh, &plan.note.path)?;
                if self.edit.fix
                    && crate::repair::plan(self.runtime, &fresh, &plan.note.path, &plan.note.bytes)?
                        != plan.after
                {
                    return Err("the proof of the local-link rename changed".into());
                }
                let (bytes, identity) = read_regular(&fresh.spec_root, &plan.note.path)?;
                if !same_identity(&plan.note.identity, &identity) || bytes != plan.note.bytes {
                    return Err("file bytes, mode or identity changed since precheck".into());
                }
                Ok(warn)
            });
            match result {
                Ok(warn) => {
                    self.rows[plan.row]["status"] = json!("changed");
                    self.rows[plan.row]["message"] = json!(warn.unwrap_or_default());
                }
                Err(err) => {
                    self.rows[plan.row]["status"] = json!("refused");
                    self.rows[plan.row]["message"] = json!(err);
                    return Err(error("publication stopped; see per-path outcomes"));
                }
            }
        }
        if self.edit.fix {
            let validated = crate::validate::context_result(
                self.runtime,
                context,
                crate::ValidationScope::WithCode,
                false,
            )?;
            self.validation = Some(validated.value());
            if validated.errors != 0 {
                return Err(error("link changed, but revalidation reported errors"));
            }
        }
        Ok(())
    }
}

fn replace(
    plan: &Planned,
    ready: impl FnOnce() -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let io = |e: std::io::Error| e.to_string();
    let path = &plan.note.path;
    let tmp = path.with_file_name(format!(
        ".vibe-quality-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp).map_err(io)?;
    let result = (|| {
        file.write_all(&plan.after).map_err(io)?;
        file.set_permissions(plan.note.identity.permissions())
            .map_err(io)?;
        file.sync_all().map_err(io)?;
        drop(file);
        let warning = ready()?;
        fs::rename(&tmp, path).map_err(io)?;
        Ok(warning)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// The complete replacement is accepted only after it matches the local repair proof.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentEdit {
    pub before: String,
    pub after: String,
    pub identity: String,
}

fn agent_note(context: &SpecContext, path: &Path) -> Result<(Note, String), String> {
    let relative = path
        .strip_prefix(&context.spec_root)
        .map_err(|_| "path is outside the spec root")?;
    if context.mode != StorageMode::RepoFirst || !relative.starts_with("tech") {
        return Err("agent repair is limited to repo-first technical notes".into());
    }
    let note = inspect(&context.spec_root, path)?;
    if note.bytes.len() > 16 * 1024 || protected_content(&note.bytes) {
        return Err("protected or oversized technical note".into());
    }
    let before = String::from_utf8(note.bytes.clone()).map_err(|e| e.to_string())?;
    if before
        .lines()
        .any(|line| line.trim_start().starts_with("### Requirement:"))
        || !crate::frontmatter::parse(&note.bytes).is_some_and(|f| f.scalar("type") == Some("tech"))
    {
        return Err("agent repair requires a typed technical note without requirements".into());
    }
    Ok((note, before))
}

fn plain_words(paragraph: &str, eol: &str) -> Option<String> {
    let lines: Vec<_> = paragraph.split(eol).collect();
    lines
        .iter()
        .all(|line| {
            line.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && line.split(' ').all(|word| {
                    !word.is_empty()
                        && word
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b",.!?':".contains(&b))
                })
        })
        .then(|| lines.join(" "))
}

/// Only one blank-delimited plain prose paragraph can be reflowed. Its
/// words and punctuation stay identical and it must intersect cited evidence.
fn paragraph_reflow(before: &str, after: &str, evidence: &[usize]) -> Result<(), String> {
    let (_, eol) = native(before.as_bytes())?;
    let (_, new_eol) = native(after.as_bytes())?;
    let body = frontmatter_end(before, eol)?;
    let reject = || "replacement is outside the presentation-only repair pilot".to_owned();
    if eol != new_eol
        || !after.starts_with(&before[..body])
        || before[body..].contains(['`', '<', '~'])
    {
        return Err(reject());
    }
    let delimiter = format!("{eol}{eol}");
    let old: Vec<_> = before[body..].split(&delimiter).collect();
    let new: Vec<_> = after[body..].split(&delimiter).collect();
    if old.len() != new.len() {
        return Err(reject());
    }
    let mut changed = old
        .iter()
        .zip(new)
        .enumerate()
        .filter(|(_, (a, b))| **a != *b);
    let Some((index, (a, b))) = changed.next() else {
        return Err(reject());
    };
    // Guard both paragraph boundaries, including the final one: no change to
    // terminators, list or heading structure is within this proof.
    if index == 0
        || index + 1 == old.len()
        || changed.next().is_some()
        || plain_words(a, eol).is_none()
        || plain_words(a, eol) != plain_words(b, eol)
    {
        return Err(reject());
    }
    let start = 1
        + before[..body].matches(eol).count()
        + old[..index]
            .iter()
            .map(|p| p.matches(eol).count() + 2)
            .sum::<usize>();
    let end = start + a.matches(eol).count();
    if !evidence.iter().any(|line| (start..=end).contains(line)) {
        return Err("reflow does not intersect the confirmed evidence".into());
    }
    Ok(())
}

fn agent_edit(
    context: &SpecContext,
    path: &Path,
    after: &str,
    evidence: &[usize],
) -> Result<(Note, AgentEdit), String> {
    let (note, before) = agent_note(context, path)?;
    if after.len() > 16 * 1024 || after == before {
        return Err("expected a bounded presentation change".into());
    }
    if note
        .limit
        .is_some_and(|limit| after.lines().count() > limit)
    {
        return Err("repair would exceed the document line budget".into());
    }
    paragraph_reflow(&before, after, evidence)?;
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt as _;
        format!(
            "{}:{}:{}",
            note.identity.dev(),
            note.identity.ino(),
            note.identity.mode()
        )
    };
    #[cfg(not(unix))]
    let identity = format!(
        "{:?}:{}",
        note.identity.created(),
        note.identity.permissions().readonly()
    );
    Ok((
        note,
        AgentEdit {
            before,
            after: after.to_owned(),
            identity,
        },
    ))
}

/// Read the exact preimage after checking that the note is eligible.
pub fn agent_repair_source(runtime: &Runtime, path: &Path) -> Result<String, SpecError> {
    let context = crate::context::resolve_locked(runtime, &ContextSelector::default())?;
    agent_note(&context, path)
        .map(|(_, source)| source)
        .map_err(error)
}

/// Prove the replacement is a safe reflow of the cited paragraph.
pub fn preview_agent_edit(
    runtime: &Runtime,
    path: &Path,
    after: &str,
    evidence: &[usize],
) -> Result<AgentEdit, SpecError> {
    let context = crate::context::resolve_locked(runtime, &ContextSelector::default())?;
    agent_edit(&context, path, after, evidence)
        .map(|(_, edit)| edit)
        .map_err(error)
}

/// Recompute the allowlist and publish under the existing checkout writer lock.
/// The adapter verifies and consumes the private approval while holding that lock.
pub fn apply_agent_edit(
    runtime: &Runtime,
    path: &Path,
    expected: &AgentEdit,
    evidence: &[usize],
    approve: impl FnOnce() -> Result<(), String>,
    policy: &SpecWritePolicy,
) -> Result<Value, SpecError> {
    let selector = ContextSelector::default();
    let initial = crate::context::resolve_locked(runtime, &selector)?;
    let api = SpecApi::new(runtime.clone())?;
    let mut validation = Value::Null;
    crate::transaction::quality_write(&api, &selector, &initial, |current| {
        let (note, actual) = agent_edit(current, path, &expected.after, evidence).map_err(error)?;
        if &actual != expected {
            return Err(error("the approved bytes or file identity changed"));
        }
        let root = current.require_code()?;
        let relative = path
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| error("path is outside the checkout or is not UTF-8"))?;
        let check = || {
            if let Some(reason) = policy(root, &relative.replace('\\', "/"))? {
                return Err(format!("agent repair cannot apply on a warning: {reason}"));
            }
            Ok(())
        };
        check().map_err(error)?;
        approve().map_err(error)?;
        let plan = Planned {
            row: 0,
            note,
            after: actual.after.into_bytes(),
        };
        replace(&plan, || {
            let fresh = crate::context::resolve_for_routing(runtime, &selector)
                .map_err(|e| e.to_string())?;
            crate::transaction::same_selection(current, &fresh).map_err(|e| e.to_string())?;
            if current.code_head != fresh.code_head {
                return Err("selected code or spec changed".into());
            }
            check()?;
            let (bytes, identity) = read_regular(&fresh.spec_root, path)?;
            if !same_identity(&plan.note.identity, &identity) || bytes != plan.note.bytes {
                return Err("file bytes, mode or identity changed since approval".into());
            }
            Ok(None)
        })
        .map_err(error)?;
        validation = match crate::validate::context_result(
            runtime,
            current,
            crate::ValidationScope::WithCode,
            false,
        ) {
            Ok(validated) => validated.value(),
            Err(why) => json!({"incomplete": true, "reason": why.to_string()}),
        };
        Ok(())
    })?;
    Ok(validation)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::cell::Cell;

    #[test]
    fn task5_plain_reflow_preserves_words_and_uses_the_cited_paragraph() {
        let start = "---\ntype: tech\n---\n\n# Topic\n\n";
        let before = format!("{start}One sentence. Another sentence.\n\nLast paragraph.\n");
        let reflow = format!("{start}One sentence.\nAnother sentence.\n\nLast paragraph.\n");
        assert!(paragraph_reflow(&before, &reflow, &[7]).is_ok());
        assert!(paragraph_reflow(&before, &reflow, &[9]).is_err());
        for after in [
            reflow.replace("Another", "Different"),
            reflow.replace("Another sentence.", "- Another sentence."),
            reflow.replace("One sentence.\n", "One sentence.  \n"),
            reflow.replace("Last paragraph.", "Changed paragraph."),
        ] {
            assert!(paragraph_reflow(&before, &after, &[7]).is_err(), "{after}");
        }
    }

    #[test]
    fn task_3_a_later_concurrent_edit_keeps_earlier_writes_and_its_own_bytes() {
        let scratch = vibe_core::testscratch::scratch("spec-quality", "publish-race");
        fs::create_dir_all(scratch.join("docs/spec/tech")).unwrap();
        let paths = [
            PathBuf::from("docs/spec/tech/first.md"),
            PathBuf::from("docs/spec/tech/second.md"),
            PathBuf::from("docs/spec/tech/third.md"),
        ];
        for path in &paths {
            fs::write(scratch.join(path), "# Original").unwrap();
        }
        let second = scratch.join(&paths[1]);
        let inject = second.clone();
        let visits = Cell::new(0);
        let policy = move |_: &Path, path: &str| {
            if path.ends_with("second.md") {
                visits.set(visits.get() + 1);
                if visits.get() == 2 {
                    fs::write(&inject, "# Concurrent edit\n").unwrap();
                }
            }
            Ok(None)
        };
        let runtime = Runtime {
            cwd: scratch.to_path_buf(),
            env: [("VIBE_STORE".into(), scratch.join("store").into_os_string())].into(),
        };
        let out = run(
            &runtime,
            &ContextSelector::default(),
            Edit {
                fix: false,
                dry_run: false,
                json: true,
                paths: &paths,
            },
            Some(&policy),
        );
        assert_eq!(out.exit, 1, "{}", String::from_utf8_lossy(&out.stderr));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["paths"][0]["status"], "changed", "{report}");
        assert_eq!(report["paths"][1]["status"], "refused", "{report}");
        assert_eq!(report["paths"][2]["status"], "refused", "{report}");
        assert_eq!(fs::read(scratch.join(&paths[0])).unwrap(), b"# Original\n");
        assert_eq!(fs::read(second).unwrap(), b"# Concurrent edit\n");
        assert_eq!(fs::read(scratch.join(&paths[2])).unwrap(), b"# Original");
    }
}
