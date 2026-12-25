//! What a reviewer says a change does, and the sequence diagram it draws.
//!
//! Both are a reviewer's words about untrusted code, and may reach a public
//! page: they are limited and cleaned on the way in and again when read back.
use serde_json::{Value, json};

use super::brief::invisible;

const DID: usize = 300;
const ENTRIES: usize = 4;
const ENTRY: usize = 200;
const PARTICIPANTS: std::ops::RangeInclusive<usize> = 2..=8;
const MESSAGES: std::ops::RangeInclusive<usize> = 1..=15;
const NAME: usize = 40;
const TEXT: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub did: String,
    pub points: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub from: String,
    pub to: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagram {
    pub participants: Vec<String>,
    pub messages: Vec<Message>,
}

/// The summary of one worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub worktree: String,
    pub summary: Summary,
}

/// The diagram of one worktree, or the note that says why there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramEntry {
    pub worktree: String,
    pub commit: Option<String>,
    pub drawing: Result<Diagram, String>,
}

/// One line without controls or characters a reader cannot see.
pub fn clean(text: &str) -> String {
    let visible: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| {
            !(c.is_control() || invisible(c) || matches!(c, '\u{180E}' | '\u{E0000}'..='\u{E007F}'))
        })
        .collect();
    visible.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Trimmed after the cut, so that reading a stored value leaves it as it is.
fn cut(text: &str, limit: usize) -> String {
    let short: String = text.chars().take(limit).collect();
    short.trim_end().to_string()
}

fn entries(list: &[Value]) -> Option<Vec<String>> {
    let texts: Vec<&str> = list.iter().map(Value::as_str).collect::<Option<_>>()?;
    Some(
        texts
            .into_iter()
            .map(|t| cut(&clean(t), ENTRY))
            .filter(|t| !t.is_empty())
            .take(ENTRIES)
            .collect(),
    )
}

pub fn parse_summary(object: &Value) -> Option<Summary> {
    let did = cut(&clean(object.get("did")?.as_str()?), DID);
    let points = match object.get("points") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => entries(value.as_array()?)?,
    };
    (!did.is_empty()).then_some(Summary { did, points })
}

/// `Some` and empty says nothing unasked for was found; `None` says nothing.
pub fn parse_unrelated(value: Option<&Value>) -> Option<Vec<String>> {
    entries(value?.as_array()?)
}

fn within(value: Option<&Value>, limit: usize) -> Option<String> {
    let text = clean(value?.as_str()?);
    (1..=limit).contains(&text.chars().count()).then_some(text)
}

/// A diagram outside its limits is dropped whole: a shortened flow would be a
/// wrong one.
pub fn parse_diagram(value: &Value) -> Result<Diagram, &'static str> {
    let list = |key| value.get(key).and_then(Value::as_array);
    let (Some(named), Some(sent)) = (list("participants"), list("messages")) else {
        return Err("not an object with participants and messages");
    };
    let participants = parse_participants(named)?;
    if !MESSAGES.contains(&sent.len()) {
        return Err("needs 1 to 15 messages");
    }
    let messages = sent
        .iter()
        .map(|m| parse_message(m, &participants))
        .collect::<Result<_, _>>()?;
    Ok(Diagram {
        participants,
        messages,
    })
}

fn parse_participants(named: &[Value]) -> Result<Vec<String>, &'static str> {
    const COUNT: &str = "needs 2 to 8 distinct participants";
    if !PARTICIPANTS.contains(&named.len()) {
        return Err(COUNT);
    }
    let names: Vec<String> = named
        .iter()
        .map(|n| within(Some(n), NAME).ok_or("a name has 1 to 40 characters"))
        .collect::<Result<_, _>>()?;
    if repeats(&names) {
        return Err(COUNT);
    }
    let shown: Vec<String> = names.iter().map(|n| drawn(n)).collect();
    let blank = |n: &String| !n.chars().any(|c| c.is_ascii_alphanumeric());
    if repeats(&shown) || shown.iter().any(blank) {
        return Err("names are equal or hold no letter or digit");
    }
    Ok(names)
}

fn repeats(names: &[String]) -> bool {
    names
        .iter()
        .enumerate()
        .any(|(i, n)| names[..i].contains(n))
}

fn parse_message(value: &Value, participants: &[String]) -> Result<Message, &'static str> {
    let end = |key| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(clean)
            .filter(|name| participants.contains(name))
            .ok_or("a message names an unknown participant")
    };
    Ok(Message {
        from: end("from")?,
        to: end("to")?,
        text: within(value.get("text"), TEXT).ok_or("a message text has 1 to 80 characters")?,
    })
}

/// The agent's diagram, or a note. No text of the agent enters the note.
pub fn answer_diagram(answer: &Value) -> Result<Diagram, String> {
    match answer.get("diagram") {
        None => Err("the diagram agent gave no diagram".into()),
        Some(Value::Null) => Err("the diagram agent found no flow to show".into()),
        Some(value) => parse_diagram(value).map_err(dropped),
    }
}

fn dropped(why: &str) -> String {
    format!("the diagram agent's drawing was dropped: {why}")
}

/// Reviewer text as Mermaid may hold it. A leading `wrap:` or `nowrap:` is a
/// command to Mermaid, so its colon goes too.
fn drawn(text: &str) -> String {
    let mut shown: String = clean(text)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " ._,()/:-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let from = usize::from(shown.starts_with(':'));
    let lower = shown.to_ascii_lowercase();
    for word in ["wrap:", "nowrap:"] {
        if lower[from..].starts_with(word) {
            let colon = from + word.len() - 1;
            shown.replace_range(colon..=colon, "_");
        }
    }
    shown
}

/// The Mermaid source, without a code fence. All syntax is written here and
/// participant ids are generated.
pub fn mermaid(diagram: &Diagram) -> String {
    let id = |name: &str| {
        let at = diagram.participants.iter().position(|p| p == name);
        at.map(|i| format!("P{}", i + 1))
    };
    let mut out = String::from("sequenceDiagram\n");
    for (i, name) in diagram.participants.iter().enumerate() {
        out.push_str(&format!("  participant P{} as {}\n", i + 1, drawn(name)));
    }
    for message in &diagram.messages {
        let (Some(from), Some(to)) = (id(&message.from), id(&message.to)) else {
            continue;
        };
        out.push_str(&format!("  {from}->>{to}: {}\n", drawn(&message.text)));
    }
    out
}

impl Part {
    pub fn to_value(&self) -> Value {
        json!({
            "worktree": self.worktree,
            "did": self.summary.did,
            "points": self.summary.points,
        })
    }
}

impl DiagramEntry {
    pub fn to_value(&self) -> Value {
        let diagram = match &self.drawing {
            Ok(diagram) => diagram,
            Err(note) => return json!({"worktree": self.worktree, "note": note}),
        };
        let messages: Vec<Value> = diagram
            .messages
            .iter()
            .map(|m| json!({"from": m.from, "to": m.to, "text": m.text}))
            .collect();
        let mut entry = json!({
            "worktree": self.worktree,
            "participants": diagram.participants,
            "messages": messages,
        });
        if let Some(commit) = &self.commit {
            entry["commit"] = json!(commit);
        }
        entry
    }
}

fn worktree(item: &Value) -> Option<String> {
    item.get("worktree")?.as_str().map(str::to_string)
}

pub fn read_parts(result: &Value) -> Vec<Part> {
    let items = result.get("parts").and_then(Value::as_array);
    items
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(Part {
                worktree: worktree(item)?,
                summary: parse_summary(item)?,
            })
        })
        .collect()
}

/// `None` when the run was not asked for a diagram.
pub fn read_diagrams(result: &Value) -> Option<Vec<DiagramEntry>> {
    let items = result.get("diagrams")?.as_array();
    Some(items.into_iter().flatten().filter_map(read_entry).collect())
}

fn read_entry(item: &Value) -> Option<DiagramEntry> {
    let commit = item
        .get("commit")
        .and_then(Value::as_str)
        .filter(|c| matches!(c.len(), 40 | 64))
        .filter(|c| c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .map(str::to_string);
    let drawing = match item.get("note").and_then(Value::as_str) {
        Some(note) => Err(cut(&clean(note), ENTRY)),
        None => parse_diagram(item).map_err(dropped),
    };
    Some(DiagramEntry {
        worktree: worktree(item)?,
        commit,
        drawing,
    })
}

/// Reviewer text as Markdown prose that opens no block or HTML, and no link or
/// image written as Markdown. A bare URL still links itself.
fn prose(text: &str) -> String {
    let line = clean(text);
    let mut shown = String::with_capacity(line.len());
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = digits > 0 && line[digits..].starts_with(['.', ')']);
    for (at, c) in line.char_indices() {
        let opens = at == 0 && "-+=".contains(c);
        if opens || (numbered && at == digits) || "\\`*_[]!#~|&<>".contains(c) {
            shown.push('\\');
        }
        shown.push(c);
    }
    shown
}

fn part_lines(part: &Part, headed: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if headed {
        lines.push(format!("### {}", prose(&part.worktree)));
    }
    lines.push(prose(&part.summary.did));
    let points = part.summary.points.iter();
    lines.extend(points.map(|p| format!("- {}", prose(p))));
    lines.push(String::new());
    lines
}

fn entry_lines(entry: &DiagramEntry, headed: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if headed {
        lines.push(format!("### Flow in {}", prose(&entry.worktree)));
    }
    match &entry.drawing {
        Ok(diagram) => lines.extend([
            "```mermaid".into(),
            mermaid(diagram).trim_end().to_string(),
            "```".into(),
        ]),
        Err(note) => lines.push(format!("No diagram: {}.", prose(note))),
    }
    lines.push(String::new());
    lines
}

/// The report's opening section, or nothing when there is nothing to say.
/// A run over `several_worktrees` names the worktree even when only one of
/// them said anything.
pub fn report_section(
    parts: &[Part],
    unrelated: Option<&[String]>,
    diagrams: Option<&[DiagramEntry]>,
    several_worktrees: bool,
) -> Vec<String> {
    let unrelated = unrelated.unwrap_or_default();
    let diagrams = diagrams.unwrap_or_default();
    if parts.is_empty() && unrelated.is_empty() && diagrams.is_empty() {
        return Vec::new();
    }
    let mut lines = vec!["## What this change does".into(), String::new()];
    for part in parts {
        lines.extend(part_lines(part, several_worktrees || parts.len() > 1));
    }
    if !unrelated.is_empty() {
        let carried: Vec<String> = unrelated.iter().map(|u| prose(u)).collect();
        lines.push(format!("Also carries: {}", carried.join("; ")));
        lines.push(String::new());
    }
    let headed = several_worktrees || parts.len() > 1 || diagrams.len() > 1;
    for entry in diagrams {
        lines.extend(entry_lines(entry, headed));
    }
    lines
}
