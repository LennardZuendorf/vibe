//! A local stand-in for the model API: it asks codex to run each command in
//! turn (`js:` marks a code-mode script, `call:<name> <arguments>` any other call), then answers with no findings. Every request body is kept.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

pub struct Mock {
    pub port: u16,
    pub requests: Arc<Mutex<Vec<Value>>>,
    pub commands: Arc<Mutex<Vec<String>>>,
}

fn reply(commands: &[String], request: &Value) -> String {
    let done = request["input"].as_array().map_or(0, |items| {
        items
            .iter()
            .filter(|i| {
                i["type"]
                    .as_str()
                    .is_some_and(|t| t.ends_with("call_output"))
            })
            .count()
    });
    let next = commands.get(done);
    let call = next
        .and_then(|c| c.strip_prefix("call:"))
        .and_then(|c| c.split_once(' '));
    if let Some((name, arguments)) = call {
        return events(&json!({
            "type": "function_call", "id": format!("f{done}"),
            "call_id": format!("c{done}"), "name": name,
            "arguments": arguments, "status": "completed",
        }));
    }
    let item = match (next.and_then(|c| c.strip_prefix("js:")), next) {
        (Some(script), _) => json!({
            "type": "custom_tool_call", "id": format!("f{done}"),
            "call_id": format!("c{done}"), "name": "exec",
            "input": script, "status": "completed",
        }),
        (None, Some(cmd)) => json!({
            "type": "function_call", "id": format!("f{done}"),
            "call_id": format!("c{done}"), "name": "exec_command",
            "arguments": json!({"cmd": cmd}).to_string(), "status": "completed",
        }),
        (None, None) => json!({
            "type": "message", "id": "m", "role": "assistant", "status": "completed",
            "content": [{"type": "output_text", "text": "{\"findings\":[]}", "annotations": []}],
        }),
    };
    events(&item)
}

/// The event stream of a response holding one item.
fn events(item: &Value) -> String {
    let usage = json!({"input_tokens": 1, "output_tokens": 1, "total_tokens": 2});
    [
        json!({"type": "response.created", "response": {"id": "r"}}),
        json!({"type": "response.output_item.done", "output_index": 0, "item": item}),
        json!({"type": "response.completed", "response": {
            "id": "r", "status": "completed", "output": [item], "usage": usage,
        }}),
    ]
    .iter()
    .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap_or("")))
    .collect()
}

pub fn start() -> Mock {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let commands = Arc::new(Mutex::new(Vec::new()));
    let (seen, script) = (Arc::clone(&requests), Arc::clone(&commands));
    // Ends with the test process.
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (seen, script) = (Arc::clone(&seen), Arc::clone(&script));
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream);
                let (mut first, mut length) = (String::new(), 0usize);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    if first.is_empty() {
                        first = line.clone();
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut body = vec![0; length];
                if reader.read_exact(&mut body).is_err() {
                    return;
                }
                let (kind, text) = if first.starts_with("POST") {
                    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    let text = reply(&script.lock().unwrap(), &request);
                    seen.lock().unwrap().push(request);
                    ("text/event-stream", text)
                } else {
                    ("application/json", "{\"data\":[]}".to_string())
                };
                let _ = write!(
                    reader.into_inner(),
                    "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{text}",
                    text.len()
                );
            });
        }
    });
    Mock {
        port,
        requests,
        commands,
    }
}
