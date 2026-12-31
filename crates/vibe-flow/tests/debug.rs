#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe debug`: probe markers, and the moves that refuse while one is in the tree.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{git, put, root as data_root, run, write_cursor};
use vibe_core::testscratch::Scratch;
use vibe_flow::debug::markers::{self, Scan};
use vibe_flow::paths::FlowPaths;

/// A marker line, built from pieces so this file holds no real marker.
fn marker(comment: &str, which: &str) -> String {
    format!("{comment} vibe-{}:{which} dbg-0a1b2c p1", "debug")
}

fn probed(comment: &str) -> String {
    format!(
        "{}\nprobe();\n{}\n",
        marker(comment, "begin"),
        marker(comment, "end")
    )
}

fn repo(name: &str) -> Scratch {
    let root = data_root(name);
    git(&root, &["init", "-q", "-b", "main"]);
    put(&root, "src/lib.rs", "fn base() {}\n");
    put(&root, ".gitignore", ".vibe/\nlocal/\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    git(&root, &["checkout", "-q", "-b", "work"]);
    root
}

fn set(root: &Path, args: &[&str]) -> (u8, String, String) {
    run(root, &[&["state", "set"][..], args].concat())
}

fn done(root: &Path, more: &[&str]) -> (u8, String, String) {
    run(
        root,
        &[&["simplify", "done", "--check", "true"][..], more].concat(),
    )
}

fn paths(root: &Path) -> FlowPaths {
    FlowPaths::resolve(Some(root), None, root, &support::NoEnv)
}

fn found(scan: Scan) -> Vec<(String, usize)> {
    let Scan::Found(list) = scan else {
        panic!("expected markers, got {scan:?}");
    };
    list.iter()
        .map(|m| {
            let name = m.file.file_name().unwrap().to_string_lossy().into_owned();
            (name, m.line)
        })
        .collect()
}

#[test]
fn a_marker_needs_a_comment_and_a_session_id() {
    for comment in ["//", "#", "--", "/*", "<!--", "    //"] {
        for (which, begin) in [("begin", true), ("end", false)] {
            assert_eq!(
                markers::parse(&marker(comment, which)),
                Some((begin, "dbg-0a1b2c".to_string(), "p1".to_string())),
                "{comment} {which}"
            );
        }
    }
    let word = format!("vibe-{}", "debug");
    for line in [
        format!("{word}:begin dbg-0a1b2c p1"),
        format!("put {word}:begin dbg-0a1b2c p1 above the probe"),
        format!("let s = \"// {word}:begin dbg-0a1b2c p1\";"),
        format!("x(); // {word}:begin dbg-0a1b2c p1"),
        format!("// {word}:begin p1"),
        format!("// {word}:begin dbg-0A1B2C p1"),
        format!("// {word}:begin dbg-0a1b2 p1"),
        format!("// {word}:begin dbg-0a1b2c3 p1"),
        format!("// {word}:begin dbg-0a1b2c p"),
        format!("// {word}:start dbg-0a1b2c p1"),
    ] {
        assert_eq!(markers::parse(&line), None, "{line}");
    }
}

#[test]
fn the_guard_finds_untracked_and_ignored_probe_files() {
    let root = repo("debug-untracked");
    assert_eq!(markers::scan(&root, &[]), Ok(Scan::Clean));
    put(&root, "src/new.rs", &probed("//"));
    put(&root, "local/skipped.py", &probed("#"));
    assert_eq!(
        found(markers::scan(&root, &[]).unwrap()),
        [("new.rs".to_string(), 1), ("new.rs".to_string(), 3)]
    );
    let files = [
        PathBuf::from("local/skipped.py"),
        PathBuf::from("local/gone.py"),
    ];
    assert_eq!(
        found(markers::scan(&root, &files).unwrap()),
        [
            ("skipped.py".to_string(), 1),
            ("skipped.py".to_string(), 3),
            ("new.rs".to_string(), 1),
            ("new.rs".to_string(), 3)
        ]
    );
    let text = markers::guard(&paths(&root), &[], &files)
        .unwrap()
        .expect("a refusal");
    assert!(text.contains("skipped.py:1"), "{text}");
    assert!(text.contains("new.rs:3"), "{text}");
}

#[test]
fn the_guard_finds_a_probe_in_a_tracked_file_that_is_ignored() {
    let root = repo("debug-forced");
    put(&root, "local/kept.py", "pass\n");
    git(&root, &["add", "-f", "local/kept.py"]);
    git(&root, &["commit", "-q", "-m", "kept"]);
    put(&root, "local/kept.py", &probed("#"));
    assert_eq!(found(markers::scan(&root, &[]).unwrap()).len(), 2);
}

#[test]
fn a_git_failure_is_never_read_as_clean() {
    let root = repo("debug-broken");
    put(&root, ".git/index", "not an index");
    assert!(markers::scan(&root, &[]).is_err());
    assert!(markers::guard(&paths(&root), &[], &[]).is_err());

    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    let (code, _, err) = set(&root, &["quick.verify"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("probes could not be searched"), "{err}");
    let (code, _, err) = set(&root, &["idle"]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("probes could not be searched"), "{err}");
}

#[test]
fn without_git_the_guard_says_it_scanned_nothing() {
    let root = data_root("debug-no-git");
    put(&root, "src/new.rs", &probed("//"));
    assert_eq!(markers::scan(&root, &[]), Ok(Scan::NoGit));
    assert_eq!(markers::guard(&paths(&root), &[], &[]), Ok(None));
    assert_eq!(
        found(markers::scan(&root, &[PathBuf::from("src/new.rs")]).unwrap()).len(),
        2
    );
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    let (_, _, err) = set(&root, &["quick.verify"]);
    assert!(err.contains("no probe was searched for"), "{err}");
}

#[test]
fn the_guard_covers_a_task_workspace_and_the_last_pass_worktrees() {
    let workspace = data_root("debug-workspace");
    let member = workspace.join("api");
    fs::create_dir_all(&member).unwrap();
    git(&member, &["init", "-q", "-b", "main"]);
    put(&member, "a.rs", &probed("//"));
    let text = markers::guard(&paths(&workspace), &[], &[])
        .unwrap()
        .expect("a member's probe");
    assert!(text.contains("a.rs:1"), "{text}");

    let root = repo("debug-receipt");
    let other = repo("debug-receipt-other");
    let flag = other.to_str().unwrap();
    let (code, _, err) = done(&root, &["--worktree", flag]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(markers::guard(&paths(&root), &[], &[]), Ok(None));
    put(&other, "src/probe.rs", &probed("//"));
    let text = markers::guard(&paths(&root), &[], &[])
        .unwrap()
        .expect("the receipt's worktree");
    assert!(text.contains("probe.rs:1"), "{text}");
}

#[test]
fn simplify_done_compound_and_both_verify_moves_refuse_a_probe() {
    let refused = |(code, _, err): (u8, String, String)| {
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("src/new.rs:1"), "{err}");
    };

    let root = repo("debug-moves");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "src/new.rs", &probed("//"));
    refused(done(&root, &[]));
    assert!(!root.join(".vibe/run/flow/simplify.json").exists());
    refused(set(&root, &["quick.verify"]));
    for state in [("quick", "verify"), ("feature", "compound")] {
        write_cursor(
            &root,
            &format!(
                "{{\"flow\":\"{}\",\"phase\":\"{}\",\"feature\":\"demo\",\"updated\":null}}\n",
                state.0, state.1
            ),
        );
        refused(run(&root, &["compound", "--no-lesson", "none"]));
        refused(run(
            &root,
            &["compound", "--no-lesson", "none", "--dry-run"],
        ));
    }

    let root = repo("debug-moves-feature");
    assert_eq!(set(&root, &["feature.design", "demo"]).0, 0);
    assert_eq!(set(&root, &["feature.plan"]).0, 0);
    assert_eq!(set(&root, &["feature.impl", "--confirm"]).0, 0);
    put(&root, "src/new.rs", &probed("//"));
    refused(set(&root, &["feature.verify"]));
}

#[test]
fn idle_stays_reachable_and_warns() {
    let root = repo("debug-idle");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    put(&root, "src/new.rs", &probed("//"));
    let (code, out, err) = set(&root, &["idle"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("-> idle"), "{out}");
    assert!(err.contains("WARN"), "{err}");
    assert!(err.contains("src/new.rs:1"), "{err}");
}
