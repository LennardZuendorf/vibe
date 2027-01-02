//! A Claude Code session as an ordered list of events.
//!
//! The transcript format is internal to Claude Code, so anything this reader
//! does not recognise marks the session `unclear`; a caller must not read the
//! absence of an event in such a session as proof that it did not happen.
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::{Path, PathBuf};

use serde_json::Value;
use vibe_spec::transcript::loads_in;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub host_version: Option<String>,
    pub cwd: Option<PathBuf>,
    pub events: Vec<Event>,
    /// Why the session cannot be fully known; the first reason found.
    pub unclear: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: String,
    /// The subagent's id; `None` on the main thread.
    pub agent: Option<String>,
    pub cwd: Option<PathBuf>,
    pub file: PathBuf,
    pub line: usize,
    pub what: What,
    pub call: Option<Call>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Skill(String),
    Tool { name: String, input: Value },
    Result(ToolResult),
    User(String),
    Assistant(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub id: Option<String>,
    name: String,
    command: Option<String>,
    pub outcome: ToolOutcome,
    pub completed_at: Option<String>,
    pub ledger_state: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolOutcome {
    Unverified,
    Failed,
    Succeeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub id: String,
    pub name: Option<String>,
    pub command: Option<String>,
    pub agent_id: Option<String>,
    pub outcome: ToolOutcome,
    pub text: String,
}

impl Event {
    pub(crate) fn outcome(&self) -> ToolOutcome {
        self.call
            .as_ref()
            .map_or(ToolOutcome::Succeeded, |call| call.outcome)
    }
}

/// Record types that carry no message.
const NOT_MESSAGES: &[&str] = &[
    "agent-color",
    "agent-name",
    "agent-setting",
    "ai-title",
    "api-request-route",
    "atis-latch",
    "attachment",
    "bridge-session",
    "call-started",
    "content-replacement",
    "cost-state",
    "custom-title",
    "file-history-delta",
    "file-history-snapshot",
    "frame-link",
    "last-prompt",
    "mode",
    "permission-mode",
    "pr-link",
    "progress",
    "queue-operation",
    "speculation-accept",
    "summary",
    "system",
    "tag",
    "tools-used",
    "worktree-state",
];

/// Whether `id` is a plain file name.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The session `session` under the Claude config directory `config`. An id that
/// is not a plain file name opens nothing.
pub fn read(config: &Path, session: &str) -> Session {
    let mut reader = Reader::new(session);
    if !safe_id(session) {
        reader.doubt("unsafe session id".to_owned());
        return reader.finish();
    }
    let name = format!("{session}.jsonl");
    let mut mains = Vec::new();
    for project in reader.list(&config.join("projects")) {
        let main = project.join(&name);
        match main.try_exists() {
            Ok(true) => mains.push(main),
            Ok(false) => {}
            Err(e) if e.kind() == ErrorKind::NotADirectory => {}
            Err(e) => reader.doubt(format!("a project folder cannot be read: {}", e.kind())),
        }
    }
    if mains.len() > 1 {
        reader.doubt("the session has transcripts in more than one project folder".to_owned());
    }
    if mains.is_empty() {
        reader.doubt("no transcript file for the session".to_owned());
    }
    for main in mains {
        reader.session_files(&main);
    }
    reader.finish()
}

/// The session whose main transcript is `main`.
pub fn read_file(main: &Path) -> Session {
    let id = main.file_stem().unwrap_or_default().to_string_lossy();
    let mut reader = Reader::new(&id);
    reader.session_files(main);
    reader.finish()
}

struct Reader {
    session: Session,
    /// Subagents a tool result says were started.
    named: Vec<String>,
}

impl Reader {
    fn new(id: &str) -> Self {
        Self {
            named: Vec::new(),
            session: Session {
                id: id.to_owned(),
                host_version: None,
                cwd: None,
                events: Vec::new(),
                unclear: None,
            },
        }
    }

    fn finish(mut self) -> Session {
        // Stable, so records of one file that share a time keep their order.
        self.session.events.sort_by(|a, b| a.at.cmp(&b.at));
        correlate(&mut self.session.events);
        self.session
    }

    fn doubt(&mut self, reason: String) {
        self.session.unclear.get_or_insert(reason);
    }

    /// The entries of `dir` in name order; a missing `dir` has none.
    fn list(&mut self, dir: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).and_then(|entries| {
            entries
                .map(|entry| entry.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()
        });
        match entries {
            Ok(mut paths) => {
                paths.sort();
                paths
            }
            Err(e) => {
                if e.kind() != ErrorKind::NotFound {
                    self.doubt(format!("a transcript folder cannot be read: {}", e.kind()));
                }
                Vec::new()
            }
        }
    }

    fn session_files(&mut self, main: &Path) {
        self.file(main, None);
        let mut read = Vec::new();
        for path in self.list(&main.with_extension("").join("subagents")) {
            if path.is_dir() {
                self.doubt("subagent transcripts in a nested folder are not read".to_owned());
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let agent = name
                .strip_prefix("agent-")
                .and_then(|n| n.strip_suffix(".jsonl"))
                .map(str::to_owned);
            if let Some(agent) = agent {
                self.file(&path, Some(&agent));
                read.push(agent);
            }
        }
        if let Some(lost) = self.named.iter().find(|id| !read.contains(id)) {
            let lost = label(lost);
            self.doubt(format!("no transcript for subagent {lost}"));
        }
        self.named.clear();
    }

    fn file(&mut self, path: &Path, agent: Option<&str>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut input = match File::open(path) {
            Ok(file) => BufReader::new(file),
            Err(e) => return self.doubt(format!("{name} cannot be read: {}", e.kind())),
        };
        let mut bytes = Vec::new();
        let mut line = 0;
        let mut messages = 0;
        // The line of a message the model has not answered on disk.
        let mut awaiting = None;
        loop {
            bytes.clear();
            match input.read_until(b'\n', &mut bytes) {
                Ok(0) => break,
                Ok(_) => line += 1,
                Err(e) => return self.doubt(format!("{name} cannot be read: {}", e.kind())),
            }
            let cut = !bytes.ends_with(b"\n");
            if cut {
                self.doubt(format!("{name}:{line}: the last line is cut"));
            }
            if bytes.trim_ascii().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_slice::<Value>(&bytes) else {
                self.doubt(format!("{name}:{line}: the line is not JSON"));
                continue;
            };
            let kind = record["type"].as_str().unwrap_or_default();
            if let Err(problem) = self.record(&record, kind, path, line, agent) {
                self.doubt(format!("{name}:{line}: {problem}"));
            }
            match kind {
                "assistant" if replies(&record) => awaiting = None,
                "user" if expects_reply(&record) => awaiting = Some(line),
                _ => {}
            }
            messages += usize::from(matches!(kind, "assistant" | "user"));
        }
        if messages == 0 {
            self.doubt(format!("{name} holds no messages"));
        }
        if let Some(line) = awaiting {
            self.doubt(format!(
                "{name}:{line}: the reply to the last message is not on disk"
            ));
        }
    }

    fn record(
        &mut self,
        record: &Value,
        kind: &str,
        path: &Path,
        line: usize,
        agent: Option<&str>,
    ) -> Result<(), String> {
        let whats = match kind {
            "assistant" => assistant(record)?,
            "user" => {
                if let Some(id) = record["toolUseResult"]["agentId"].as_str() {
                    self.named.push(id.to_owned());
                }
                user(record, agent.is_some())?
            }
            "attachment" => queued_prompt(record)?
                .into_iter()
                .map(without_call)
                .collect(),
            _ if NOT_MESSAGES.contains(&kind) => return Ok(()),
            _ => return Err(format!("unknown record type `{}`", label(kind))),
        };
        let cwd = record["cwd"].as_str().map(PathBuf::from);
        if agent.is_none() && matches!(kind, "assistant" | "user") {
            if let Some(version) = record["version"].as_str() {
                self.session.host_version = Some(version.to_owned());
            }
            if self.session.cwd.is_none() {
                self.session.cwd.clone_from(&cwd);
            }
        }
        if whats.is_empty() {
            return Ok(());
        }
        let at = record["timestamp"]
            .as_str()
            .ok_or("a message record has no timestamp")?;
        let agent = agent
            .or_else(|| {
                let inline = record["isSidechain"] == true;
                record["agentId"].as_str().filter(|_| inline)
            })
            .map(str::to_owned);
        for (what, call) in whats {
            self.session.events.push(Event {
                at: at.to_owned(),
                agent: agent.clone(),
                cwd: cwd.clone(),
                file: path.to_path_buf(),
                line,
                what,
                call,
            });
        }
        Ok(())
    }
}

/// Match a result only to a unique, earlier call in the same transcript and thread.
fn correlate(events: &mut [Event]) {
    let key = |event: &Event, id: &str| (event.file.clone(), event.agent.clone(), id.to_owned());
    let mut calls = HashMap::new();
    for (index, event) in events.iter().enumerate() {
        if let Some(id) = event.call.as_ref().and_then(|call| call.id.as_deref()) {
            calls
                .entry(key(event, id))
                .and_modify(|index| *index = None)
                .or_insert(Some(index));
        }
    }
    for index in 0..events.len() {
        let (before, after) = events.split_at_mut(index);
        let event = &mut after[0];
        let What::Result(result) = &event.what else {
            continue;
        };
        let Some(call_index) = calls.get(&key(event, &result.id)).copied().flatten() else {
            continue;
        };
        let Some(call) = before
            .get_mut(call_index)
            .and_then(|earlier| earlier.call.as_mut())
        else {
            continue;
        };
        let What::Result(result) = &mut event.what else {
            continue;
        };
        result.name = Some(call.name.clone());
        result.command.clone_from(&call.command);
        call.outcome = result.outcome;
        call.completed_at = Some(event.at.clone());
    }
}

type Message = (What, Option<Call>);

fn without_call(what: What) -> Message {
    (what, None)
}

/// A record type or block type, safe to repeat in a report.
fn label(kind: &str) -> String {
    kind.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect()
}

fn assistant(record: &Value) -> Result<Vec<Message>, String> {
    let blocks = record["message"]["content"]
        .as_array()
        .ok_or("unknown message record shape")?;
    let mut whats = Vec::new();
    for block in blocks {
        match block["type"].as_str().unwrap_or_default() {
            "text" => whats.push(without_call(What::Assistant(text_of(block)?))),
            "tool_use" | "server_tool_use" | "mcp_tool_use" => whats.push(tool(record, block)?),
            "thinking" | "redacted_thinking" | "fallback" | "connector_text" => {}
            other if other.ends_with("_tool_result") => {}
            other => return Err(format!("unknown content block `{}`", label(other))),
        }
    }
    Ok(whats)
}

fn text_of(block: &Value) -> Result<String, String> {
    block["text"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "a text block has no text".to_owned())
}

fn tool(record: &Value, block: &Value) -> Result<Message, String> {
    let name = block["name"].as_str().ok_or("a tool call has no name")?;
    let alone = serde_json::json!({"type": record["type"], "message": {"content": [block]}});
    let what = match loads_in(&alone).pop() {
        Some(skill) => What::Skill(skill),
        None => What::Tool {
            name: name.to_owned(),
            input: block["input"].clone(),
        },
    };
    Ok((
        what,
        Some(Call {
            id: block["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
            name: name.to_owned(),
            command: block["input"]["command"]
                .as_str()
                .filter(|_| name == "Bash")
                .map(str::to_owned),
            outcome: ToolOutcome::Unverified,
            completed_at: None,
            ledger_state: None,
        }),
    ))
}

/// Skills a slash command loads, then the words the user typed. Text the host
/// or another agent put in a user record is neither.
fn user(record: &Value, subagent: bool) -> Result<Vec<Message>, String> {
    let content = &record["message"]["content"];
    let texts = match content {
        Value::String(text) => vec![text.clone()],
        Value::Array(blocks) => texts_of(blocks)?,
        _ => return Err("unknown message record shape".to_owned()),
    };
    if let Some(blocks) = content.as_array()
        && blocks.iter().any(|block| block["type"] == "tool_result")
    {
        return Ok(blocks
            .iter()
            .filter_map(|block| result(record, block))
            .map(without_call)
            .collect());
    }
    if record["isMeta"] == true
        || record["isCompactSummary"] == true
        || (!subagent && record["isSidechain"] == true)
        || !from_person(record)
    {
        return Ok(Vec::new());
    }
    let mut whats = Vec::new();
    // A subagent's brief may quote a command; only the person can run one.
    if !subagent && record["isSidechain"] != true && content.as_str().is_some_and(is_command) {
        whats.extend(loads_in(record).into_iter().map(What::Skill));
    }
    whats.extend(prompts(texts));
    Ok(whats.into_iter().map(without_call).collect())
}

fn result(record: &Value, block: &Value) -> Option<What> {
    if block["type"] != "tool_result" {
        return None;
    }
    let id = block["tool_use_id"].as_str()?.to_owned();
    let metadata = &record["toolUseResult"];
    let status = metadata["status"].as_str();
    let outcome = if block["is_error"] == true
        || metadata["interrupted"] == true
        || metadata["exitCode"].as_i64().is_some_and(|code| code != 0)
        || matches!(
            status,
            Some("failed" | "error" | "cancelled" | "killed" | "timed_out")
        ) {
        ToolOutcome::Failed
    } else if metadata["backgroundTaskId"].is_string()
        || matches!(status, Some("async_launched" | "running" | "pending"))
        || (block["content"].is_null() && block["is_error"] != false && status != Some("completed"))
    {
        ToolOutcome::Unverified
    } else {
        ToolOutcome::Succeeded
    };
    let content = &block["content"];
    let text = if let Some(text) = content.as_str() {
        text.to_owned()
    } else {
        content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| part["type"] == "text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    Some(What::Result(ToolResult {
        id,
        name: None,
        command: None,
        agent_id: metadata["agentId"].as_str().map(str::to_owned),
        outcome,
        text,
    }))
}

/// The text blocks of a user message.
fn texts_of(blocks: &[Value]) -> Result<Vec<String>, String> {
    let mut texts = Vec::new();
    for block in blocks {
        match block["type"].as_str().unwrap_or_default() {
            "text" => texts.push(text_of(block)?),
            "tool_result" | "image" | "document" => {}
            other => return Err(format!("unknown content block `{}`", label(other))),
        }
    }
    Ok(texts)
}

fn prompts(texts: Vec<String>) -> impl Iterator<Item = What> {
    texts
        .into_iter()
        .filter(|text| !host_text(text))
        .map(What::User)
}

fn is_command(text: &str) -> bool {
    text.starts_with("<command-name>") || text.starts_with("<command-message>")
}

/// A prompt typed while the model was working is stored as an attachment.
fn queued_prompt(record: &Value) -> Result<Vec<What>, String> {
    let queued = &record["attachment"];
    if queued["type"] != "queued_command"
        || queued["commandMode"] != "prompt"
        || queued["isMeta"] == true
        || !from_person(queued)
    {
        return Ok(Vec::new());
    }
    let texts = match &queued["prompt"] {
        Value::String(text) => vec![text.clone()],
        Value::Array(blocks) if !blocks.iter().any(|block| block["type"] == "tool_result") => {
            texts_of(blocks)?
        }
        Value::Array(_) => return Ok(Vec::new()),
        _ => return Err("unknown queued prompt shape".to_owned()),
    };
    Ok(prompts(texts).collect())
}

fn from_person(value: &Value) -> bool {
    value["isSynthetic"] != true
        && value["sourceToolAssistantUUID"].is_null()
        && value["origin"]["kind"]
            .as_str()
            .is_none_or(|kind| kind == "human")
}

fn host_text(text: &str) -> bool {
    [
        "<local-command-",
        "<bash-",
        "<user-memory-input>",
        "<teammate-message",
        "<task-notification",
        "[Request interrupted",
    ]
    .iter()
    .any(|start| text.starts_with(start))
}

/// Thinking alone is not yet an answer.
fn replies(record: &Value) -> bool {
    record["message"]["content"]
        .as_array()
        .is_some_and(|blocks| {
            blocks.iter().any(|block| {
                matches!(
                    block["type"].as_str(),
                    Some("text" | "tool_use" | "server_tool_use" | "mcp_tool_use")
                )
            })
        })
}

/// False for a user record after which the model stays silent.
fn expects_reply(record: &Value) -> bool {
    let content = &record["message"]["content"];
    let first = content.as_str().or_else(|| content[0]["text"].as_str());
    record["isMeta"] != true
        && record["isCompactSummary"] != true
        && record["toolEndsTurn"] != true
        && !first.is_some_and(|text| host_text(text) || text.starts_with("<command-name>"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn config() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reflect")
    }

    fn fixture(name: &str) -> PathBuf {
        config().join("projects/-work-demo").join(name)
    }

    fn whats(session: &Session, agent: Option<&str>) -> Vec<What> {
        session
            .events
            .iter()
            .filter(|e| e.agent.as_deref() == agent)
            .filter(|e| !matches!(e.what, What::Result(_)))
            .map(|e| e.what.clone())
            .collect()
    }

    fn user(s: &str) -> What {
        What::User(s.to_owned())
    }

    fn said(s: &str) -> What {
        What::Assistant(s.to_owned())
    }

    fn tool(name: &str, input: Value) -> What {
        What::Tool {
            name: name.to_owned(),
            input,
        }
    }

    #[test]
    fn reads_main_and_subagent_records() {
        let session = read(&config(), "s-main");
        assert_eq!(session.unclear, None);
        assert_eq!(session.id, "s-main");
        assert_eq!(session.host_version.as_deref(), Some("9.9.9"));
        assert_eq!(session.cwd.as_deref(), Some(Path::new("/work/demo")));
        assert_eq!(
            whats(&session, None),
            [
                user("please add a greeting"),
                What::Skill("vibe:quick".to_owned()),
                What::Skill("review".to_owned()),
                user(
                    "<command-name>/review</command-name>\n<command-args>the greeting</command-args>"
                ),
                user("keep it short"),
                said("adding it now"),
                tool(
                    "Bash",
                    json!({"command": "vibe flow state set quick.triage"})
                ),
                said("done"),
            ]
        );
        assert_eq!(
            whats(&session, Some("a1")),
            [
                user("look at the greeting file"),
                tool("Read", json!({"file_path": "/work/demo/greeting.txt"})),
                tool("SubagentHandback", json!({"message": "found it"})),
            ]
        );
        let times: Vec<&str> = session.events.iter().map(|e| e.at.as_str()).collect();
        assert!(times.is_sorted(), "{times:?}");

        let first = &session.events[0];
        assert_eq!(first.at, "2026-01-01T10:00:01.000Z");
        assert_eq!(
            (first.file.clone(), first.line),
            (fixture("s-main.jsonl"), 2)
        );
        let sub = session.events.iter().find(|e| e.agent.is_some()).unwrap();
        assert_eq!(sub.file, fixture("s-main/subagents/agent-a1.jsonl"));
        assert_eq!(sub.line, 1);
        assert_eq!(sub.cwd.as_deref(), Some(Path::new("/work/demo/sub")));

        assert_eq!(read_file(&fixture("s-main.jsonl")), session);
    }

    #[test]
    fn a_cut_last_line_marks_the_session_unclear() {
        let session = read(&config(), "s-cut");
        assert_eq!(
            session.unclear.as_deref(),
            Some("s-cut.jsonl:4: the last line is cut")
        );
        assert_eq!(
            whats(&session, None),
            [
                user("first request"),
                tool("Bash", json!({"command": "ls"}))
            ]
        );
    }

    #[test]
    fn a_reply_not_yet_on_disk_marks_the_session_unclear() {
        assert_eq!(
            read(&config(), "s-waiting").unclear.as_deref(),
            Some("s-waiting.jsonl:3: the reply to the last message is not on disk")
        );
        assert_eq!(read(&config(), "s-pending").unclear, None);
    }

    #[test]
    fn an_unknown_record_format_marks_the_session_unclear() {
        for (id, reason) in [
            (
                "s-unknown",
                "s-unknown.jsonl:2: unknown record type `turn-v2`",
            ),
            (
                "s-block",
                "s-block.jsonl:2: unknown content block `tool_call_v2`",
            ),
            ("s-shape", "s-shape.jsonl:2: unknown message record shape"),
        ] {
            let session = read(&config(), id);
            assert_eq!(session.unclear.as_deref(), Some(reason));
            assert_eq!(session.events[0].what, user("hello"));
        }
    }

    #[test]
    fn a_missing_session_is_unclear_not_empty() {
        for session in [
            read(&config(), "s-absent"),
            read(&config().join("no-such-config"), "s-main"),
            read_file(&fixture("s-absent.jsonl")),
            read(&config(), "s-empty"),
        ] {
            assert!(session.events.is_empty());
            assert!(session.unclear.is_some(), "{session:?}");
        }
    }

    #[test]
    fn a_session_id_with_a_path_is_not_opened() {
        for id in [
            "../-work-demo/s-main",
            "s-main/subagents/agent-a1",
            "..",
            "",
        ] {
            let session = read(&config(), id);
            assert!(session.events.is_empty(), "{id}");
            assert_eq!(session.unclear.as_deref(), Some("unsafe session id"));
        }
    }

    #[test]
    fn two_sessions_stay_apart() {
        let (main, other) = (read(&config(), "s-main"), read(&config(), "s-other"));
        assert_eq!(other.unclear, None);
        assert_eq!(
            whats(&other, None),
            [user("rename the file"), said("renamed")]
        );
        assert_eq!(other.events.len(), 2);
        assert!(
            other
                .events
                .iter()
                .all(|e| e.file == fixture("s-other.jsonl"))
        );
        assert!(!main.events.iter().any(|e| e.what == said("renamed")));
    }

    fn skills(session: &Session) -> Vec<&str> {
        session
            .events
            .iter()
            .filter_map(|e| match &e.what {
                What::Skill(name) => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_a_real_command_record_loads_a_skill() {
        assert_eq!(skills(&read(&config(), "s-quoted")), ["quick"]);
    }

    #[test]
    fn a_queued_prompt_in_blocks_is_read_and_another_shape_is_unclear() {
        let session = read(&config(), "s-queued");
        assert_eq!(session.unclear, None);
        assert_eq!(
            whats(&session, None),
            [user("go"), user("also this"), said("ok")]
        );
        assert_eq!(
            read(&config(), "s-queued-odd").unclear.as_deref(),
            Some("s-queued-odd.jsonl:2: unknown queued prompt shape")
        );
    }

    #[test]
    fn a_subagent_without_a_transcript_marks_the_session_unclear() {
        assert_eq!(
            read(&config(), "s-lost").unclear.as_deref(),
            Some("no transcript for subagent gone")
        );
    }

    #[test]
    fn thinking_alone_is_not_a_reply() {
        assert_eq!(
            read(&config(), "s-thinking").unclear.as_deref(),
            Some("s-thinking.jsonl:1: the reply to the last message is not on disk")
        );
    }

    #[test]
    fn one_id_in_two_project_folders_is_unclear() {
        assert_eq!(
            read(&config(), "s-twice").unclear.as_deref(),
            Some("the session has transcripts in more than one project folder")
        );
    }

    #[test]
    fn shell_mode_records_are_not_prompts() {
        let session = read(&config(), "s-bang");
        assert_eq!(session.unclear, None);
        assert_eq!(session.events, []);
    }
}
