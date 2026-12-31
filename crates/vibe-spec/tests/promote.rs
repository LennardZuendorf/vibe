#![cfg(unix)]
// vibe-spec: literal-file
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe-spec promote` (F18): merge blocks from a subdirectory and on failure,
//! requirement deltas (Task 6) and superpowers (Task 7). The streams and files of plain merge
//! blocks are transcripts in `tests/behaviour/spec.txt`.
mod common;

use std::fs;

use common::{assert_spec_json, git, layered_tree, project, spec, write};

const TECH: &str = "---\ntype: feature-tech\n---\n\n<!-- merge -->\n## Auth\n\nSessions live in signed cookies.\n<!-- /merge -->\n\n<!-- merge -->\nTokens expire after 1 hour.\n<!-- /merge -->\n";

fn tree(name: &str, tech: &str, target: &str) -> vibe_core::testscratch::Scratch {
    let p = project(name);
    write(&p, ".spec/features/auth/tech.md", tech);
    write(&p, ".spec/tech.md", target);
    p
}

#[test]
fn promote_from_a_subdirectory_uses_the_discovered_root() {
    let p = tree("pr-sub-cwd", TECH, "# Tech\n");
    fs::create_dir_all(p.join("sub")).unwrap();
    let got = spec(&p.join("sub"), &["promote", "auth"], &[]);
    assert_eq!(got.code, 0, "{}", got.stderr);
    let text = fs::read_to_string(p.join(".spec/tech.md")).unwrap();
    assert!(text.contains("Tokens expire after 1 hour."), "{text}");
}

#[cfg(unix)]
fn chmod(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn an_unreadable_target_fails_without_writing() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    for dry in [false, true] {
        let p = tree(&format!("pr-unread-target-{dry}"), TECH, "# Tech\n");
        let target = p.join(".spec/tech.md");
        chmod(&target, 0o000);
        let args: Vec<&str> = if dry {
            vec!["promote", "auth", "--dry-run"]
        } else {
            vec!["promote", "auth"]
        };
        let got = spec(&p, &args, &[]);
        chmod(&target, 0o644);
        assert_eq!(got.code, 1, "dry={dry} {}", got.stderr);
        assert!(got.stdout.is_empty(), "dry={dry}");
        assert!(
            got.stderr
                .starts_with("promote: ERROR: cannot read .spec/tech.md: "),
            "dry={dry} {}",
            got.stderr
        );
        assert_eq!(fs::read(&target).unwrap(), b"# Tech\n", "dry={dry}");
    }
}

#[test]
fn an_unreadable_feature_tech_fails() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = tree("pr-unread-tech", TECH, "# Tech\n");
    let tech = p.join(".spec/features/auth/tech.md");
    chmod(&tech, 0o000);
    let got = spec(&p, &["promote", "auth"], &[]);
    chmod(&tech, 0o644);
    assert_eq!(got.code, 1, "{}", got.stderr);
    assert!(got.stdout.is_empty());
    assert!(
        got.stderr
            .starts_with("promote: ERROR: cannot read .spec/features/auth/tech.md: "),
        "{}",
        got.stderr
    );
    assert_eq!(fs::read(p.join(".spec/tech.md")).unwrap(), b"# Tech\n");
}

const TOPIC: &str = "# auth — Product\n\n## Requirements\n\n### Requirement: Sign in (R1)\nThe system SHALL sign users in.\n\n#### Scenario: ok\n- **WHEN** valid\n- **THEN** in\n\n### Requirement: Sign out (R2)\nThe system SHALL sign users out.\n\n#### Scenario: out\n- **WHEN** asked\n- **THEN** out\n";
const DELTA: &str = "---\ntype: feature-product\nfeature: auth\nparent: ../../product-auth.md\n---\n\n# Feature: Auth — Product\n\n## MODIFIED Requirements\n\n### Requirement: Sign in (R1)\nThe system SHALL sign users in with a passkey.\n\n#### Scenario: ok\n- **WHEN** valid\n- **THEN** in\n\n## REMOVED Requirements\n\n### Requirement: Sign out (R2)\n**Reason**: sessions expire.\n\n## ADDED Requirements\n\n### Requirement: Enrol (R3)\nThe system MUST enrol passkeys.\n\n#### Scenario: enrol\n- **WHEN** added\n- **THEN** stored\n";
const AFTER: &str = "# auth — Product\n\n## Requirements\n\n### Requirement: Sign in (R1)\nThe system SHALL sign users in with a passkey.\n\n#### Scenario: ok\n- **WHEN** valid\n- **THEN** in\n\n### Requirement: Enrol (R3)\nThe system MUST enrol passkeys.\n\n#### Scenario: enrol\n- **WHEN** added\n- **THEN** stored\n";

fn delta_tree(name: &str, product: &str) -> vibe_core::testscratch::Scratch {
    let p = tree(name, TECH, "# Tech\n");
    write(&p, ".spec/product-auth.md", TOPIC);
    write(&p, ".spec/features/auth/product.md", product);
    p
}

#[test]
fn deltas_apply_after_merge_blocks() {
    let p = delta_tree("pr-delta", DELTA);
    let out = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.text(),
        "PROMOTED 2 block(s) from .spec/features/auth/tech.md → .spec/tech.md (0 already present)\n\
         APPLIED 3 requirement change(s) from .spec/features/auth/product.md → .spec/product-auth.md (0 already applied)\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        AFTER
    );
    let again = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(
        again.text(),
        "No new blocks to promote — all 2 already present in .spec/tech.md\n\
         No requirement changes to apply — all 3 already in .spec/product-auth.md\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        AFTER
    );
}

#[test]
fn delta_dry_run_writes_nothing() {
    let p = delta_tree("pr-delta-dry", DELTA);
    let out = spec(&p, &["promote", "auth", "--dry-run"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.text(),
        "--- would promote 2 block(s) to .spec/tech.md (0 already present) ---\n\
         \n## Auth\n\nSessions live in signed cookies.\n\
         \nTokens expire after 1 hour.\n\
         --- would apply 3 requirement change(s) to .spec/product-auth.md (0 already applied) ---\n\
         REMOVED Sign out (R2)\nMODIFIED Sign in (R1)\nADDED Enrol (R3)\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        TOPIC
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/tech.md")).unwrap(),
        "# Tech\n"
    );
}

#[test]
fn a_refused_delta_writes_nothing_at_all() {
    let p = delta_tree(
        "pr-delta-bad",
        &DELTA.replace(
            "Sign in (R1)\nThe system SHALL sign users in with",
            "Ghost\nThe system SHALL haunt",
        ),
    );
    let out = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(out.code, 1);
    assert!(out.text().is_empty());
    assert_eq!(
        out.stderr,
        "promote: ERROR: MODIFIED 'Ghost' is not in the target (.spec/features/auth/product.md)\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        TOPIC
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/tech.md")).unwrap(),
        "# Tech\n"
    );
}

#[test]
fn a_parent_outside_the_root_is_refused() {
    let p = delta_tree(
        "pr-delta-out",
        &DELTA.replace("../../product-auth.md", "../../../outside.md"),
    );
    let out = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "promote: ERROR: parent '../../../outside.md' leaves the spec root (.spec/features/auth/product.md)\n"
    );
}

#[test]
fn deltas_run_without_merge_blocks_and_share_a_target() {
    let p = delta_tree("pr-delta-only", DELTA);
    write(&p, ".spec/features/auth/tech.md", "no blocks\n");
    let out = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.stderr,
        "WARN: no <!-- merge --> blocks found in .spec/features/auth/tech.md\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        AFTER
    );
    let shared = delta_tree("pr-delta-shared", DELTA);
    let out = spec(
        &shared,
        &["promote", "auth", "--target", ".spec/product-auth.md"],
        &[],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    let text = fs::read_to_string(shared.join(".spec/product-auth.md")).unwrap();
    assert_eq!(
        text,
        format!(
            "{AFTER}\n## Auth\n\nSessions live in signed cookies.\n\nTokens expire after 1 hour.\n"
        )
    );
    assert_eq!(
        out.text(),
        "PROMOTED 2 block(s) from .spec/features/auth/tech.md → .spec/product-auth.md (0 already present)\n\
         APPLIED 3 requirement change(s) from .spec/features/auth/product.md → .spec/product-auth.md (0 already applied)\n"
    );
}

#[test]
fn unreadable_delta_files_fail_without_writing() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    for (file, shown) in [
        (
            ".spec/features/auth/product.md",
            ".spec/features/auth/product.md",
        ),
        (".spec/product-auth.md", ".spec/product-auth.md"),
    ] {
        for dry in [false, true] {
            let p = delta_tree(&format!("pr-delta-unread-{dry}-{}", file.len()), DELTA);
            let path = p.join(file);
            chmod(&path, 0o000);
            let args: Vec<&str> = if dry {
                vec!["promote", "auth", "--dry-run"]
            } else {
                vec!["promote", "auth"]
            };
            let got = spec(&p, &args, &[]);
            chmod(&path, 0o644);
            assert_eq!(got.code, 1, "{file} dry={dry} {}", got.stderr);
            assert!(got.stdout.is_empty(), "{file} dry={dry}");
            assert!(
                got.stderr
                    .starts_with(&format!("promote: ERROR: cannot read {shown}: ")),
                "{file} dry={dry} {}",
                got.stderr
            );
            assert_eq!(
                fs::read_to_string(p.join(".spec/tech.md")).unwrap(),
                "# Tech\n"
            );
        }
    }
}

#[test]
fn a_failed_delta_write_restores_the_merge_target() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = delta_tree(
        "pr-delta-restore",
        &DELTA.replace("../../product-auth.md", "../../sub/topic.md"),
    );
    write(&p, ".spec/sub/topic.md", TOPIC);
    chmod(&p.join(".spec/sub"), 0o555);
    let got = spec(&p, &["promote", "auth"], &[]);
    chmod(&p.join(".spec/sub"), 0o755);
    assert_eq!(got.code, 1, "{}", got.stderr);
    assert!(got.stdout.is_empty());
    assert!(
        got.stderr
            .starts_with("promote: ERROR: .spec/sub/topic.md: "),
        "{}",
        got.stderr
    );
    assert!(
        got.stderr.ends_with(" — restored .spec/tech.md\n"),
        "{}",
        got.stderr
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/tech.md")).unwrap(),
        "# Tech\n"
    );
    assert_eq!(
        fs::read_to_string(p.join(".spec/sub/topic.md")).unwrap(),
        TOPIC
    );
}

#[test]
fn dry_run_refuses_a_merge_induced_delta_conflict_like_the_real_run() {
    let block = "<!-- merge -->\n### Requirement: Sign in (R1)\nThe system SHALL sign users in quickly.\n<!-- /merge -->\n";
    let mut seen = Vec::new();
    for dry in [false, true] {
        let p = delta_tree(&format!("pr-delta-conflict-{dry}"), DELTA);
        write(&p, ".spec/features/auth/tech.md", block);
        let mut args = vec!["promote", "auth", "--target", ".spec/product-auth.md"];
        if dry {
            args.push("--dry-run");
        }
        let got = spec(&p, &args, &[]);
        assert_eq!(got.code, 1, "dry={dry} {}", got.stderr);
        assert!(got.stdout.is_empty(), "dry={dry}");
        assert_eq!(
            fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
            TOPIC
        );
        seen.push((got.code, got.stderr));
    }
    assert_eq!(seen[0], seen[1]);
}

#[test]
fn a_missing_delta_target_is_reported_with_the_promote_prefix() {
    let p = delta_tree(
        "pr-delta-missing",
        &DELTA.replace("../../product-auth.md", "../../nope.md"),
    );
    let got = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(got.code, 1);
    assert_eq!(got.stderr, "promote: ERROR: .spec/nope.md not found\n");
}

const STAMP: &str = "2026-01-01T00:00:00Z";

/// A committed repo on branch `feat` off `main`, with two artifacts bound
/// to `auth` and one that is not (`auth-v2`).
fn sp_repo(name: &str) -> vibe_core::testscratch::Scratch {
    let p = project(name);
    write(&p, ".spec/plan.md", "# Plan\n");
    write(
        &p,
        "docs/superpowers/specs/2026-01-02-auth-design.md",
        "# Auth design\n",
    );
    write(&p, "docs/superpowers/plans/2026-01-14-auth.md", "x\n");
    write(&p, "docs/superpowers/plans/2026-01-14-auth-v2.md", "x\n");
    git(&p, STAMP, &["init", "-q", "-b", "main"]);
    git(&p, STAMP, &["add", "-A"]);
    git(&p, STAMP, &["commit", "-q", "-m", "base"]);
    git(&p, STAMP, &["checkout", "-q", "-b", "feat"]);
    p
}

fn bound_exist(p: &std::path::Path) -> (bool, bool) {
    (
        p.join("docs/superpowers/specs/2026-01-02-auth-design.md")
            .is_file(),
        p.join("docs/superpowers/plans/2026-01-14-auth.md")
            .is_file(),
    )
}

#[test]
fn checklist_names_targets_per_layout() {
    let p = sp_repo("pr-sp-flat");
    let out = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.text(),
        "superpowers artifacts for 'auth':\n\
         \x20 docs/superpowers/plans/2026-01-14-auth.md\n\
         \x20 docs/superpowers/specs/2026-01-02-auth-design.md\n\
         Promote durable facts, then run: vibe-spec promote auth --done\n\
         \x20 [ ] declared shape changes (description of the code only; never rules, D56) \u{2192} .spec/tech.md\n\
         \x20 [ ] failures \u{2192} .spec/lessons.md\n"
    );
    let l = layered_tree("pr-sp-layered");
    write(&l, "docs/superpowers/plans/2026-01-14-auth.md", "x\n");
    let out = spec(&l, &["promote", "auth"], &[]);
    assert_eq!(
        out.text(),
        "superpowers artifacts for 'auth':\n\
         \x20 docs/superpowers/plans/2026-01-14-auth.md\n\
         Promote durable facts, then run: vibe-spec promote auth --done\n\
         \x20 [ ] declared shape changes (description of the code only; never rules, D56) \u{2192} docs/spec/areas/\n\
         \x20 [ ] failures \u{2192} docs/spec/lessons.md\n"
    );
}

#[test]
fn done_refuses_when_the_spec_root_is_unchanged() {
    let p = sp_repo("pr-done-same");
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 1);
    assert!(out.text().is_empty());
    assert!(
        out.stderr
            .starts_with("promote: refused \u{2014} .spec/ is unchanged since "),
        "{}",
        out.stderr
    );
    assert!(
        out.stderr.contains(r#"--no-facts "<reason>""#),
        "{}",
        out.stderr
    );
    assert_eq!(bound_exist(&p), (true, true));
}

#[test]
fn a_blank_line_is_no_promotion() {
    type Setup = fn(&std::path::Path);
    let blank: [(&str, Setup); 6] = [
        ("line", |p| write(p, ".spec/plan.md", "# Plan\n\n\n")),
        ("spaces", |p| write(p, ".spec/plan.md", "  #  Plan \t\r\n")),
        ("committed", |p| {
            write(p, ".spec/plan.md", "\n# Plan\n");
            git(p, STAMP, &["commit", "-q", "-am", "blank"]);
        }),
        ("untracked", |p| write(p, ".spec/decisions.md", " \n\n\t\n")),
        ("empty", |p| write(p, ".spec/decisions.md", "")),
        ("staged", |p| {
            write(p, ".spec/decisions.md", "\n");
            git(p, STAMP, &["add", ".spec/decisions.md"]);
        }),
    ];
    for (name, setup) in blank {
        let p = sp_repo(&format!("pr-done-blank-{name}"));
        setup(&p);
        for extra in [&["--dry-run"][..], &[]] {
            let mut args = vec!["promote", "auth", "--done"];
            args.extend(extra);
            let out = spec(&p, &args, &[]);
            assert_eq!(out.code, 1, "{name}: {}", out.stderr);
            assert!(out.text().is_empty(), "{name}: {}", out.text());
            let (head, tail) = out
                .stderr
                .split_once(" has only blank changes since ")
                .unwrap_or_else(|| panic!("{name}: {}", out.stderr));
            assert_eq!(head, "promote: refused \u{2014} .spec/", "{name}");
            assert_eq!(
                &tail[7..],
                "; promote the durable facts, or pass --no-facts: `vibe spec promote auth --done --no-facts \"<reason>\"`; nothing deleted\n",
                "{name}"
            );
            assert_eq!(bound_exist(&p), (true, true), "{name}");
        }
    }
    let content: [(&str, Setup); 4] = [
        ("removed", |p| {
            fs::remove_file(p.join(".spec/plan.md")).unwrap();
        }),
        ("renamed", |p| {
            git(p, STAMP, &["mv", ".spec/plan.md", ".spec/roadmap.md"]);
        }),
        ("split", |p| write(p, ".spec/plan.md", "#\nPlan\n")),
        ("sub", |p| write(p, ".spec/areas/a b.md", "fact\n")),
    ];
    for (name, setup) in content {
        let p = sp_repo(&format!("pr-done-content-{name}"));
        setup(&p);
        let out = spec(&p, &["promote", "auth", "--done"], &[]);
        assert_eq!(out.code, 0, "{name}: {}", out.stderr);
        assert_eq!(bound_exist(&p), (false, false), "{name}");
    }
}

#[test]
fn a_spec_file_replaced_by_a_directory_is_a_change() {
    let p = sp_repo("pr-done-dir");
    fs::remove_file(p.join(".spec/plan.md")).unwrap();
    fs::create_dir(p.join(".spec/plan.md")).unwrap();
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(bound_exist(&p), (false, false));
}

#[test]
fn no_facts_takes_one_line() {
    let p = sp_repo("pr-nofacts-line");
    for reason in ["a\nDELETED x", "a\rb", "a\u{1b}[2K"] {
        let out = spec(
            &p,
            &["promote", "auth", "--done", "--no-facts", reason],
            &[],
        );
        assert_eq!(out.code, 2, "{reason:?}: {}", out.stderr);
        assert!(out.text().is_empty(), "{reason:?}: {}", out.text());
        assert_eq!(out.stderr, "promote: --no-facts takes one line of text\n");
        assert_eq!(bound_exist(&p), (true, true), "{reason:?}");
    }
}

#[test]
fn no_facts_needs_a_reason() {
    let p = sp_repo("pr-nofacts-usage");
    let cases: [(&[&str], &str); 5] = [
        (&["--done", "--no-facts"], "--no-facts requires a reason"),
        (
            &["--done", "--no-facts", ""],
            "--no-facts requires a reason",
        ),
        (
            &["--done", "--no-facts", " \t"],
            "--no-facts requires a reason",
        ),
        (
            &["--done", "--no-facts", "--dry-run"],
            "--no-facts requires a reason",
        ),
        (&["--no-facts", "typo fix"], "--no-facts requires --done"),
    ];
    for (extra, message) in cases {
        let mut args = vec!["promote", "auth"];
        args.extend(extra);
        let out = spec(&p, &args, &[]);
        assert_eq!(out.code, 2, "{extra:?}: {}", out.stderr);
        assert!(out.text().is_empty(), "{extra:?}: {}", out.text());
        assert!(out.stderr.contains(message), "{extra:?}: {}", out.stderr);
        assert_eq!(bound_exist(&p), (true, true), "{extra:?}");
    }
}

#[test]
fn no_facts_closes_a_feature_without_spec_changes() {
    let deleted = "DELETED docs/superpowers/plans/2026-01-14-auth.md\nDELETED docs/superpowers/specs/2026-01-02-auth-design.md\n";
    let args = ["promote", "auth", "--done", "--no-facts", "typo fix only"];
    let p = sp_repo("pr-nofacts");
    let dry = spec(&p, &[&args[..], &["--dry-run"]].concat(), &[]);
    assert_eq!(dry.code, 0, "{}", dry.stderr);
    assert_eq!(
        dry.text(),
        format!(
            "NO FACTS typo fix only\n{}",
            deleted.replace("DELETED", "WOULD DELETE")
        )
    );
    assert_eq!(bound_exist(&p), (true, true));
    let out = spec(&p, &args, &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(out.text(), format!("NO FACTS typo fix only\n{deleted}"));
    assert_eq!(bound_exist(&p), (false, false));

    let p = sp_repo("pr-nofacts-json");
    write(&p, ".spec/plan.md", "# Plan\n\n");
    for extra in [&["--json", "--dry-run"][..], &["--json"]] {
        let out = spec(&p, &[&args[..], extra].concat(), &[]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_spec_json("promote", &out.text());
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["no_facts"], "typo fix only", "{extra:?}");
    }
    assert_eq!(bound_exist(&p), (false, false));
}

#[test]
fn no_facts_still_refuses_uncommitted_documents() {
    let p = sp_repo("pr-nofacts-keep");
    write(
        &p,
        "docs/superpowers/plans/2026-01-14-auth.md",
        "new notes\n",
    );
    for extra in [&["--dry-run"][..], &[]] {
        let mut args = vec!["promote", "auth", "--done", "--no-facts", "none"];
        args.extend(extra);
        let out = spec(&p, &args, &[]);
        assert_eq!(out.code, 1, "{}", out.stderr);
        assert!(out.text().is_empty(), "{}", out.text());
        assert!(out.stderr.contains("not committed"), "{}", out.stderr);
        assert_eq!(bound_exist(&p), (true, true));
    }
}

#[test]
fn done_deletes_after_promotion() {
    let p = sp_repo("pr-done-ok");
    write(&p, ".spec/plan.md", "# Plan\n\nD47 promoted.\n");
    let dry = spec(&p, &["promote", "auth", "--done", "--dry-run"], &[]);
    assert_eq!(
        dry.text(),
        "WOULD DELETE docs/superpowers/plans/2026-01-14-auth.md\nWOULD DELETE docs/superpowers/specs/2026-01-02-auth-design.md\n"
    );
    assert_eq!(bound_exist(&p), (true, true));
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.text(),
        "DELETED docs/superpowers/plans/2026-01-14-auth.md\nDELETED docs/superpowers/specs/2026-01-02-auth-design.md\n"
    );
    assert_eq!(bound_exist(&p), (false, false));
    assert!(
        p.join("docs/superpowers/plans/2026-01-14-auth-v2.md")
            .is_file()
    );
}

#[test]
fn done_counts_untracked_files() {
    let p = sp_repo("pr-done-new");
    write(&p, ".spec/decisions.md", "# new\n");
    assert_eq!(spec(&p, &["promote", "auth", "--done"], &[]).code, 0);
    assert_eq!(bound_exist(&p), (false, false));
}

#[test]
fn done_refuses_without_a_base() {
    let bare = project("pr-done-nogit");
    write(&bare, ".spec/plan.md", "x\n");
    write(&bare, "docs/superpowers/plans/2026-01-14-auth.md", "x\n");
    let out = spec(&bare, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "promote: refused \u{2014} no branch base found (pass --base <ref>); nothing deleted\n"
    );
    assert!(
        bare.join("docs/superpowers/plans/2026-01-14-auth.md")
            .is_file()
    );
    let p = sp_repo("pr-done-badbase");
    write(&p, ".spec/plan.md", "changed\n");
    let bad = spec(&p, &["promote", "auth", "--done", "--base", "nope"], &[]);
    assert_eq!(bad.code, 1);
    assert_eq!(
        bad.stderr,
        "promote: refused \u{2014} no branch base found (pass --base <ref>); nothing deleted\n"
    );
    assert_eq!(bound_exist(&p), (true, true));
}

#[test]
fn done_rejects_unsafe_names() {
    let p = sp_repo("pr-done-name");
    write(&p, ".spec/plan.md", "changed\n");
    let out = spec(&p, &["promote", "../auth", "--done"], &[]);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "promote: refused \u{2014} invalid feature name \"../auth\" (lowercase-kebab); nothing deleted\n"
    );
    assert_eq!(bound_exist(&p), (true, true));
    let none = spec(&p, &["promote", "billing", "--done"], &[]);
    assert_eq!(
        (none.code, none.stderr.as_str()),
        (
            1,
            "promote: ERROR: no superpowers artifacts for 'billing'\n"
        )
    );
}

#[test]
fn json_validates() {
    let p = sp_repo("pr-json");
    let check = spec(&p, &["promote", "auth", "--json"], &[]);
    assert_eq!(check.code, 0, "{}", check.stderr);
    assert_spec_json("promote", &check.text());
    write(&p, ".spec/plan.md", "changed\n");
    let done = spec(&p, &["promote", "auth", "--done", "--json"], &[]);
    assert_eq!(done.code, 0, "{}", done.stderr);
    assert_spec_json("promote", &done.text());
    let v: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(v["deleted"].as_array().unwrap().len(), 2);
    let d = delta_tree("pr-json-delta", DELTA);
    let both = spec(&d, &["promote", "auth", "--json", "--dry-run"], &[]);
    assert_spec_json("promote", &both.text());
    let v: serde_json::Value = serde_json::from_slice(&both.stdout).unwrap();
    assert_eq!(
        v["delta"]["changes"][0],
        serde_json::json!({ "op": "REMOVED", "name": "Sign out (R2)", "applied": true })
    );
    assert_eq!(v["merge"]["appended"], 2);
}

#[test]
fn done_reports_every_path_it_could_not_delete() {
    let p = sp_repo("pr-done-fail");
    write(&p, ".spec/plan.md", "changed\n");
    let plans = p.join("docs/superpowers/plans");
    let specs = p.join("docs/superpowers/specs");
    if vibe_core::testpriv::delegated() {
        return;
    }
    chmod(&plans, 0o555);
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    chmod(&plans, 0o755);
    assert_eq!(out.code, 1);
    assert!(
        out.stderr
            .contains("docs/superpowers/plans/2026-01-14-auth.md"),
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains("not deleted"), "{}", out.stderr);
    assert!(plans.join("2026-01-14-auth.md").is_file());
    assert!(!specs.join("2026-01-02-auth-design.md").exists());
    // JSON mode: the same failure prints the actual deleted list.
    write(
        &p,
        "docs/superpowers/specs/2026-01-02-auth-design.md",
        "# Auth design\n",
    );
    chmod(&plans, 0o555);
    let j = spec(&p, &["promote", "auth", "--done", "--json"], &[]);
    chmod(&plans, 0o755);
    assert_eq!(j.code, 1);
    assert!(j.stderr.contains("not deleted"), "{}", j.stderr);
    assert_spec_json("promote", &j.text());
    let v: serde_json::Value = serde_json::from_slice(&j.stdout).unwrap();
    assert_eq!(
        v["deleted"],
        serde_json::json!(["docs/superpowers/specs/2026-01-02-auth-design.md"])
    );
    assert_eq!(v["artifacts"].as_array().unwrap().len(), 2);
}

#[test]
fn an_unreadable_artifact_dir_fails_closed() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    let p = sp_repo("pr-sp-unread");
    write(&p, ".spec/plan.md", "changed\n");
    let plans = p.join("docs/superpowers/plans");
    chmod(&plans, 0o000);
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    let chk = spec(&p, &["promote", "auth"], &[]);
    chmod(&plans, 0o755);
    assert_eq!((out.code, chk.code), (1, 1));
    assert!(out.stderr.contains("cannot read"), "{}", out.stderr);
    assert!(out.text().is_empty());
    assert_eq!(bound_exist(&p), (true, true));
}

#[test]
fn a_symlinked_artifact_dir_is_refused_everywhere() {
    let p = sp_repo("pr-sp-symlink");
    write(&p, ".spec/plan.md", "changed\n");
    let outside = project("pr-sp-outside");
    write(&outside, "2026-01-14-auth.md", "keep\n");
    let plans = p.join("docs/superpowers/plans");
    fs::remove_dir_all(&plans).unwrap();
    std::os::unix::fs::symlink(&outside, &plans).unwrap();
    for args in [&["promote", "auth", "--done"][..], &["promote", "auth"][..]] {
        let out = spec(&p, args, &[]);
        assert_eq!(out.code, 1, "{args:?}: {}", out.stderr);
        assert!(out.text().is_empty());
        assert!(
            out.stderr
                .contains("docs/superpowers/plans is a symlink \u{2014} refusing to follow it"),
            "{}",
            out.stderr
        );
        assert!(outside.join("2026-01-14-auth.md").is_file());
    }
}

#[test]
fn json_without_anything_to_report_still_prints_one_object() {
    let p = project("pr-json-empty");
    write(&p, ".spec/plan.md", "# Plan\n");
    write(&p, ".spec/features/auth/tech.md", "# Tech\n");
    write(&p, ".spec/tech.md", "# Tech\n");
    let out = spec(&p, &["promote", "auth", "--json"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_spec_json("promote", &out.text());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["artifacts"], serde_json::json!([]));
    assert_eq!(v["deleted"], serde_json::json!([]));
}

#[test]
fn json_without_a_root_exits_3_with_empty_stdout() {
    let bare = project("pr-json-noroot");
    for args in [
        &["promote", "auth", "--json"][..],
        &["promote", "auth", "--done", "--json"][..],
    ] {
        let out = spec(&bare, args, &[]);
        assert_eq!(out.code, 3, "{args:?}: {}", out.stderr);
        assert!(out.stdout.is_empty());
    }
    assert_eq!(spec(&bare, &["promote", "auth"], &[]).code, 1);
}

#[test]
fn a_leading_dash_name_is_refused_and_other_slugs_do_not_bind() {
    let p = sp_repo("pr-done-slug");
    write(&p, ".spec/plan.md", "changed\n");
    let out = spec(&p, &["promote", "-auth", "--done"], &[]);
    assert_eq!(out.code, 1);
    assert!(
        out.stderr.contains("invalid feature name"),
        "{}",
        out.stderr
    );
    write(
        &p,
        "docs/superpowers/specs/2026-01-14-auth-v2-design.md",
        "x\n",
    );
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        p.join("docs/superpowers/specs/2026-01-14-auth-v2-design.md")
            .is_file()
    );
    assert!(
        p.join("docs/superpowers/plans/2026-01-14-auth-v2.md")
            .is_file()
    );
}

#[test]
fn one_file_under_two_paths_gets_one_write_with_merge_and_delta() {
    let p = delta_tree("pr-alias", DELTA);
    std::os::unix::fs::symlink(".spec", p.join(".spec2")).unwrap();
    let out = spec(
        &p,
        &["promote", "auth", "--target", ".spec2/product-auth.md"],
        &[],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        fs::read_to_string(p.join(".spec/product-auth.md")).unwrap(),
        format!(
            "{AFTER}\n## Auth\n\nSessions live in signed cookies.\n\nTokens expire after 1 hour.\n"
        )
    );
    assert_eq!(
        out.text(),
        "PROMOTED 2 block(s) from .spec/features/auth/tech.md → .spec2/product-auth.md (0 already present)\n\
         APPLIED 3 requirement change(s) from .spec/features/auth/product.md → .spec/product-auth.md (0 already applied)\n"
    );
}

#[test]
fn a_symlinked_write_target_is_refused() {
    for dry in [false, true] {
        let p = tree(&format!("pr-link-{dry}"), TECH, "# Tech\n");
        std::os::unix::fs::symlink("tech.md", p.join(".spec/link.md")).unwrap();
        let mut args = vec!["promote", "auth", "--target", ".spec/link.md"];
        if dry {
            args.push("--dry-run");
        }
        let got = spec(&p, &args, &[]);
        assert_eq!(got.code, 1, "dry={dry} {}", got.stderr);
        assert!(got.stdout.is_empty(), "dry={dry}");
        assert_eq!(
            got.stderr,
            "promote: ERROR: .spec/link.md is a symlink — refusing to write through it\n"
        );
        assert_eq!(fs::read(p.join(".spec/tech.md")).unwrap(), b"# Tech\n");
    }
}

#[test]
fn a_promote_write_keeps_the_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    let p = tree("pr-mode", TECH, "# Tech\n");
    chmod(&p.join(".spec/tech.md"), 0o644);
    let got = spec(&p, &["promote", "auth"], &[]);
    assert_eq!(got.code, 0, "{}", got.stderr);
    let mode = fs::metadata(p.join(".spec/tech.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644);
}

#[test]
fn done_refuses_in_a_shallow_clone() {
    let p = sp_repo("pr-done-shallow");
    let dest = project("pr-done-shallow-clone");
    let url = format!("file://{}", p.display());
    git(&dest, STAMP, &["clone", "-q", "--depth", "1", &url, "c"]);
    let c = dest.join("c");
    write(&c, ".spec/plan.md", "changed\n");
    for extra in [&[][..], &["--base", "HEAD"][..]] {
        let mut args = vec!["promote", "auth", "--done"];
        args.extend_from_slice(extra);
        let out = spec(&c, &args, &[]);
        assert_eq!(out.code, 1, "{args:?}: {}", out.stderr);
        assert!(out.text().is_empty());
        assert_eq!(
            out.stderr,
            "promote: refused \u{2014} no branch base found (pass --base <ref>); nothing deleted\n"
        );
        assert_eq!(bound_exist(&c), (true, true));
    }
}

#[test]
fn a_symlinked_artifact_leaf_refuses_everywhere() {
    let p = sp_repo("pr-sp-leaf-link");
    write(&p, ".spec/plan.md", "changed\n");
    let plan = p.join("docs/superpowers/plans/2026-01-14-auth.md");
    let keep = p.join("keep.md");
    fs::write(&keep, "keep\n").unwrap();
    fs::remove_file(&plan).unwrap();
    std::os::unix::fs::symlink(&keep, &plan).unwrap();
    for args in [&["promote", "auth", "--done"][..], &["promote", "auth"][..]] {
        let out = spec(&p, args, &[]);
        assert_eq!(out.code, 1, "{args:?}: {}", out.stderr);
        assert!(out.text().is_empty());
        assert!(
            out.stderr
                .contains("docs/superpowers/plans/2026-01-14-auth.md is a symlink"),
            "{}",
            out.stderr
        );
    }
    assert!(keep.is_file());
    assert!(
        p.join("docs/superpowers/specs/2026-01-02-auth-design.md")
            .is_file()
    );
}

#[test]
fn done_without_a_root_exits_3() {
    let p = project("pr-done-noroot");
    let out = spec(&p, &["promote", "auth", "--done"], &[]);
    assert_eq!(out.code, 3, "{}", out.stderr);
    assert!(out.text().is_empty());
}

#[test]
fn usage_errors_exit_2() {
    // skill-revision/13: the contract's usage code, messages unchanged.
    let p = tree("pr-usage", TECH, "# Tech\n");
    for (args, msg) in [
        (&["promote"][..], "usage: vibe-spec promote"),
        (&["promote", ""], "usage: vibe-spec promote"),
        (&["promote", "--bogus", "x"], "Unknown option: x"),
        (&["promote", "auth", "--bogus"], "Unknown option: --bogus"),
        (&["promote", "auth", "--target"], "--target requires a path"),
        (&["promote", "auth", "--base"], "--base requires a ref"),
    ] {
        let out = spec(&p, args, &[]);
        assert_eq!(out.code, 2, "{args:?}: {}", out.stderr);
        assert!(out.stdout.is_empty(), "{args:?}: {}", out.text());
        assert!(out.stderr.contains(msg), "{args:?}: {}", out.stderr);
    }
    // Controls: a refused action stays exit 1.
    let out = spec(&p, &["promote", "missing"], &[]);
    assert_eq!(out.code, 1, "{}", out.stderr);
}

/// `--done` deletes: a file Git cannot give back must survive it.
#[test]
fn done_refuses_artifacts_git_cannot_restore() {
    type Setup = fn(&std::path::Path);
    let cases: [(&str, Setup); 4] = [
        ("untracked", |p| {
            git(
                p,
                STAMP,
                &[
                    "rm",
                    "-q",
                    "--cached",
                    "docs/superpowers/plans/2026-01-14-auth.md",
                ],
            );
            git(p, STAMP, &["commit", "-q", "-m", "drop"]);
        }),
        ("ignored", |p| {
            git(p, STAMP, &["rm", "-rq", "--cached", "docs/superpowers"]);
            write(p, ".gitignore", "docs/superpowers/\n");
            git(p, STAMP, &["add", ".gitignore"]);
            git(p, STAMP, &["commit", "-q", "-m", "ignore"]);
        }),
        ("staged", |p| {
            git(
                p,
                STAMP,
                &[
                    "rm",
                    "-q",
                    "--cached",
                    "docs/superpowers/plans/2026-01-14-auth.md",
                ],
            );
            git(p, STAMP, &["commit", "-q", "-m", "drop"]);
            git(
                p,
                STAMP,
                &["add", "docs/superpowers/plans/2026-01-14-auth.md"],
            );
        }),
        ("edited", |p| {
            write(
                p,
                "docs/superpowers/plans/2026-01-14-auth.md",
                "new notes\n",
            );
        }),
    ];
    for (name, setup) in cases {
        let p = sp_repo(&format!("pr-done-keep-{name}"));
        setup(&p);
        write(&p, ".spec/plan.md", "# Plan\n\nPromoted.\n");
        for extra in [&["--dry-run"][..], &[]] {
            let mut args = vec!["promote", "auth", "--done"];
            args.extend(extra);
            let out = spec(&p, &args, &[]);
            assert_eq!(out.code, 1, "{name}: {}", out.stderr);
            assert!(out.text().is_empty(), "{name}: {}", out.text());
            assert!(
                out.stderr
                    .contains("docs/superpowers/plans/2026-01-14-auth.md"),
                "{name}: {}",
                out.stderr
            );
            assert_eq!(bound_exist(&p), (true, true), "{name}");
        }
    }
}

/// The shape target of the CLI checklist and of the typed answer.
fn shape_targets(p: &std::path::Path, root: &str) -> (String, String) {
    write(p, "docs/superpowers/plans/2026-01-14-auth.md", "x\n");
    let cli = spec(p, &["promote", "auth"], &[]);
    assert_eq!(cli.code, 0, "{}", cli.stderr);
    let text = cli.text();
    let cli = text
        .lines()
        .find(|l| l.contains("declared shape changes"))
        .and_then(|l| l.split('\u{2192}').nth(1))
        .unwrap_or_else(|| panic!("no checklist: {text}"))
        .trim()
        .strip_prefix(&format!("{root}/"))
        .unwrap()
        .to_string();
    let env = [("PATH".into(), std::env::var_os("PATH").unwrap_or_default())]
        .into_iter()
        .chain([("HOME".into(), p.as_os_str().to_owned())])
        .collect();
    let api = vibe_spec::SpecApi::new(vibe_spec::Runtime {
        cwd: p.to_path_buf(),
        env,
    })
    .unwrap();
    let typed = api
        .execute(vibe_spec::SpecRequest::Promote(vibe_spec::PromoteRequest {
            selector: vibe_spec::ContextSelector::default(),
            feature: "auth".into(),
            expected_revision: String::new(),
            dry_run: true,
            done: false,
            target: None,
            base: None,
        }))
        .unwrap();
    let typed = typed.data["checklist"][0]["target"]
        .as_str()
        .unwrap()
        .strip_prefix("spec/")
        .unwrap()
        .to_string();
    (cli, typed)
}

#[test]
fn shape_changes_go_to_contexts() {
    let both = layered_tree("pr-shape-both");
    write(&both, "docs/spec/contexts/billing/README.md", "# Billing\n");
    let neither = layered_tree("pr-shape-neither");
    for dir in ["areas", "parts"] {
        fs::remove_dir_all(neither.join("docs/spec").join(dir)).unwrap();
    }
    let areas = layered_tree("pr-shape-areas");
    for (p, want) in [
        (&both, "contexts/"),
        (&neither, "contexts/"),
        (&areas, "areas/"),
    ] {
        let got = shape_targets(p, "docs/spec");
        assert_eq!(got, (want.to_string(), want.to_string()));
    }
    let flat = project("pr-shape-flat");
    write(&flat, ".spec/plan.md", "# Plan\n");
    let got = shape_targets(&flat, ".spec");
    assert_eq!(got, ("tech.md".to_string(), "tech.md".to_string()));
}
