#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The per-turn prompt inject and the session-start doctrine (Task 3).
//!
//! The expected lines are literal: what a repo carrying the shipped flow gets.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use support::{MapEnv, paths_for, root, write_cursor};
use vibe_flow::hook::{prompt, session_start};
use vibe_flow::paths::FlowPaths;

/// The shipped standing rule.
const STYLE: &str = "style: brief technical English · answer first · one idea per sentence · active voice · cut filler and hedging · keep code, paths, commands byte-exact\n";

/// A root with the shipped machine and skill, so orders and doctrine resolve.
fn flow_root(name: &str) -> vibe_core::testscratch::Scratch {
    let root = root(name);
    let skill = support::manifest().join("../../flow/SKILL.md");
    for dir in [".agents/flow", ".agents/skills/vibe"] {
        let dir = root.join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::copy(&skill, dir.join("SKILL.md")).unwrap();
    }
    support::seed_skill(&root, "quick");
    support::seed_skill(&root, "strategy");
    support::seed_skill(&root, "task");
    root
}

fn cursor(root: &Path, state: &str, feature: Option<&str>) {
    let (flow, phase) = vibe_flow::machine::split_target(state);
    let feature = feature.map_or("null".to_string(), |f| format!("\"{f}\""));
    write_cursor(
        root,
        &format!("{{\"flow\":\"{flow}\",\"phase\":\"{phase}\",\"feature\":{feature}}}\n"),
    );
}

fn turn(root: &Path) -> String {
    let out = prompt(&paths_for(root), b"{}");
    assert_eq!(out.code, 0);
    out.stdout
}

fn warn_log(root: &Path) -> PathBuf {
    root.join(".agents/flow/warnings.log")
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(status.status.success(), "git {args:?}");
}

// -- the prompt ---------------------------------------------------------------

#[test]
fn prompt_no_cursor_is_empty() {
    // Neither a machine nor a cursor: a global install in a repo without flow.
    let root = support::scratch("prompt-none");
    let out = prompt(&paths_for(&root), b"{}");
    assert_eq!(out.code, 0);
    assert!(out.stdout.is_empty(), "{:?}", out.stdout);
    assert!(out.stderr.is_empty(), "{:?}", out.stderr);
    assert!(
        !root.join(".vibe").exists(),
        "a no-op must not create the marker directory"
    );
}

#[test]
fn prompt_flow_without_cursor_reads_as_idle() {
    let root = flow_root("prompt-idle");
    let first = turn(&root);
    assert!(
        first.starts_with("state=idle · transition: vibe flow state set setup.detect | vibe flow state set strategy.brainstorm | vibe flow state set feature.design | vibe flow state set quick.triage\n"),
        "{first}"
    );
    assert!(
        first.contains("state=idle · spec-less (no spec root) · do: quick.triage"),
        "{first}"
    );
    assert!(first.ends_with(STYLE), "{first}");
}

#[test]
fn prompt_unchanged_cursor_level_only() {
    let root = flow_root("prompt-level");
    cursor(&root, "feature.design", Some("auth"));
    let _edge_turn = turn(&root);
    let second = turn(&root);
    assert_eq!(
        second,
        format!(
            "state=feature.design · transition: vibe flow state set feature.plan | vibe flow state set idle\n{STYLE}"
        )
    );
    // Byte-stable: a third quiet turn is identical.
    assert_eq!(turn(&root), second);
}

#[test]
fn prompt_moved_cursor_emits_orders_once() {
    let root = flow_root("prompt-edge");
    cursor(&root, "feature.design", Some("auth"));
    let first = turn(&root);
    let level = "state=feature.design · transition: vibe flow state set feature.plan | vibe flow state set idle\n";
    assert!(first.starts_with(level), "{first}");
    assert!(
        first.contains("write docs/superpowers/specs/*-auth-design.md + "),
        "orders carry the feature: {first}"
    );
    assert!(
        first.contains("delegates: superpowers:brainstorming, code-explorer, code-architect\n"),
        "{first}"
    );
    assert!(first.ends_with(STYLE), "{first}");

    assert!(
        !turn(&root).contains("write docs/superpowers"),
        "orders repeated"
    );

    // The cursor moves: the new state's orders arrive once, and a gated edge
    // renders as its `/flow ... confirm` form.
    cursor(&root, "feature.plan", Some("auth"));
    let moved = turn(&root);
    assert!(
        moved.starts_with("state=feature.plan · transition: /flow feature.impl confirm | vibe flow state set feature.design | vibe flow state set idle\n"),
        "{moved}"
    );
    assert!(moved.contains("writing-plans"), "new orders: {moved}");
    assert!(!turn(&root).contains("writing-plans"), "orders repeated");

    // Same state, different feature is a move too.
    cursor(&root, "feature.plan", Some("billing"));
    assert!(turn(&root).contains("billing"));
}

#[test]
fn prompt_feature_is_part_of_the_edge_key() {
    let root = flow_root("prompt-key");
    cursor(&root, "feature.design", None);
    let _ = turn(&root);
    // A feature-less cursor must match its own recorded key: no re-emit.
    assert!(!turn(&root).contains("skill=task"));
}

#[test]
fn prompt_missing_or_corrupt_marker_reads_as_moved() {
    let root = flow_root("prompt-marker");
    cursor(&root, "feature.design", Some("auth"));
    let _ = turn(&root);
    assert!(
        root.join(".vibe/run/last-inject").is_file(),
        "marker recorded"
    );
    fs::write(root.join(".vibe/run/last-inject"), "").unwrap();
    assert!(turn(&root).contains("skill=task"), "empty marker re-emits");
    fs::remove_file(root.join(".vibe/run/last-inject")).unwrap();
    assert!(turn(&root).contains("skill=task"), "absent marker re-emits");
    fs::write(root.join(".vibe/run/last-inject"), [0xff, 0xfe, b'\n']).unwrap();
    assert!(
        turn(&root).contains("skill=task"),
        "corrupt marker re-emits"
    );
}

#[test]
fn prompt_relay_warnings_are_collapsed_capped_and_drained() {
    let root = flow_root("prompt-warn");
    cursor(&root, "feature.design", Some("auth"));
    let _ = turn(&root);
    fs::write(warn_log(&root), "guard: a\nguard: a\nguard: b\n").unwrap();
    let out = turn(&root);
    assert!(
        out.ends_with("vibe-warn: guard: a (x2)\nvibe-warn: guard: b\n"),
        "{out}"
    );
    assert_eq!(fs::read_to_string(warn_log(&root)).unwrap(), "");
    assert!(!turn(&root).contains("vibe-warn"), "drained once");

    let many: String = (1..=12).map(|n| format!("guard: w{n}\n")).collect();
    fs::write(warn_log(&root), many).unwrap();
    let out = turn(&root);
    assert_eq!(out.matches("vibe-warn: ").count(), 11, "{out}");
    assert!(out.contains("vibe-warn: guard: w10\n"));
    assert!(!out.contains("guard: w11"));
    assert!(out.ends_with("vibe-warn: +2 more\n"), "{out}");
}

#[test]
fn prompt_drift_nudge_names_only_legal_edges() {
    let root = flow_root("prompt-drift");
    git(&root, &["init", "-q", "."]);
    cursor(&root, "feature.design", Some("auth"));
    let _ = turn(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/a.rs"), "x").unwrap();
    let level = "state=feature.design · transition: vibe flow state set feature.plan | vibe flow state set idle\n";
    let out = turn(&root);
    assert_eq!(
        out,
        format!(
            "vibe-drift: src/tests edits at feature.design — the cursor does not match your work; move it with one of: vibe flow state set feature.plan | vibe flow state set idle\n{level}{STYLE}"
        )
    );
    assert!(!out.contains("set-state.sh"), "{out}");

    // The plan to impl edge is human-gated: the nudge must not steer around it.
    cursor(&root, "feature.plan", Some("auth"));
    let out = turn(&root);
    let nudge = out.lines().next().unwrap();
    assert!(nudge.contains("/flow feature.impl confirm"), "{nudge}");
    assert!(!nudge.contains("state set feature.impl"), "{nudge}");

    // From idle the illegal feature.impl / quick.fix jump is never suggested.
    cursor(&root, "idle", None);
    let nudge = turn(&root).lines().next().unwrap().to_string();
    assert!(
        nudge.starts_with("vibe-drift: src/tests edits at idle"),
        "{nudge}"
    );
    assert!(!nudge.contains("feature.impl"), "{nudge}");
    assert!(!nudge.contains("quick.fix"), "{nudge}");

    // Every suggested command is one the level line lists as legal.
    for state in [
        "feature.design",
        "feature.plan",
        "quick.triage",
        "strategy.spec",
        "idle",
    ] {
        cursor(&root, state, None);
        let out = turn(&root);
        let mut lines = out.lines();
        let nudge = lines.next().unwrap();
        let level = lines.next().unwrap();
        let route = nudge.split("one of: ").nth(1).unwrap();
        assert_eq!(
            level.split("transition: ").nth(1).unwrap(),
            route,
            "{state}"
        );
    }

    // A building state legitimately churns src: no nudge.
    cursor(&root, "feature.impl", Some("auth"));
    assert!(!turn(&root).contains("vibe-drift"));
}

#[test]
fn prompt_standing_rules_follow_vibe_json() {
    let root = flow_root("prompt-config");
    cursor(&root, "feature.design", Some("auth"));
    fs::write(
        root.join("vibe.json"),
        r#"{"channels":{"user-prompt":{"add":["repo.rule"],"remove":["style.ste100"]}},
            "blocks":{"repo.rule":{"summary":"rule: state is {{state}} for {{feature}}"}}}"#,
    )
    .unwrap();
    let _ = turn(&root);
    let out = turn(&root);
    assert_eq!(
        out,
        "state=feature.design · transition: vibe flow state set feature.plan | vibe flow state set idle\nrule: state is feature.design for auth\n"
    );
}

#[test]
fn prompt_event_channel_renders_only_on_an_event_turn() {
    let root = flow_root("prompt-event");
    cursor(&root, "feature.design", Some("auth"));
    fs::write(
        root.join("vibe.json"),
        r#"{"channels":{"user-prompt.event":{"add":["repo.ev"]}},
            "blocks":{"repo.ev":{"summary":"event: something happened"}}}"#,
    )
    .unwrap();
    let _ = turn(&root);
    assert!(!turn(&root).contains("event: something"));
    fs::write(warn_log(&root), "guard: x\n").unwrap();
    let out = turn(&root);
    assert!(
        out.contains("event: something happened\n") && out.contains("vibe-warn: guard: x\n"),
        "{out}"
    );
}

#[test]
fn prompt_never_blocks_and_survives_junk_stdin() {
    let root = flow_root("prompt-junk");
    cursor(&root, "feature.design", Some("auth"));
    for stdin in [&b""[..], b"not json", b"[1,2]", b"\xff\xfe"] {
        let out = prompt(&paths_for(&root), stdin);
        assert_eq!(out.code, 0);
        assert!(out.stdout.contains("state=feature.design"));
    }
    // A corrupt cursor degrades to idle, never an error.
    support::write_cursor(&root, "{not json");
    let out = prompt(&paths_for(&root), b"{}");
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("state=idle"), "{}", out.stdout);
}

#[test]
fn prompt_text_never_cites_the_retired_commands() {
    let root = flow_root("prompt-strings");
    for state in [
        "idle",
        "feature.design",
        "feature.plan",
        "quick.fix",
        "setup.apply",
    ] {
        cursor(&root, state, Some("auth"));
        let out = turn(&root);
        assert!(!out.contains("set-state.sh"), "{state}: {out}");
        assert!(!out.contains("cli.mjs"), "{state}: {out}");
    }
}

#[test]
fn quick_fix_gets_the_conduct_line() {
    let root = flow_root("quick-conduct");
    let dir = root.join(".agents/flow/content/blocks/flow");
    fs::create_dir_all(&dir).unwrap();
    fs::copy(
        support::manifest().join("../../flow/content/blocks/flow/conduct.md"),
        dir.join("conduct.md"),
    )
    .unwrap();
    cursor(&root, "quick.fix", None);
    let out = turn(&root);
    assert!(out.contains("conduct: dispatch"), "{out}");
}

// -- the session on the ledger ------------------------------------------------

const MOVE: &str = "{\"ts\":\"2026-01-01T00:00:00Z\",\"kind\":\"transition\",\"from\":\"idle\",\"to\":\"quick.fix\",\"feature\":null,\"session\":\"first\"}\n";

fn ledger_file(root: &Path) -> PathBuf {
    root.join(".vibe/run/flow/ledger.jsonl")
}

fn ledger(root: &Path) -> String {
    fs::read_to_string(ledger_file(root)).unwrap_or_default()
}

fn turn_in(root: &Path, env: &MapEnv, payload: &str) {
    let paths = FlowPaths::resolve(Some(root), None, root, env);
    let out = prompt(&paths, payload.as_bytes());
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
}

/// The sessions the hook lines name, in order.
fn sessions(root: &Path) -> Vec<String> {
    ledger(root)
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|line| line["kind"] == "hook")
        .map(|line| {
            assert!(line["from"].is_null() && line["to"].is_null(), "{line}");
            assert_eq!(line["ts"].as_str().map(str::len), Some(20), "{line}");
            line["session"].as_str().unwrap().to_string()
        })
        .collect()
}

#[test]
fn a_new_session_on_active_work_is_recorded_once() {
    let root = flow_root("prompt-session");
    cursor(&root, "quick.fix", None);
    fs::write(ledger_file(&root), MOVE).unwrap();
    let env = MapEnv::new(&[("CLAUDE_CODE_SESSION_ID", "from-env")]);

    // The transition line already names this one.
    turn_in(&root, &env, r#"{"session_id":"first"}"#);
    assert_eq!(ledger(&root), MOVE);

    // The payload wins over the variable; a second turn adds nothing.
    turn_in(&root, &env, r#"{"session_id":"second"}"#);
    turn_in(&root, &env, r#"{"session_id":"second"}"#);
    assert_eq!(sessions(&root), ["second"]);

    // Without a payload id the variable names the session.
    turn_in(&root, &env, "{}");
    turn_in(&root, &env, "not json");
    assert_eq!(sessions(&root), ["second", "from-env"]);
}

#[test]
fn a_session_seen_only_in_earlier_work_is_recorded_again() {
    let root = flow_root("prompt-session-cycle");
    cursor(&root, "quick.fix", None);
    let back = MOVE.replace(
        r#""from":"idle","to":"quick.fix""#,
        r#""from":"quick.fix","to":"idle""#,
    );
    let next = MOVE.replace("first", "other");
    fs::write(ledger_file(&root), format!("{MOVE}{back}{next}")).unwrap();
    turn_in(&root, &MapEnv::new(&[]), r#"{"session_id":"first"}"#);
    assert_eq!(sessions(&root), ["first"]);
}

#[test]
fn work_without_a_ledger_gets_the_session() {
    let root = flow_root("prompt-session-no-ledger");
    cursor(&root, "quick.fix", None);
    turn_in(&root, &MapEnv::new(&[]), r#"{"session_id":"only"}"#);
    assert_eq!(sessions(&root), ["only"]);
}

#[test]
fn an_unsafe_session_id_adds_no_line() {
    let root = flow_root("prompt-session-unsafe");
    cursor(&root, "quick.fix", None);
    let env = MapEnv::new(&[("CLAUDE_CODE_SESSION_ID", "from-env")]);
    turn_in(&root, &env, r#"{"session_id":"../x"}"#);
    turn_in(
        &root,
        &MapEnv::new(&[("CLAUDE_CODE_SESSION_ID", "a/b")]),
        "{}",
    );
    turn_in(&root, &MapEnv::new(&[]), "{}");
    assert_eq!(ledger(&root), "");
}

#[test]
fn an_idle_or_missing_flow_records_nothing() {
    let env = MapEnv::new(&[]);
    let payload = r#"{"session_id":"s"}"#;

    let idle = flow_root("prompt-session-idle");
    cursor(&idle, "idle", None);
    turn_in(&idle, &env, payload);
    assert!(!ledger_file(&idle).exists());
    write_cursor(&idle, "{not json");
    turn_in(&idle, &env, payload);
    assert!(!ledger_file(&idle).exists());

    let guest = vibe_core::testscratch::scratch("vibe-flow", "prompt-session-guest");
    turn_in(&guest, &env, payload);
    assert!(!guest.join(".vibe").exists(), "a guest got a trace of vibe");
}

#[cfg(unix)]
#[test]
fn a_session_line_is_never_written_through_a_link() {
    let root = flow_root("prompt-session-link");
    let outside = vibe_core::testscratch::scratch("vibe-flow", "prompt-session-link-outside");
    let keeper = outside.join("keeper.jsonl");
    fs::write(&keeper, "keep\n").unwrap();
    cursor(&root, "quick.fix", None);
    std::os::unix::fs::symlink(&keeper, ledger_file(&root)).unwrap();
    turn_in(&root, &MapEnv::new(&[]), r#"{"session_id":"s"}"#);
    assert_eq!(fs::read_to_string(&keeper).unwrap(), "keep\n");
}

#[test]
fn a_session_line_never_rotates_the_ledger() {
    let root = flow_root("prompt-session-full");
    cursor(&root, "quick.fix", None);
    let full = format!("{MOVE}{}\n", "x".repeat(5 * 1024 * 1024));
    fs::write(ledger_file(&root), &full).unwrap();
    turn_in(&root, &MapEnv::new(&[]), r#"{"session_id":"late"}"#);
    assert!(!root.join(".vibe/run/flow/ledger.jsonl.1").exists());
    assert!(ledger(&root).starts_with(MOVE), "the cycle start was lost");
}

// -- session start ------------------------------------------------------------

#[test]
fn session_start_emits_doctrine() {
    let root = flow_root("session-doctrine");
    cursor(&root, "feature.plan", Some("auth"));
    let out = session_start(&paths_for(&root), br#"{"source":"startup"}"#);
    assert_eq!(out.code, 0);
    assert!(
        out.stdout.starts_with("vibe flow — working model."),
        "{}",
        out.stdout
    );
    for fact in [
        "feature.plan>feature.impl",
        "feature.verify>feature.compound",
        "strategy.brainstorm>strategy.spec",
        "lessons.md",
        ".vibe/run/flow/state.json",
        "vibe flow state set",
        "vibe flow policy decide",
    ] {
        assert!(out.stdout.contains(fact), "{fact}: {}", out.stdout);
    }
    // No live state rides the doctrine (a resumed session replays it stale): the
    // output is exactly the skill's doctrine block, whatever the cursor says.
    assert_eq!(
        out.stdout,
        vibe_flow::doctrine::run(&paths_for(&root)).stdout
    );
    assert!(!out.stdout.contains("state="), "{}", out.stdout);
    assert!(!out.stdout.contains("auth"), "{}", out.stdout);
}

#[test]
fn session_start_appends_the_session_start_channel() {
    let root = flow_root("session-channel");
    fs::write(
        root.join("vibe.json"),
        r#"{"channels":{"session-start":{"add":["repo.evidence"]}},
            "blocks":{"repo.evidence":{"summary":"evidence: run the suite before claiming done"}}}"#,
    )
    .unwrap();
    let out = session_start(&paths_for(&root), br#"{"source":"startup"}"#);
    assert!(
        out.stdout
            .ends_with("\nevidence: run the suite before claiming done\n"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.starts_with("vibe flow — working model."));
    // compact and clear carry the same content as a fresh start.
    for source in ["compact", "clear"] {
        let again = session_start(
            &paths_for(&root),
            format!("{{\"source\":\"{source}\"}}").as_bytes(),
        );
        assert_eq!(again.stdout, out.stdout, "{source}");
    }
}

#[test]
fn session_start_resume_emits_staleness_only() {
    let root = flow_root("session-resume");
    cursor(&root, "feature.plan", Some("auth"));
    fs::write(
        root.join("vibe.json"),
        r#"{"channels":{"session-start":{"add":["repo.evidence"]}},
            "blocks":{"repo.evidence":{"summary":"evidence: run the suite"}}}"#,
    )
    .unwrap();
    let out = session_start(&paths_for(&root), br#"{"source":"resume"}"#);
    assert_eq!(out.code, 0);
    assert_eq!(
        out.stdout,
        "vibe flow: session resumed — the doctrine and rules replayed from the session start may be stale; the per-turn `state=` line is the live cursor.\n"
    );
}

#[test]
fn session_start_without_flow_is_empty() {
    let root = support::scratch("session-none");
    let out = session_start(&paths_for(&root), br#"{"source":"startup"}"#);
    assert_eq!(out.code, 0);
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let out = session_start(&paths_for(&root), br#"{"source":"resume"}"#);
    assert!(
        out.stdout.is_empty(),
        "resume in a flow-less repo is silent"
    );
}

#[test]
fn session_start_survives_junk_stdin() {
    let root = flow_root("session-junk");
    for stdin in [&b""[..], b"not json", b"[]"] {
        let out = session_start(&paths_for(&root), stdin);
        assert_eq!(out.code, 0);
        assert!(out.stdout.starts_with("vibe flow — working model."));
    }
}

// -- the edge marker across sessions ------------------------------------------

#[test]
fn session_start_startup_resets_edge_marker() {
    let root = flow_root("session-reset");
    cursor(&root, "feature.design", Some("auth"));
    assert!(turn(&root).contains("skill=task"), "edge on the first turn");
    assert!(!turn(&root).contains("skill=task"), "consumed");
    assert!(root.join(".vibe/run/last-inject").is_file());

    // A new session (startup, clear or compact) at the unchanged cursor.
    for source in ["startup", "clear", "compact"] {
        let _ = turn(&root);
        assert!(root.join(".vibe/run/last-inject").is_file());
        let out = session_start(
            &paths_for(&root),
            format!("{{\"source\":\"{source}\"}}").as_bytes(),
        );
        assert_eq!(out.code, 0);
        assert!(
            !root.join(".vibe/run/last-inject").exists(),
            "{source} must reset the marker"
        );
        // The orders re-emit once, then stay quiet again.
        let first = turn(&root);
        assert!(
            first.contains("write docs/superpowers/specs/*-auth-design.md"),
            "{source}: {first}"
        );
        assert!(!turn(&root).contains("skill=task"), "{source}: repeated");
    }

    // An absent or unreadable source is not a resume: it resets too.
    let _ = turn(&root);
    let _ = session_start(&paths_for(&root), b"not json");
    assert!(!root.join(".vibe/run/last-inject").exists());
}

#[test]
fn session_start_resume_keeps_edge_marker() {
    let root = flow_root("session-resume-keeps");
    cursor(&root, "feature.design", Some("auth"));
    let _ = turn(&root);
    let before = fs::read(root.join(".vibe/run/last-inject")).unwrap();
    let out = session_start(&paths_for(&root), br#"{"source":"resume"}"#);
    assert_eq!(out.code, 0);
    assert_eq!(
        fs::read(root.join(".vibe/run/last-inject")).unwrap(),
        before
    );
    assert!(
        !turn(&root).contains("skill=task"),
        "resume must not re-emit"
    );
}

#[cfg(unix)]
#[test]
fn session_start_never_resets_through_a_link() {
    let root = flow_root("session-reset-link");
    cursor(&root, "feature.design", Some("auth"));
    let elsewhere = support::scratch("session-reset-link-target");
    fs::create_dir_all(elsewhere.join("run")).unwrap();
    fs::write(elsewhere.join("run/last-inject"), "feature.design auth\n").unwrap();
    fs::remove_dir_all(root.join(".vibe")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, root.join(".vibe")).unwrap();
    let _ = session_start(&paths_for(&root), br#"{"source":"startup"}"#);
    assert!(
        elsewhere.join("run/last-inject").is_file(),
        "reset the marker through a linked .vibe"
    );
}
