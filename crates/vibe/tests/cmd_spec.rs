#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Embedded spec dispatch (spec-projects-mcp/1).
mod common;
use common::Home;

#[cfg(unix)]
#[test]
fn spec_projects_mcp_1_embedded_without_peer() {
    let home = Home::new("spec-embedded");
    let fake = home.write_exec(
        "fake-spec",
        "#!/bin/sh\nprintf called > \"$HOME/peer-called\"\nexit 7\n",
    );
    let out = home.vibe(
        &["spec", "--help"],
        &[("VIBE_SPEC_BIN", fake.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().contains("Usage: vibe-spec"), "{}", out.text());
    assert!(
        out.stderr.contains("VIBE_SPEC_BIN is deprecated"),
        "{}",
        out.stderr
    );
    assert!(!home.dir.join("peer-called").exists());
}

#[test]
fn spec_embedded_ignores_path_peer() {
    let home = Home::new("spec-no-peer");
    #[cfg(unix)]
    home.write_exec(
        "bin/vibe-spec",
        "#!/bin/sh\nprintf called > \"$HOME/peer-called\"\nexit 7\n",
    );
    let out = home.vibe(&["spec", "root"], &[]);
    assert_eq!(out.code, 3, "{}", out.stderr);
    assert!(out.stderr.contains("no spec root"), "{}", out.stderr);
    assert!(!home.path("peer-called").exists());
}

#[test]
fn embedded_spec_retains_the_raw_double_dash_tail() {
    // spec-projects-mcp/1: outer clap must not consume legacy spec arguments.
    let home = Home::new("spec-raw-tail");
    home.write("docs/spec/lessons.md", "# Lessons\n");
    let out = home.vibe(&["spec", "lessons-for", "--"], &[]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stderr, "Unknown option: --\n");
}

#[test]
fn spec_quality_task_1_legacy_commands_match_the_multicall_alias() {
    let home = Home::new("spec-quality-alias");
    let alias = home.path(&format!("vibe-spec{}", std::env::consts::EXE_SUFFIX));
    common::copy_exec(std::path::Path::new(env!("CARGO_BIN_EXE_vibe")), &alias);
    home.write("chosen spec/product.md", "# Product\n");
    home.write("chosen spec/lessons.md", "# Lessons\n");
    let selected = ["--root", "chosen spec"];
    let path = home.path("bin");
    let store = home.path("store");
    let env = [
        ("VIBE_SPEC_ROOT", "missing root"),
        ("VIBE_STORE", store.to_str().unwrap()),
        ("PATH", path.to_str().unwrap()),
    ];

    for (tail, code) in [
        (&["validate", "--help"][..], 0),
        (&["validate", "--format", "hook", "--json"][..], 1),
        (&["validate", "--changed", "--file", "product.md"][..], 2),
        (&["check-drift"][..], 0),
        (&["check-drift", "--pre-merge", "--json"][..], 0),
        (&["tidy", "--json"][..], 0),
        (&["lessons-for", "--"][..], 2),
        (&["--checkout", ".", "hook", "validate"][..], 1),
    ] {
        let args: Vec<_> = selected.into_iter().chain(tail.iter().copied()).collect();
        let mut command = std::process::Command::new(&alias);
        command
            .args(&args)
            .current_dir(&home.dir)
            .env_clear()
            .env("HOME", &home.dir)
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .envs(env);
        let want = common::output(&mut command).unwrap();
        let unified: Vec<_> = std::iter::once("spec").chain(args).collect();
        let got = home.vibe(&unified, &env);
        assert_eq!(got.code, code, "{tail:?}: {}", got.stderr);
        assert_eq!(want.status.code(), Some(code), "{tail:?}");
        assert_eq!(got.stdout, want.stdout, "{tail:?}");
        assert_eq!(got.stderr.as_bytes(), want.stderr, "{tail:?}");
        if tail.contains(&"--json") {
            let json: serde_json::Value = serde_json::from_slice(&got.stdout).unwrap();
            assert_eq!(json["v"], 1, "{tail:?}");
        }
    }
}

#[test]
fn spec_quality_task_3_preview_formats_only_explicit_paths() {
    let home = Home::new("spec-quality-format");
    let path = "docs/spec/product.md";
    let original = "---\r\ntype: hub\r\n---\r\n# Product\r\nBody";
    home.write(path, original);
    let preview = home.vibe(&["spec", "format", "--dry-run", "--json", "--", path], &[]);
    assert_eq!(preview.code, 0, "{}", preview.stderr);
    let report: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert_eq!(report["paths"][0]["status"], "changed");
    assert_eq!(std::fs::read_to_string(home.path(path)).unwrap(), original);
    let blocked = home.vibe(&["spec", "format", "--", path], &[]);
    assert_eq!(blocked.code, 1, "{}", blocked.stderr);
    assert_eq!(std::fs::read_to_string(home.path(path)).unwrap(), original);
}

#[test]
fn spec_quality_task_3_formats_without_changing_the_index_or_mode() {
    use std::{fs, process::Command};
    let home = Home::new("spec-quality-format-write");
    let a = "docs/spec/tech/a.md";
    let b = "docs/spec/tech/b.md";
    let front = "---\r\ntype: tech\r\nunknown: retained # keep\r\n---\r\n";
    let prose = "# Title\r\n- item  \r\n  continuation\r\n\r\n| A | B |\r\n| - | - |\r\n\r\n```\r\n# code  \r\n```\r\n\r\nEnd";
    let before = format!("{front} \t\r\n\r\n{prose}");
    let after = format!("{front}\r\n{prose}\r\n");
    home.write(a, "# Staged\n");
    for args in [&["init", "-q"][..], &["add", "--", a]] {
        assert!(
            Command::new("git")
                .current_dir(&home.dir)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    home.write(a, &before);
    home.write(b, "# Unrelated dirty\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(home.path(a), fs::Permissions::from_mode(0o640)).unwrap();
    }
    let index = fs::read(home.path(".git/index")).unwrap();
    let out = home.vibe(
        &["spec", "format", "--", a, "docs/spec/tech/missing.md"],
        &[],
    );
    assert_eq!(out.code, 1, "{}{}", out.stderr, out.text());
    assert_eq!(fs::read_to_string(home.path(a)).unwrap(), before);
    let out = home.vibe(&["spec", "format", "--", a], &[]);
    assert_eq!(out.code, 0, "{}{}", out.stderr, out.text());
    assert_eq!(fs::read_to_string(home.path(a)).unwrap(), after);
    assert_eq!(
        fs::read_to_string(home.path(b)).unwrap(),
        "# Unrelated dirty\n"
    );
    assert_eq!(fs::read(home.path(".git/index")).unwrap(), index);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(home.path(a)).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
    let out = home.vibe(&["spec", "format", "--", a], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().starts_with("unchanged"));
}

#[test]
fn spec_quality_task_3_fix_applies_only_the_destination_then_validates() {
    use common::git::{commit_all, git, init_repo};
    use std::fs;
    let home = Home::new("spec-quality-fix-write");
    init_repo(&home.dir);
    let setup = home.vibe(&["spec", "init"], &[]);
    assert_eq!(setup.code, 0, "{}", setup.stderr);
    let root = "docs/spec/tech.md";
    let guide = "docs/spec/tech/guide.md";
    let old = "docs/spec/tech/old.md";
    let new = "docs/spec/tech/new.md";
    let front = "---\ntype: tech\napplies: src/app.rs\nupdated: 2027-01-01\n---\n\n";
    let hub = fs::read_to_string(home.path(root)).unwrap();
    home.write(root, &format!("{hub}\n[Guide](tech/guide.md)\n"));
    home.write(
        guide,
        &format!("{front}# Guide\n\nKeep [the `exact` label](old.md#the-anchor \"title\") here.\n"),
    );
    home.write(old, &format!("{front}# The anchor\n"));
    commit_all(&home.dir, "base");
    git(&home.dir, &["mv", old, new]);
    let index = fs::read(home.path(".git/index")).unwrap();
    let applied = home.vibe(&["spec", "fix", "--json", "--", guide], &[]);
    assert_eq!(applied.code, 0, "{}{}", applied.stderr, applied.text());
    let report: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(report["paths"][0]["status"], "changed", "{report}");
    assert_eq!(report["validation"]["errors"], 0, "{report}");
    assert_eq!(
        fs::read_to_string(home.path(guide)).unwrap(),
        format!("{front}# Guide\n\nKeep [the `exact` label](new.md#the-anchor \"title\") here.\n")
    );
    assert_eq!(fs::read(home.path(".git/index")).unwrap(), index);
}

#[test]
fn spec_quality_task_3_format_obeys_project_policy_as_root() {
    let home = Home::new("spec-quality-format-policy");
    let path = "docs/spec/tech/one.md";
    home.write(path, "# Note");
    home.write(
        ".agents/flow/state-machine.json",
        include_str!("../../../flow/state-machine.json"),
    );
    home.write(".agents/flow/content/policy.json", r#"{"version":1,"rules":[{"id":"actor","match":"docs/spec/tech/*","arms":[{"states":"*","actor":"root","verdict":"block","reason":"root holds this note"},{"states":"*","verdict":"allow","reason":""}]}]}"#);
    let out = home.vibe(&["spec", "format", "--", path], &[]);
    assert_eq!(out.code, 1, "{}{}", out.stderr, out.text());
    assert!(
        out.text().contains("root holds this note"),
        "{}",
        out.text()
    );
    assert_eq!(std::fs::read(home.path(path)).unwrap(), b"# Note");
}

#[cfg(unix)]
#[test]
fn spec_quality_task_3_refuses_a_selected_symlink_and_outside_file() {
    let home = Home::new("spec-quality-format-escape");
    home.write("docs/spec/product.md", "# Product\n");
    home.write("outside.md", "# Outside");
    let outside = home.path("outside.md");
    let link = home.path("docs/spec/linked.md");
    let out = home.vibe(&["spec", "format", "--", "outside.md"], &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("outside the spec root"));
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let out = home.vibe(&["spec", "format", "--", "docs/spec/linked.md"], &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("symlink"));
    assert_eq!(std::fs::read(outside).unwrap(), b"# Outside");
}

#[test]
fn task5_agent_fix_requires_a_current_completed_spec_review() {
    let home = Home::new("agent-fix-missing-review");
    home.write("docs/spec/tech/guide.md", "# Guide");
    let out = home.vibe(
        &[
            "spec",
            "fix",
            "--agent",
            "--base",
            "main",
            "--review",
            "missing",
            "--proposal-out",
            "../plan.json",
            "--json",
            "--",
            "docs/spec/tech/guide.md",
        ],
        &[],
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["status"], "refused");
    assert_eq!(
        std::fs::read(home.path("docs/spec/tech/guide.md")).unwrap(),
        b"# Guide"
    );
}

#[test]
fn task5_apply_demands_an_explicit_approval() {
    let home = Home::new("agent-fix-no-approval");
    let out = home.vibe(&["spec", "fix", "--apply-plan", "plan.json"], &[]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(out.stderr.contains("--approve"), "{}", out.stderr);
}
