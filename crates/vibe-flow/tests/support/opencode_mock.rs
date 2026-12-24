//! A local stand-in for an OpenAI-compatible chat API: it asks opencode to make
//! each scripted tool call in turn (`!error` answers with a stream error), then
//! answers with no findings. Every request and its headers are kept.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

pub struct Mock {
    pub port: u16,
    /// `(headers, body)` of every POST.
    pub requests: Arc<Mutex<Vec<(String, Value)>>>,
    /// `(tool, arguments)`.
    pub calls: Arc<Mutex<Vec<(String, Value)>>>,
}

fn reply(calls: &[(String, Value)], request: &Value) -> String {
    let done = request["messages"]
        .as_array()
        .map_or(0, |m| m.iter().filter(|m| m["role"] == "tool").count());
    // The title request offers no tools.
    let next = request["tools"].as_array().and_then(|_| calls.get(done));
    let chunk = |delta: Value, finish: Option<&str>| {
        json!({
            "id": format!("c{done}"), "object": "chat.completion.chunk", "created": 0,
            "model": "mock-model",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
        })
    };
    let chunks = match next {
        Some((name, _)) if name == "!error" => {
            vec![json!({"error": {"message": "mock-boom", "type": "invalid_request_error"}})]
        }
        Some((name, arguments)) => vec![
            chunk(
                json!({"role": "assistant", "tool_calls": [{
                    "index": 0, "id": format!("call{done}"), "type": "function",
                    "function": {"name": name, "arguments": arguments.to_string()},
                }]}),
                None,
            ),
            chunk(json!({}), Some("tool_calls")),
        ],
        None => vec![
            chunk(
                json!({"role": "assistant", "content": "{\"findings\":[]}"}),
                None,
            ),
            chunk(json!({}), Some("stop")),
        ],
    };
    let mut text: String = chunks.iter().map(|c| format!("data: {c}\n\n")).collect();
    text.push_str("data: [DONE]\n\n");
    text
}

pub fn start() -> Mock {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (seen, script) = (Arc::clone(&requests), Arc::clone(&calls));
    // Ends with the test process.
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (seen, script) = (Arc::clone(&seen), Arc::clone(&script));
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream);
                let (mut head, mut length) = (String::new(), 0usize);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    if line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0; length];
                if reader.read_exact(&mut body).is_err() {
                    return;
                }
                let (kind, text) = if head.starts_with("POST") {
                    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    let text = reply(&script.lock().unwrap(), &request);
                    seen.lock().unwrap().push((head, request));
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
        calls,
    }
}
