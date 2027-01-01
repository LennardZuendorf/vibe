#![cfg(unix)]
// vibe-spec: literal-file
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe-spec validate` what depends on the environment, the arguments or a place
//! outside the project. The reports are transcripts in `tests/behaviour/spec.txt`.
mod common;

use common::{project, write};

const ENTRY: &str = "---\ntype: entrypoint\nscope: product\nchildren:\n  - product-ux.md\nupdated: 2026-01-15\n---\n\n# P\n";

#[test]
fn no_root_exits_1_and_names_init() {
    let p = project("val-none");
    let out = common::spec(&p, &["validate"], &[]);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.text(),
        "Validating .spec/...\n\n\x1b[31m  ERROR: No spec root found. Run setup first: vibe-spec init\x1b[0m\n"
    );
}

#[test]
fn unknown_arguments_are_a_usage_error() {
    let p = project("val-args");
    write(&p, ".spec/product.md", ENTRY);
    assert_eq!(common::spec(&p, &["validate", "--bogus"], &[]).code, 2);
    assert_eq!(common::spec(&p, &["validate", "extra"], &[]).code, 2);
    assert_ne!(common::spec(&p, &["validate", "--strict"], &[]).code, 2);
}

#[test]
fn milestone_warnings_print_but_do_not_count() {
    let p = project("val-subshell");
    write(
        &p,
        ".spec/plan.md",
        "---\ntype: entrypoint\nchildren:\nupdated: 2026-01-15\n---\n\n## M1\n\n### auth/1 — leaked\n",
    );
    let out = common::spec(&p, &["validate"], &[]);
    assert!(
        out.text().contains("milestone section embeds unit heading"),
        "{}",
        out.text()
    );
    assert!(
        out.text().ends_with("Errors:   0\nWarnings: 0\n"),
        "{}",
        out.text()
    );
}

#[test]
fn claude_md_links_to_an_outside_root_are_checked_as_is() {
    let p = project("val-claude-abs");
    let outside = project("val-claude-abs-root");
    let root = outside.join(".spec");
    write(&outside, ".spec/product.md", ENTRY);
    let link = format!("{}/product.md", root.display());
    write(&p, "CLAUDE.md", &format!("# C\n\n[spec]({link})\n"));
    let out = common::spec(&p, &["--root", root.to_str().unwrap(), "validate"], &[]);
    assert!(
        !out.text().contains("CLAUDE.md: broken link"),
        "{}",
        out.text()
    );
}

#[test]
fn the_design_lint_runs_only_when_asked() {
    use std::os::unix::fs::PermissionsExt;
    let p = project("val-lint");
    common::legacy(&p);
    write(&p, ".spec/product.md", ENTRY);
    write(
        &p,
        ".spec/design.md",
        "---\ntype: entrypoint\nchildren:\nupdated: 2026-01-15\n---\n",
    );
    for (name, body) in [
        ("node", "#!/bin/sh\nexit 0\n"),
        (
            "npx",
            "#!/bin/sh\necho \"lint: $4 has issues\" >&2\necho 'second\\tline'\nexit 1\n",
        ),
        ("curl", "#!/bin/sh\nexit 0\n"),
    ] {
        write(&p, &format!("fakebin/{name}"), body);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(p.join("fakebin").join(name), mode).unwrap();
    }
    let path = format!(
        "{}:{}",
        p.join("fakebin").display(),
        std::env::var("PATH").unwrap()
    );
    let off = common::spec(&p, &["validate"], &[("PATH", &path)]);
    assert!(!off.text().contains("lint"), "{}", off.text());
    let on = common::spec(
        &p,
        &["validate"],
        &[("PATH", &path), ("VIBE_DESIGN_LINT", "1")],
    );
    let report = "\n--- design.md ---\n\
        \x1b[33m  WARN:  design.md: design.md lint reported issues (advisory)\x1b[0m\n\
        \x1b[33m  WARN:  design.md:   lint: .spec/design.md has issues\x1b[0m\n\
        \x1b[33m  WARN:  design.md:   second\tline\x1b[0m\n";
    assert!(on.text().contains(report), "{}", on.text());
    assert!(on.text().ends_with("Errors:   1\nWarnings: 3\n"));
}

/// SF15's limit is read the way bash arithmetic reads a number; one it cannot read is no limit.
#[test]
fn sf15_reads_its_limit_from_the_environment() {
    let p = project("val-sf15");
    common::legacy(&p);
    assert_eq!(ENTRY.lines().count(), 9);
    write(&p, ".spec/product.md", ENTRY);
    write(&p, ".spec/plan.md", "");
    let (product, plan) = (("product", 9), ("plan", 0));
    for (limit, over) in [
        ("010", vec![product]),
        ("0x10", vec![]),
        ("+7", vec![product]),
        (" 5 ", vec![product]),
        ("-5", vec![product, plan]),
        ("09", vec![]),
        ("1x", vec![]),
    ] {
        let out = common::spec(&p, &["validate"], &[("SPEC_ROOT_MAX_LINES", limit)]);
        let got: Vec<String> = out
            .text()
            .lines()
            .filter_map(|line| line.split_once("SF15: ")?.1.split_once(';'))
            .map(|(said, _)| said.to_string())
            .collect();
        let want: Vec<String> = over
            .iter()
            .map(|(doc, lines)| format!(".spec/{doc}.md is {lines} lines (>{limit})"))
            .collect();
        assert_eq!(got, want, "SPEC_ROOT_MAX_LINES={limit:?}");
        assert!(out.text().ends_with(&format!("Warnings: {}\n", over.len())));
    }
}

/// The findings and exit code of a flat tree with these files.
fn lessons(name: &str, files: &[(&str, &str)]) -> (i32, Vec<(String, String, String)>) {
    let p = project(name);
    write(&p, ".spec/product.md", ENTRY);
    write(&p, ".spec/product-ux.md", "# U\n");
    for (rel, text) in files {
        write(&p, rel, text);
    }
    let (code, v) = common::validate_json(&p, &[], &[]);
    let found = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["message"].as_str().unwrap().contains("lesson"))
        .map(|f| {
            let text = |key: &str| f[key].as_str().unwrap_or_default().to_owned();
            (text("check"), text("severity"), text("message"))
        })
        .collect();
    (code, found)
}

fn has(found: &[(String, String, String)], check: &str, severity: &str, needle: &str) -> bool {
    found
        .iter()
        .any(|(c, s, m)| c == check && s == severity && m.contains(needle))
}

#[test]
fn nine_topic_files_fail() {
    let paths: Vec<String> = (1..=9).map(|n| format!(".spec/lessons/t{n}.md")).collect();
    let files: Vec<(&str, &str)> = paths.iter().map(|p| (p.as_str(), "")).collect();
    let (_, eight) = lessons("val-eight", &files[..8]);
    assert!(eight.iter().all(|(c, _, _)| c != "SF37"), "{eight:#?}");
    let (code, nine) = lessons("val-nine", &files);
    assert_eq!(code, 1);
    assert!(has(&nine, "SF37", "error", "9 topic files"), "{nine:#?}");
}

#[test]
fn a_folder_in_lessons_fails() {
    let (code, found) = lessons("val-folder", &[(".spec/lessons/sub/x.md", "")]);
    assert_eq!(code, 1);
    assert!(has(&found, "SF38", "error", "lessons/sub"), "{found:#?}");
}

#[test]
fn a_lesson_without_a_rule_warns() {
    let (_, found) = lessons(
        "val-norule",
        &[
            (".spec/lessons.md", "### Root one\n**Tags:** a\n"),
            (".spec/lessons/rust.md", "### Topic one\n**Rule:**\n"),
        ],
    );
    let root = "lesson 'Root one' in lessons.md has no **Rule:** line";
    let topic = "lesson 'Topic one' in lessons/rust.md has no **Rule:** line";
    assert!(has(&found, "SF16", "warning", root), "{found:#?}");
    assert!(has(&found, "SF16", "warning", topic), "{found:#?}");
}

#[test]
fn a_lesson_without_tags_is_clean() {
    let (_, found) = lessons(
        "val-notags",
        &[(".spec/lessons.md", "### A\n**Rule:** x\n")],
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn an_unknown_field_warns() {
    let (_, found) = lessons(
        "val-unknown",
        &[(
            ".spec/lessons/rust.md",
            "### A\n**Rule:** x\n**Colour:** red\n",
        )],
    );
    let needle = "lesson 'A' in lessons/rust.md has an unknown field **Colour:**";
    assert!(has(&found, "SF39", "warning", needle), "{found:#?}");
}
