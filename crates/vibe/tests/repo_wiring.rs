#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! This repository's own `.claude/`: it wires what the shipped plugin wires, and neither a
//! missing nor an older `vibe` on PATH ever stops the work.
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::Home;
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `(event, matcher, command)` of every hook of a settings or plugin file.
fn hooks(text: &str) -> Vec<(String, Value, String)> {
    let doc: Value = serde_json::from_str(text).unwrap();
    let mut out = Vec::new();
    for (event, groups) in doc["hooks"].as_object().unwrap() {
        for group in groups.as_array().unwrap() {
            for hook in group["hooks"].as_array().unwrap() {
                let command = hook["command"].as_str().unwrap().to_string();
                out.push((event.clone(), group["matcher"].clone(), command));
            }
        }
    }
    out
}

fn settings() -> Vec<(String, Value, String)> {
    hooks(&fs::read_to_string(repo().join(".claude/settings.json")).unwrap())
}

/// Runs a hook command the way Claude Code does, with `bin` before the system's own PATH.
fn sh(command: &str, bin: &Path, home: &Home, stdin: &str) -> (i32, String, String) {
    let mut child = Command::new("/bin/sh")
        .args(["-c", command])
        .current_dir(&home.dir)
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    common::write_stdin(child.stdin.take(), stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// A directory holding a `vibe` that is this shell script.
fn stub(home: &Home, name: &str, body: &str) -> PathBuf {
    let bin = home.path(name);
    fs::create_dir_all(&bin).unwrap();
    let file = bin.join("vibe");
    fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[test]
fn the_same_events_are_wired_as_in_the_plugin() {
    let template = include_str!("../payload/claude-format/hooks/hooks.json.tmpl")
        .replace("\\\"{{vibe}}\\\"", "vibe")
        .replace("{{host}}", "claude")
        .replace("{{pre_matcher}}", "Edit|Write|MultiEdit|NotebookEdit|Bash")
        .replace("{{post_matcher}}", "Edit|Write|MultiEdit|Agent|Task");
    let mut shipped = hooks(&template);
    let mut ours = settings();
    shipped.sort_by(|a, b| a.0.cmp(&b.0));
    ours.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!((shipped.len(), ours.len()), (5, 5));
    for (shipped, ours) in shipped.iter().zip(&ours) {
        assert_eq!((&shipped.0, &shipped.1), (&ours.0, &ours.1));
        assert!(
            ours.2.contains(&shipped.2),
            "{} is not in {}",
            shipped.2,
            ours.2
        );
    }
}

#[test]
fn a_missing_or_older_vibe_never_blocks() {
    let home = Home::new("wiring-old");
    let none = home.path("empty");
    let old = stub(
        &home,
        "old",
        "echo \"error: unrecognized subcommand 'hook'\" >&2; exit 2",
    );
    let crash = stub(&home, "crash", "exit 101");
    for (event, _, command) in settings() {
        assert_eq!(
            sh(&command, &none, &home, "{}"),
            (0, String::new(), String::new()),
            "{event} without vibe"
        );
        for bin in [&old, &crash] {
            let (code, out, _) = sh(&command, bin, &home, "{}");
            assert_eq!(
                (code, out.as_str()),
                (0, ""),
                "{event} with {}",
                bin.display()
            );
        }
    }
}

#[test]
fn a_real_block_still_blocks_and_context_still_arrives() {
    let home = Home::new("wiring-live");
    let bin = Path::new(env!("CARGO_BIN_EXE_vibe")).parent().unwrap();
    let repo = home.path("repo");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join(".vibe/run/flow")).unwrap();
    fs::write(
        repo.join(".vibe/run/flow/state.json"),
        r#"{"flow":"feature","phase":"verify","feature":"demo"}"#,
    )
    .unwrap();
    let run = |event: &str, extra: Value| {
        let mut payload = json!({"hook_event_name": event, "cwd": repo, "session_id": "s"});
        for (key, value) in extra.as_object().unwrap() {
            payload[key] = value.clone();
        }
        let command = settings().into_iter().find(|h| h.0 == event).unwrap().2;
        sh(&command, bin, &home, &payload.to_string())
    };
    let cursor = repo.join(".vibe/run/flow/state.json");
    let write = |path: &Path| json!({"tool_name": "Write", "tool_input": {"file_path": path, "content": "x"}});
    let (code, out, err) = run("PreToolUse", write(&cursor));
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("BLOCKED"), "{err}");
    let (code, _, err) = run("PreToolUse", write(&repo.join("notes.txt")));
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = run("Stop", json!({}));
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("vibe flow state set"), "{err}");
    let (code, out, _) = run("UserPromptSubmit", json!({"prompt": "go"}));
    assert_eq!(code, 0);
    assert!(out.contains("feature.verify"), "{out}");
}

#[test]
fn a_clone_offers_the_shipped_skills_and_command() {
    let build = include_str!("../build.rs");
    let names = |key: &str| -> Vec<String> {
        build
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix(key)?
                    .split('"')
                    .next()
                    .map(str::to_string)
            })
            .collect()
    };
    let (dirs, sources) = (names("dir: \""), names("source: \""));
    assert_eq!((dirs.len(), sources.len()), (10, 10));
    for root in [".claude/skills", ".agents/skills"] {
        let there: BTreeSet<String> = fs::read_dir(repo().join(root))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(there, dirs.iter().cloned().collect(), "{root}");
        for (dir, source) in dirs.iter().zip(&sources) {
            let link = repo().join(root).join(dir);
            assert_eq!(
                fs::read(link.join("SKILL.md")).unwrap(),
                fs::read(repo().join(source).join("SKILL.md")).unwrap(),
                "{root}/{dir}"
            );
        }
    }
    assert_eq!(
        fs::read(repo().join(".claude/commands/flow.md")).unwrap(),
        include_bytes!("../payload/claude-format/commands/flow.md")
    );
}

/// With the user-level plugin on, these hooks stand down: one notice, one gate run.
#[test]
fn the_repo_hooks_stand_down_when_the_user_plugin_is_enabled() {
    let home = Home::new("wiring-plugin");
    let bin = stub(&home, "bin", "echo ran");
    let run = |command: &str| sh(command, &bin, &home, "{}");
    for (settings_text, expected) in [
        (r#"{"enabledPlugins":{"vibe@vibe": true}}"#, ""),
        (r#"{"enabledPlugins":{"vibe@vibe":false}}"#, "ran\n"),
        (r#"{"enabledPlugins":{"other@vibe":true}}"#, "ran\n"),
    ] {
        fs::create_dir_all(home.path(".claude")).unwrap();
        fs::write(home.path(".claude/settings.json"), settings_text).unwrap();
        for (event, _, command) in settings() {
            let (code, out, err) = run(&command);
            assert_eq!(
                (code, out.as_str()),
                (0, expected),
                "{event} with {settings_text}: {err}"
            );
        }
    }
}
