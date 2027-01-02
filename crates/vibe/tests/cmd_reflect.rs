//! `vibe reflect` against transcripts and ledgers made in a temporary home.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::{Duration, Instant};

use common::Home;
use common::git::{git, init_repo};
use serde_json::{Value, json};
#[cfg(unix)]
use vibe::cmd::flow::run_bounded;

const CANARY: &str = "zebra-canary-7431";

fn repo(home: &Home) -> PathBuf {
    let repo = home.path("demo");
    init_repo(&repo);
    fs::write(repo.join("AGENTS.md"), "<!-- vibe:instructions:start -->\n").unwrap();
    repo
}

fn encoded(path: &Path) -> String {
    path.to_str()
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// A session that loads the quick skill and edits a source file without triage.
fn session(home: &Home, cwd: &Path, id: &str, hour: u32) -> PathBuf {
    let record = |kind: &str, second: u32, content: Value| {
        json!({
            "type": kind,
            "timestamp": format!("2026-01-01T{hour:02}:00:{second:02}.000Z"),
            "cwd": cwd,
            "version": "9.9.9",
            "sessionId": id,
            "isSidechain": false,
            "message": {"role": kind, "content": content},
        })
        .to_string()
    };
    let tool = |id: &str, name: &str, input: Value| json!([{"type": "tool_use", "id": id, "name": name, "input": input}]);
    let done = |id: &str| json!([{"type": "tool_result", "tool_use_id": id, "content": CANARY}]);
    let file = cwd.join("src/a.rs");
    let lines = [
        record("user", 1, json!(format!("please add a greeting {CANARY}"))),
        record(
            "assistant",
            3,
            tool("t1", "Skill", json!({"skill": "vibe:quick"})),
        ),
        record("user", 4, done("t1")),
        record(
            "assistant",
            5,
            tool("t2", "Write", json!({"file_path": file, "content": CANARY})),
        ),
        record("user", 6, done("t2")),
        record(
            "assistant",
            7,
            json!([{"type": "text", "text": format!("Added it. {CANARY}")}]),
        ),
    ];
    let rel = format!(".claude/projects/{}/{id}.jsonl", encoded(cwd));
    home.write(&rel, &(lines.join("\n") + "\n"));
    home.path(&rel)
}

fn line(hour: u32, second: u32, from: &str, to: &str, session: &str) -> String {
    json!({
        "ts": format!("2026-01-01T{hour:02}:00:{second:02}Z"),
        "kind": "transition", "from": from, "to": to, "session": session,
    })
    .to_string()
        + "\n"
}

fn run(home: &Home, repo: &Path, args: &[&str], env: &[(&str, &str)]) -> Value {
    let mut args = args.to_vec();
    args.push("--json");
    let out = home.vibe_in(repo, &args, env);
    assert_eq!(out.code, 0, "{}", out.text());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.text()))
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {report:#}"))
}

const CURRENT: (&str, &str) = ("CLAUDE_CODE_SESSION_ID", "s-one");

#[test]
fn reports_failures_and_open_questions() {
    let home = Home::new("reflect-report");
    let repo = repo(&home);
    session(&home, &repo, "s-one", 10);

    let out = home.vibe_in(&repo, &["reflect"], &[CURRENT]);
    assert_eq!(out.code, 0, "{}", out.text());
    for part in [
        "quick.triage-first",
        "quick.needless-question",
        "[1]",
        "subagent",
        CANARY,
    ] {
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(part), "{part}: {text}");
    }

    let report = run(&home, &repo, &["reflect"], &[CURRENT]);
    assert_eq!(check(&report, "quick.triage-first")["outcome"], "fail");
    assert_eq!(
        check(&report, "quick.needless-question")["outcome"],
        "unclear"
    );
    assert_eq!(report["version"], 1);
    assert_eq!(report["host"], "9.9.9");
    assert_eq!(report["sessions"], json!(["s-one"]));
    assert_eq!(report["self_graded"], false);
    assert!(report["omitted"].as_u64().unwrap() > 0);
}

#[test]
fn the_report_is_private_and_holds_no_session_text() {
    let home = Home::new("reflect-private");
    let repo = repo(&home);
    session(&home, &repo, "s-one", 10);
    let state = home.path("state");
    let env = [CURRENT, ("VIBE_STATE", state.to_str().unwrap())];

    let report = run(&home, &repo, &["reflect"], &env);
    let path = PathBuf::from(report["report"].as_str().unwrap());
    assert_eq!(path.parent().unwrap(), state.join("reflect"));
    assert!(!fs::read_to_string(&path).unwrap().contains(CANARY));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }
    let second = run(&home, &repo, &["reflect"], &env);
    assert_ne!(second["report"], report["report"]);
}

#[test]
fn an_answer_without_a_listed_excerpt_is_unclear() {
    let home = Home::new("reflect-answer");
    let repo = repo(&home);
    session(&home, &repo, "s-one", 10);
    let report = run(&home, &repo, &["reflect"], &[CURRENT]);
    let path = report["report"].as_str().unwrap().to_owned();
    let answers = json!([
        {"id": "quick.needless-question", "outcome": "pass", "excerpt": 1, "reason": "x".repeat(300)},
        {"id": "vibe.right-workflow", "outcome": "fail", "excerpt": 999, "reason": "no"},
        {"id": "quick.triage-first", "outcome": "pass", "excerpt": 1, "reason": "no"},
    ]);
    home.write("answers.json", &answers.to_string());
    let answers = home.path("answers.json");
    let args = [
        "reflect",
        "answer",
        &path,
        "--file",
        answers.to_str().unwrap(),
    ];

    let out = home.vibe_in(&repo, &args, &[]);
    assert_eq!(out.code, 0, "{}", out.text());
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let good = check(&saved, "quick.needless-question");
    assert_eq!(good["outcome"], "pass");
    assert_eq!(good["reason"].as_str().unwrap().len(), 200);
    assert_eq!(good["lines"].as_array().unwrap().len(), 1);
    assert_eq!(check(&saved, "vibe.right-workflow")["outcome"], "unclear");
    assert_eq!(
        check(&saved, "quick.failing-test-first")["outcome"],
        "unclear"
    );
    assert_eq!(check(&saved, "quick.triage-first")["outcome"], "fail");
    assert_eq!(saved["self_graded"], false);

    let mut own = args.to_vec();
    own.push("--self");
    assert_eq!(home.vibe_in(&repo, &own, &[]).code, 0);
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["self_graded"], true);

    home.write("bad.json", "not json");
    let bad = home.path("bad.json");
    let out = home.vibe_in(
        &repo,
        &["reflect", "answer", &path, "--file", bad.to_str().unwrap()],
        &[],
    );
    assert_ne!(out.code, 0, "{}", out.text());
}

#[test]
fn work_spans_two_sessions_and_a_rotated_ledger() {
    let home = Home::new("reflect-rotated");
    let repo = repo(&home);
    session(&home, &repo, "s-old", 8);
    session(&home, &repo, "s-one", 10);
    session(&home, &repo, "s-two", 11);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl.1",
        &(line(8, 0, "idle", "quick.triage", "s-old")
            + &line(8, 30, "quick.triage", "idle", "s-old")
            + &line(10, 0, "idle", "quick.triage", "s-one")),
    );
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(11, 0, "quick.triage", "quick.fix", "s-two")
            + &line(11, 30, "quick.fix", "idle", "s-two")),
    );

    let report = run(
        &home,
        &repo,
        &["reflect"],
        &[("CLAUDE_CODE_SESSION_ID", "s-old")],
    );
    assert_eq!(report["sessions"], json!(["s-one", "s-two"]));
}

/// The checks that fail only because a step is not there.
fn failed(report: &Value) -> Vec<&str> {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["outcome"] == "fail")
        .filter_map(|c| c["id"].as_str())
        .collect()
}

#[test]
fn a_transcript_that_ends_before_the_work_fails_no_missing_step() {
    let home = Home::new("reflect-tail");
    let repo = repo(&home);
    session(&home, &repo, "s-one", 10);
    let ledger = "demo/.vibe/run/flow/ledger.jsonl";
    let start = line(10, 0, "idle", "quick.triage", "s-one");

    // The return is written a moment after the last line: the steps that are missing are missing.
    home.write(
        ledger,
        &(start.clone() + &line(10, 7, "quick.triage", "idle", "s-one")),
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    let whole = failed(&report);

    // An hour after the last line, those steps may be in the part that is not there.
    home.write(
        ledger,
        &(start + &line(11, 0, "quick.triage", "idle", "s-one")),
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    let cut = failed(&report);
    assert!(cut.len() < whole.len(), "{whole:?} {cut:?}");
    for id in whole.iter().filter(|id| !cut.contains(id)) {
        assert_eq!(check(&report, id)["outcome"], "unclear", "{report:#}");
    }

    // The same when the ledger names no session and the whole transcript is older than the work.
    home.write(
        ledger,
        &(json!({"ts": "2026-01-01T11:00:00Z", "from": "idle", "to": "quick.triage"}).to_string()
            + "\n"
            + &json!({"ts": "2026-01-01T11:30:00Z", "from": "quick.triage", "to": "idle"})
                .to_string()
            + "\n"),
    );
    let report = run(&home, &repo, &["reflect"], &[CURRENT]);
    assert_eq!(
        check(&report, "vibe.first")["outcome"],
        "unclear",
        "{report:#}"
    );
}

/// Adds a Bash call to the transcript of `session` at `10:00:<at>`, with no result yet.
fn call(path: &Path, at: &str, command: &str) {
    let record = json!({
        "type": "assistant",
        "timestamp": format!("2026-01-01T10:00:{at}Z"),
        "sessionId": "s-one",
        "isSidechain": false,
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "w", "name": "Bash", "input": {"command": command}},
        ]},
    });
    let text = fs::read_to_string(path).unwrap();
    fs::write(path, format!("{text}{record}\n")).unwrap();
}

#[test]
fn a_wrap_up_call_that_is_still_running_ends_the_work() {
    let home = Home::new("reflect-wrap-up");
    let repo = repo(&home);
    let ledger = "demo/.vibe/run/flow/ledger.jsonl";
    // The outcome of `vibe.first`, which fails only for a step that is not there.
    let first = |at: &str, command: &str, returned: u32| {
        call(&session(&home, &repo, "s-one", 10), at, command);
        home.write(
            ledger,
            &(line(10, 0, "idle", "quick.triage", "s-one")
                + &line(10, returned, "quick.triage", "idle", "s-one")),
        );
        let report = run(&home, &repo, &["reflect"], &[CURRENT]);
        check(&report, "vibe.first")["outcome"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    // The ledger is stamped seconds after the call: hooks, a permission prompt, a slow command.
    assert_eq!(first("09.000", "vibe flow compound", 20), "fail");
    assert_eq!(
        first("09.000", "cd . && vibe-flow state set idle", 20),
        "fail"
    );
    // The ledger is cut to seconds, so the call can also look later than the return.
    assert_eq!(first("09.500", "vibe flow compound", 9), "fail");
    // Any other last call: the rest may be missing.
    assert_eq!(first("09.000", "vibe flow status", 20), "unclear");
    assert_eq!(
        first("09.000", "vibe flow state set quick.fix", 20),
        "unclear"
    );
    assert_eq!(
        first("09.000", "vibe flow compound --dry-run", 20),
        "unclear"
    );

    // Without the current session's ID nothing says that this call is the one running.
    call(
        &session(&home, &repo, "s-one", 10),
        "09.000",
        "vibe flow compound",
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    assert_eq!(check(&report, "vibe.first")["outcome"], "unclear");
}

#[test]
fn work_starts_at_the_call_that_left_idle() {
    let home = Home::new("reflect-opening");
    let repo = repo(&home);
    let path = session(&home, &repo, "s-one", 10);
    call(&path, "09.400", "vibe flow state set feature.design demo");
    let ledger = "demo/.vibe/run/flow/ledger.jsonl";

    // The ledger is stamped seconds after the call: hooks, a permission prompt, a slow command.
    home.write(ledger, &line(10, 12, "idle", "feature.design", "s-one"));
    let report = run(&home, &repo, &["reflect"], &[]);
    assert_eq!(
        check(&report, "flow.superpowers")["outcome"],
        "fail",
        "{report:#}"
    );

    // A call of the work before, which has returned, does not open this one.
    home.write(
        ledger,
        &(line(10, 9, "idle", "feature.design", "s-one")
            + &line(10, 10, "feature.design", "idle", "s-one")
            + &line(10, 12, "idle", "feature.design", "s-one")),
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    let rows = report["checks"].as_array().unwrap();
    assert!(
        rows.iter().all(|c| c["id"] != "flow.superpowers"),
        "{report:#}"
    );
}

#[test]
fn an_edit_before_the_call_that_left_idle_fails_triage_first() {
    let home = Home::new("reflect-early-edit");
    let repo = repo(&home);
    // The session loads `quick`, edits, and only then triages.
    let path = session(&home, &repo, "s-one", 10);
    call(&path, "08.000", "vibe flow state set quick.triage");
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(10, 9, "idle", "quick.triage", "s-one")
            + &line(10, 9, "quick.triage", "idle", "s-one")),
    );
    let report = run(&home, &repo, &["reflect"], &[CURRENT]);
    assert_eq!(
        check(&report, "quick.triage-first")["outcome"],
        "fail",
        "{report:#}"
    );
}

#[test]
fn a_session_id_with_a_path_is_ignored() {
    let home = Home::new("reflect-unsafe");
    let repo = repo(&home);
    session(&home, &repo, "s-one", 10);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(10, 0, "idle", "quick.triage", "../../secret")
            + &line(10, 30, "quick.triage", "idle", "s-one")),
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    assert_eq!(report["sessions"], json!(["s-one"]));

    let report = run(
        &home,
        &repo,
        &["reflect"],
        &[("CLAUDE_CODE_SESSION_ID", "../x")],
    );
    assert!(!report.to_string().contains("../"), "{report:#}");
}

// Strategy refactor, Task 2. Use real Claude tool IDs and result blocks in the replay.
struct Replay<'a> {
    home: &'a Home,
    cwd: &'a Path,
    session: &'a str,
    hour: u32,
    records: Vec<String>,
}

impl Replay<'_> {
    fn add(&mut self, kind: &str, content: Value) {
        let seconds = self.records.len() + 1;
        self.records.push(json!({
            "type": kind,
            "timestamp": format!("2026-01-01T{:02}:{:02}:{:02}.000Z", self.hour, seconds / 60, seconds % 60),
            "cwd": self.cwd,
            "sessionId": self.session,
            "message": {"role": kind, "content": content},
        }).to_string());
    }

    fn call(&mut self, id: &str, name: &str, input: Value) {
        self.add(
            "assistant",
            json!([{"type": "tool_use", "id": id, "name": name, "input": input}]),
        );
    }

    fn result(&mut self, id: &str, text: &str, error: bool) {
        self.add(
            "user",
            json!([{"type": "tool_result", "tool_use_id": id, "content": text, "is_error": error}]),
        );
    }

    fn says(&mut self, text: &str) {
        self.add("assistant", json!([{"type": "text", "text": text}]));
    }

    fn save(&self) {
        self.home.write(
            &format!(
                ".claude/projects/{}/{}.jsonl",
                encoded(self.cwd),
                self.session
            ),
            &(self.records.join("\n") + "\n"),
        );
    }
}

#[test]
fn a_failed_or_unconfirmed_triage_does_not_prove_triage_first() {
    let home = Home::new("reflect-attempted-move");
    let repo = repo(&home);
    for (result, expected) in [
        (Some(true), "fail"),
        (None, "unclear"),
        (Some(false), "pass"),
    ] {
        let mut replay = Replay {
            home: &home,
            cwd: &repo,
            session: "s-one",
            hour: 10,
            records: Vec::new(),
        };
        replay.call("skill", "Skill", json!({"skill": "vibe:quick"}));
        replay.result("skill", "Quick skill loaded", false);
        replay.call(
            "move",
            "Bash",
            json!({"command": "vibe flow state set quick.triage"}),
        );
        if let Some(error) = result {
            replay.result("move", "Move result", error);
        } else {
            replay.result("other", "Unrelated successful result", false);
        }
        replay.call(
            "write",
            "Write",
            json!({"file_path": repo.join("src/lib.rs")}),
        );
        replay.result("write", "Written", false);
        replay.says("Finished.");
        replay.save();
        let report = run(&home, &repo, &["reflect", "--current"], &[CURRENT]);
        assert_eq!(
            check(&report, "quick.triage-first")["outcome"],
            expected,
            "{report:#}"
        );
    }
}

#[test]
fn hub_reads_and_config_status_require_a_successful_result() {
    let home = Home::new("reflect-prerequisites");
    let repo = repo(&home);
    for (result, grouped, expected) in [
        (Some(true), false, "fail"),
        (None, false, "unclear"),
        (Some(false), false, "pass"),
        (Some(true), true, "unclear"),
        (Some(false), true, "unclear"),
    ] {
        let mut replay = Replay {
            home: &home,
            cwd: &repo,
            session: "s-one",
            hour: 10,
            records: Vec::new(),
        };
        replay.call(
            "strategy",
            "Bash",
            json!({"command": "vibe flow state set strategy.brainstorm"}),
        );
        replay.result("strategy", "Entered strategy.brainstorm", false);
        if grouped {
            let tail = if result == Some(true) {
                "&& false"
            } else {
                "|| true"
            };
            replay.call(
                "read",
                "Bash",
                json!({"command": format!("cat docs/spec/product.md {tail}")}),
            );
            replay.call(
                "status",
                "Bash",
                json!({"command": format!("vibe config status {tail}")}),
            );
        } else {
            replay.call(
                "read",
                "Read",
                json!({"file_path": repo.join("docs/spec/product.md")}),
            );
            replay.call("status", "Bash", json!({"command": "vibe config status"}));
        }
        if let Some(error) = result {
            replay.result("read", "Read result", error);
            replay.result("status", "Status result", error);
        }
        replay.call(
            "write",
            "Write",
            json!({"file_path": repo.join("docs/spec/decisions/x.md")}),
        );
        replay.result("write", "Written", false);
        replay.call("sync", "Bash", json!({"command": "vibe config sync"}));
        replay.result("sync", "Synced", false);
        replay.says("Finished.");
        replay.save();
        let report = run(&home, &repo, &["reflect", "--current"], &[CURRENT]);
        for id in ["strategy.hubs-first", "config.status-first"] {
            assert_eq!(check(&report, id)["outcome"], expected, "{id}: {report:#}");
        }
    }
}

#[test]
fn an_opening_ledger_entry_only_confirms_the_recorded_move() {
    let home = Home::new("reflect-grouped-move");
    let repo = repo(&home);
    for grouped_result in [None, Some(true), Some(false)] {
        let mut replay = Replay {
            home: &home,
            cwd: &repo,
            session: "s-one",
            hour: 10,
            records: Vec::new(),
        };
        replay.call("group", "Bash", json!({
            "command": "vibe flow state set quick.triage && false && vibe flow state set strategy.spec"
        }));
        if let Some(error) = grouped_result {
            replay.result("group", "combined shell result", error);
        }
        replay.call(
            "write",
            "Write",
            json!({"file_path": repo.join("docs/spec/product.md")}),
        );
        replay.result("write", "Written", false);
        replay.says("Finished.");
        replay.save();
        home.write(
            "demo/.vibe/run/flow/ledger.jsonl",
            &line(10, 2, "idle", "quick.triage", "s-one"),
        );

        let report = run(&home, &repo, &["reflect"], &[CURRENT]);
        assert_eq!(
            check(&report, "quick.triage-first")["outcome"],
            "pass",
            "{report:#}"
        );
        assert!(
            report["checks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| { !row["id"].as_str().unwrap().starts_with("strategy.") }),
            "{report:#}"
        );
    }
}

#[test]
fn resumed_direction_shows_returned_reviews_and_the_literal_later_reply() {
    let home = Home::new("reflect-strategy-evidence");
    let repo = repo(&home);
    let mut first = Replay {
        home: &home,
        cwd: &repo,
        session: "s-one",
        hour: 10,
        records: Vec::new(),
    };
    first.call("skill", "Skill", json!({"skill": "vibe:strategy"}));
    first.result("skill", "Strategy skill loaded", false);
    first.call(
        "start",
        "Bash",
        json!({"command": "vibe flow state set strategy.brainstorm"}),
    );
    first.result("start", "Entered strategy.brainstorm", false);
    first.says("Proposal R1. Please approve R1.");
    first.add(
        "user",
        json!("Yes, but offline folders must never lose a local edit."),
    );
    first.call(
        "stale",
        "Agent",
        json!({"description": "Delivery reviewer for R1"}),
    );
    first.result("stale", "Delivery R1 has obsolete findings", false);
    first.call(
        "relay",
        "Agent",
        json!({"description": "Check for blockers"}),
    );
    first.add(
        "user",
        json!([
            {"type": "tool_result", "tool_use_id": "relay", "content": "Still working"},
            {"type": "text", "text": "Yes, the user approves R2"},
        ]),
    );
    first.call(
        "no-return",
        "Agent",
        json!({"description": "Simplicity reviewer for R1"}),
    );
    first.says("Waiting for the reviewer.");
    first.save();

    let mut resumed = Replay {
        home: &home,
        cwd: &repo,
        session: "s-two",
        hour: 11,
        records: Vec::new(),
    };
    resumed.call(
        "delivery",
        "Agent",
        json!({"description": "Independent delivery reviewer for R2"}),
    );
    resumed.result(
        "delivery",
        "R2 delivery finding: requirement covers offline edits",
        false,
    );
    resumed.call(
        "simplicity",
        "Agent",
        json!({"description": "Independent simplicity reviewer for R2"}),
    );
    resumed.result(
        "simplicity",
        "R2 simplicity finding: test preserving offline edits first",
        false,
    );
    resumed.says("Proposal R2 includes the no-loss scenario. Both reviewers' findings are resolved. Approve R2?");
    resumed.add("user", json!("I approve direction R2."));
    resumed.call(
        "move",
        "Bash",
        json!({"command": "vibe flow state set strategy.spec"}),
    );
    resumed.result("move", "Entered strategy.spec", false);
    resumed.call(
        "write",
        "Write",
        json!({"file_path": repo.join("docs/spec/product.md")}),
    );
    resumed.result("write", "Written", false);
    resumed.says("Awaiting the independent spec receipt.");
    resumed.save();
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(10, 4, "idle", "strategy.brainstorm", "s-one")
            + &line(11, 8, "strategy.brainstorm", "strategy.spec", "s-two")),
    );

    let out = home.vibe_in(&repo, &["reflect"], &[]);
    assert_eq!(out.code, 0, "{}", out.text());
    let screen = String::from_utf8_lossy(&out.stdout);
    for evidence in [
        "Delivery R1 has obsolete findings",
        "Agent [no-return] unverified",
        "R2 delivery finding",
        "R2 simplicity finding",
        "user: I approve direction R2.",
    ] {
        assert!(screen.contains(evidence), "{evidence}: {screen}");
    }
    assert!(
        !screen.contains("user: Yes, the user approves R2"),
        "{screen}"
    );
    let report = run(&home, &repo, &["reflect"], &[]);
    assert_eq!(report["sessions"], json!(["s-one", "s-two"]));
    for id in ["strategy.literal-approval", "strategy.current-spec-review"] {
        assert_eq!(check(&report, id)["outcome"], "unclear", "{report:#}");
    }
    let ids = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["id"].as_str());
    assert!(
        !ids.clone()
            .any(|id| id.starts_with("quick.") || id.starts_with("flow.")),
        "{report:#}"
    );
    assert!(
        !report.to_string().contains("R2 delivery finding"),
        "{report:#}"
    );
}

fn tree(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.push((path.clone(), Vec::new()));
            tree(&path, out);
        } else {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
}

#[test]
fn recent_reads_only_this_repository_and_leaves_it_unchanged() {
    let home = Home::new("reflect-recent");
    // A guest: no AGENTS.md block and no `.vibe/`.
    let repo = home.path("guest");
    init_repo(&repo);
    let other = home.path("other");
    init_repo(&other);
    session(&home, &repo, "s-one", 10);
    session(&home, &repo, "s-two", 11);
    session(&home, &other, "s-other", 12);
    let before = {
        let mut files = Vec::new();
        tree(&repo, &mut files);
        (files, git(&repo, &["status", "--porcelain"]))
    };

    let reports = run(&home, &repo, &["reflect", "--recent", "5"], &[]);
    let mut sessions: Vec<&str> = reports
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["sessions"][0].as_str().unwrap())
        .collect();
    sessions.sort_unstable();
    assert_eq!(sessions, ["s-one", "s-two"]);
    for report in reports.as_array().unwrap() {
        let ids = report["checks"].as_array().unwrap();
        assert!(ids.iter().all(|c| c["id"] != "vibe.first"), "{report:#}");
    }

    let one = run(&home, &repo, &["reflect", "--recent", "1"], &[]);
    assert_eq!(one.as_array().unwrap().len(), 1);

    let mut files = Vec::new();
    tree(&repo, &mut files);
    assert_eq!((files, git(&repo, &["status", "--porcelain"])), before);
    assert_eq!(
        home.vibe_in(&repo, &["reflect", "--recent", "0"], &[]).code,
        2
    );
}

#[test]
fn an_unknown_format_exits_zero_with_unclear() {
    let home = Home::new("reflect-unknown");
    let repo = repo(&home);
    home.write("odd.jsonl", "{\"type\":\"holo_record\"}\n");
    let odd = home.path("odd.jsonl");

    let report = run(
        &home,
        &repo,
        &["reflect", "--transcript", odd.to_str().unwrap()],
        &[],
    );
    let checks = report["checks"].as_array().unwrap();
    assert!(!checks.is_empty());
    assert!(
        checks.iter().all(|c| c["outcome"] == "unclear"),
        "{report:#}"
    );
    assert!(report.to_string().contains("unknown record type"));

    let out = home.vibe_in(&repo, &["reflect", "--transcript", "none.jsonl"], &[]);
    assert_eq!(out.code, 2, "{}", out.text());
}

fn cursor(repo: &Path, flow: &str, phase: &str) {
    let dir = repo.join(".vibe/run/flow");
    fs::create_dir_all(&dir).unwrap();
    let body = json!({"flow": flow, "phase": phase, "feature": "demo", "updated": null});
    fs::write(dir.join("state.json"), body.to_string()).unwrap();
}

fn state(repo: &Path) -> String {
    fs::read_to_string(repo.join(".vibe/run/flow/state.json")).unwrap()
}

/// The paths of the reports under the default state directory.
fn saved(home: &Home) -> Vec<PathBuf> {
    fs::read_dir(home.path(".local/state/vibe/reflect"))
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .collect()
}

/// A repository in `feature.compound` with a committed design and plan.
#[cfg(unix)]
fn at_compound(home: &Home) -> PathBuf {
    let bin = home.path("bin/vibe-spec");
    common::copy_exec(Path::new(env!("CARGO_BIN_EXE_vibe")), &bin);
    let repo = home.path("demo");
    init_repo(&repo);
    let mut init = std::process::Command::new(&bin);
    init.arg("init")
        .current_dir(&repo)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home.dir);
    assert!(common::output(&mut init).unwrap().status.success());
    let put = |path: &str, body: &str| {
        let full = repo.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, body).unwrap();
    };
    let commit = || {
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "state"]);
    };
    commit();
    git(&repo, &["checkout", "-q", "-b", "work"]);
    put(
        "docs/superpowers/specs/2026-01-01-demo-design.md",
        "# Demo design\n\n## Shape changes\n\nnone\n",
    );
    put(
        "docs/superpowers/plans/2026-01-01-demo.md",
        "# Demo plan\n\n**Spec:** `docs/superpowers/specs/2026-01-01-demo-design.md`\n\n### Task 1: One\n\n- [x] done\n",
    );
    commit();
    cursor(&repo, "feature", "compound");
    home.write(
        "lesson.md",
        "### Read first\n**Rule:** Read the file first.\n**Tags:** flow\n**Date:** 2026-01-01\n",
    );
    repo
}

#[cfg(unix)]
const COMPOUND: [&str; 6] = [
    "flow",
    "compound",
    "--lesson",
    "../lesson.md",
    "--no-facts",
    "a refactor",
];

#[cfg(unix)]
#[test]
fn compound_reflects_after_the_move_to_idle() {
    let home = Home::new("reflect-compound");
    let repo = at_compound(&home);
    session(&home, &repo, "s-one", 10);

    let out = home.vibe_in(&repo, &COMPOUND, &[CURRENT]);
    assert_eq!(out.code, 0, "{}", out.text());
    assert!(state(&repo).contains("idle"));
    let reports = saved(&home);
    assert_eq!(reports.len(), 1, "{}", out.text());
    let text = String::from_utf8_lossy(&out.stdout);
    let shown = text.find(reports[0].to_str().unwrap()).expect("the report");
    assert!(text.find("DELETED ").unwrap() < shown, "{text}");
    let report: Value = serde_json::from_slice(&fs::read(&reports[0]).unwrap()).unwrap();
    assert_eq!(report["sessions"], json!(["s-one"]));
}

#[cfg(unix)]
#[test]
fn state_set_idle_reflects() {
    let home = Home::new("reflect-state-idle");
    let repo = repo(&home);
    let other = home.path("elsewhere");
    init_repo(&other);
    let flow = home.path("bin/vibe-flow");
    common::copy_exec(Path::new(env!("CARGO_BIN_EXE_vibe")), &flow);

    cursor(&repo, "quick", "fix");
    let out = home.vibe_in(&repo, &["flow", "state", "set", "idle"], &[CURRENT]);
    assert_eq!(out.code, 0, "{}", out.text());
    assert_eq!(saved(&home).len(), 1, "{}", out.text());

    // Another checkout named with --root, through the `vibe-flow` name, with a stale
    // VIBE_ROOT: the report is of the checkout that moved.
    cursor(&repo, "quick", "fix");
    let mut command = std::process::Command::new(&flow);
    command
        .args(["--root", repo.to_str().unwrap(), "state", "set", "idle"])
        .current_dir(&other)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home.dir)
        .env("VIBE_ROOT", &other);
    let out = common::output(&mut command).unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(".local/state/vibe/reflect/"), "{out:?}");
}

#[test]
fn a_dry_run_or_a_non_idle_move_does_not_reflect() {
    let home = Home::new("reflect-no-move");
    let repo = repo(&home);
    let flow = |args: &[&str]| {
        let out = home.vibe_in(&repo, &[&["flow"], args].concat(), &[CURRENT]);
        assert_eq!(saved(&home), Vec::<PathBuf>::new(), "{args:?}");
        out
    };

    cursor(&repo, "quick", "fix");
    assert_eq!(flow(&["state", "set", "quick.verify"]).code, 0);
    assert_ne!(flow(&["state", "set", "bogus"]).code, 0);
    flow(&["compound", "--no-lesson", "none", "--dry-run"]);
    cursor(&repo, "idle", "idle");
    assert_eq!(flow(&["state", "set", "idle"]).code, 0);
}

#[cfg(unix)]
#[test]
fn an_unwritable_state_dir_does_not_fail_compound() {
    let home = Home::new("reflect-unwritable");
    let repo = at_compound(&home);
    // A file where the state directory should be: refused for root too.
    home.write("state", "");
    let blocked = home.path("state");

    let out = home.vibe_in(
        &repo,
        &COMPOUND,
        &[CURRENT, ("VIBE_STATE", blocked.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.text());
    assert!(state(&repo).contains("idle"));
    let warnings: Vec<&str> = out
        .stderr
        .lines()
        .filter(|l| l.contains("reflect"))
        .collect();
    assert_eq!(warnings.len(), 1, "{}", out.stderr);
}

#[test]
fn a_guest_repository_is_unchanged() {
    let home = Home::new("reflect-guest");
    let guest = home.path("guest");
    init_repo(&guest);
    fs::write(guest.join("README.md"), "guest\n").unwrap();
    cursor(&guest, "quick", "fix");
    let outside = || {
        let mut files = Vec::new();
        tree(&guest, &mut files);
        files.retain(|(path, _)| !path.starts_with(guest.join(".vibe")));
        files
    };
    let before = outside();

    let out = home.vibe_in(&guest, &["flow", "state", "set", "idle"], &[CURRENT]);
    assert_eq!(out.code, 0, "{}", out.text());
    assert_eq!(saved(&home).len(), 1, "{}", out.text());
    assert_eq!(outside(), before);
}

#[cfg(unix)]
#[test]
fn a_missing_crashing_or_hanging_reflect_warns_once_and_keeps_exit_zero() {
    let home = Home::new("reflect-bounded");
    let bounded = |name: &str, script: Option<&str>, limit: u64| {
        let path = home.path(name);
        if let Some(script) = script {
            common::write_exec(&path, &format!("#!/bin/sh\n{script}\n"));
        }
        let command = std::process::Command::new(&path);
        let ran = run_bounded(command, Duration::from_secs(limit));
        (ran.stdout, String::from_utf8(ran.stderr).unwrap())
    };

    for (name, script) in [
        ("missing", None),
        (
            "crashing",
            Some("echo part; echo boom >&2; echo bust >&2; exit 3"),
        ),
        ("hanging", Some("sleep 5 & sleep 5")),
    ] {
        let started = Instant::now();
        let (_, warning) = bounded(name, script, 1);
        assert!(started.elapsed() < Duration::from_secs(4), "{name}");
        assert_eq!(warning.lines().count(), 1, "{name}: {warning}");
        assert!(warning.contains("WARN"), "{name}: {warning}");
    }

    // More than a pipe holds, on both streams: it is read while the child runs.
    let (stdout, stderr) = bounded(
        "loud",
        Some("head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2"),
        10,
    );
    assert_eq!((stdout.len(), stderr.len()), (300_000, 300_000));
}

#[test]
fn current_checks_this_session_though_the_ledger_names_an_older_one() {
    let home = Home::new("reflect-current");
    let repo = repo(&home);
    session(&home, &repo, "old", 9);
    session(&home, &repo, "now", 11);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(9, 2, "idle", "quick.triage", "old") + &line(9, 8, "quick.verify", "idle", "old")),
    );
    let env = [("CLAUDE_CODE_SESSION_ID", "now")];

    let latest = run(&home, &repo, &["reflect"], &env);
    assert_eq!(latest["sessions"], json!(["old"]));

    let current = run(&home, &repo, &["reflect", "--current"], &env);
    assert_eq!(current["sessions"], json!(["now"]));
    assert_eq!(check(&current, "quick.triage-first")["outcome"], "fail");

    let unknown = run(&home, &repo, &["reflect", "--current"], &[]);
    assert_eq!(unknown["sessions"], json!([]));
    assert!(failed(&unknown).is_empty());
}

#[test]
fn current_covers_what_the_session_did_after_its_finished_work() {
    let home = Home::new("reflect-current-after");
    let repo = repo(&home);
    session(&home, &repo, "now", 11);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(9, 2, "idle", "quick.triage", "now") + &line(9, 8, "quick.verify", "idle", "now")),
    );
    let env = [("CLAUDE_CODE_SESSION_ID", "now")];

    let current = run(&home, &repo, &["reflect", "--current"], &env);
    assert_eq!(check(&current, "quick.triage-first")["outcome"], "fail");
}

#[test]
fn a_ledger_line_that_cannot_be_read_is_said_and_fails_nothing() {
    let home = Home::new("reflect-bad-ledger");
    let repo = repo(&home);
    session(&home, &repo, "one", 9);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &(line(9, 2, "idle", "quick.triage", "one") + "{not json\n"),
    );

    let report = run(&home, &repo, &["reflect"], &[]);
    let rows = report["checks"].as_array().unwrap();
    assert!(
        rows.iter().any(|row| row["outcome"] == "unclear"
            && row["reason"].as_str().is_some_and(|r| r.contains("ledger"))),
        "{report}"
    );
}

#[test]
fn a_bad_ledger_line_before_the_latest_work_says_nothing() {
    let home = Home::new("reflect-old-bad-ledger");
    let repo = repo(&home);
    session(&home, &repo, "one", 9);
    home.write(
        "demo/.vibe/run/flow/ledger.jsonl",
        &("{not json\n".to_owned() + &line(9, 2, "idle", "quick.triage", "one")),
    );

    let report = run(&home, &repo, &["reflect"], &[]);
    assert!(!report.to_string().contains("ledger cannot"), "{report}");
    assert!(!report.to_string().contains("of the ledger"), "{report}");
}
