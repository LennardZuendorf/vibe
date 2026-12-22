//! The runtime lock, and what the removed v2 runtime left in a repository.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use serde_json::Value;
use std::{ffi::OsString, fs, path::Path};
use vibe_flow::{cli, paths::Env};
struct Empty;
impl Env for Empty {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
}
fn root() -> vibe_core::testscratch::Scratch {
    let p = vibe_core::testscratch::scratch("vibe-flow", "runtime");
    fs::create_dir_all(p.join(".agents/flow")).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/state-machine.json"),
        p.join(".agents/flow/state-machine.json"),
    )
    .unwrap();
    // The guard and the Stop gate act only where the policy data exists.
    fs::create_dir_all(p.join(".agents/flow/content")).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/content/policy.json"),
        p.join(".agents/flow/content/policy.json"),
    )
    .unwrap();
    p
}
fn run(p: &Path, args: &[&str]) -> (u8, String, String) {
    let a: Vec<OsString> = ["vibe-flow"]
        .into_iter()
        .chain(args.iter().copied())
        .map(Into::into)
        .collect();
    let (c, o, e) = cli::run(p, &a, &Empty);
    (
        c,
        String::from_utf8(o).unwrap(),
        String::from_utf8(e).unwrap(),
    )
}
fn paths(p: &Path) -> vibe_flow::paths::FlowPaths {
    vibe_flow::paths::FlowPaths::resolve(Some(p), None, p, &Empty)
}

const EDIT: &[u8] = b"{\"tool_name\":\"Edit\",\"tool_input\":{\"file_path\":\"src/a.rs\"}}";
/// The shape `state upgrade` of 0.9.0 wrote.
const V2: &str = r#"{"v":2,"run_id":"run-1","revision":3,"flow":"feature","phase":"verify","feature":"demo","updated":"2026-11-11T10:00:00Z","plan_digest":"plan-a","scope_digest":"scope-a","task_state":{},"evidence_refs":[]}"#;

fn stranded_records(p: &Path) {
    let run_dir = p.join(".vibe/run/flow/runs/run-1");
    fs::create_dir_all(&run_dir).unwrap();
    fs::write(run_dir.join("legacy.json"), "{}").unwrap();
}

fn adopted(p: &Path) -> std::path::PathBuf {
    stranded_records(p);
    let cursor = p.join(".vibe/run/flow/state.json");
    fs::write(&cursor, V2).unwrap();
    cursor
}

/// One line, naming the way out.
fn one_clear_line(text: &str) {
    assert_eq!(text.trim_end().lines().count(), 1, "{text}");
    assert!(text.contains("vibe flow state set idle"), "{text}");
}

#[test] // Task 5: a present busy lock prevents every cursor write.
fn concurrent_writer_is_refused_and_leaves_cursor_unchanged() {
    let p = root();
    fs::create_dir_all(p.join(".vibe/run/flow")).unwrap();
    fs::write(p.join(".vibe/run/flow/runtime.lock"), "foreign").unwrap();
    for target in ["idle", "quick.triage"] {
        assert_ne!(run(&p, &["state", "set", target]).0, 0);
    }
    assert!(!p.join(".vibe/run/flow/state.json").exists());
}

#[test] // #266: records of the removed runtime beside no cursor or a v1 cursor stop nothing.
fn leftover_records_do_not_stop_any_command() {
    let p = root();
    stranded_records(&p);
    for target in ["quick.triage", "quick.fix"] {
        let r = run(&p, &["state", "set", target]);
        assert_eq!(r.0, 0, "{r:?}");
        assert_eq!(vibe_flow::hook::guard(&paths(&p), EDIT).code, 0);
        assert_eq!(vibe_flow::hook::stop(&paths(&p), b"{}").code, 0);
        assert!(run(&p, &["status"]).1.contains(target));
    }
    assert!(p.join(".vibe/run/flow/runs/run-1/legacy.json").is_file());
}

#[test] // #266: hooks fail open on a leftover v2 cursor; every reader gives one clear line.
fn leftover_v2_cursor_never_locks_the_repository() {
    let p = root();
    let cursor = adopted(&p);
    assert_eq!(vibe_flow::hook::guard(&paths(&p), EDIT).code, 0);
    let stop = vibe_flow::hook::stop(&paths(&p), b"{}");
    assert_eq!(stop.code, 0);
    one_clear_line(&stop.stderr);
    let prompt = vibe_flow::inject::prompt(&paths(&p), b"{}");
    assert_eq!(prompt.code, 0);
    one_clear_line(&prompt.stdout);
    let orders = run(&p, &["orders"]);
    assert_eq!(orders.0, 0);
    one_clear_line(&orders.1);
    let status = run(&p, &["status"]);
    assert_eq!(status.0, 0);
    assert!(status.1.contains("vibe flow state set idle"), "{status:?}");
    let dispatch = run(&p, &["dispatch"]);
    assert_eq!(dispatch.0, 0);
    one_clear_line(&dispatch.1);
    for args in [&["state", "get"][..], &["state", "set", "quick.triage"]] {
        let r = run(&p, args);
        assert_eq!(r.0, 1, "{args:?} {r:?}");
        one_clear_line(&r.2);
    }
    assert_eq!(fs::read_to_string(&cursor).unwrap(), V2);
}

#[test] // #266: hooks of an older install must never read a removed command as a block (2).
fn removed_commands_do_not_answer_with_the_block_code() {
    let p = root();
    for name in [
        "upgrade",
        "transition",
        "task-result",
        "recover",
        "candidate",
        "guided",
    ] {
        assert_eq!(run(&p, &["state", name]).0, 1, "{name}");
    }
}

#[test] // #264: `set idle` is the way out of records without a cursor.
fn set_idle_recovers_from_stranded_records() {
    let p = root();
    stranded_records(&p);
    let r = run(&p, &["state", "set", "idle"]);
    assert_eq!(r.0, 0, "{r:?}");
    assert!(!p.join(".vibe/run/flow/runs").exists());
    let r = run(&p, &["state", "set", "quick.triage"]);
    assert_eq!(r.0, 0, "{r:?}");
}

#[test] // #264: idle aborts an adopted run too, and keeps its records.
fn set_idle_retires_an_adopted_runtime() {
    for damaged in [None, Some("broken")] {
        let p = root();
        let cursor = adopted(&p);
        if let Some(bytes) = damaged {
            fs::write(&cursor, bytes).unwrap();
        }
        let before = fs::read(&cursor).unwrap();
        let r = run(&p, &["state", "set", "idle"]);
        assert_eq!(r.0, 0, "{r:?}");
        let now: Value = serde_json::from_slice(&fs::read(&cursor).unwrap()).unwrap();
        assert_eq!((now["phase"].as_str(), now.get("v")), (Some("idle"), None));
        let retired = fs::read_dir(p.join(".vibe/run/flow"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|d| {
                d.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("retired-")
            })
            .expect("retired records");
        assert_eq!(fs::read(retired.join("cursor.json")).unwrap(), before);
        assert!(retired.join("runs/run-1/legacy.json").is_file());
    }
}
