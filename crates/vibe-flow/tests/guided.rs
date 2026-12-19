#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::fs;

use support::{root, run, write_cursor};

// Task 3: a partial claim is authoritative even when the primary cursor is gone.
#[test]
fn task_to_pr_guided_never_adopts_v2_or_bypasses_partial_bind() {
    for name in [
        "guided.marker.json",
        "guided.binding.json",
        "guided.journal.json",
    ] {
        let root = root(name);
        let runtime = root.join(".vibe/run/flow");
        fs::create_dir_all(&runtime).unwrap();
        let legacy = root.join(".agents/skills/vibe/state.json");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let old = r#"{"flow":"feature","phase":"plan","feature":"demo","updated":"now"}"#;
        fs::write(&legacy, old).unwrap();
        let claim = runtime.join(name);
        fs::write(&claim, b"{}").unwrap();
        for args in [
            &["state", "set", "idle"][..],
            &["state", "upgrade", "v2-test", "plan", "scope"][..],
            &["state", "recover", "digest", "v2-test", "plan", "scope"][..],
            &["state", "get"][..],
        ] {
            let (code, stdout, stderr) = run(&root, args);
            assert_ne!(code, 0, "{name} {args:?} unexpectedly succeeded: {stdout}");
            assert!(stderr.contains("guided"), "{name} {args:?}: {stderr}");
            assert!(!runtime.join("state.json").exists(), "{name} {args:?}");
            assert!(!runtime.join("runs").exists(), "{name} {args:?}");
            assert_eq!(fs::read(&claim).unwrap(), b"{}");
            assert_eq!(fs::read_to_string(&legacy).unwrap(), old);
        }
    }
}

#[test]
fn task_to_pr_guided_status_reports_journal_without_recovering() {
    let root = root("guided-read-only-status");
    write_cursor(
        &root,
        r#"{"flow":"feature","phase":"plan","feature":"demo","updated":"now"}"#,
    );
    let runtime = root.join(".vibe/run/flow");
    let journal = runtime.join("guided.journal.json");
    fs::write(&journal, b"{}").unwrap();
    let (code, stdout, stderr) = run(
        &root,
        &["state", "guided", "status", "--reservation", "demo"],
    );
    assert_eq!(code, 0, "{stderr}");
    let status: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(status["status"], "pending_recovery");
    assert_eq!(fs::read(&journal).unwrap(), b"{}");
    assert!(!runtime.join("guided.binding.json").exists());
    assert!(!runtime.join("ledger.jsonl").exists());
}

#[test]
fn task_to_pr_guided_bind_requires_strategy_and_strict_input() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let root = root("guided-closed-strategy");
    let run_bind = |input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
            .args(["--root", root.to_str().unwrap(), "state", "guided", "bind"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(!out.status.success());
        String::from_utf8(out.stderr).unwrap()
    };
    let invalid = run_bind(r#"{"task_id":"demo","task_id":"different"}"#);
    assert!(invalid.contains("duplicate key"), "{invalid}");
    let invalid = run_bind(r#"{"unapproved_option":true}"#);
    assert!(invalid.contains("unapproved_option"), "{invalid}");
    let valid = serde_json::json!({
        "task_id": "demo", "reservation_id": "reserved-demo", "expected_fingerprint": "absent", "expected_spec_revision":"fixture-revision",
        "context": {
            "root": &*root, "project": "team/project", "branch": "refs/heads/demo",
            "feature": "demo", "anchor": &*root, "layer": "superpowers",
            "base_commit": "0000000000000000000000000000000000000000",
            "base_ref": null,
            "identity": { "directory":{"path":&*root,"device":0,"inode":0},
                "common":{"path":&*root,"device":0,"inode":0}, "git_dir":{"path":&*root,"device":0,"inode":0} }
        }
    });
    let refused = run_bind(&valid.to_string());
    assert!(refused.contains("strategy"), "{refused}");
    assert!(!root.join(".vibe/run/flow").exists());
}

#[test]
fn task_to_pr_guided_explicit_replacement_keeps_strategy_closed() {
    let root = root("guided-replace-closed");
    let (code, _, stderr) = run(
        &root,
        &[
            "dispatch",
            "--guided",
            "--run",
            "guide",
            "--expect-revision",
            "2",
            "--unit",
            "Task 1",
            "--replace-attempt",
            "finished-attempt",
        ],
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("strategy disposition"), "{stderr}");
    assert!(!root.join(".vibe/run/flow").exists());
}
