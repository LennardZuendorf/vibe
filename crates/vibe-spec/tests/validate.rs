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

#[test]
fn pre_merge_requires_git_and_rejects_partial_or_hook_modes() {
    // spec-quality-cli Task 2
    let p = common::layered_tree("validate-pre-merge-no-git");
    for extra in [
        vec!["--spec-only"],
        vec!["--file", "docs/spec/product.md"],
        vec!["--changed"],
        vec!["--format", "hook"],
        vec!["--event", "Stop"],
    ] {
        let out = common::spec(&p, &[vec!["validate", "--pre-merge"], extra].concat(), &[]);
        assert_eq!(out.code, 2, "{}", out.stderr);
    }
    let out = common::spec(&p, &["validate", "--pre-merge", "--json"], &[]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["v"], 1);
    assert_eq!(value["profile"], "pre-merge");
    assert_eq!(value["outcome"], "incomplete");
    assert_eq!(value["diagnostics"][0]["code"], "git_evidence_unavailable");
}

#[test]
fn pre_merge_keeps_drift_warning_severity_and_escalates_leftovers() {
    let p = common::layered_tree("validate-pre-merge-drift");
    let date = "2026-01-01T00:00:00Z";
    common::git(&p, date, &["init", "-b", "main"]);
    common::git(&p, date, &["add", "."]);
    common::git(&p, date, &["commit", "-m", "seed"]);
    write(&p, "docs/spec/features/example/plan.md", "NOT STARTED\n");
    write(&p, "docs/spec/questions/tension-example.md", "# Open\n");
    write(&p, "docs/superpowers/plans/example.md", "# Plan\n");
    write(&p, "README.md", "8 passed\n");
    let out = common::spec(
        &p,
        &["validate", "--pre-merge", "--strict", "--format", "json"],
        &[],
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["outcome"], "failed");
    assert_eq!(value["validate"]["strict"], true);
    for (id, severity) in [
        ("unstarted_unit", "warning"),
        ("dead_path", "warning"),
        ("test_count", "error"),
        ("tension", "error"),
        ("artifact", "error"),
    ] {
        assert!(
            value["drift"]["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["id"] == id && finding["severity"] == severity),
            "{value}"
        );
    }
    let text = common::spec(&p, &["validate", "--pre-merge"], &[]);
    assert_eq!(text.code, 1);
    assert!(text.text().contains("Validate\n"));
    assert!(text.text().contains("Check-drift\n"));
    assert!(text.text().ends_with("pre-merge: failed\n"));
}

#[test]
fn clean_pre_merge_passes_without_invoking_external_lint() {
    let p = common::layered_tree("validate-pre-merge-pass");
    let date = "2026-01-01T00:00:00Z";
    common::git(&p, date, &["init", "-b", "main"]);
    common::git(&p, date, &["add", "."]);
    common::git(&p, date, &["commit", "-m", "seed"]);
    let out = common::spec(
        &p,
        &["validate", "--pre-merge", "--json"],
        &[("VIBE_DESIGN_LINT", "1")],
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.code, 0, "{value}");
    assert_eq!(value["outcome"], "passed");
    assert_eq!(value["validate"]["errors"], 0);
    assert_eq!(value["drift"]["errors"], 0);
    assert_eq!(
        value["validate"]["diagnostics"][0]["code"],
        "external_lint_disabled"
    );
    let head = common::git_out(&p, &["rev-parse", "HEAD"]);
    common::git(&p, date, &["switch", "--detach", &head]);
    let detached = common::spec(&p, &["validate", "--pre-merge", "--json"], &[]);
    assert_eq!(detached.code, 0, "{}", detached.text());
}

#[test]
fn pre_merge_refuses_when_checkout_evidence_changes_during_the_checks() {
    use std::os::unix::fs::PermissionsExt;
    let p = common::layered_tree("validate-pre-merge-changing-checkout");
    let date = "2026-01-01T00:00:00Z";
    common::git(&p, date, &["init", "-b", "main"]);
    common::git(&p, date, &["add", "."]);
    common::git(&p, date, &["commit", "-m", "seed"]);
    write(&p, "README.md", "# Before\n");
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    let shim = project("validate-pre-merge-git-shim");
    write(
        &shim,
        "git",
        "#!/bin/sh\ncase \"$*\" in\n  *' ls-files -z') printf '# After\\n' > \"$TEST_README\" ;;\nesac\nexec \"$TEST_GIT\" \"$@\"\n",
    );
    let shim_git = shim.join("git");
    std::fs::set_permissions(shim_git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(shim.to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let readme = p.join("README.md");
    let out = common::spec(
        &p,
        &["validate", "--pre-merge", "--json"],
        &[
            ("PATH", path.to_str().unwrap()),
            ("TEST_README", readme.to_str().unwrap()),
            ("TEST_GIT", git.to_str().unwrap()),
        ],
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.code, 1, "{value}");
    assert_eq!(value["outcome"], "incomplete");
    assert_eq!(value["diagnostics"][0]["code"], "candidate_changed");
    assert_eq!(std::fs::read_to_string(readme).unwrap(), "# After\n");
}
