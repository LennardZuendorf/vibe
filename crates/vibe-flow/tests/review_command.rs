#![allow(clippy::unwrap_used, clippy::expect_used)]
//! vibe-review/10: `vibe-flow review` end to end through the built binary and
//! the fake host installed as `claude`. Exit statuses are 0 clean, 1 blocking,
//! 2 usage, 3 incomplete.
mod support;

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=tester",
            "-c",
            "user.email=tester@example.com",
        ])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn make_repo(base: &Path) -> PathBuf {
    let root = base.join("repo");
    fs::create_dir_all(root.join("src")).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    fs::write(root.join("src/lib.rs"), "pub fn one() {}\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "initial"]);
    git(&root, &["checkout", "-q", "-b", "feature"]);
    fs::write(root.join("src/lib.rs"), "pub fn one() { /* changed */ }\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "change the library"]);
    fs::canonicalize(&root).unwrap()
}

fn wrap(answer: &Value) -> String {
    json!({"type":"result","subtype":"success","is_error":false,"result": answer.to_string()})
        .to_string()
}

struct Fx {
    base: vibe_core::testscratch::Scratch,
    repo: PathBuf,
    state: PathBuf,
    store: PathBuf,
    bin: PathBuf,
    host: PathBuf,
}

impl Fx {
    fn new(tag: &str) -> Fx {
        let base = vibe_core::testscratch::scratch("vibe-cmd", tag);
        let repo = make_repo(&base);
        let (state, store, bin, host) = (
            base.join("state"),
            base.join("store"),
            base.join("bin"),
            base.join("host"),
        );
        for d in [&state, &store, &bin, &host] {
            fs::create_dir_all(d).unwrap();
        }
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/fakehost");
        fs::copy(&fake, bin.join("claude")).unwrap();
        let fx = Fx {
            base,
            repo,
            state,
            store,
            bin,
            host,
        };
        fx.settings(json!({"skip_without_requirements": true}));
        fx
    }

    fn settings(&self, review: Value) {
        fs::write(
            self.store.join("store.json"),
            json!({"v": 1, "review": review}).to_string(),
        )
        .unwrap();
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.host.join(name), text).unwrap();
    }

    fn script(&self, name: &str, a: &Value) {
        self.put(name, &wrap(a));
    }

    fn cmd(&self) -> Command {
        let local = self.bin.join("vibe-flow");
        let binary = if local.exists() {
            local.as_path()
        } else {
            Path::new(env!("CARGO_BIN_EXE_vibe-flow"))
        };
        let mut c = Command::new(binary);
        c.env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env("HOME", &*self.base)
            .env("VIBE_STATE", &self.state)
            .env("VIBE_STORE", &self.store)
            .env("VIBE_FAKEHOST_MODE", "script")
            .env("VIBE_FAKEHOST_DIR", &self.host)
            .current_dir(&self.repo)
            .stdin(Stdio::null());
        c
    }

    fn flow(&self, args: &[&str]) -> Output {
        self.cmd()
            .arg("--root")
            .arg(&self.repo)
            .args(args)
            .output()
            .unwrap()
    }

    fn review(&self, extra: &[&str]) -> Output {
        let mut args = vec!["review", "--host", "claude", "--base", "main"];
        args.extend_from_slice(extra);
        self.flow(&args)
    }

    fn cursor(&self, flow: &str, phase: &str, feature: Option<&str>) {
        let body = json!({"flow": flow, "phase": phase, "feature": feature, "updated": "2026-01-01T00:00:00Z"});
        support::write_cursor(&self.repo, &body.to_string());
    }

    fn starts(&self) -> usize {
        fs::read_to_string(self.host.join("starts.log")).map_or(0, |t| t.lines().count())
    }

    fn reviews(&self) -> PathBuf {
        self.repo.join(".vibe/run/flow/reviews")
    }

    fn touch_source(&self, n: u32) {
        fs::write(
            self.repo.join("src/lib.rs"),
            format!("pub fn one() {{ /* edit {n} */ }}\n"),
        )
        .unwrap();
    }
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn json_of(o: &Output) -> Value {
    serde_json::from_str(&out(o)).unwrap_or_else(|e| panic!("{e}: {}", out(o)))
}

fn finding(id: &str, severity: &str) -> Value {
    json!({
        "id": id, "severity": severity, "category": "correctness",
        "summary": format!("summary of {id}"),
        "evidence": [{"file": "src/lib.rs", "line": 1}]
    })
}

fn blocking(fx: &Fx) {
    fx.script("s2", &json!({"findings": [finding("f-block", "must_fix")]}));
    fx.script("verify", &json!({"verdict": "confirmed"}));
}

// ------------------------------------------------------------------ exits

#[test]
fn command_clean_run_exits_0_with_a_short_summary() {
    let fx = Fx::new("clean");
    let o = fx.review(&[]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let text = out(&o);
    assert!(text.starts_with("review: passed\n"), "{text}");
    assert!(text.contains("run: rev-"), "{text}");
    assert!(text.contains("S-3 skipped (one worktree)"), "{text}");
    assert!(
        text.contains("report: .vibe/run/flow/reviews/rev-"),
        "{text}"
    );
    assert!(
        fx.repo
            .join(
                text.lines()
                    .find_map(|l| l.strip_prefix("report: "))
                    .unwrap()
            )
            .is_file()
    );
}

#[test]
fn command_blocking_run_exits_1() {
    let fx = Fx::new("blocking");
    blocking(&fx);
    let o = fx.review(&[]);
    assert_eq!(code(&o), 1, "{} {}", out(&o), err(&o));
    assert!(out(&o).starts_with("review: gaps_found\n"), "{}", out(&o));
    assert!(out(&o).contains("1 confirmed"), "{}", out(&o));
}

#[test]
fn command_incomplete_run_exits_3() {
    let fx = Fx::new("incomplete");
    fx.put("s2.exit", "3");
    let o = fx.review(&[]);
    assert_eq!(code(&o), 3, "{} {}", out(&o), err(&o));
    let text = out(&o);
    assert!(text.starts_with("review: human_needed\n"), "{text}");
    assert!(text.contains("S-2 could_not_run"), "{text}");
}

#[test]
fn command_json_prints_the_result_with_the_report_path() {
    let fx = Fx::new("json");
    blocking(&fx);
    let o = fx.review(&["--json"]);
    assert_eq!(code(&o), 1);
    let v = json_of(&o);
    assert_eq!(v["verdict"], "gaps_found");
    assert_eq!(v["findings"][0]["id"], "f-block");
    assert!(v["report"].as_str().unwrap().ends_with("report.md"));
    assert_eq!(v["v"], 1);
    // `--json` before the subcommand means the same.
    fx.touch_source(1);
    let o = fx.flow(&["--json", "review", "--host", "claude", "--base", "main"]);
    assert_eq!(json_of(&o)["verdict"], "gaps_found");
}

#[test]
fn command_usage_errors_exit_2_not_1() {
    let fx = Fx::new("usage");
    for args in [
        vec!["review", "--host", "claude", "--base", "main", "--bogus"],
        vec!["review", "--base", "main", "--host"],
        vec!["review", "--host", "nope", "--base", "main"],
        vec!["review", "--host", "claude", "--base", "main", "stray"],
        vec![
            "review",
            "--host",
            "claude",
            "--base",
            "main",
            "--record=yes",
        ],
        vec![
            "review", "--host", "claude", "--base", "main", "--wait", "3",
        ],
        vec!["review", "fetch"],
        vec!["review", "fetch", "rev-0123456789ab-1", "--wait", "soon"],
        vec!["review", "fetch", "rev-0123456789ab-1", "--host", "claude"],
        vec![
            "review", "start", "--host", "claude", "--base", "main", "--wait", "1",
        ],
        vec!["review", "fetch", "not-a-run-id"],
        vec!["review", "fetch", "rev-0123456789ab-1"],
    ] {
        let o = fx.flow(&args);
        assert_eq!(code(&o), 2, "{args:?}: {} {}", out(&o), err(&o));
        assert!(
            err(&o).contains("vibe-flow review"),
            "{args:?}: {}",
            err(&o)
        );
    }
    assert_eq!(fx.starts(), 0, "a usage error starts no agent");
    // No host named and none inferable: the refusal lists the candidates.
    let o = fx.flow(&["review", "--base", "main"]);
    assert_eq!(code(&o), 2, "{}", err(&o));
    for id in ["claude", "opencode", "codex", "droid"] {
        assert!(err(&o).contains(id), "{}", err(&o));
    }
    // An unrelated clap error still answers 1: only `review` is special.
    assert_eq!(code(&fx.flow(&["state", "bogus"])), 1);
    // Help is not an error.
    let o = fx.flow(&["review", "--help"]);
    assert_eq!(code(&o), 0);
    assert!(out(&o).contains("usage: vibe-flow review"));
}

#[test]
fn command_host_is_inferred_from_the_environment() {
    let fx = Fx::new("infer");
    let o = fx
        .cmd()
        .env("CLAUDECODE", "1")
        .args(["--root"])
        .arg(&fx.repo)
        .args(["review", "--base", "main"])
        .output()
        .unwrap();
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
}

#[test]
fn command_default_base_finds_main() {
    let fx = Fx::new("base");
    let o = fx.flow(&["review", "--host", "claude"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let o = fx.flow(&[
        "review",
        "--host",
        "claude",
        "--base",
        "no-such-ref",
        "--json",
    ]);
    assert_eq!(code(&o), 2, "{}", err(&o));
}

// ------------------------------------------------------------ start, fetch

#[test]
fn command_start_returns_at_once_and_fetch_wait_reaches_done() {
    let fx = Fx::new("start");
    fx.put("delay.s2", "3");
    let began = Instant::now();
    let o = fx.review_start(&[]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "start waited for the review: {:?}",
        began.elapsed()
    );
    let id = json_of(&o)["run_id"].as_str().unwrap().to_string();
    assert!(id.starts_with("rev-"));
    let running = json_of(&fx.flow(&["review", "fetch", &id]));
    assert_eq!(running["state"], "running", "{running}");
    assert!(running["verdict"].is_null());
    let o = fx.flow(&["review", "fetch", &id, "--wait", "60"]);
    assert_eq!(code(&o), 0);
    let done = json_of(&o);
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["verdict"], "passed");
    assert!(done["report"].as_str().unwrap().ends_with("report.md"));
    // The handoff file does not outlive the start.
    let leftovers: Vec<_> = fs::read_dir(fx.reviews())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("handoff-"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn command_start_of_an_unchanged_candidate_returns_the_existing_run() {
    let fx = Fx::new("start-existing");
    let first = fx.review(&["--json"]);
    let id = json_of(&first)["run_id"].as_str().unwrap().to_string();
    let starts = fx.starts();
    let o = fx.review_start(&[]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(json_of(&o)["run_id"], id.as_str());
    assert_eq!(fx.starts(), starts, "no agent for an unchanged candidate");
}

#[test]
fn command_start_surfaces_a_refusal_from_the_background_run() {
    let fx = Fx::new("start-refuse");
    let o = fx.flow(&[
        "review",
        "start",
        "--host",
        "claude",
        "--base",
        "no-such-ref",
    ]);
    assert_eq!(code(&o), 2, "{} {}", out(&o), err(&o));
    assert!(err(&o).contains("no-such-ref"), "{}", err(&o));
}

#[test]
fn command_start_forwards_its_options_to_the_background_run() {
    let fx = Fx::new("start-options");
    fx.cursor("feature", "verify", Some("login"));
    let o = fx.review_start(&["--record", "--continue", "--feature", "login"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let id = json_of(&o)["run_id"].as_str().unwrap().to_string();
    let done = json_of(&fx.flow(&["review", "fetch", &id, "--wait", "60"]));
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["feature"], "login");
    assert_eq!(done["explicit"], true, "--continue reached the run");
    let text =
        fs::read_to_string(fx.repo.join(".vibe/run/flow/evidence/feature-login.md")).unwrap();
    assert!(text.contains(&format!("run: {id}")), "{text}");
}

impl Fx {
    fn review_start(&self, extra: &[&str]) -> Output {
        let mut args = vec!["review", "start", "--host", "claude", "--base", "main"];
        args.extend_from_slice(extra);
        self.flow(&args)
    }
}

// ----------------------------------------------------- report only (R9)

#[test]
fn command_blocking_run_leaves_the_cursor_and_the_candidate_alone() {
    let fx = Fx::new("report-only");
    fx.cursor("feature", "verify", Some("login"));
    blocking(&fx);
    let cursor_path = fx.repo.join(".vibe/run/flow/state.json");
    let cursor_before = fs::read(&cursor_path).unwrap();
    let candidate_before = vibe_flow::candidate::snapshot(&fx.repo).unwrap();
    let status_before = git_status(&fx.repo);
    let o = fx.review(&[]);
    assert_eq!(code(&o), 1, "{} {}", out(&o), err(&o));
    assert_eq!(
        fs::read(&cursor_path).unwrap(),
        cursor_before,
        "cursor bytes"
    );
    assert_eq!(
        vibe_flow::candidate::snapshot(&fx.repo).unwrap(),
        candidate_before,
        "candidate digest"
    );
    assert_eq!(git_status(&fx.repo), status_before, "source tree");
}

fn git_status(root: &Path) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v1", "--untracked-files=all"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| !l.contains(".vibe/"))
        .collect::<Vec<_>>()
        .join("\n")
}

// --------------------------------------------------------------- run cap

#[test]
fn command_sixth_automatic_run_stops_with_the_reason() {
    let fx = Fx::new("cap");
    for n in 1..=5 {
        fx.touch_source(n);
        let o = fx.review(&["--feature", "login"]);
        assert_eq!(code(&o), 0, "run {n}: {} {}", out(&o), err(&o));
    }
    let starts = fx.starts();
    fx.touch_source(6);
    let o = fx.review(&["--feature", "login"]);
    assert_eq!(code(&o), 3, "{} {}", out(&o), err(&o));
    assert!(err(&o).contains("stopped"), "{}", err(&o));
    assert!(err(&o).contains("--continue"), "{}", err(&o));
    assert!(err(&o).contains("5 automatic reviews"), "{}", err(&o));
    assert_eq!(fx.starts(), starts, "the stopped run started no agent");
    // An explicit instruction goes on.
    let o = fx.review(&["--feature", "login", "--continue"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    // Another feature has its own count.
    fx.touch_source(7);
    let o = fx.review(&["--feature", "other"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
}

// ------------------------------------------------- record and the cursor

#[test]
fn command_record_outside_a_verify_state_exits_2_and_writes_nothing() {
    let fx = Fx::new("record-refuse");
    let evidence = fx.repo.join(".vibe/run/flow/evidence");
    // No cursor at all is idle.
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 2, "{} {}", out(&o), err(&o));
    assert!(
        err(&o).contains("feature.verify or quick.verify"),
        "{}",
        err(&o)
    );
    assert!(err(&o).contains("idle"), "{}", err(&o));
    // An impl cursor is no better.
    fx.cursor("feature", "impl", Some("login"));
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("feature.impl"), "{}", err(&o));
    assert!(!evidence.exists());
    assert_eq!(fx.starts(), 0, "the refusal starts no agent");
    // An unreadable cursor refuses too, naming the problem.
    support::write_cursor(&fx.repo, "{not json");
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("cursor"), "{}", err(&o));
    // Without --record the same cursor is not an obstacle.
    fx.cursor("feature", "impl", Some("login"));
    assert_eq!(code(&fx.review(&[])), 0);
    assert!(!evidence.exists(), "no --record, no evidence");
}

#[test]
fn command_start_record_refusals_relay_the_reason_with_exit_2() {
    let fx = Fx::new("start-record-refuse");
    let base = ["review", "start", "--host", "claude", "--base", "main"];
    let run = |extra: &[&str]| {
        let mut args = base.to_vec();
        args.extend_from_slice(extra);
        fx.flow(&args)
    };
    fx.cursor("feature", "impl", Some("login"));
    let o = run(&["--record"]);
    assert_eq!(code(&o), 2, "{} {}", out(&o), err(&o));
    assert!(err(&o).contains("feature.impl"), "{}", err(&o));
    assert!(!err(&o).contains("before creating a run"), "{}", err(&o));
    fx.cursor("feature", "verify", Some("login"));
    let o = run(&["--record", "--feature", "other"]);
    assert_eq!(code(&o), 2, "{} {}", out(&o), err(&o));
    assert!(err(&o).contains("active feature login"), "{}", err(&o));
    assert!(!err(&o).contains("before creating a run"), "{}", err(&o));
    assert_eq!(fx.starts(), 0, "a refusal starts no agent");
}

#[test]
fn command_record_in_a_verify_state_writes_the_derived_evidence() {
    let fx = Fx::new("record");
    fx.cursor("feature", "verify", Some("login"));
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let file = fx.repo.join(".vibe/run/flow/evidence/feature-login.md");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("verdict: passed"), "{text}");
    assert!(text.contains("run: rev-"), "{text}");
    assert!(text.contains("candidate: git-object:"), "{text}");
    // Blocking findings are recorded as such: the verdict is derived, not chosen.
    fx.touch_source(1);
    blocking(&fx);
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 1);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("verdict: gaps_found"), "{text}");
    // A feature that is not the active one cannot be recorded.
    fx.touch_source(2);
    let o = fx.review(&["--record", "--feature", "other"]);
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("active feature login"), "{}", err(&o));
    // quick.verify records quick.md.
    fx.cursor("quick", "verify", None);
    fx.touch_source(3);
    let o = fx.review(&["--record"]);
    assert_eq!(code(&o), 1, "{} {}", out(&o), err(&o));
    let quick = fs::read_to_string(fx.repo.join(".vibe/run/flow/evidence/quick.md")).unwrap();
    assert!(quick.contains("verdict: gaps_found"), "{quick}");
}

#[test]
fn command_feature_defaults_to_the_cursor_and_a_flag_overrides_it() {
    let fx = Fx::new("feature");
    fx.cursor("feature", "impl", Some("login"));
    let o = fx.review(&["--json"]);
    let id = json_of(&o)["run_id"].as_str().unwrap().to_string();
    let status = json_of(&fx.flow(&["review", "fetch", &id]));
    assert_eq!(status["feature"], "login");
    fx.touch_source(1);
    let o = fx.review(&["--json", "--feature", "other"]);
    let id = json_of(&o)["run_id"].as_str().unwrap().to_string();
    assert_eq!(
        json_of(&fx.flow(&["review", "fetch", &id]))["feature"],
        "other"
    );
}

// ------------------------------------------------------ nested repositories

#[test]
fn command_review_skips_a_nested_worktree_and_lists_it() {
    let fx = Fx::new("nested");
    let wt = fx.repo.join(".claude/worktrees/agent-x");
    fs::create_dir_all(wt.parent().unwrap()).unwrap();
    git(
        &fx.repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &wt.display().to_string(),
        ],
    );
    fs::create_dir_all(fx.repo.join("vendor/other")).unwrap();
    git(&fx.repo.join("vendor/other"), &["init", "-q", "-b", "main"]);
    let o = fx.review(&["--json"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let v = json_of(&o);
    assert_eq!(v["verdict"], "passed", "{v}");
    assert_eq!(
        v["nested_repositories"],
        json!([".claude/worktrees/agent-x", "vendor/other"]),
        "{v}"
    );
    let report = fs::read_to_string(fx.repo.join(v["report"].as_str().unwrap())).unwrap();
    assert!(report.contains("  - .claude/worktrees/agent-x"), "{report}");
}

// ---------------------------------------------------------------- dismiss

fn dismissed_file(fx: &Fx, feature: &str) -> PathBuf {
    fx.reviews().join(format!("dismissed-{feature}.json"))
}

fn verify_prompts_mentioning(fx: &Fx, needle: &str) -> usize {
    fs::read_dir(&fx.host)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("prompt.verify"))
        .filter(|e| fs::read_to_string(e.path()).is_ok_and(|t| t.contains(needle)))
        .count()
}

#[test]
fn command_dismiss_records_ids_and_a_repeat_is_dropped() {
    let fx = Fx::new("dismiss");
    blocking(&fx);
    let o = fx.review(&["--feature", "login"]);
    assert_eq!(code(&o), 1, "{} {}", out(&o), err(&o));
    let o = fx.flow(&[
        "review",
        "dismiss",
        "--feature",
        "login",
        "f-block",
        "f-extra",
    ]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(out(&o), "dismissed for login: f-block, f-extra\n");
    let doc: Value =
        serde_json::from_str(&fs::read_to_string(dismissed_file(&fx, "login")).unwrap()).unwrap();
    assert_eq!(doc["ids"], json!(["f-block", "f-extra"]));
    fx.touch_source(1);
    let o = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let v = json_of(&o);
    assert_eq!(v["verdict"], "passed");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
}

const DISMISS_USAGE: &str = "vibe-flow review dismiss <finding_id>... [--feature <name>] [--json]";

#[test]
fn command_dismiss_help_and_usage_error_show_the_current_form() {
    let fx = Fx::new("dismiss-usage");
    let help = fx.flow(&["review", "dismiss", "--help"]);
    assert_eq!(code(&help), 0, "{} {}", out(&help), err(&help));
    let bad = fx.flow(&["review", "dismiss", "--feature", "login"]);
    assert_eq!(code(&bad), 2, "{} {}", out(&bad), err(&bad));
    for text in [out(&help), err(&bad)] {
        assert!(text.contains(DISMISS_USAGE), "{text}");
        assert!(!text.contains("[<feature>]"), "{text}");
    }
}

#[test]
fn command_dismissal_survives_a_run_that_dropped_the_finding() {
    let fx = Fx::new("dismiss-persists");
    blocking(&fx);
    assert_eq!(code(&fx.review(&["--feature", "login"])), 1);
    let o = fx.flow(&["review", "dismiss", "--feature", "login", "f-block"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    fx.touch_source(1);
    fx.script("s2", &json!({"findings": []}));
    let o = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    fx.touch_source(2);
    fx.script("s2", &json!({"findings": [finding("f-block", "must_fix")]}));
    let o = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert!(json_of(&o)["findings"].as_array().unwrap().is_empty());
}

#[test]
fn command_dismiss_json_lists_what_was_dismissed() {
    let fx = Fx::new("dismiss-json");
    let o = fx.flow(&[
        "review",
        "dismiss",
        "--json",
        "--feature",
        "login",
        "f-a",
        "f-a",
        "f-b",
    ]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(
        json_of(&o),
        json!({"feature": "login", "dismissed": ["f-a", "f-b"]})
    );
    let o = fx.flow(&["--json", "review", "dismiss", "--feature", "login", "f-c"]);
    assert_eq!(json_of(&o)["dismissed"], json!(["f-c"]));
}

#[test]
fn command_dismiss_a_repeat_marked_worse_is_kept_and_verified() {
    let fx = Fx::new("dismiss-worse");
    blocking(&fx);
    assert_eq!(code(&fx.review(&["--feature", "login"])), 1);
    let o = fx.flow(&["review", "dismiss", "--feature", "login", "f-block"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    fx.touch_source(1);
    let mut worse = finding("f-block", "must_fix");
    worse["worse"] = json!(true);
    fx.script("s2", &json!({"findings": [worse]}));
    assert_eq!(
        verify_prompts_mentioning(&fx, "dismissed this finding earlier"),
        0
    );
    let o = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&o), 1, "{} {}", out(&o), err(&o));
    let v = json_of(&o);
    assert_eq!(v["findings"][0]["id"], "f-block");
    assert_eq!(v["findings"][0]["verdict"], "confirmed");
    assert_eq!(
        verify_prompts_mentioning(&fx, "dismissed this finding earlier"),
        1,
        "the verifier is told the finding was dismissed and re-raised as worse"
    );
}

#[test]
fn command_dismiss_refuses_bad_ids_with_exit_2_and_records_nothing() {
    let fx = Fx::new("dismiss-bad");
    for args in [
        vec!["review", "dismiss", "--feature", "login", "bad id"],
        vec![
            "review",
            "dismiss",
            "--feature",
            "login",
            "f-ok",
            "no/slash",
        ],
        vec![
            "review",
            "dismiss",
            "--feature",
            "login",
            "f-ok",
            "semi;colon",
        ],
        vec!["review", "dismiss", "--feature", "login", "has space"],
        vec!["review", "dismiss", "--feature", "bad feature", "f-ok"],
        vec!["review", "dismiss"],
        vec!["review", "dismiss", "--bogus", "login", "f-ok"],
        vec![
            "review",
            "dismiss",
            "--feature",
            "login",
            "f-ok",
            "--host",
            "claude",
        ],
    ] {
        let o = fx.flow(&args);
        assert_eq!(code(&o), 2, "{args:?}: {} {}", out(&o), err(&o));
        assert!(
            err(&o).contains("vibe-flow review"),
            "{args:?}: {}",
            err(&o)
        );
    }
    assert!(!dismissed_file(&fx, "login").exists());
    assert!(!dismissed_file(&fx, "bad feature").exists());
}

#[test]
fn command_dismiss_without_any_feature_exits_2() {
    let fx = Fx::new("dismiss-nofeature");
    let o = fx.flow(&["review", "dismiss", "f-one"]);
    assert_eq!(code(&o), 2, "{} {}", out(&o), err(&o));
    assert!(err(&o).contains("feature"), "{}", err(&o));
    fx.cursor("quick", "fix", None);
    assert_eq!(code(&fx.flow(&["review", "dismiss", "f-one"])), 2);
    assert!(fs::read_dir(fx.reviews()).map_or(true, |d| d.count() == 0));
}

#[test]
fn command_dismiss_feature_defaults_to_the_cursor_and_a_flag_overrides_it() {
    let fx = Fx::new("dismiss-cursor");
    fx.cursor("feature", "impl", Some("login"));
    let o = fx.flow(&["review", "dismiss", "f-one"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(out(&o), "dismissed for login: f-one\n");
    let o = fx.flow(&["review", "dismiss", "--feature", "other", "f-one", "f-two"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(out(&o), "dismissed for other: f-one, f-two\n");
    assert!(dismissed_file(&fx, "login").is_file());
    assert!(dismissed_file(&fx, "other").is_file());
}

#[test]
fn command_dismiss_never_reads_a_positional_as_the_feature() {
    let fx = Fx::new("dismiss-positional");
    fx.cursor("feature", "verify", Some("login"));
    let o = fx.flow(&["review", "dismiss", "f-a", "f-b"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    assert_eq!(out(&o), "dismissed for login: f-a, f-b\n");
}

#[test]
fn command_dismiss_then_review_on_an_unchanged_tree_starts_a_new_run() {
    let fx = Fx::new("dismiss-fresh");
    blocking(&fx);
    let first = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&first), 1, "{} {}", out(&first), err(&first));
    let first_id = json_of(&first)["run_id"].as_str().unwrap().to_string();
    let o = fx.flow(&["review", "dismiss", "--feature", "login", "f-block"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let starts = fx.starts();
    fx.script("s2", &json!({"findings": [finding("f-block", "must_fix")]}));
    let o = fx.review(&["--feature", "login", "--json"]);
    assert_eq!(code(&o), 0, "{} {}", out(&o), err(&o));
    let doc = json_of(&o);
    assert_ne!(doc["run_id"].as_str().unwrap(), first_id);
    assert!(doc["findings"].as_array().unwrap().is_empty());
    assert!(fx.starts() > starts, "a new run started agents");
}

#[test]
fn command_without_a_dismissal_the_unchanged_tree_reuses_the_run_and_says_how_to_refresh() {
    let fx = Fx::new("reuse-message");
    blocking(&fx);
    let first = fx.review(&["--feature", "login", "--json"]);
    let first_id = json_of(&first)["run_id"].as_str().unwrap().to_string();
    let starts = fx.starts();
    let o = fx.review(&["--feature", "login"]);
    assert_eq!(fx.starts(), starts, "no agent for an unchanged tree");
    let text = out(&o);
    assert!(text.contains(&first_id), "{text}");
    assert!(text.contains("reused run"), "{text}");
    assert!(text.contains("--continue"), "{text}");
}

// Task 4 fixtures seed only this isolated checkout. The production guided writer remains closed.
#[cfg(unix)]
struct GuideReview {
    fx: Fx,
    preview: Value,
    binding: Value,
}

#[cfg(unix)]
impl GuideReview {
    fn new(tag: &str) -> Self {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        use vibe_flow::{candidate, paths::FlowPaths};
        let fx = Fx::new(tag);
        fs::copy(env!("CARGO_BIN_EXE_vibe-flow"), fx.bin.join("vibe-flow")).unwrap();
        let spec = fx.bin.join("vibe-spec");
        fs::write(
            &spec,
            r#"#!/bin/sh
set -eu
[ "$#" -eq 12 ]
[ "$1 $2 $3" = "--project pilot/repo --checkout" ]
[ "$4" = "$PWD" ]
shift 4
[ "$1 $2 $3 $4 $5 $6" = "feature preview demo --expect-branch feature --flow-root" ]
[ "$7" = "$PWD" ] && [ "$8" = "--json" ]
cat "$(dirname "$0")/preview.json"
"#,
        )
        .unwrap();
        fs::set_permissions(&spec, fs::Permissions::from_mode(0o755)).unwrap();
        let branch = fx.base.join("global/feature");
        let anchor = branch.join("spec");
        fs::create_dir_all(branch.join("superpowers/plans")).unwrap();
        fs::create_dir_all(&anchor).unwrap();
        let plan = "### Task 4: Review exact candidate\n";
        let plan_path = "superpowers/plans/demo.md";
        fs::write(branch.join(plan_path), plan).unwrap();
        let design = "The scoped requirement applies to src/lib.rs.";
        let design_path = "superpowers/specs/demo-design.md";
        let artifact = |path, text: &str| {
            let hash = vibe_core::markers::hash_bytes(text.as_bytes());
            json!({"path":path,"revision":hash,"digest":hash})
        };
        let mut requirement = artifact(design_path, design);
        requirement["content"] = json!(design);
        let location = |path: PathBuf| {
            let meta = fs::metadata(&path).unwrap();
            json!({"path":path,"device":meta.dev(),"inode":meta.ino()})
        };
        let git_dir = fs::canonicalize(fx.repo.join(".git")).unwrap();
        let checkout = json!({
            "directory":location(fx.repo.clone()), "git_dir":location(git_dir.clone()),
            "common":location(git_dir),
        });
        let preview = json!({
            "v":1,"store":"global","project":"pilot/repo","branch":"feature",
            "checkout":fx.repo,"layer":"superpowers","anchor":anchor,"feature":"demo",
            "revision":"scope-one","problem":null,"design":artifact(design_path, design),
            "plan":artifact(plan_path, plan),
            "requirements":{"digest":"requirement-one","source":[requirement]},
        });
        let tip = Self::git_bytes(&fx.repo, &["rev-parse", "refs/heads/main"]);
        let sha = |refname| {
            String::from_utf8(Self::git_bytes(&fx.repo, &["rev-parse", refname]))
                .unwrap()
                .trim()
                .to_owned()
        };
        let head = sha("HEAD");
        let tree = sha("HEAD^{tree}");
        let base = String::from_utf8(tip).unwrap().trim().to_owned();
        let index = Self::git_bytes(&fx.repo, &["ls-files", "--stage", "-z"]);
        let committed = Self::git_bytes(&fx.repo, &["ls-tree", "-r", "-z", "HEAD"]);
        let scope = |tag: &str, body: &[u8]| {
            let mut bytes = tag.as_bytes().to_vec();
            bytes.push(0);
            bytes.extend_from_slice(body);
            candidate::digest(&fx.repo, &bytes).unwrap()
        };
        let file = fx.repo.join("src/lib.rs");
        let mut path_entry = committed.split(|b| *b == b'\t').next().unwrap().to_vec();
        path_entry.push(0);
        path_entry.extend_from_slice(index.split(|b| *b == b'\t').next().unwrap());
        path_entry.push(0);
        path_entry.extend_from_slice(&(fs::metadata(&file).unwrap().mode() & 0o777).to_be_bytes());
        path_entry.push(2);
        path_entry.extend_from_slice(&fs::read(&file).unwrap());
        let mut encoded_req = serde_json::to_vec(&preview["requirements"]["source"]).unwrap();
        encoded_req.push(b'\n');
        fx.cursor("feature", "verify", Some("demo"));
        let paths = FlowPaths::resolve(Some(&fx.repo), None, &fx.repo, &support::NoEnv);
        let cursor = fs::read(paths.cursor_path()).unwrap();
        let binding = json!({
            "v":1,"task_id":"task-demo","reservation_id":"reservation-demo",
            "run_id":"guide-demo","revision":4,"verify_epoch":1,
            "context":{"root":fx.repo,"project":"pilot/repo","branch":"refs/heads/feature","feature":"demo",
                "anchor":anchor,"layer":"superpowers","base_commit":base,"base_ref":"refs/heads/main","identity":checkout},
            "checkout":checkout,"cursor_fingerprint":scope("primary",&cursor),"terminal":false,
            "approval":{"id":"approval-demo","units":[{"id":"Task 4"}],
                "artifacts":{"design":preview["design"],"plan":preview["plan"],"requirements":"requirement-one"},
                "requirements_bytes":scope("approved-requirements",&encoded_req),"plan_bytes":scope("approved-plan",plan.as_bytes())},
            "attempt":null,"accepted":{},"reopened":[],"rework_count":0,
            "verify_candidate":{"head":head,"tree":tree,"digest":candidate::snapshot(&fx.repo).unwrap(),
                "base":base,"merge_base":base,"index":scope("index",&index),"files":{"src/lib.rs":scope("scope-path",&path_entry)}},
        });
        let guide = Self {
            fx,
            preview,
            binding,
        };
        guide.write_preview(&guide.preview);
        guide.write_binding(&guide.binding);
        guide
    }

    fn git_bytes(root: &Path, args: &[&str]) -> Vec<u8> {
        let o = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {}", out(&o));
        o.stdout
    }

    fn runtime(&self) -> PathBuf {
        self.fx.repo.join(".vibe/run/flow")
    }

    fn write_binding(&self, binding: &Value) {
        fs::write(
            self.runtime().join("guided.binding.json"),
            binding.to_string(),
        )
        .unwrap();
        let marker = json!({
            "v":1,"task_id":binding["task_id"],"reservation_id":binding["reservation_id"],
            "run_id":binding["run_id"],"root":self.fx.repo,
        });
        fs::write(
            self.runtime().join("guided.marker.json"),
            marker.to_string(),
        )
        .unwrap();
    }

    fn write_preview(&self, preview: &Value) {
        fs::write(self.fx.bin.join("preview.json"), preview.to_string()).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = self.fx.cmd();
        cmd.arg("--root").arg(&self.fx.repo).args(args);
        cmd
    }

    fn review(&self, extra: &[&str]) -> Output {
        let mut args = vec![
            "review",
            "--host",
            "claude",
            "--base",
            "main",
            "--feature",
            "demo",
            "--record",
            "--json",
        ];
        args.extend_from_slice(extra);
        self.command(&args).output().unwrap()
    }

    fn freshness(&self, preview: &Value) -> Option<Value> {
        let paths = vibe_flow::paths::FlowPaths::resolve(
            Some(&self.fx.repo),
            None,
            &self.fx.repo,
            &support::NoEnv,
        );
        let state = vibe_flow::guided::active(&paths).unwrap().unwrap().json();
        vibe_flow::review::run::recorded_review(&paths, &state, Some(preview)).unwrap()
    }
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_requires_global_first_requirements_before_reuse() {
    let guide = GuideReview::new("guided-requirements");
    guide.fx.script(
        "s2",
        &json!({"findings":[{
            "id":"task-four","severity":"must_fix","category":"correctness","summary":"fixture",
            "evidence":[{"file":"src/lib.rs","line":1}]
        }]}),
    );
    guide
        .fx
        .script("verify@task-four", &json!({"verdict":"rejected"}));
    let first = guide.review(&[]);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{} {}",
        out(&first),
        err(&first)
    );
    let stages = json_of(&first)["stages"].as_array().unwrap().clone();
    assert!(
        stages
            .iter()
            .any(|s| s["id"] == "S-1" && s["outcome"] == "ran")
    );
    assert!(
        stages
            .iter()
            .any(|s| s["id"] == "S-2" && s["outcome"] == "ran")
    );
    assert_eq!(guide.fx.starts(), 3);
    let prompt = fs::read_to_string(guide.fx.host.join("prompt.s1.1")).unwrap();
    assert!(prompt.contains("The scoped requirement applies to src/lib.rs."));
    let repeated = guide.review(&[]);
    assert_eq!(repeated.status.code(), Some(0), "{}", out(&repeated));
    assert_eq!(json_of(&repeated)["run_id"], json_of(&first)["run_id"]);
    assert_eq!(guide.fx.starts(), 3);
    for (field, value) in [
        ("requirements", Value::Null),
        ("problem", json!({"code":"recovery_required"})),
        ("project", json!("wrong/project")),
        ("branch", json!("wrong-branch")),
    ] {
        let mut preview = guide.preview.clone();
        preview[field] = value;
        guide.write_preview(&preview);
        let refuse = guide.review(&[]);
        assert_eq!(refuse.status.code(), Some(3), "{field}: {}", out(&refuse));
        assert_eq!(guide.freshness(&preview).unwrap()["fresh"], false);
        assert_eq!(guide.fx.starts(), 3);
    }
    let anchor = Path::new(guide.preview["anchor"].as_str().unwrap())
        .parent()
        .unwrap();
    let plan = anchor.join(guide.preview["plan"]["path"].as_str().unwrap());
    let saved = fs::read(&plan).unwrap();
    fs::write(&plan, b"changed approved plan").unwrap();
    assert_eq!(guide.review(&[]).status.code(), Some(3));
    fs::write(&plan, saved).unwrap();

    let mut revision = guide.preview.clone();
    revision["revision"] = json!("scope-two");
    assert_eq!(guide.freshness(&revision).unwrap()["fresh"], false);
    guide.write_preview(&revision);
    let rerun = guide.review(&[]);
    assert_eq!(rerun.status.code(), Some(0), "{}", out(&rerun));
    assert_ne!(json_of(&rerun)["run_id"], json_of(&first)["run_id"]);
    assert_eq!(guide.fx.starts(), 6);
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_refuses_tree_equal_amend_and_base_move() {
    let guide = GuideReview::new("guided-head-base");
    let start = guide.review(&[]);
    assert_eq!(
        start.status.code(),
        Some(0),
        "{} {}",
        out(&start),
        err(&start)
    );
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], true);
    for event in [
        "session-start-doctrine",
        "user-prompt-submit-inject",
        "user-prompt-submit-inject",
    ] {
        let hook = guide.command(&["hook", event]).output().unwrap();
        assert!(hook.status.success(), "{}", out(&hook));
    }
    let root = &guide.fx.repo;
    assert!(guide.runtime().join("guided.last-inject").is_file());
    let emit = guide.command(&["emit"]).output().unwrap();
    assert!(emit.status.success(), "{}", err(&emit));
    assert!(root.join(".vibe/run/inject/flow.json").is_file());
    fs::write(root.join(".vibe/run/last-inject"), "feature.verify demo\n").unwrap();
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], true);
    let runtime_before = guide.review(&[]);
    assert_eq!(
        runtime_before.status.code(),
        Some(0),
        "{}",
        err(&runtime_before)
    );
    assert_eq!(
        json_of(&runtime_before)["run_id"],
        json_of(&start)["run_id"]
    );
    let leaf = root.join(".vibe/run/last-inject");
    git(root, &["add", "-f", ".vibe/run/last-inject"]);
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    git(
        root,
        &["reset", "-q", "HEAD", "--", ".vibe/run/last-inject"],
    );
    fs::remove_file(&leaf).unwrap();
    std::os::unix::fs::symlink(root.join("src/lib.rs"), &leaf).unwrap();
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    fs::remove_file(&leaf).unwrap();
    for relative in [".vibe/run/inject/other.rs", "src/lib.rs"] {
        let path = root.join(relative);
        let original = fs::read(&path).ok();
        fs::write(&path, "dirty code\n").unwrap();
        assert_eq!(guide.review(&[]).status.code(), Some(3));
        assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
        if let Some(original) = original {
            fs::write(&path, original).unwrap()
        } else {
            fs::remove_file(&path).unwrap()
        }
    }
    fs::write(root.join(".git/info/exclude"), "ignored.rs\n").unwrap();
    let ignored = root.join("ignored.rs");
    fs::write(&ignored, "untracked ignored code").unwrap();
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    fs::remove_file(&ignored).unwrap();
    let base_before = GuideReview::git_bytes(root, &["merge-base", "HEAD", "main"]);
    git(root, &["checkout", "-q", "main"]);
    git(root, &["commit", "--allow-empty", "-qm", "advance base"]);
    git(root, &["checkout", "-q", "feature"]);
    assert_eq!(
        base_before,
        GuideReview::git_bytes(root, &["merge-base", "HEAD", "main"])
    );
    assert_eq!(guide.review(&[]).status.code(), Some(3));
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    git(
        root,
        &[
            "update-ref",
            "refs/heads/main",
            guide.binding["verify_candidate"]["base"].as_str().unwrap(),
        ],
    );
    let tree = GuideReview::git_bytes(root, &["rev-parse", "HEAD^{tree}"]);
    git(root, &["commit", "--amend", "-qm", "same tree new head"]);
    assert_eq!(
        tree,
        GuideReview::git_bytes(root, &["rev-parse", "HEAD^{tree}"])
    );
    assert_eq!(guide.review(&[]).status.code(), Some(3));
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    assert_eq!(guide.fx.starts(), 2);
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_rechecks_at_close() {
    for case in ["re-enter", "abort", "replan", "spec"] {
        let guide = GuideReview::new(case);
        guide.fx.put("delay.s1", "2");
        let args = [
            "review",
            "--host",
            "claude",
            "--base",
            "main",
            "--feature",
            "demo",
            "--record",
            "--json",
        ];
        let launch = || {
            guide
                .command(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let first = launch();
        let end = Instant::now() + Duration::from_secs(8);
        while guide.fx.starts() == 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(guide.fx.starts(), 1);
        let handoff = guide.fx.base.join("running.json");
        let waiter = guide
            .command(&args)
            .args(["--internal-handoff", handoff.to_str().unwrap()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        while !handoff.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        let handoff: Value = serde_json::from_slice(&fs::read(handoff).unwrap()).unwrap();
        assert_eq!(handoff["existing"], true);
        match case {
            "spec" => {
                let mut changed = guide.preview.clone();
                changed["revision"] = json!("during-review");
                guide.write_preview(&changed);
            }
            "abort" | "replan" => {
                let phase = if case == "abort" { "idle" } else { "plan" };
                let flow = if case == "abort" { "idle" } else { "feature" };
                guide.fx.cursor(
                    flow,
                    phase,
                    if case == "abort" { None } else { Some("demo") },
                );
                let path = guide.runtime().join("state.json");
                let mut bytes = b"primary\0".to_vec();
                bytes.extend_from_slice(&fs::read(path).unwrap());
                let mut binding = guide.binding.clone();
                binding["cursor_fingerprint"] =
                    json!(vibe_flow::candidate::digest(&guide.fx.repo, &bytes).unwrap());
                binding["terminal"] = json!(case == "abort");
                binding["approval"] = Value::Null;
                guide.write_binding(&binding);
            }
            _ => {
                let mut binding = guide.binding.clone();
                binding["verify_epoch"] = json!(2);
                binding["revision"] = json!(5);
                guide.write_binding(&binding);
            }
        }
        for child in [first, waiter] {
            let refused = child.wait_with_output().unwrap();
            assert_eq!(refused.status.code(), Some(3), "{case}: {}", out(&refused));
        }
        assert!(!guide.runtime().join("evidence/feature-demo.md").exists());
        let fetch = guide
            .command(&["review", "fetch", handoff["run_id"].as_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(fetch.status.code(), Some(3), "{case}: {}", err(&fetch));
    }
}

// Task 4: recording a review may not restore a superseded passing receipt.
#[cfg(unix)]
#[test]
fn task_to_pr_review_keeps_latest_human_needed() {
    let guide = GuideReview::new("newest-human-needed");
    let pass = guide.review(&[]);
    assert_eq!(code(&pass), 0, "{}", err(&pass));
    let old_run = json_of(&pass)["run_id"].as_str().unwrap().to_owned();
    let evidence = guide.runtime().join("evidence/feature-demo.md");
    let obsolete = fs::read(&evidence).unwrap();
    guide.fx.script(
        "s1",
        &json!({"findings":[], "human_checks":["fixture requires a decision"]}),
    );
    let second = guide.review(&["--continue"]);
    assert_eq!(code(&second), 3, "{}", err(&second));
    let second = json_of(&second);
    assert_eq!(second["verdict"], "human_needed");
    let saved = fs::read(&evidence).unwrap();
    fs::write(&evidence, obsolete).unwrap();
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], false);
    let next = guide.review(&[]);
    assert_eq!(code(&next), 3, "{}", out(&next));
    assert_eq!(json_of(&next)["run_id"], second["run_id"]);
    assert_eq!(guide.fx.starts(), 4);
    assert_eq!(fs::read(evidence).unwrap(), saved);
    assert_eq!(
        guide.freshness(&guide.preview).unwrap()["run_id"],
        second["run_id"]
    );
    let old = guide
        .command(&["review", "fetch", &old_run])
        .output()
        .unwrap();
    assert_eq!(code(&old), 3, "{}", out(&old));
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_refuses_late_publisher_and_waiter() {
    use std::os::unix::fs::PermissionsExt;

    let guide = GuideReview::new("newest-concurrent");
    let claude = guide.fx.bin.join("claude");
    fs::rename(&claude, guide.fx.bin.join("claude-fixture")).unwrap();
    fs::write(
        &claude,
        r#"#!/bin/sh
set -eu
barrier="$VIBE_FAKEHOST_DIR/first-host"
if mkdir "$barrier" 2>/dev/null; then
    : >"$barrier/ready"
    remaining=1200
    while [ ! -f "$barrier/release" ]; do
        if [ ! -d "$barrier" ] || [ "$remaining" -eq 0 ]; then
            printf 'fixture timed out waiting for the first-host release\n' >&2
            exit 1
        fi
        sleep 0.1
        remaining=$((remaining - 1))
    done
fi
exec "$(dirname "$0")/claude-fixture" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    let barrier = guide.fx.host.join("first-host");
    let args = [
        "review",
        "--host",
        "claude",
        "--base",
        "main",
        "--feature",
        "demo",
        "--record",
        "--json",
    ];
    let spawn = |handoff: &Path| {
        guide
            .command(&args)
            .args(["--internal-handoff", handoff.to_str().unwrap()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let await_file = |path: &Path| {
        let until = Instant::now() + Duration::from_secs(30);
        while !path.is_file() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(path.is_file(), "fixture did not publish {}", path.display());
    };
    let await_handoff = |path: &Path| {
        await_file(path);
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap()
    };
    let first_path = guide.fx.base.join("old-first.json");
    let mut first = spawn(&first_path);
    let first_meta = await_handoff(&first_path);
    assert_eq!(first_meta["existing"], false);
    await_file(&barrier.join("ready"));
    let waiter_path = guide.fx.base.join("old-waiter.json");
    let mut waiter = spawn(&waiter_path);
    let waiter_meta = await_handoff(&waiter_path);
    assert_eq!(waiter_meta["existing"], true);
    assert_eq!(waiter_meta["run_id"], first_meta["run_id"]);
    guide.fx.script(
        "s2.1",
        &json!({"findings":[finding("task-four","must_fix")]}),
    );
    guide.fx.script(
        "verify@task-four",
        &json!({"verdict":"confirmed","check":"confirmed"}),
    );
    let second = guide.review(&["--continue"]);
    let first_pending = first.try_wait().unwrap().is_none();
    let waiter_pending = waiter.try_wait().unwrap().is_none();
    fs::write(barrier.join("release"), b"").unwrap();
    assert_eq!(code(&second), 1, "{} {}", out(&second), err(&second));
    let second = json_of(&second);
    assert_eq!(second["verdict"], "gaps_found");
    assert!(
        first_pending && waiter_pending,
        "old review exited before release"
    );
    for pending in [first, waiter] {
        let old = pending.wait_with_output().unwrap();
        assert_eq!(code(&old), 3, "{}", out(&old));
        assert!(err(&old).contains("superseded"), "{}", err(&old));
    }
    let fresh = guide.freshness(&guide.preview).unwrap();
    assert_eq!(fresh["fresh"], true);
    assert_eq!(fresh["verdict"], "gaps_found");
    assert_eq!(fresh["run_id"], second["run_id"]);
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_requires_consistent_guided_records() {
    for case in [
        "stage",
        "altered-stage",
        "host",
        "base",
        "status-host",
        "binding",
    ] {
        let guide = GuideReview::new(case);
        assert_eq!(guide.review(&[]).status.code(), Some(0));
        let current = guide.freshness(&guide.preview).unwrap();
        assert_eq!(current["fresh"], true);
        let id = current["run_id"].as_str().unwrap();
        let dir = guide.fx.reviews().join(id);
        match case {
            "stage" => fs::remove_file(dir.join("stages/S-1.json")).unwrap(),
            "binding" => fs::remove_file(dir.join("guided.json")).unwrap(),
            "altered-stage" => {
                let file = dir.join("stages/S-2.json");
                let mut value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
                value["human_checks"] = json!(["different record"]);
                fs::write(file, value.to_string()).unwrap();
            }
            _ => {
                let file = dir.join(if case == "status-host" {
                    "status.json"
                } else {
                    "latest.json"
                });
                let mut value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
                if case == "base" {
                    value["candidate"]["base"] = json!("another-base");
                } else {
                    value["host"] = json!("another-host");
                }
                fs::write(file, value.to_string()).unwrap();
            }
        }
        assert_eq!(
            guide.freshness(&guide.preview).unwrap()["fresh"],
            false,
            "{case}"
        );
        assert_eq!(code(&guide.review(&[])), 3, "{case}");
        let fetched = guide.command(&["review", "fetch", id]).output().unwrap();
        assert_eq!(code(&fetched), 3, "{case}");
        assert_eq!(guide.fx.starts(), 2, "{case}");
    }
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_refuses_truncated_scoped_requirements() {
    let mut guide = GuideReview::new("requirements-bound");
    let body = format!("{}DO NOT OMIT THIS REQUIREMENT", "\n".repeat(1000));
    let hash = vibe_core::markers::hash_bytes(body.as_bytes());
    guide.preview["design"]["revision"] = json!(hash);
    guide.preview["design"]["digest"] = json!(hash);
    guide.binding["approval"]["artifacts"]["design"] = guide.preview["design"].clone();
    let mut source = guide.preview["design"].clone();
    source["content"] = json!(body);
    guide.preview["requirements"]["source"][0] = source;
    let mut encoded = b"approved-requirements\0".to_vec();
    encoded.extend(serde_json::to_vec(&guide.preview["requirements"]["source"]).unwrap());
    encoded.push(b'\n');
    guide.binding["approval"]["requirements_bytes"] =
        json!(vibe_flow::candidate::digest(&guide.fx.repo, &encoded).unwrap());
    guide.write_preview(&guide.preview);
    guide.write_binding(&guide.binding);
    let result = guide.review(&[]);
    assert_eq!(code(&result), 3, "{}", out(&result));
    assert!(
        err(&result).contains("requirements exceed"),
        "{}",
        err(&result)
    );
    assert_eq!(guide.fx.starts(), 0);
    assert!(!guide.runtime().join("evidence/feature-demo.md").exists());
}

// Task 4: removing one of the guided markers must never turn a run into legacy evidence.
#[cfg(unix)]
#[test]
fn task_to_pr_review_metadata_keeps_run_out_of_legacy() {
    use vibe_flow::{paths::FlowPaths, review::store::Store};
    for malformed in [false, true] {
        let guide = GuideReview::new(if malformed {
            "unreadable-guided-marker"
        } else {
            "guided-marker-only"
        });
        guide
            .fx
            .script("s2", &json!({"findings":[finding("note","could_fix")]}));
        guide
            .fx
            .script("verify@note", &json!({"verdict":"confirmed"}));
        let first = guide.review(&[]);
        assert_eq!(code(&first), 0, "{}", err(&first));
        let first = json_of(&first);
        let id = first["run_id"].as_str().unwrap();
        let dir = guide.fx.reviews().join(id);
        let status_path = dir.join("status.json");
        let mut status: Value = serde_json::from_slice(&fs::read(&status_path).unwrap()).unwrap();
        status.as_object_mut().unwrap().remove("guided");
        fs::write(status_path, status.to_string()).unwrap();
        if malformed {
            fs::write(dir.join("guided.json"), b"broken guided metadata").unwrap();
        }
        for name in ["guided.marker.json", "guided.binding.json"] {
            fs::rename(guide.runtime().join(name), guide.fx.base.join(name)).unwrap();
        }

        let paths = FlowPaths::resolve(Some(&guide.fx.repo), None, &guide.fx.repo, &support::NoEnv);
        let store = Store::new(&paths);
        let starts = guide.fx.starts();
        let standalone = guide.review(&[]);
        assert_eq!(code(&standalone), 0, "{}", err(&standalone));
        assert_ne!(json_of(&standalone)["run_id"], id);
        assert!(guide.fx.starts() > starts);
        assert_eq!(store.automatic_runs("demo").unwrap(), 1);
        assert!(
            store
                .prior("demo", first["candidate"]["digest"].as_str().unwrap())
                .unwrap()
                .is_empty()
        );
        // Remove the legitimate standalone result from prior consideration while
        // retaining the damaged guided run as the only different-candidate result.
        let legacy = guide
            .fx
            .reviews()
            .join(json_of(&standalone)["run_id"].as_str().unwrap());
        fs::rename(legacy, guide.fx.base.join("saved-standalone")).unwrap();
        assert!(
            store
                .prior("demo", "git-object:different-candidate")
                .unwrap()
                .is_empty()
        );
    }
}

#[cfg(unix)]
#[test]
fn task_to_pr_review_refuses_stage_changed_before_close() {
    let guide = GuideReview::new("stage-edited-before-close");
    guide.fx.put("delay.s2", "3");
    let handoff_path = guide.fx.base.join("before-close.json");
    let worker = guide
        .command(&[
            "review",
            "--host",
            "claude",
            "--base",
            "main",
            "--feature",
            "demo",
            "--record",
            "--json",
        ])
        .args(["--internal-handoff", handoff_path.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(8);
    while guide.fx.starts() < 2 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(guide.fx.starts(), 2);
    let handoff: Value = serde_json::from_slice(&fs::read(handoff_path).unwrap()).unwrap();
    let id = handoff["run_id"].as_str().unwrap();
    let dir = guide.fx.reviews().join(id);
    let artifact = dir.join("stages/S-1.json");
    let mut stage: Value = serde_json::from_slice(&fs::read(&artifact).unwrap()).unwrap();
    stage["human_checks"] = json!(["added after the reviewer completed"]);
    fs::write(artifact, stage.to_string()).unwrap();
    let end = worker.wait_with_output().unwrap();
    assert_eq!(code(&end), 3, "{} {}", out(&end), err(&end));
    assert!(
        err(&end).contains("artifacts changed before close"),
        "{}",
        err(&end)
    );
    assert!(!dir.join("guided-result.json").exists());
    assert!(!dir.join("verdict.json").exists());
    assert!(!guide.runtime().join("evidence/feature-demo.md").exists());

    guide.fx.put("delay.s2", "0");
    let retry = guide.review(&[]);
    assert_eq!(code(&retry), 0, "{}", err(&retry));
    assert_ne!(json_of(&retry)["run_id"], id);
    assert_eq!(guide.freshness(&guide.preview).unwrap()["fresh"], true);
}
