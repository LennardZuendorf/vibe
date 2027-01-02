#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Skills, orders and code agree about review: the copies an agent reads cannot drift.
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The lines under `heading`, up to the next heading of the same level.
fn section(text: &str, heading: &str) -> String {
    let body = text.lines().skip_while(|l| *l != heading).skip(1);
    let body: Vec<_> = body.take_while(|l| !l.starts_with("## ")).collect();
    assert!(!body.is_empty(), "no `{heading}` section");
    body.join("\n")
}

/// The skills that send an agent to a review.
const REVIEWING: [&str; 3] = ["tasks/SKILL.md", "quick/SKILL.md", "review/SKILL.md"];

#[test]
fn the_fallback_is_one_sentence_and_narrow() {
    const FALLBACK: &str = "Fallback only when vibe review says the host cannot enforce a capability, or no host is named: review with code-reviewer (opus), write the receipt without run:, with `verdict:` and `independent: false` in its frontmatter, and state independent: false at the gate. Any other failure is not a verdict.";
    const HOST: &str =
        "A request for `--host` alone is not \"no host is named\": pass the host you run on.";
    for rel in REVIEWING {
        let text = read(rel);
        let fallback = if rel == "tasks/SKILL.md" {
            FALLBACK.replace("code-reviewer (opus)", "code-reviewer (strong)")
        } else {
            FALLBACK.to_owned()
        };
        // One line of its own in each skill, so the copies cannot drift.
        assert_eq!(text.lines().filter(|l| *l == fallback).count(), 1, "{rel}");
        assert!(flat(&text).contains(HOST), "{rel}: `--host` is no fallback");
    }
    for (rel, state, model) in [
        ("tasks/SKILL.md", "feature.verify", "strong"),
        ("quick/SKILL.md", "quick.verify", "opus"),
    ] {
        let open = format!("<!-- vibe:orders:{state} -->");
        let text = read(rel);
        let orders = text.lines().skip_while(|l| *l != open).nth(1).unwrap();
        assert!(
            orders.contains(&format!(
                "vibe flow review --record (--host if asked; cannot enforce: code-reviewer ({model}))"
            )),
            "{state}: {orders}"
        );
    }
    // The fallback reviewer is held to the rules as they were, not as the change left them.
    assert!(flat(&read("tasks/SKILL.md")).contains(
        "Give that reviewer the requirement and the rules its `## Context` cites, as committed at the branch point."
    ));
}

#[test]
fn no_skill_counts_an_open_verdict_as_done() {
    let mut examined = 0;
    for dir in [
        "vibe", "flow", "strategy", "quick", "spec", "review", "tasks", "config", "debug", "memory",
    ] {
        for paragraph in read(&format!("{dir}/SKILL.md")).split("\n\n") {
            if !paragraph.starts_with("Done means") {
                continue;
            }
            examined += 1;
            for open in ["gaps_found", "human_needed"] {
                assert!(!paragraph.contains(open), "{dir}: done counts {open}");
            }
        }
    }
    assert!(examined >= 1, "no `Done means` paragraph examined");
    assert!(flat(&read("quick/SKILL.md")).contains("unless the fallback applies"));
}

#[test]
fn the_review_skill_lists_every_flag_and_exit_code() {
    let source = read("crates/vibe-flow/src/cmd/review.rs");
    let usage = source
        .lines()
        .find(|l| l.starts_with("const USAGE"))
        .expect("USAGE");
    let flags: BTreeSet<String> = usage
        .split("--")
        .skip(1)
        .map(|rest| {
            let name = rest
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '-');
            format!("--{}", name.collect::<String>())
        })
        .collect();
    assert!(flags.len() >= 8, "only {flags:?} examined");
    let running = section(&read("review/SKILL.md"), "## Running it");
    for flag in &flags {
        assert!(running.contains(flag.as_str()), "review skill omits {flag}");
    }
    for code in 0..4 {
        assert!(running.contains(&format!("| {code} |")), "no exit {code}");
    }
    // `start` and `fetch` exit 0 whatever the verdict, so the table is not theirs.
    assert!(flat(&running).contains("`start` and `fetch` exit 0 on success"));
}

/// The repo paths with an extension that `text` cites under one of the `tops` directories.
fn cited<'a>(text: &'a str, tops: &BTreeSet<String>) -> BTreeSet<&'a str> {
    let part = |c: char| c.is_ascii_alphanumeric() || "_./-".contains(c);
    text.split(|c| !part(c))
        .filter_map(|token| {
            let (top, _) = token.split_once('/')?;
            if !tops.contains(top) {
                return None;
            }
            // The path ends at its last extension, not at a sentence's full stop.
            let (dot, _) = token
                .rmatch_indices('.')
                .find(|(i, _)| token[i + 1..].starts_with(|c: char| c.is_ascii_lowercase()))?;
            let extension = token[dot + 1..]
                .chars()
                .take_while(char::is_ascii_lowercase)
                .count();
            Some(&token[..dot + 1 + extension])
        })
        .collect()
}

#[test]
fn review_sources_cite_only_paths_git_tracks() {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo())
        .args(["ls-files", "-z"])
        .output()
        .unwrap();
    assert!(out.status.success(), "git ls-files failed");
    let files = String::from_utf8(out.stdout).unwrap();
    let tracked: BTreeSet<&str> = files.split_terminator('\0').collect();
    let tops: BTreeSet<String> = tracked
        .iter()
        .filter(|f| !f.starts_with('.'))
        .filter_map(|f| f.split_once('/').map(|(top, _)| top.to_string()))
        .collect();
    let canary = "//! mirrors `flow/reference/host-surfaces.json`.\n";
    assert_eq!(
        cited(canary, &tops),
        BTreeSet::from(["flow/reference/host-surfaces.json"])
    );
    assert!(!tracked.contains("flow/reference/host-surfaces.json"));

    let mut citing = 0;
    for file in tracked
        .iter()
        .filter(|f| f.starts_with("crates/vibe-flow/src/review/") && f.ends_with(".rs"))
    {
        let text = read(file);
        let paths = cited(&text, &tops);
        citing += usize::from(!paths.is_empty());
        for path in paths {
            assert!(tracked.contains(path), "{file} cites `{path}`");
        }
    }
    assert!(citing >= 2, "only {citing} review sources cite a repo path");
}
