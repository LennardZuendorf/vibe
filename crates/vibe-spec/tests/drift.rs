#![cfg(unix)]
// vibe-spec: literal-file
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe-spec check-drift` (F18): the superpowers artifact gate, JSON and unreadable files.
//! The three streams are transcripts in `tests/behaviour/spec.txt`.
mod common;

use common::{assert_spec_json, project, spec, write};

#[test]
fn a_symlinked_root_is_scanned() {
    let p = project("dr-link");
    write(&p, "real/c.md", "8 passed\n");
    write(&p, "real/plan.md", "x\n");
    std::os::unix::fs::symlink(p.join("real"), p.join(".spec")).unwrap();
    let got = spec(&p, &["check-drift"], &[]);
    assert_eq!(got.code, 1, "{}", got.stderr);
    assert!(
        got.stderr
            .contains("check-drift: ERROR: hand-written test count in .spec/c.md:1:8 passed"),
        "{}",
        got.stderr
    );
}

const NEXT: &str = " — promote its facts, then run vibe-spec promote <feature> --done";

#[test]
fn superpowers_artifacts_warn_and_fail_pre_merge() {
    let p = project("dr-sp");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, "docs/superpowers/plans/2026-01-01-auth.md", "x\n");
    write(
        &p,
        "docs/superpowers/specs/deep/2026-01-01-auth-design.md",
        "x\n",
    );
    write(&p, "docs/superpowers/.DS_Store", "x");
    let plain = spec(&p, &["check-drift"], &[]);
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert_eq!(plain.text(), "check-drift: OK — 0 errors, 2 warning(s).\n");
    assert_eq!(
        plain.stderr,
        format!(
            "check-drift: WARN: superpowers artifact remains: docs/superpowers/plans/2026-01-01-auth.md{NEXT}\n\
             check-drift: WARN: superpowers artifact remains: docs/superpowers/specs/deep/2026-01-01-auth-design.md{NEXT}\n"
        )
    );
    let gate = spec(&p, &["check-drift", "--pre-merge"], &[]);
    assert_eq!(gate.code, 1);
    assert!(gate.text().is_empty());
    assert_eq!(
        gate.stderr,
        format!(
            "check-drift: ERROR: superpowers artifact remains: docs/superpowers/plans/2026-01-01-auth.md{NEXT}\n\
             check-drift: ERROR: superpowers artifact remains: docs/superpowers/specs/deep/2026-01-01-auth-design.md{NEXT}\n\
             check-drift: FAIL — 2 error(s), 0 warning(s).\n"
        )
    );
}

#[test]
fn json_validates_and_exits_like_text() {
    let p = project("dr-json");
    write(&p, ".spec/plan.md", "8 passed\n");
    write(&p, ".spec/features/auth/plan.md", "NOT STARTED\n");
    let out = spec(&p, &["check-drift", "--json"], &[]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.is_empty(), "{}", out.stderr);
    assert_spec_json("check-drift", &out.text());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (v["errors"].as_u64(), v["warnings"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(v["pre_merge"], false);
    assert_eq!(v["features"], serde_json::json!([]));
    let f = v["findings"].as_array().unwrap();
    assert_eq!(f.len(), 2);
    assert_eq!(f[0]["severity"], "warning");
    assert_eq!(f[0]["file"], ".spec/features/auth/plan.md");
    assert_eq!(f[1]["severity"], "error");
    assert_eq!(f[1]["file"], ".spec/plan.md");
    let none = project("dr-json-none");
    let miss = spec(&none, &["check-drift", "--json"], &[]);
    assert_eq!((miss.code, miss.stdout.is_empty()), (3, true));
}

#[test]
fn json_pre_merge_reports_artifacts_with_file() {
    let p = project("dr-json-sp");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, "docs/superpowers/plans/2026-01-01-auth.md", "x\n");
    let out = spec(&p, &["check-drift", "--json", "--pre-merge"], &[]);
    assert_eq!(out.code, 1);
    assert_spec_json("check-drift", &out.text());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["pre_merge"], true);
    let f = v["findings"].as_array().unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0]["severity"], "error");
    assert_eq!(f[0]["file"], "docs/superpowers/plans/2026-01-01-auth.md");
}

#[test]
fn unreadable_artifact_dir_fails_closed() {
    use std::os::unix::fs::PermissionsExt;
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = project("dr-locked");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, "docs/superpowers/locked/secret.md", "x\n");
    let locked = p.join("docs").join("superpowers").join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let plain = spec(&p, &["check-drift"], &[]);
    let gate = spec(&p, &["check-drift", "--pre-merge"], &[]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert!(
        plain
            .stderr
            .contains("check-drift: WARN: cannot read docs/superpowers: "),
        "{}",
        plain.stderr
    );
    assert_eq!(gate.code, 1, "{}", gate.stderr);
    assert!(
        gate.stderr
            .contains("check-drift: ERROR: cannot read docs/superpowers: "),
        "{}",
        gate.stderr
    );
}

fn locked_run(rel: &str, dir: bool, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = project(name);
    write(&p, ".spec/plan.md", "x\n");
    if dir {
        write(&p, &format!("{rel}/inner.md"), "x\n");
    } else {
        write(&p, rel, "x\n");
    }
    let locked = p.join(rel);
    let set = |mode: u32| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode));
    set(0o000).unwrap();
    let text = spec(&p, &["check-drift"], &[]);
    let json = spec(&p, &["check-drift", "--json"], &[]);
    set(if dir { 0o755 } else { 0o644 }).unwrap();
    assert_eq!(text.code, 1, "{}", text.stderr);
    assert!(
        text.stderr.contains("check-drift: ERROR: cannot read "),
        "{}",
        text.stderr
    );
    assert_eq!(json.code, 1, "{}", json.stderr);
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert!(
        v["findings"].as_array().unwrap().iter().any(|f| {
            f["severity"] == "error" && f["message"].as_str().unwrap().starts_with("cannot read ")
        }),
        "{v}"
    );
}

#[test]
fn unreadable_root_plan_fails_closed() {
    locked_run(".spec/plan.md", false, "dr-locked-plan");
}

#[test]
fn unreadable_dir_in_the_count_walk_fails_closed() {
    locked_run(".spec/locked", true, "dr-locked-walk");
}

#[test]
fn unreadable_feature_plan_fails_closed() {
    use std::os::unix::fs::PermissionsExt;
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = project("dr-locked-fplan");
    write(&p, ".spec/plan.md", "| auth | IN PROGRESS |\n");
    write(&p, ".spec/features/auth/plan.md", "x\n");
    let f = p.join(".spec/features/auth/plan.md");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = spec(&p, &["check-drift"], &[]);
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(out.stderr.contains("cannot read "), "{}", out.stderr);
}

#[test]
fn symlinked_artifacts_are_findings() {
    let p = project("dr-link");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, "keep/real.md", "x\n");
    std::fs::create_dir_all(p.join("docs/superpowers/plans")).unwrap();
    std::os::unix::fs::symlink(
        p.join("keep/real.md"),
        p.join("docs/superpowers/plans/2026-01-01-auth.md"),
    )
    .unwrap();
    std::os::unix::fs::symlink(p.join("keep"), p.join("docs/superpowers/specs")).unwrap();
    let plain = spec(&p, &["check-drift"], &[]);
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert!(
        plain.stderr.contains(
            "check-drift: WARN: superpowers artifact is a symlink: docs/superpowers/plans/2026-01-01-auth.md\n"
        ),
        "{}",
        plain.stderr
    );
    assert!(
        plain.stderr.contains(
            "check-drift: WARN: superpowers artifact is a symlink: docs/superpowers/specs\n"
        ),
        "{}",
        plain.stderr
    );
    let gate = spec(&p, &["check-drift", "--pre-merge", "--json"], &[]);
    assert_eq!(gate.code, 1, "{}", gate.stderr);
    let v: serde_json::Value = serde_json::from_slice(&gate.stdout).unwrap();
    let f = v["findings"].as_array().unwrap();
    assert_eq!(f.len(), 2, "{v}");
    assert!(f.iter().all(|f| f["severity"] == "error"));
    assert_eq!(f[0]["file"], "docs/superpowers/plans/2026-01-01-auth.md");
}

#[test]
fn an_entry_that_cannot_be_inspected_in_the_count_walk_fails_closed() {
    use std::os::unix::fs::PermissionsExt;
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = project("dr-noexec");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".spec/locked/inner.md", "x\n");
    let locked = p.join(".spec/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = spec(&p, &["check-drift"], &[]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("check-drift: ERROR: cannot read .spec/locked/inner.md: "),
        "{}",
        out.stderr
    );
}

const TENSION_MSG: &str = "spec tension note remains: .spec/questions/tension-auth.md — resolve it in strategy, or move it to the PR description or an issue, then delete it";

#[test]
fn spec_context_4_tension_note_warns_without_pre_merge() {
    let p = project("dr-tension-warn");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".spec/questions/tension-auth.md", "x\n");
    let got = spec(&p, &["check-drift"], &[]);
    assert_eq!(got.code, 0, "{}", got.stderr);
    assert!(
        got.stderr
            .contains(&format!("check-drift: WARN: {TENSION_MSG}")),
        "{}",
        got.stderr
    );
}

#[test]
fn spec_context_4_tension_note_fails_pre_merge() {
    let p = project("dr-tension-gate");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".spec/questions/tension-auth.md", "x\n");
    let got = spec(&p, &["check-drift", "--pre-merge"], &[]);
    assert_eq!(got.code, 1, "{}", got.stderr);
    assert!(
        got.stderr
            .contains(&format!("check-drift: ERROR: {TENSION_MSG}")),
        "{}",
        got.stderr
    );
}

#[test]
fn spec_context_4_unrelated_question_notes_are_not_tension() {
    let p = project("dr-tension-none");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".spec/questions/resolved-questions.md", "x\n");
    let got = spec(&p, &["check-drift", "--pre-merge"], &[]);
    assert_eq!(got.code, 0, "{}", got.stderr);
    assert!(!got.stderr.contains("tension"), "{}", got.stderr);
}

fn drift_json(p: &std::path::Path) -> (i32, serde_json::Value) {
    let out = spec(p, &["check-drift", "--json"], &[]);
    assert_spec_json("check-drift", &out.text());
    (out.code, serde_json::from_slice(&out.stdout).unwrap())
}

#[test]
fn a_feature_without_a_plan_row_is_not_drift() {
    let p = common::layered_tree("dr-no-row");
    write(
        &p,
        "docs/spec/features/demo/product.md",
        "---\ntype: feature-product\nupdated: 2026-01-15\n---\n\n# P\n",
    );
    let out = spec(&p, &["check-drift"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("row"), "{}", out.stderr);
    let (_, v) = drift_json(&p);
    assert_eq!(v["features"], serde_json::json!([]));
    let (_, v) = common::validate_json(&p, &["--strict"], &[]);
    assert!(
        v["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["check"] != "SF28"),
        "{v}"
    );
}

#[test]
fn a_config_that_names_sf28_still_loads() {
    let p = project("dr-sf28-config");
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".vibe/spec.json", r#"{"strictness":{"SF28":"error"}}"#);
    let (_, v) = common::validate_json(&p, &[], &[]);
    let checks = v["checks"].as_array().unwrap();
    assert!(
        checks
            .iter()
            .any(|c| c["id"] == "SF28" && c["level"] == "error"),
        "{v}"
    );
}

fn dead_tree(name: &str, git: bool) -> vibe_core::testscratch::Scratch {
    let p = project(name);
    write(&p, ".spec/plan.md", "x\n");
    write(&p, ".spec/areas/gone.md", "---\ncode: src/gone\n---\n");
    write(
        &p,
        ".spec/areas/live.md",
        "---\ncode: src/a.rs\napplies:\n  - \"**/*.rs\"\n---\n",
    );
    write(&p, "src/a.rs", "\n");
    if git {
        common::git(&p, "2026-01-15T12:00:00Z", &["init", "-q"]);
        common::git(&p, "2026-01-15T12:00:00Z", &["add", "-A"]);
    }
    write(&p, "src/gone/untracked.rs", "\n");
    p
}

const DEAD: &str = "dead path in .spec/areas/gone.md: code 'src/gone' matches no tracked file";

#[test]
fn dead_entries_warn_and_never_fail() {
    let p = dead_tree("dr-dead", true);
    for args in [&["check-drift"][..], &["check-drift", "--pre-merge"][..]] {
        let out = spec(&p, args, &[]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(out.stderr, format!("check-drift: WARN: {DEAD}\n"));
        assert_eq!(out.text(), "check-drift: OK — 0 errors, 1 warning(s).\n");
    }
}

#[test]
fn without_git_the_check_says_skipped() {
    let p = dead_tree("dr-dead-nogit", false);
    let out = spec(&p, &["check-drift"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.stderr,
        "check-drift: note: dead path check skipped — tracked files are not available\n"
    );
    let (_, v) = drift_json(&p);
    assert_eq!(v["warnings"], 0, "{v}");
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["diagnostics"][0]["code"], "dead_paths_skipped");

    let bare = project("dr-nogit-bare");
    write(&bare, ".spec/plan.md", "x\n");
    let out = spec(&bare, &["check-drift"], &[]);
    assert_eq!(out.stderr, "");
    let (_, v) = drift_json(&bare);
    assert!(v.get("diagnostics").is_none(), "{v}");
}
