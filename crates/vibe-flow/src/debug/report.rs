//! `vibe debug report`: what the runs showed. Events are data that a program
//! wrote: they are printed as data, never as they came.

use std::collections::BTreeMap;
use std::fs;

use serde_json::Value;

use crate::debug::run;
use crate::debug::session::Session;
use crate::hook::diagnostic_value;

/// How many events of one hypothesis are printed, the last ones.
const SHOWN: usize = 20;

/// A JSON value as one safe line: a string without its quotes.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => diagnostic_value(text),
        Value::Null => String::new(),
        other => diagnostic_value(&other.to_string()),
    }
}

/// The batches; unless `brief`, then the events per hypothesis.
pub fn report(session: &Session, brief: bool) -> Result<String, String> {
    let batches = run::batches(session)?;
    let mut out = String::new();
    for batch in &batches {
        out.push_str(&run::line(batch));
        out.push('\n');
    }
    if batches.is_empty() {
        out.push_str("no run recorded\n");
    }
    if brief {
        return Ok(out);
    }
    // One events file per run; `events.ndjson` is for a run made by hand.
    let mut files: Vec<_> = batches
        .iter()
        .filter_map(|b| b["runs"].as_array())
        .flatten()
        .filter_map(|r| r["id"].as_str())
        .map(|id| {
            let file = session.dir().join("out").join(format!("{id}.ndjson"));
            (id.to_string(), file)
        })
        .collect();
    files.push(("manual".to_string(), session.dir().join("events.ndjson")));
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut unread = 0;
    for (run, file) in files {
        // A manual attempt has no events file of its own.
        let Ok(bytes) = fs::read(&file) else {
            continue;
        };
        for line in String::from_utf8_lossy(&bytes).lines() {
            let event: Value = serde_json::from_str(line).unwrap_or_default();
            let Some(hypothesis) = event["h"].as_str() else {
                unread += 1;
                continue;
            };
            let text = format!(
                "  {run} {} {} {}",
                plain(&event["p"]),
                plain(&event["msg"]),
                plain(&event["data"])
            );
            found
                .entry(diagnostic_value(hypothesis))
                .or_default()
                .push(text.trim_end().to_string());
        }
    }
    for (hypothesis, events) in found {
        let n = events.len();
        let s = if n == 1 { "" } else { "s" };
        out.push_str(&format!("{hypothesis}: {n} event{s}"));
        if n > SHOWN {
            out.push_str(&format!(", the last {SHOWN}"));
        }
        out.push('\n');
        for event in &events[n.saturating_sub(SHOWN)..] {
            out.push_str(event);
            out.push('\n');
        }
    }
    if unread == 1 {
        out.push_str("1 line is not an event\n");
    } else if unread > 1 {
        out.push_str(&format!("{unread} lines are not events\n"));
    }
    Ok(out)
}
