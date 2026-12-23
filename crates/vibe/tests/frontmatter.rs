#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Every shipped skill, agent and command has frontmatter a real YAML parser accepts.
mod common;
use common::Home;
use saphyr_parser::{Event, Parser, ScanError};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use vibe::paths::Paths;
use vibe::payload::materialize;
use vibe_core::dirs::Env;

/// A top-level value: a scalar's text, or `None` for a sequence or a mapping.
type Fields = BTreeMap<String, Option<String>>;

fn parse(yaml: &str) -> Result<Fields, String> {
    let events = Parser::new_from_str(yaml)
        .map(|item| item.map(|(event, _)| event))
        .collect::<Result<Vec<_>, ScanError>>()
        .map_err(|e| e.to_string())?;
    let mut events = events
        .into_iter()
        .skip_while(|e| matches!(e, Event::StreamStart | Event::DocumentStart(_)));
    if !matches!(events.next(), Some(Event::MappingStart(..))) {
        return Err("frontmatter is not a mapping".into());
    }
    let (mut fields, mut key, mut depth) = (Fields::new(), None::<String>, 0u32);
    for event in events {
        let value = match event {
            Event::Scalar(text, ..) if depth == 0 => Some(text.into_owned()),
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                depth += 1;
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd if depth > 0 => {
                depth -= 1;
                if depth > 0 {
                    continue;
                }
                None
            }
            Event::MappingEnd => break,
            _ => continue,
        };
        match key.take() {
            None => key = Some(value.ok_or("a key is not a scalar")?),
            Some(k) => {
                if fields.insert(k.clone(), value).is_some() {
                    return Err(format!("duplicate key `{k}`"));
                }
            }
        }
    }
    Ok(fields)
}

/// The frontmatter and the body of a markdown file.
fn split(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix("---\n")?.split_once("\n---\n")
}

fn markdown(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            markdown(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            let rel = path.strip_prefix(root).unwrap();
            out.push((rel.to_string_lossy().replace('\\', "/"), path));
        }
    }
}

#[test]
fn shipped_frontmatter_is_valid_yaml() {
    let home = Home::new("frontmatter");
    let vars = [("HOME".to_string(), home.dir.to_string_lossy().into_owned())];
    let paths = Paths::from_env(&Env::new(vars, false)).unwrap();
    let dir = materialize(&paths, Path::new("/opt/vibe/bin/vibe"), "0.0.0").unwrap();
    let mut files = Vec::new();
    markdown(&dir, &dir, &mut files);
    files.sort();

    let mut bad = Vec::new();
    let (mut skills, mut agents, mut commands) = (0, 0, 0);
    let mut docs = BTreeMap::new();
    for (rel, path) in &files {
        let parts: Vec<&str> = rel.split('/').collect();
        let kind = match parts.as_slice() {
            [_, "skills", _, "SKILL.md"] => &mut skills,
            [_, "agents", _] => &mut agents,
            [_, "commands", _] => &mut commands,
            _ => continue,
        };
        *kind += 1;
        let text = fs::read_to_string(path).unwrap();
        let Some((front, body)) = split(&text) else {
            bad.push(format!("{rel}: no frontmatter block"));
            continue;
        };
        let fields = match parse(front) {
            Ok(fields) => fields,
            Err(e) => {
                bad.push(format!("{rel}: {e}"));
                continue;
            }
        };
        for key in ["name", "description", "compatibility", "argument-hint"] {
            let required = key == "description" || (key == "name" && parts[1] != "commands");
            match fields.get(key) {
                Some(Some(v)) if !v.is_empty() => {}
                None if !required => {}
                _ => bad.push(format!("{rel}: `{key}` is not a non-empty string")),
            }
        }
        if parts[1] == "skills" {
            // A skill with `allowed-tools` needs the user's approval before Claude can load it.
            if fields.contains_key("allowed-tools") {
                bad.push(format!("{rel}: declares `allowed-tools`"));
            }
            // And without it, an injected `!` command fails the load.
            if body.lines().any(|l| l.starts_with("!`")) {
                bad.push(format!("{rel}: injects a shell command"));
            }
        }
        docs.insert(rel.clone(), fields);
    }

    // A command and a skill of one name share `<plugin>:<name>`; the command wins the Skill
    // tool unless the model cannot invoke it.
    for (rel, fields) in &docs {
        let Some((host, name)) = rel.split_once("/commands/") else {
            continue;
        };
        let skill = format!("{host}/skills/{}/SKILL.md", name.trim_end_matches(".md"));
        let hidden = fields.get("disable-model-invocation") == Some(&Some("true".to_string()));
        if docs.contains_key(&skill) && !hidden {
            bad.push(format!("{rel}: shadows {skill}"));
        }
    }

    // Four trees (claude, codex, droid, omp) with eight skills each, two agents, two commands.
    assert_eq!((skills, agents, commands), (32, 2, 2));
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn the_lint_rejects_what_yaml_rejects() {
    assert!(parse("compatibility: Required: vibe. Optional: none.").is_err());
    assert!(parse("argument-hint: [list|status [<id>]|resume <id>]").is_err());
    let fields = parse("a: \"x: y\"\nb: [c]\nd: e").unwrap();
    assert_eq!(fields["a"].as_deref(), Some("x: y"));
    assert_eq!(fields["b"], None);
    assert_eq!(fields["d"].as_deref(), Some("e"));
}
