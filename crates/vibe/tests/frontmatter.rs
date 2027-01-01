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

    // Four trees (claude, codex, droid, omp) with ten skills each, seven agents, two commands.
    assert_eq!((skills, agents, commands), (40, 7, 2));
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

/// The ten shipped skills: source directory and skill name.
const SKILLS: [(&str, &str); 10] = [
    ("vibe", "vibe"),
    ("flow", "flow"),
    ("strategy", "strategy"),
    ("quick", "quick"),
    ("spec", "spec"),
    ("review", "review"),
    ("tasks", "task"),
    ("config", "config"),
    ("debug", "debug"),
    ("memory", "memory"),
];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fields of one source file, and its frontmatter text.
fn source(rel: &str) -> (Fields, String) {
    let text = fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let (front, _) = split(&text).unwrap_or_else(|| panic!("{rel}: no frontmatter"));
    (parse(front).unwrap(), front.to_string())
}

fn field<'a>(fields: &'a Fields, key: &str) -> &'a str {
    fields
        .get(key)
        .and_then(Option::as_deref)
        .unwrap_or_default()
}

#[test]
fn skill_descriptions_fit_what_a_host_shows_the_model() {
    for (dir, name) in SKILLS {
        let (fields, front) = source(&format!("{dir}/SKILL.md"));
        assert_eq!(field(&fields, "name"), name, "{dir}: name");
        let description = field(&fields, "description").trim();
        let chars = description.chars().count();
        assert!(
            chars > 0 && chars <= 500,
            "{dir}: description is {chars} chars"
        );
        assert!(!description.contains(['<', '>']), "{dir}: angle bracket");
        // The model picks a skill by this text, so it leads with when to use it.
        assert!(description.starts_with("Use "), "{dir}: not trigger-first");
        // A quoted one-liner is cut at its first inner quote by naive readers.
        assert!(
            front.lines().any(|l| matches!(
                l,
                "description: >-" | "description: |-" | "description: >" | "description: |"
            )),
            "{dir}: description is not a block scalar"
        );
    }
}

#[test]
fn skill_requirements_match_the_tooling_manifest() {
    let mut checked = 0;
    for (dir, _) in SKILLS {
        let (fields, _) = source(&format!("{dir}/SKILL.md"));
        let line = field(&fields, "compatibility");
        let (required, optional) = line
            .strip_prefix("Required: ")
            .and_then(|l| l.split_once(". Optional: "))
            .unwrap_or_else(|| panic!("{dir}: unreadable compatibility `{line}`"));
        let optional = optional.split_once('.').map_or(optional, |(list, _)| list);
        for (list, needed) in [(required, true), (optional, false)] {
            for tool in list.split(", ").filter(|t| *t != "none") {
                // `vibe` is the CLI itself, so the manifest does not list it.
                if tool == "vibe" {
                    assert!(needed, "{dir}: vibe cannot be optional");
                    continue;
                }
                let item = vibe::tooling::ITEMS
                    .iter()
                    .find(|i| i.id == tool)
                    .unwrap_or_else(|| panic!("{dir}: `{tool}` is not in the manifest"));
                assert_eq!(item.required, needed, "{dir}: `{tool}` required flag");
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "only {checked} requirements examined");
}

#[test]
fn spec_agents_declare_name_tools_and_model() {
    for name in [
        "spec-consolidator",
        "spec-promoter",
        "spec-scout",
        "spec-validator",
    ] {
        let (fields, _) = source(&format!("spec/agents/{name}.md"));
        assert!(
            ["haiku", "sonnet"].contains(&field(&fields, "model")),
            "{name}: model"
        );
        assert_eq!(field(&fields, "name"), name);
        for key in ["description", "tools", "model"] {
            assert!(!field(&fields, key).is_empty(), "{name}: no `{key}`");
        }
        let link = repo().join(format!(".claude/agents/{name}.md"));
        assert!(link.is_file(), "{name}: not wired into .claude/agents");
    }
}

#[test]
fn the_consolidator_never_drops_rules() {
    let text = fs::read_to_string(repo().join("spec/agents/spec-consolidator.md")).unwrap();
    assert!(
        text.lines()
            .any(|l| l.contains("Never drop a requirement or a decision."))
    );
}

#[test]
fn the_consolidator_applies_only_quoted_proposals() {
    let text = fs::read_to_string(repo().join("spec/agents/spec-consolidator.md")).unwrap();
    assert!(text.contains("`apply: all` means every proposal quoted in your task"));
    assert!(text.lines().count() <= 40);
}

#[test]
fn the_consolidator_keeps_what_git_cannot_restore() {
    let text = fs::read_to_string(repo().join("spec/agents/spec-consolidator.md")).unwrap();
    assert!(text.contains("Once, before your first edit"));
    assert!(text.contains("status --porcelain --ignored -- <its file name>"));
    assert!(text.contains(
        "A failed git command, also outside a repository, or a missing file is `BLOCKED`"
    ));
}

#[test]
fn task_agents_declare_name_tools_and_model() {
    // The builder and the debugger name no model: the dispatch takes it from the repository's instructions.
    for (name, dir, model, tools) in [
        (
            "builder",
            "flow",
            None,
            "Read, Write, Edit, Bash, Glob, Grep, Skill",
        ),
        (
            "debugger",
            "debug",
            None,
            "Read, Write, Edit, Bash, Glob, Grep, Skill",
        ),
        (
            "plan-reviewer",
            "tasks",
            Some("opus"),
            "Read, Glob, Grep, Bash",
        ),
    ] {
        let rel = format!("{dir}/agents/{name}.md");
        let (fields, _) = source(&rel);
        assert_eq!(field(&fields, "name"), name);
        assert!(
            !field(&fields, "description").is_empty(),
            "{name}: no description"
        );
        assert_eq!(
            fields.get("model").and_then(Option::as_deref),
            model,
            "{name}: model"
        );
        assert_eq!(field(&fields, "tools"), tools, "{name}: tools");
        let lines = fs::read_to_string(repo().join(&rel))
            .unwrap()
            .lines()
            .count();
        assert!(lines <= 40, "{name}: {lines} lines");
        let link = repo().join(format!(".claude/agents/{name}.md"));
        assert!(link.is_file(), "{name}: not wired into .claude/agents");
    }
}

/// Relative link targets of a document, outside code fences.
fn links(text: &str) -> Vec<&str> {
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for piece in line.split("](").skip(1) {
            let Some((target, _)) = piece.split_once(')') else {
                continue;
            };
            let remote = target.contains(':') || target.contains(char::is_whitespace);
            if !target.is_empty() && !remote {
                out.push(target);
            }
        }
    }
    out
}

/// The anchor a heading gets.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => c.to_lowercase().next(),
            _ => None,
        })
        .collect()
}

/// Why `target`, written in `from`, does not resolve.
fn broken(from: &Path, target: &str) -> Option<String> {
    let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
    let file = if path.is_empty() {
        from.to_path_buf()
    } else {
        from.parent()?.join(path)
    };
    if !file.exists() {
        return Some(format!("{}: {target}: no such file", from.display()));
    }
    if anchor.is_empty() {
        return None;
    }
    let text = fs::read_to_string(&file).unwrap();
    let found = text
        .lines()
        .filter(|l| l.starts_with('#'))
        .any(|l| slug(l.trim_start_matches('#')) == anchor);
    (!found).then(|| format!("{}: {target}: no such heading", from.display()))
}

/// Links must work where the file is written and where an agent loads it from.
#[test]
fn skill_links_resolve_in_the_source_and_the_skills_layout() {
    let mut bad = Vec::new();
    let mut checked = 0;
    for (dir, name) in SKILLS {
        let mut files = Vec::new();
        let root = repo().join(dir);
        markdown(&root, &root, &mut files);
        for (rel, _) in files {
            // Templates link to files that exist only after they are filled in.
            if rel.contains("templates/") || rel.starts_with("tests/") {
                continue;
            }
            for from in [
                root.join(&rel),
                repo().join(".agents/skills").join(name).join(&rel),
            ] {
                let text = fs::read_to_string(&from).unwrap();
                for target in links(&text) {
                    checked += 1;
                    bad.extend(broken(&from, target));
                }
            }
        }
    }
    assert!(checked >= 40, "only {checked} links examined");
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn the_link_check_reports_a_missing_file_and_heading() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(broken(&here, "Cargo.toml").is_none());
    assert!(broken(&here, "gone.md").is_some());
    let readme = repo().join("README.md");
    assert!(broken(&readme, "#no-such-heading").is_some());
    assert_eq!(links("[a](b.md) ```\n[c](https://x.y/z)"), ["b.md"]);
    assert_eq!(slug(" Orders (D12)"), "orders-d12");
}
