#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! What the docs name exists: every path in this repository's own part of `AGENTS.md`, and
//! every `vibe` command and flag in `AGENTS.md`, `docs/` and the README files.
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::Home;

/// Paths `AGENTS.md` names because they are absent, or appear only while a flow runs.
const ABSENT: [&str; 11] = [
    ".claude/state.json",
    ".vibe/run/flow/evidence/",
    ".vibe/run/flow/state.json",
    "docs/spec/features/<feature>/",
    "docs/spec/features/<feature>/product.md",
    "docs/spec/features/<feature>/tech.md",
    "feature-<feature>.md",
    "flow.json",
    "flow/evidence/",
    "questions/",
    "quick.md",
];

/// Files named by their last part alone, with the folder the text means.
const SHORT: [(&str, &str); 13] = [
    ("SKILL.md", "vibe"),
    ("areas/", "docs/spec"),
    ("concepts/", "docs/spec"),
    ("decisions/", "docs/spec"),
    ("design.md", "docs/spec"),
    ("parts/", "docs/spec"),
    ("plan.md", "docs/spec"),
    ("platform/", "docs/spec"),
    ("research.md", ""),
    ("state-machine.json", "flow"),
    ("state.example.json", "flow"),
    ("state.json", ""),
    ("tech/", "docs/spec"),
];

/// The markers of the generated rules block.
const RULES: (&str, &str) = ("<!-- vibe:rules -->", "<!-- /vibe:rules -->");

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(name: &str) -> String {
    fs::read_to_string(repo().join(name)).unwrap()
}

/// The text outside the managed blocks: those describe any repository, not this one.
fn own_text(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        if line == RULES.0 || (line.starts_with("<!-- vibe:") && line.ends_with(":start -->")) {
            inside = true;
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
        if line == RULES.1 || (line.starts_with("<!-- vibe:") && line.ends_with(":end -->")) {
            inside = false;
        }
    }
    assert!(!inside, "a managed block does not end");
    out
}

/// Inline code spans, and the lines of fenced blocks, apart.
fn code(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut spans, mut lines) = (Vec::new(), Vec::new());
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            lines.push(line.to_string());
        } else {
            spans.extend(line.split('`').skip(1).step_by(2).map(str::to_string));
        }
    }
    (spans, lines)
}

/// `a/{b,c}/d` as `a/b/d` and `a/c/d`.
fn expand(token: &str) -> Vec<String> {
    let Some((head, rest)) = token.split_once('{') else {
        return vec![token.to_string()];
    };
    let Some((options, tail)) = rest.split_once('}') else {
        return vec![token.to_string()];
    };
    options
        .split(',')
        .flat_map(|o| expand(&format!("{head}{o}{tail}")))
        .collect()
}

fn paths(text: &str) -> BTreeSet<String> {
    let (spans, lines) = code(text);
    let tree = lines
        .iter()
        .filter(|l| l.contains(" # "))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string));
    let links = text
        .split("](")
        .skip(1)
        .filter_map(|r| r.split(')').next())
        .filter(|l| !l.contains("://") && !l.starts_with('#'))
        .map(str::to_string);
    let file = |t: &str| {
        !t.contains([' ', ':'])
            && (t.contains('/')
                || [".md", ".json", ".sh", ".rs"]
                    .iter()
                    .any(|e| t.ends_with(e)))
            && !t.starts_with('/')
    };
    spans
        .into_iter()
        .chain(tree)
        .chain(links)
        .filter(|t| file(t))
        .flat_map(|t| expand(&t))
        .collect()
}

/// The part before the first placeholder or wildcard must exist.
fn missing_paths(text: &str) -> Vec<String> {
    let root = repo();
    paths(text)
        .into_iter()
        .filter(|p| !ABSENT.contains(&p.as_str()))
        .filter(|p| {
            let fixed = match p.find(['<', '*']) {
                Some(at) => &p[..p[..at].rfind('/').map_or(0, |i| i + 1)],
                None => p.as_str(),
            };
            let folder = SHORT.iter().find(|s| s.0 == p).map_or("", |s| s.1);
            if SHORT.iter().any(|s| s.0 == p && s.1.is_empty()) {
                return false;
            }
            !root.join(folder).join(fixed).exists()
        })
        .collect()
}

/// `(words, flags)` of every `vibe`, `vibe-spec` and `vibe-flow` command in the text.
fn commands(text: &str) -> BTreeSet<(Vec<String>, Vec<String>)> {
    let (spans, lines) = code(text);
    let mut out = BTreeSet::new();
    for part in spans
        .iter()
        .chain(&lines)
        .flat_map(|l| l.split(" # ").next())
        .flat_map(|l| l.split([';', '|']).flat_map(|p| p.split("&&")))
    {
        let part = part.replace("<event>", "stop");
        let mut tokens = part.split_whitespace();
        let Some(tool @ ("vibe" | "vibe-spec" | "vibe-flow")) = tokens.next() else {
            continue;
        };
        let word = |t: &str| t.starts_with(|c: char| c.is_ascii_lowercase());
        let (mut words, mut flags) = (vec![tool.to_string()], Vec::new());
        let mut leading = true;
        for t in tokens {
            if let Some(flag) = t.trim_matches(['[', ']']).strip_prefix("--") {
                let name = flag.split(['=', '|']).next().unwrap();
                // Every command has these two; `--help` does not list `--version`.
                if !["help", "version"].contains(&name) {
                    flags.push(format!("--{name}"));
                }
                leading = ["project", "branch"].contains(&name);
            } else if leading && t.starts_with("\"$") {
                // The value of `--project` or `--branch`: the command follows it.
            } else if leading && word(t) && !t.contains(['.', '/']) {
                words.push(t.to_string());
            } else {
                leading = false;
            }
        }
        if words.len() > 1 || !flags.is_empty() {
            out.insert((words, flags));
        }
    }
    out
}

fn wrong_commands(text: &str, home: &Home) -> Vec<String> {
    // `vibe review` runs its `vibe-flow` link, as an install lays it out.
    let bin = home.path("bin");
    if !bin.exists() {
        fs::create_dir_all(&bin).unwrap();
        for name in ["vibe", "vibe-flow", "vibe-spec"] {
            std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_vibe"), bin.join(name)).unwrap();
        }
    }
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut wrong = Vec::new();
    for (words, flags) in commands(text) {
        let shown = format!("{} {}", words.join(" "), flags.join(" "));
        let sub = match words[0].as_str() {
            "vibe-spec" => Some("spec"),
            "vibe-flow" => Some("flow"),
            _ => None,
        };
        let help = |words: &[String]| {
            Command::new(bin.join("vibe"))
                .args(sub)
                .args(words)
                .arg("--help")
                .current_dir(&home.dir)
                .env("HOME", &home.dir)
                .env("PATH", &path)
                .output()
                .unwrap()
        };
        let out = help(&words[1..]);
        // A parent's flag, such as `vibe spec --project`, is only in the parent's help.
        let parent = help(&words[1..words.len().min(2)]);
        let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&parent.stdout);
        if !out.status.success() {
            wrong.push(shown);
        } else if let Some(flag) = flags.iter().find(|f| !text.contains(f.as_str())) {
            wrong.push(format!("{shown}: no {flag}"));
        }
    }
    wrong
}

#[test]
fn agents_md_names_only_paths_that_exist() {
    let own = own_text(&read("AGENTS.md"));
    let found = paths(&own);
    assert!(found.len() > 40, "only {} paths read", found.len());
    for name in ABSENT.iter().copied().chain(SHORT.iter().map(|s| s.0)) {
        assert!(found.contains(name), "{name} is exempt but not named");
    }
    assert_eq!(missing_paths(&own), Vec::<String>::new());
}

#[test]
fn the_docs_name_only_commands_that_exist() {
    let home = Home::new("docs-truth");
    for (file, floor) in [
        ("AGENTS.md", 10),
        ("README.md", 5),
        ("docs/claude-code-web.md", 2),
        ("docs/cli.md", 30),
        ("docs/flow.md", 5),
        ("docs/spec-storage.md", 15),
        ("flow/README.md", 5),
        ("review/README.md", 5),
        ("spec/README.md", 5),
        ("vibe/SKILL.md", 3),
        ("vibe/reference/tools.md", 20),
        ("spec/SKILL.md", 8),
        ("flow/SKILL.md", 5),
        ("quick/SKILL.md", 4),
        ("strategy/SKILL.md", 4),
        ("review/SKILL.md", 3),
        ("tasks/SKILL.md", 4),
        ("config/SKILL.md", 5),
        ("memory/SKILL.md", 6),
    ] {
        let text = read(file);
        let n = commands(&text).len();
        assert!(n >= floor, "{file}: only {n} commands read");
        assert_eq!(wrong_commands(&text, &home), Vec::<String>::new(), "{file}");
    }
}

/// Skills name the commands one way: `vibe flow …`, `vibe spec …`.
#[test]
fn skills_use_one_spelling() {
    for dir in [
        "vibe", "flow", "strategy", "quick", "spec", "review", "tasks", "config", "debug", "memory",
    ] {
        let file = format!("{dir}/SKILL.md");
        let text = read(&file);
        let body = text.split_once("\n---\n").expect("frontmatter").1;
        let old: Vec<&str> = body
            .lines()
            .filter(|line| {
                ["vibe-flow ", "vibe-spec "].iter().any(|old| {
                    line.split(old)
                        .skip(1)
                        .any(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()))
                })
            })
            .collect();
        assert_eq!(old, Vec::<&str>::new(), "{file}");
    }
}

#[test]
fn a_false_path_or_command_is_found() {
    let home = Home::new("docs-false");
    let text = "`docs/nope.md` `crates/{vibe,nope}/` [x](docs/gone.md) `docs/spec/`\n\
                `vibe sync` `vibe-flow tui` `vibe doctor --nope` `vibe doctor`\n\
                ```bash\nvibe-flow migrate # move it\n```\n\
                ```text\nold/   # a folder\n```\n";
    assert_eq!(
        missing_paths(text),
        ["crates/nope/", "docs/gone.md", "docs/nope.md", "old/"]
    );
    assert_eq!(
        wrong_commands(text, &home),
        [
            "vibe doctor --nope: no --nope",
            "vibe sync ",
            "vibe-flow migrate ",
            "vibe-flow tui "
        ]
    );
}

#[test]
fn strategy_requires_current_independent_spec_review_after_writes() {
    let skill = read("strategy/SKILL.md");
    let orders = skill
        .split_once("<!-- vibe:orders:strategy.spec -->")
        .unwrap()
        .1
        .split_once("<!-- /vibe:orders -->")
        .unwrap()
        .0;
    for required in [
        "vibe spec review --strategy",
        "--check-run",
        "blocked",
        "passed",
    ] {
        assert!(
            orders.contains(required),
            "Strategy writer orders lack {required}"
        );
    }
    for required in [
        "including wording-only",
        "on resume",
        "after any later write",
        "human_needed",
        "older binary",
        "inline review",
        "hand-written receipt",
    ] {
        assert!(skill.contains(required), "Strategy skill lacks {required}");
    }
    assert!(read("strategy/checks.md").contains("strategy.current-spec-review"));
}
