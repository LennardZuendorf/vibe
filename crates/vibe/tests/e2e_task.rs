#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! Two-repo task workspace end to end (#111). Gated by `VIBE_E2E=1`; `VIBE_E2E_REQUIRE=1` turns a
//! missing prerequisite (`git`) into a failure. Everything runs through the real `vibe` binary
//! against two scratch git repositories (one repo-first, one global-first) in a scratch store,
//! with real worktrees. The facts the run proved are written to
//! `target/e2e-evidence/task-two-repo.json`.
mod common;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::Out;
use common::git::{commit_all, git};
use common::ws::Fx;
use serde_json::{Value, json};

const ID: &str = "feat";
/// `task start` waits about a minute for another holder of the workspace lock.
const LOCK_WAIT_CEILING: Duration = Duration::from_secs(150);

fn gate_open() -> bool {
    if std::env::var_os("VIBE_E2E").is_none() {
        eprintln!(
            "skipped: set VIBE_E2E=1 to run the two-repo task proof (real git worktrees; the stale-lock case waits about a minute)"
        );
        return false;
    }
    let git_ok = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !git_ok {
        assert!(
            std::env::var_os("VIBE_E2E_REQUIRE").is_none(),
            "VIBE_E2E_REQUIRE=1 but `git` is not on PATH"
        );
        eprintln!("skipped: `git` not on PATH");
        return false;
    }
    true
}

/// The facts the run proved, in the order they were asserted.
#[derive(Default)]
struct Facts(Vec<String>);

impl Facts {
    fn check(&mut self, name: &str, cond: bool, detail: impl FnOnce() -> String) {
        assert!(cond, "{name}: {}", detail());
        self.0.push(name.to_string());
    }
}

fn flow(fx: &Fx, ws: &Path, args: &[&str]) -> Out {
    let mut argv = vec!["flow", "--root", ws.to_str().unwrap()];
    argv.extend_from_slice(args);
    fx.vibe(&fx.plain_dir(), &argv)
}

fn cursor_state(ws: &Path) -> String {
    let text = fs::read_to_string(ws.join(".vibe/run/flow/state.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    format!(
        "{}.{}",
        doc["flow"].as_str().unwrap(),
        doc["phase"].as_str().unwrap()
    )
}

fn detail(out: &Out) -> String {
    format!("exit {}\n{}\n{}", out.code, out.text(), out.stderr)
}

fn status_json(fx: &Fx, id: &str) -> (i32, Value) {
    let out = fx.vibe(&fx.plain_dir(), &["task", "status", id, "--json"]);
    let doc: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("status --json: {e}\n{}", detail(&out)));
    (out.code, doc["workspaces"][0].clone())
}

fn entry_state(fx: &Fx, id: &str) -> Option<String> {
    fx.registry()["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .map(|e| e["state"].as_str().unwrap().to_string())
}

fn commits(dir: &Path) -> BTreeSet<String> {
    git(dir, &["rev-list", "HEAD"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn has_object(repo: &Path, sha: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "-e", &format!("{sha}^{{commit}}")])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
        .status
        .success()
}

fn write_evidence(facts: &Facts, extra: Value) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/e2e-evidence");
    fs::create_dir_all(&dir).unwrap();
    let version = std::process::Command::new(env!("CARGO_BIN_EXE_vibe"))
        .arg("--version")
        .output()
        .unwrap();
    let doc = json!({
        "v": 1,
        "test": "two_repo_task_runs_to_ship_gate",
        "timestamp": vibe_flow::cursor::now_utc_seconds(),
        "binary_version": String::from_utf8_lossy(&version.stdout).trim(),
        "facts": facts.0,
        "details": extra,
    });
    let path = dir.join("task-two-repo.json");
    fs::write(&path, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    path
}

#[test]
fn two_repo_task_runs_to_ship_gate() {
    if !gate_open() {
        return;
    }
    let mut f = Facts::default();
    let fx = Fx::new("e2e-task");
    let a_main = fx.registered_unique("a", "a", true, "repo-first");
    let b_main = fx.registered_unique("b", "b", true, "global-first");
    let plain = fx.plain_dir();
    let ws = fx.ws(ID);
    let (a_wt, b_wt) = (ws.join("a"), ws.join("b"));

    // 1. Start the two-repo task with a brief.
    let out = fx.vibe(
        &plain,
        &[
            "task",
            "start",
            ID,
            "--repo",
            "a",
            "--repo",
            "b",
            "--brief",
            "Add the shared widget",
        ],
    );
    f.check("start exits 0", out.code == 0, || detail(&out));
    f.check(
        "one worktree per repo on the shared branch",
        git(&a_wt, &["rev-parse", "--abbrev-ref", "HEAD"]).trim() == "task/feat"
            && git(&b_wt, &["rev-parse", "--abbrev-ref", "HEAD"]).trim() == "task/feat",
        || "branches".into(),
    );
    f.check(
        "brief and spec folder seeded at the workspace root",
        fs::read_to_string(ws.join("brief.md"))
            .unwrap()
            .contains("shared widget")
            && ws.join("spec/docs/superpowers").is_dir()
            && ws.join("AGENTS.md").is_file(),
        || "root files".into(),
    );
    f.check(
        "flow cursor seeded at feature.design",
        cursor_state(&ws) == "feature.design",
        || cursor_state(&ws),
    );
    f.check(
        "entry is ready with the two repos, one per spec mode",
        entry_state(&fx, ID).as_deref() == Some("ready")
            && fx.registry()["workspaces"][0]["repos"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["spec_mode"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
                == ["repo-first", "global-first"],
        || fx.registry().to_string(),
    );

    // 2. Drive the root cursor design -> plan -> impl -> verify; both human gates hold.
    let out = flow(&fx, &ws, &["state", "set", "feature.plan"]);
    f.check(
        "design -> plan",
        out.code == 0 && cursor_state(&ws) == "feature.plan",
        || detail(&out),
    );
    let out = flow(&fx, &ws, &["state", "set", "feature.impl"]);
    f.check(
        "plan -> impl without --confirm is refused at the plan gate",
        out.code == 1
            && out.stderr.contains("human gate")
            && out.stderr.contains("--confirm")
            && cursor_state(&ws) == "feature.plan",
        || detail(&out),
    );
    let out = flow(&fx, &ws, &["state", "set", "feature.impl", "--confirm"]);
    f.check(
        "plan -> impl with --confirm",
        out.code == 0 && cursor_state(&ws) == "feature.impl",
        || detail(&out),
    );
    let out = flow(&fx, &ws, &["state", "set", "feature.verify"]);
    f.check(
        "impl -> verify",
        out.code == 0 && cursor_state(&ws) == "feature.verify",
        || detail(&out),
    );

    // 3. One commit in each repo worktree; the histories stay independent.
    fs::write(a_wt.join("widget-a.txt"), "a side\n").unwrap();
    fs::write(b_wt.join("widget-b.txt"), "b side\n").unwrap();
    commit_all(&a_wt, "feat(a): widget");
    commit_all(&b_wt, "feat(b): widget");
    let (a_set, b_set) = (commits(&a_wt), commits(&b_wt));
    let a_tip = git(&a_wt, &["rev-parse", "HEAD"]).trim().to_string();
    let b_tip = git(&b_wt, &["rev-parse", "HEAD"]).trim().to_string();
    f.check(
        "each repo's branch is one commit ahead of its own main",
        git(&a_wt, &["rev-list", "--count", "main..HEAD"]).trim() == "1"
            && git(&b_wt, &["rev-list", "--count", "main..HEAD"]).trim() == "1",
        || "ahead counts".into(),
    );
    f.check(
        "no commit is shared between the two histories",
        a_set.is_disjoint(&b_set),
        || format!("{:?}", a_set.intersection(&b_set).collect::<Vec<_>>()),
    );
    f.check(
        "a commit of one repo does not exist in the other repo",
        !has_object(&b_main, &a_tip) && !has_object(&a_main, &b_tip),
        || "cross objects".into(),
    );
    f.check(
        "the root cursor did not move when the repos were committed",
        cursor_state(&ws) == "feature.verify",
        || cursor_state(&ws),
    );
    let (code, row) = status_json(&fx, ID);
    f.check(
        "status of the healthy workspace: exit 0, phase verify, both repos ahead by 1, no problems",
        code == 0
            && row["phase"] == "verify"
            && row["problems"] == json!([])
            && row["repos"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["ahead"] == 1 && r["uncommitted"] == 0),
        || row.to_string(),
    );

    // 4. Interrupted start: repo b cannot take its worktree, so the start fails after a's was
    //    created. The registry keeps the intent as `creating`; the retry completes it.
    let squat = fx.base.join("squat");
    git(
        &b_main,
        &[
            "worktree",
            "add",
            "-q",
            squat.to_str().unwrap(),
            "-b",
            "task/intr",
        ],
    );
    let intr = fx.ws("intr");
    let start_intr = [
        "task",
        "start",
        "intr",
        "--repo",
        "a",
        "--repo",
        "b",
        "--brief",
        "Resume proof",
    ];
    let out = fx.vibe(&plain, &start_intr);
    f.check(
        "interrupted start fails with one line naming repo b",
        out.code == 1
            && out.stderr.starts_with("vibe: ")
            && out.stderr.trim_end().lines().count() == 1
            && out.stderr.contains("b:"),
        || detail(&out),
    );
    f.check(
        "the interruption left a `creating` entry and only a's worktree",
        entry_state(&fx, "intr").as_deref() == Some("creating")
            && intr.join("a").is_dir()
            && !intr.join("b").exists(),
        || fx.registry().to_string(),
    );
    git(
        &b_main,
        &["worktree", "remove", "--force", squat.to_str().unwrap()],
    );
    let out = fx.vibe(&plain, &start_intr);
    f.check("resumed start exits 0", out.code == 0, || detail(&out));
    f.check(
        "resume completed the workspace: ready, both worktrees on the branch, a's not duplicated",
        entry_state(&fx, "intr").as_deref() == Some("ready")
            && git(&intr.join("a"), &["rev-parse", "--abbrev-ref", "HEAD"]).trim() == "task/intr"
            && git(&intr.join("b"), &["rev-parse", "--abbrev-ref", "HEAD"]).trim() == "task/intr"
            && git(&a_main, &["worktree", "list", "--porcelain"])
                .matches("worktree ")
                .count()
                == 3
            && cursor_state(&intr) == "feature.design",
        || fx.registry().to_string(),
    );

    // 5. Stale lock: a holder that died leaves `workspace-<id>.lock`. The start waits, then
    //    refuses with the path to remove; after removal the start succeeds.
    let lock = fx.store().join("workspace-locked.lock");
    fs::create_dir_all(fx.store()).unwrap();
    fs::write(&lock, "999999:0:0").unwrap();
    let began = Instant::now();
    let out = fx.vibe(
        &plain,
        &["task", "start", "locked", "--repo", "a", "--repo", "b"],
    );
    let waited = began.elapsed();
    f.check(
        "stale lock: start refuses within its wait with one line naming the lock path",
        out.code == 1
            && waited < LOCK_WAIT_CEILING
            && out.stderr.starts_with("vibe: ")
            && out.stderr.trim_end().lines().count() == 1
            && out.stderr.contains(lock.to_str().unwrap()),
        || format!("{waited:?}\n{}", detail(&out)),
    );
    f.check(
        "the refused start created nothing",
        entry_state(&fx, "locked").is_none() && !fx.ws("locked").exists(),
        || fx.registry().to_string(),
    );
    fs::remove_file(&lock).unwrap();
    let out = fx.vibe(
        &plain,
        &["task", "start", "locked", "--repo", "a", "--repo", "b"],
    );
    f.check(
        "after removing the lock the start succeeds",
        out.code == 0 && entry_state(&fx, "locked").as_deref() == Some("ready"),
        || detail(&out),
    );

    // 6. Per-repo failure: delete b's worktree of `feat`; status names b, exits 1, a stays fine.
    fs::remove_dir_all(&b_wt).unwrap();
    let out = fx.vibe(&plain, &["task", "status", ID]);
    let text = out.text();
    f.check(
        "broken b worktree: status exits 1 with a problem row naming b",
        out.code == 1
            && text
                .lines()
                .any(|l| l.trim_start().starts_with("problem: b: worktree ")),
        || detail(&out),
    );
    let (code, row) = status_json(&fx, ID);
    let problems: Vec<String> = row["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_string())
        .collect();
    f.check(
        "only b is reported; a's row is intact",
        code == 1
            && !problems.is_empty()
            && problems.iter().all(|p| p.starts_with("b: "))
            && row["repos"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["name"] == "a" && r["ahead"] == 1),
        || row.to_string(),
    );

    // 7. The ship gate: verify -> compound needs the human's confirmation.
    let before = fs::read(ws.join(".vibe/run/flow/state.json")).unwrap();
    let out = flow(&fx, &ws, &["state", "set", "feature.compound"]);
    f.check(
        "verify -> compound without --confirm is refused at the ship gate; cursor unchanged",
        out.code == 1
            && out.stderr.contains("human gate")
            && out.stderr.contains("approves ship")
            && fs::read(ws.join(".vibe/run/flow/state.json")).unwrap() == before
            && cursor_state(&ws) == "feature.verify",
        || detail(&out),
    );

    let path = write_evidence(
        &f,
        json!({
            "repos": {"a": "repo-first", "b": "global-first"},
            "workspace": ID,
            "branch": "task/feat",
            "a_tip": a_tip,
            "b_tip": b_tip,
            "final_cursor": cursor_state(&ws),
        }),
    );
    eprintln!("evidence: {}", path.display());
}

/// Waits until `path` exists; panics with `what` after `within`.
fn wait_for(path: &Path, within: Duration, what: &str) {
    let began = Instant::now();
    while !path.exists() {
        assert!(began.elapsed() < within, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A real `vibe task start` is SIGKILLed while it holds its workspace lock. Git's
/// `post-checkout` hook is the seam: it runs inside `git worktree add`, which `task start` runs
/// under the lock, and blocks until the test lets it go, so the kill lands at a known point and
/// not on a race. Proves the lock outlives the process, `vibe doctor` names it, and removing it
/// by hand lets `task start` resume the `creating` workspace.
#[test]
fn killed_start_leaves_a_lock_that_doctor_names_and_removing_it_resumes() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Stdio;

    if !gate_open() {
        return;
    }
    let mut f = Facts::default();
    let fx = Fx::new("e2e-kill");
    let main = fx.registered_unique("a", "a", true, "repo-first");
    let plain = fx.plain_dir();
    let ws = fx.ws(ID);
    let lock = fx.store().join(format!("workspace-{ID}.lock"));

    let gates = fx.base.join("gates");
    fs::create_dir_all(&gates).unwrap();
    let (entered, release, done) = (
        gates.join("entered"),
        gates.join("release"),
        gates.join("done"),
    );
    let hook = main.join(".git/hooks/post-checkout");
    fs::write(
        &hook,
        format!(
            "#!/bin/sh\n: > '{}'\nwhile [ ! -e '{}' ]; do sleep 0.05; done\n: > '{}'\n",
            entered.display(),
            release.display(),
            done.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

    let start_args = ["task", "start", ID, "--repo", "a", "--brief", "Kill proof"];
    let mut cmd = fx.command(&plain);
    cmd.args(start_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = common::spawn_guarded(&mut cmd).unwrap();
    wait_for(&entered, Duration::from_secs(60), "the start to reach git");

    // The start is inside `git worktree add`, under both its locks' protection.
    f.check(
        "the running start holds workspace-<id>.lock",
        fs::read_to_string(&lock).is_ok_and(|t| t.starts_with(&format!("{}:", child.id()))),
        || format!("{:?}", fs::read_to_string(&lock)),
    );
    child.kill().unwrap();
    let status = child.wait().unwrap();
    f.check(
        "the start died from SIGKILL, so it released nothing",
        status.signal() == Some(9),
        || format!("{status:?}"),
    );
    // Let the orphaned hook, and so git, finish; the resume must not block on it.
    fs::write(&release, "").unwrap();
    wait_for(
        &done,
        Duration::from_secs(60),
        "the orphaned hook to finish",
    );
    fs::remove_file(&hook).unwrap();

    f.check("the lock remains after the kill", lock.is_file(), || {
        format!("{} is gone", lock.display())
    });
    f.check(
        "the interrupted start left a `creating` entry",
        entry_state(&fx, ID).as_deref() == Some("creating"),
        || fx.registry().to_string(),
    );

    let out = fx.vibe(&plain, &["doctor"]);
    let text = out.text();
    let named = text
        .lines()
        .find(|l| l.starts_with("workspace lock ") && l.contains(lock.to_str().unwrap()));
    f.check(
        "doctor names the lock file with its holder and age",
        named.is_some_and(|l| l.contains(&format!("held by {}", child.id())) && l.contains("age ")),
        || detail(&out),
    );

    fs::remove_file(&lock).unwrap();
    let out = fx.vibe(&plain, &start_args);
    f.check("the resumed start exits 0", out.code == 0, || detail(&out));
    f.check(
        "the resume completed the workspace: ready, worktree on the branch, cursor seeded",
        entry_state(&fx, ID).as_deref() == Some("ready")
            && git(&ws.join("a"), &["rev-parse", "--abbrev-ref", "HEAD"]).trim() == "task/feat"
            && cursor_state(&ws) == "feature.design",
        || fx.registry().to_string(),
    );
    f.check("the resume released its own lock", !lock.exists(), || {
        format!("{} is back", lock.display())
    });
    f.check(
        "doctor no longer lists a workspace lock",
        !fx.vibe(&plain, &["doctor"])
            .text()
            .lines()
            .any(|l| l.starts_with("workspace lock ")),
        || "still listed".into(),
    );
}

// Task 3: the built-in Flow writer shares the standalone refusal.
#[test]
fn task_to_pr_builtin_flow_preserves_partial_guided_claim() {
    let fx = Fx::new("task-to-pr-guided-claim");
    let repo = fx.plain_dir();
    let data = repo.join(".agents/flow");
    fs::create_dir_all(&data).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/state-machine.json"),
        data.join("state-machine.json"),
    )
    .unwrap();
    let runtime = repo.join(".vibe/run/flow");
    fs::create_dir_all(&runtime).unwrap();
    let marker = runtime.join("guided.marker.json");
    fs::write(&marker, b"{}").unwrap();
    for args in [
        &["state", "set", "idle"][..],
        &["state", "upgrade", "v2-test", "plan", "scope"][..],
        &["state", "recover", "digest", "v2-test", "plan", "scope"][..],
    ] {
        let out = flow(&fx, &repo, args);
        assert_ne!(out.code, 0, "{}", detail(&out));
        assert!(out.stderr.contains("guided"), "{}", detail(&out));
        assert!(!runtime.join("runs").exists());
        assert!(!runtime.join("state.json").exists());
        assert_eq!(fs::read(&marker).unwrap(), b"{}");
    }
}

// Task 3: idle CLI and hook orders use the same registered Spec destinations.
#[test]
fn task_to_pr_guided_orders_use_global_spec_at_idle() {
    let fx = Fx::new("guided-idle-orders");
    let repo = fx.registered_unique("api", "api", false, "global-first");
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "alpha",
            "--checkout",
            repo.to_str().unwrap(),
            "--base",
            "main",
            "--project",
            "api",
            "--feature",
            "alpha",
        ],
    );
    assert_eq!(out.code, 0, "{}", detail(&out));
    // The embedded CLI and hooks must work without a sibling executable named vibe.
    let binary = fx.base.join("vibe-local");
    common::copy_exec(Path::new(env!("CARGO_BIN_EXE_vibe")), &binary);
    let elsewhere = fx.plain_dir();
    let fixture_env = fx.command(&elsewhere);
    let run_flow = |root: &Path, store: &Path, args: &[&str]| {
        let mut command = std::process::Command::new(&binary);
        command.current_dir(&elsewhere).env_clear().envs(
            fixture_env
                .get_envs()
                .filter_map(|(key, value)| value.map(|value| (key, value))),
        );
        let output = common::output(
            command
                .env("VIBE_STORE", store)
                .args(["flow", "--root", root.to_str().unwrap()])
                .args(args),
        )
        .unwrap();
        Out {
            code: output.status.code().unwrap_or(-1),
            stdout: output.stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    };
    let orders = run_flow(&repo, &fx.store(), &["orders"]);
    let hook = run_flow(&repo, &fx.store(), &["hook", "user-prompt-submit-inject"]);
    for out in [&orders, &hook] {
        assert_eq!(out.code, 0, "{}", detail(out));
        assert!(
            out.text()
                .contains("superpowers/specs/YYYY-MM-DD-alpha-design.md"),
            "{}",
            detail(out)
        );
        assert!(
            out.text().contains("superpowers/plans/YYYY-MM-DD-alpha.md"),
            "{}",
            detail(out)
        );
        assert!(!out.text().contains("docs/superpowers"));
        assert!(!out.text().contains("spec-less"));
    }
    for (root, store) in [
        (&elsewhere, fx.store()),
        (&repo, fx.base.join("unregistered-store")),
    ] {
        let orders = run_flow(root, &store, &["orders"]);
        assert_eq!(orders.code, 0, "{}", detail(&orders));
        assert!(orders.text().contains("spec-less"), "{}", detail(&orders));
        let hook = run_flow(root, &store, &["hook", "user-prompt-submit-inject"]);
        assert_eq!(hook.code, 0, "{}", detail(&hook));
        assert!(hook.stdout.is_empty(), "{}", detail(&hook));
    }
}

// Unit 6. The public strategy gates stay closed. Seed only the records that an
// approved run would have reached, then exercise the installed CLI and hook boundary.
#[test]
fn task_to_pr_integrated_status_resume_and_production_refusal() {
    use common::ws::{put, write_cursor};
    use std::os::unix::fs::symlink;
    use vibe_flow::candidate;

    const TASK: &str = "integrated";
    const RUN: &str = "fixture-flow-run";
    const APPROVAL: &str = "fixture-approval";
    const UNIT: &str = "Task 1";
    const ACCEPTED_REVISION: u64 = 5;
    const REVISION: u64 = ACCEPTED_REVISION + 1;
    const SOURCE: &str = "src/lib.rs";
    const DESIGN: &str = "# Integrated fixture\n\nReturn the value 2 from `value`.\n";
    const PLAN: &str = r#"# Integrated plan

**Spec:** [Integrated fixture](../specs/2026-01-15-integrated-design.md)

### Task 1: Return the requested value

- [x] Update `src/lib.rs`.
- [x] Run `["grep","-Fq","{ 2 }","src/lib.rs"]`.
"#;

    let fx = Fx::new("task-to-pr-integrated");
    let elsewhere = fx.plain_dir();
    let repo = fx.registered_unique("pilot", "pilot", false, "global-first");
    let bin = fx.base.join("bin");
    fs::create_dir(&bin).unwrap();
    let binary = bin.join("vibe");
    common::copy_exec(Path::new(env!("CARGO_BIN_EXE_vibe")), &binary);
    let host = fx.base.join("review-host");
    fs::create_dir(&host).unwrap();
    let fakehost = include_str!("../../vibe-flow/tests/support/fakehost");
    common::write_exec(&bin.join("review-fixture"), fakehost);
    common::write_exec(
        &bin.join("claude"),
        "#!/bin/sh\n[ \"${1:-}\" != plugin ] || exit 0\nexec \"$(dirname \"$0\")/review-fixture\" \"$@\"\n",
    );
    let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let command = |cwd: &Path| {
        let fixture_env = fx.command(cwd);
        let mut cmd = std::process::Command::new(&binary);
        cmd.current_dir(cwd).env_clear().envs(
            fixture_env
                .get_envs()
                .filter_map(|(key, value)| value.map(|value| (key, value))),
        );
        cmd.env("PATH", &path)
            .env("VIBE_FAKEHOST_MODE", "script")
            .env("VIBE_FAKEHOST_DIR", &host);
        cmd
    };
    let invoke = |cwd: &Path, args: &[&str], input: &[u8]| {
        let mut cmd = command(cwd);
        let out = common::output_with_stdin(cmd.args(args), input).unwrap();
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    };
    let ok = |out: Out| {
        assert_eq!(out.code, 0, "{}", detail(&out));
        out
    };
    let json_out = |out: Out| -> Value {
        let out = ok(out);
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", detail(&out)))
    };
    let blocked = |out: Out, reason: &str| {
        assert_ne!(out.code, 0, "{}", detail(&out));
        assert!(detail(&out).contains(reason), "{}", detail(&out));
    };
    let code = repo.to_str().unwrap();
    let projects = json_out(invoke(&elsewhere, &["spec", "project", "list"], b""));
    let project = projects["projects"][0]["id"].as_str().unwrap();
    let from_root = |cwd: &Path, args: &[&str], input: &[u8]| {
        let mut argv = vec!["flow", "--root", code];
        argv.extend_from_slice(args);
        invoke(cwd, &argv, input)
    };
    let read_task = |cwd| json_out(invoke(cwd, &["task", "status", TASK, "--json"], b""));
    let spec = |op: &str, extra: &[&str], input: &[u8]| {
        let mut args = vec![
            "spec",
            "--project",
            project,
            "--checkout",
            code,
            "feature",
            op,
            TASK,
            "--expect-branch",
            "topic",
            "--flow-root",
            code,
        ];
        args.extend_from_slice(extra);
        invoke(&elsewhere, &args, input)
    };
    let preview = || json_out(spec("preview", &["--json"], b""));

    // Commit the projected instructions as a project can when Claude is wired at user scope.
    // The local install receipt stays in the installer fixture.
    let install_root = fx.base.join("install-root");
    common::git::init_repo(&install_root);
    symlink("AGENTS.md", install_root.join("CLAUDE.md")).unwrap();
    ok(invoke(
        &install_root,
        &["install", "--claude", "--local", "--no-plugins", "--yes"],
        b"",
    ));
    for file in ["AGENTS.md", ".gitignore"] {
        fs::copy(install_root.join(file), repo.join(file)).unwrap();
    }
    symlink("AGENTS.md", repo.join("CLAUDE.md")).unwrap();
    let payload = fx
        .base
        .join(".local/share/vibe/plugins")
        .join(env!("CARGO_PKG_VERSION"))
        .join("claude");
    let root_skill = fs::read_to_string(payload.join("skills/vibe/SKILL.md")).unwrap();
    let task_skill = fs::read_to_string(payload.join("skills/task/SKILL.md")).unwrap();
    assert!(root_skill.contains("The guided Feature recipe is disabled"));
    assert!(task_skill.contains("vibe task status <task-id> --json"));
    let claude = fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert_eq!(claude.matches("<!-- vibe:route -->").count(), 1);
    let hooks: Value =
        serde_json::from_slice(&fs::read(payload.join("hooks/hooks.json")).unwrap()).unwrap();
    let hook = |event: &str, data: Value| {
        let line = hooks["hooks"][event][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let (program, args) = line.strip_prefix('"').unwrap().split_once('"').unwrap();
        assert_eq!(fs::canonicalize(program).unwrap(), binary);
        let args = args.split_ascii_whitespace().collect::<Vec<_>>();
        json_out(invoke(&repo, &args, data.to_string().as_bytes()))
    };

    put(&repo.join(SOURCE), "pub fn value() -> u8 { 1 }\n");
    commit_all(&repo, "install fixture and add baseline code");
    let base = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["switch", "-c", "topic"]);
    ok(invoke(
        &repo,
        &[
            "spec",
            "branch",
            "init",
            "topic",
            "--from",
            "main",
            "--project",
            project,
        ],
        b"",
    ));
    ok(invoke(
        &elsewhere,
        &[
            "task",
            "register",
            TASK,
            "--checkout",
            code,
            "--base",
            "main",
            "--project",
            project,
            "--feature",
            TASK,
            "--outcome",
            "draft",
        ],
        b"",
    ));
    let registered = read_task(&elsewhere);
    assert_eq!(registered, read_task(&repo));
    assert_eq!(registered["v"], 1);
    let row = &registered["workspaces"][0];
    assert_eq!(row["flow_root"], json!(repo));
    assert_eq!(row["ownership"], "external");
    assert_eq!(row["flow"], "idle");
    assert_eq!(row["spec"]["store"], "global");
    let bind = &row["guided"]["bind"];
    assert_eq!(bind["context"]["root"], json!(repo));
    assert_eq!(bind["context"]["anchor"], row["spec"]["anchor"]);
    blocked(
        from_root(
            &elsewhere,
            &["state", "guided", "bind"],
            bind.to_string().as_bytes(),
        ),
        "strategy disposition",
    );

    let design_path = "superpowers/specs/2026-01-15-integrated-design.md";
    let plan_path = "superpowers/plans/2026-01-15-integrated.md";
    for (kind, path, body) in [("design", design_path, DESIGN), ("plan", plan_path, PLAN)] {
        let before = preview();
        ok(spec(
            "create",
            &[
                "--kind",
                kind,
                "--path",
                path,
                "--expect-revision",
                before["revision"].as_str().unwrap(),
            ],
            body.as_bytes(),
        ));
    }
    let approved = preview();
    let anchor = Path::new(approved["anchor"].as_str().unwrap())
        .parent()
        .unwrap();
    assert!(!anchor.starts_with(&repo));
    assert_eq!(
        fs::read_to_string(anchor.join(design_path)).unwrap(),
        DESIGN
    );
    assert_eq!(fs::read_to_string(anchor.join(plan_path)).unwrap(), PLAN);
    assert!(!repo.join("docs/superpowers").exists());
    assert!(!repo.join("superpowers").exists());

    let destination = json!({
        "host":"github.com","head_repo":"fixture/project","base_repo":"fixture/project",
        "head_id":1,"base_id":1,"push_url":"https://github.com/fixture/project.git",
        "head_ref":"refs/heads/topic","base_ref":"refs/heads/main","account_id":7,"account":"fixture",
    });
    git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            destination["push_url"].as_str().unwrap(),
        ],
    );
    let candidate =
        |changed: bool| task_to_pr_fixture_candidate(&repo, &base, changed.then_some(SOURCE));
    let digest = |tag: &str, bytes: &[u8]| task_to_pr_fixture_digest(&repo, tag, bytes);
    let baseline = candidate(false);
    put(&repo.join(SOURCE), "pub fn value() -> u8 { 2 }\n");
    let accepted_candidate = candidate(true);
    let argv = json!(["grep", "-Fq", "{ 2 }", SOURCE]);
    assert!(PLAN.contains(&format!("`{argv}`")));
    let checks = json!([{"id":"value","argv":argv,"exit":0}]);
    let runtime = repo.join(".vibe/run/flow");
    write_cursor(&repo, "feature", "impl", TASK);
    let reservation = &bind["reservation_id"];
    let context = &bind["context"];
    let mut binding = json!({
        "v":1,"task_id":TASK,"reservation_id":reservation,"run_id":RUN,"revision":ACCEPTED_REVISION,
        "verify_epoch":0,"context":context,"checkout":context["identity"],
        "cursor_fingerprint":digest("primary", &fs::read(runtime.join("state.json")).unwrap()),
        "terminal":false,"attempt":null,"reopened":[],"rework_count":0,
        "approval":{"id":APPROVAL,"mode":"subagent","retry_limit":2,
            "units":[{"id":UNIT,"paths":[SOURCE],"checks":checks}],
            "actions":["prepare-commit","draft"],"destinations":[destination.to_string()],"baseline":baseline,
            "artifacts":{"design":approved["design"],"plan":approved["plan"],"requirements":approved["requirements"]["digest"]},
            "requirements_bytes":digest("approved-requirements", format!("{}\n", approved["requirements"]["source"]).as_bytes()),
            "plan_bytes":digest("approved-plan", PLAN.as_bytes())},
        "accepted":{UNIT:{"id":"fixture-acceptance","unit":UNIT,"run_id":RUN,"approval_id":APPROVAL,
            "attempt_id":"fixture-attempt","candidate":accepted_candidate,"checks":checks,"revision":ACCEPTED_REVISION,
            "changed_paths":[SOURCE],"request":{"task_id":TASK,"reservation_id":reservation,"run_id":RUN,
                "expected_revision":ACCEPTED_REVISION-1,"unit":UNIT,"attempt_id":"fixture-attempt"}}},
        "verify_candidate":null,
    });
    let binding_path = runtime.join("guided.binding.json");
    put(&binding_path, &binding.to_string());
    put(
        &runtime.join("guided.marker.json"),
        &json!({"v":1,"task_id":TASK,"reservation_id":reservation,"run_id":RUN,"root":repo})
            .to_string(),
    );
    json_out(invoke(
        &elsewhere,
        &["task", "flow", TASK, "attach", "--run", RUN],
        b"",
    ));

    git(&repo, &["add", "--", SOURCE]);
    let prepare = |args: &[&str]| {
        let mut command = vec!["task", "pr", TASK, "prepare-commit"];
        command.extend_from_slice(args);
        json_out(invoke(&elsewhere, &command, b""))
    };
    let prepare_preview = prepare(&["--preview"]);
    assert_eq!(prepare_preview["head"], base);
    let prepared = prepare(&["--attestation", &prepare_preview.to_string()]);
    assert_eq!(prepared["state"], "prepared");
    commit_all(&repo, "implement scoped change");
    let commit = json_out(invoke(
        &elsewhere,
        &["task", "pr", TASK, "observe-commit"],
        b"",
    ));
    let head = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]).trim().to_owned();
    assert_eq!(
        commit,
        json!({"state":"observed","head":head,"tree":tree,"parent":base})
    );
    assert_eq!(
        git(&repo, &["diff", "--name-only", &base, &head]).trim(),
        SOURCE
    );

    let candidate = candidate(true);
    write_cursor(&repo, "feature", "verify", TASK);
    let cursor = fs::read(runtime.join("state.json")).unwrap();
    let fingerprint = digest("primary", &cursor);
    binding["revision"] = json!(REVISION);
    binding["verify_epoch"] = json!(1);
    binding["cursor_fingerprint"] = json!(fingerprint);
    binding["verify_candidate"] = candidate.clone();
    put(&binding_path, &binding.to_string());

    // Observe the committed code head in Spec before Review pins its revision.
    ok(invoke(
        &repo,
        &["spec", "context", "--project", project, "--checkout", code],
        b"",
    ));
    let validation = invoke(
        &repo,
        &[
            "spec",
            "--project",
            project,
            "--checkout",
            code,
            "validate",
            "--strict",
            "--spec-only",
        ],
        b"",
    );
    ok(validation);
    let review_args = [
        "review",
        "--host",
        "claude",
        "--base",
        "main",
        "--feature",
        TASK,
        "--record",
        "--json",
    ];
    let review_result = from_root(&repo, &review_args, b"");
    assert_eq!(
        review_result.code,
        0,
        "{}\ntracked: {}\nothers: {}",
        detail(&review_result),
        git(&repo, &["status", "--porcelain", "--untracked-files=no"]),
        git(&repo, &["ls-files", "--others"])
    );
    let review = json_out(review_result);
    assert_eq!(review["verdict"], "passed", "{review}");
    let review_run = &review["run_id"];
    assert!(review_run.is_string(), "{review}");
    for stage in ["s1", "s2"] {
        let prompt = fs::read_to_string(host.join(format!("prompt.{stage}.1"))).unwrap();
        assert!(prompt.contains(SOURCE), "{prompt}");
    }
    let before_hook = read_task(&elsewhere);
    let before_hook = &before_hook["workspaces"][0];
    assert_eq!(
        before_hook["review"]["fresh"], true,
        "before hooks: {}",
        before_hook["review"]
    );
    let startup = hook(
        "SessionStart",
        json!({"hook_event_name":"SessionStart","cwd":repo,
        "session_id":"new-session","source":"startup"}),
    );
    assert!(
        startup["hookSpecificOutput"]["additionalContext"].is_string(),
        "{startup}"
    );
    let prompt = hook(
        "UserPromptSubmit",
        json!({"hook_event_name":"UserPromptSubmit","cwd":repo,
        "session_id":"new-session","prompt":"Continue the approved change."}),
    );
    let live_status = json_out(from_root(&elsewhere, &["status"], b""));
    assert_eq!(live_status["state"], "feature.verify");
    assert_eq!(live_status["run_id"], RUN);
    assert_eq!(live_status["verify_candidate"], candidate);
    let live_orders = ok(from_root(&elsewhere, &["orders"], b"")).text();
    assert!(
        live_orders.contains(&format!("run={RUN} revision={REVISION} root={code}")),
        "{live_orders}"
    );
    assert!(
        prompt["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains(live_orders.trim()),
        "{prompt}"
    );
    let status = read_task(&elsewhere);
    assert_eq!(status, read_task(&repo));
    let row = &status["workspaces"][0];
    assert_eq!(row["problems"], json!([]), "{row}");
    assert_eq!(row["phase"], "verify");
    assert_eq!(row["candidate"], commit);
    assert_eq!(row["guided"]["run_id"], RUN);
    assert_eq!(row["guided"]["revision"], REVISION);
    assert_eq!(row["guided"]["progress"]["accepted"], 1);
    assert_eq!(row["guided"]["approval_current"], true);
    assert_eq!(
        row["guided"]["verify_candidate"]["digest"],
        candidate["digest"]
    );
    for name in ["head", "tree", "base", "merge_base"] {
        assert_eq!(row["review"][name], candidate[name], "{row}");
    }
    assert_eq!(row["review"]["run_id"], *review_run);
    assert_eq!(
        row["spec"]["revision"], before_hook["spec"]["revision"],
        "hook changed scoped Spec revision"
    );
    assert_eq!(row["review"]["fresh"], true, "{}", row["review"]);
    assert_eq!(row["review"]["verdict"], "passed");
    assert_eq!(
        json_out(from_root(&elsewhere, &review_args, b""))["run_id"],
        *review_run
    );

    // Model a lost draft-create response with the matching Task intent and Flow permit.
    // The isolated peer accepts observations and records any attempted mutation.
    let remote = fx.base.join("remote");
    fs::create_dir(&remote).unwrap();
    let route = |name: &str, body: Value| put(&remote.join(name), &body.to_string());
    install_draft_review_peer(&bin);
    route("user", json!({"id":7,"login":"fixture","type":"User"}));
    route(
        "repo",
        json!({"id":1,"full_name":"fixture/project","default_branch":"main","archived":false,"disabled":false}),
    );
    let tips = |branch, sha| json!({"ref":branch,"object":{"type":"commit","sha":sha}});
    route("base", tips("refs/heads/main", &base));
    route("head", tips("refs/heads/topic", &head));
    route("pulls", json!([]));
    route(
        "threads",
        json!({"data":{"repository":{"databaseId":1,"pullRequest":{"number":42,
        "reviewThreads":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}),
    );
    route("branch", json!({"protected":false,"commit":{"sha":base}}));
    route(
        "rules",
        json!([{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"unit","integration_id":17}]}}]),
    );
    route("status", json!({"total_count":0,"sha":head,"statuses":[]}));
    let check_run = |conclusion| {
        json!({"total_count":1,"check_runs":[{"head_sha":head,"name":"unit","status":"completed",
        "conclusion":conclusion,"app":{"id":17}}]})
    };
    route("checks", check_run("failure"));

    let hash = |value: Value| candidate::digest(&repo, value.to_string().as_bytes()).unwrap();
    let draft_key = hash(json!([
        "draft",
        [TASK, 1, 1, "refs/heads/topic", "refs/heads/main"]
    ]));
    let key = draft_key.strip_prefix("git-object:").unwrap();
    let body = format!("Draft for independent review.\n\n<!-- vibe-task-effect:{key} -->");
    // A head other than the verified candidate is refused before any effect.
    let wrong = "0".repeat(40);
    blocked(
        invoke(
            &elsewhere,
            &["task", "pr", TASK, "draft", "--head", &wrong, "--preview"],
            b"",
        ),
        "requested delivery head is not the current candidate",
    );
    let tuple = json_out(invoke(
        &elsewhere,
        &["task", "pr", TASK, "draft", "--head", &head, "--preview"],
        b"",
    ));
    assert_eq!(tuple["destination"], destination);
    assert_eq!(tuple["approval_id"], APPROVAL);
    assert!(tuple["review_run"].is_null());
    assert_eq!(tuple["body_digest"], hash(json!(body)));
    let effect = json!({"key":key,"reservation":reservation,"tuple":tuple,"result":null});
    fx.edit_entry(TASK, |entry| {
        entry["delivery"].as_array_mut().unwrap().push(effect)
    });
    let permit_path = runtime.join("guided.effect.json");
    let permit = json!({"key":key,"task_id":TASK,"reservation_id":reservation,"run_id":RUN,
        "revision":REVISION,"approval_id":APPROVAL,"operation":"draft",
        "observation_digest":candidate::digest(&repo, format!("{tuple}\n").as_bytes()).unwrap()});
    put(&permit_path, &permit.to_string());
    let before_status = fs::read(remote.join("calls")).unwrap();
    let pending = read_task(&elsewhere);
    assert_eq!(pending, read_task(&repo));
    let row = &pending["workspaces"][0];
    assert_eq!(row["next_action"], "reconcile");
    assert_eq!(row["pending_effect"]["key"], key);
    assert_eq!(row["pending_effect"]["state"], "admitted");
    assert_eq!(row["pending_effect"]["run_id"], RUN);
    assert!(row["pr"].is_null());
    assert_eq!(fs::read(remote.join("calls")).unwrap(), before_status);

    let reconcile = |cwd| invoke(cwd, &["task", "pr", TASK, "reconcile"], b"");
    blocked(
        reconcile(&elsewhere),
        "possibly sent effect has no proven result",
    );
    assert_eq!(
        fs::read_to_string(&permit_path).unwrap(),
        permit.to_string()
    );
    let url = "https://github.com/fixture/project/pull/42";
    route(
        "draft",
        json!({"id":99,"number":42,"html_url":url,"title":"Draft for integrated",
        "body":body,"state":"open","draft":true,"merged":false,"user":{"id":7,"login":"fixture"},
        "head":{"repo":{"id":1},"ref":"topic","sha":head},"base":{"repo":{"id":1},"ref":"main","sha":base}}),
    );
    route("pulls", json!([{"id":99,"number":42}]));
    let observed = json_out(reconcile(&repo));
    assert_eq!(
        observed,
        json!({"state":"observed","pr":42,"url":url,"head":head,"base":base})
    );
    assert_eq!(fs::read_to_string(&permit_path).unwrap().trim(), "null");
    let failed = json_out(reconcile(&elsewhere));
    assert_eq!(failed["handoff"]["state"], "paused", "{failed}");
    assert!(
        failed["handoff"]["reason"]
            .as_str()
            .unwrap()
            .contains("required exact-head CI"),
        "{failed}"
    );
    route("checks", check_run("success"));
    let ready = json_out(reconcile(&elsewhere));
    assert_eq!(ready["pr"], observed["pr"]);
    assert_eq!(ready["handoff"]["state"], "passed", "{ready}");
    assert_eq!(
        ready["handoff"]["required_ci"],
        json!([{"name":"unit","app_id":17,"head":head,"state":"passed"}])
    );
    assert_eq!(ready["handoff"]["checks"], checks);
    let after = read_task(&elsewhere);
    let row = &after["workspaces"][0];
    assert_eq!(row["phase"], "verify");
    assert_eq!(row["pr"], observed);
    assert_eq!(row["review"]["fresh"], true);
    assert!(row["pending_effect"].is_null());

    blocked(
        from_root(
            &elsewhere,
            &["state", "set", "feature.compound", "--confirm"],
            b"",
        ),
        "guided",
    );
    blocked(
        from_root(
            &elsewhere,
            &["state", "guided", "advance"],
            &serde_json::to_vec(&json!({
                "run_id":RUN,"expected_revision":REVISION,"expected_fingerprint":fingerprint,
                "target":"feature.compound",
            }))
            .unwrap(),
        ),
        "strategy disposition",
    );
    blocked(
        invoke(
            &elsewhere,
            &[
                "task",
                "pr",
                TASK,
                "draft",
                "--head",
                &head,
                "--attestation",
                "{}",
            ],
            b"",
        ),
        "strategy disposition",
    );
    assert_eq!(fs::read(runtime.join("state.json")).unwrap(), cursor);
    assert!(
        !fs::read_to_string(remote.join("calls"))
            .unwrap()
            .lines()
            .any(|line| line == "WRITE")
    );
}

fn task_to_pr_fixture_digest(repo: &Path, tag: &str, bytes: &[u8]) -> String {
    vibe_flow::candidate::digest(repo, &[tag.as_bytes(), b"\0", bytes].concat()).unwrap()
}

fn task_to_pr_fixture_candidate(repo: &Path, base: &str, file: Option<&str>) -> Value {
    use std::os::unix::fs::PermissionsExt;

    let head = git(repo, &["rev-parse", "HEAD"]);
    let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
    let index = git(repo, &["ls-files", "--stage", "-z"]);
    let mut files = serde_json::Map::new();
    if let Some(file) = file {
        let entry = |args: &[&str]| {
            git(repo, args)
                .split('\t')
                .next()
                .unwrap()
                .as_bytes()
                .to_vec()
        };
        let path = repo.join(file);
        let mode = (fs::metadata(&path).unwrap().permissions().mode() & 0o777).to_be_bytes();
        let file_bytes = [
            entry(&["ls-tree", "HEAD", file]).as_slice(),
            b"\0",
            entry(&["ls-files", "--stage", "--", file]).as_slice(),
            b"\0",
            &mode,
            &[2],
            &fs::read(&path).unwrap(),
        ]
        .concat();
        files.insert(
            file.to_owned(),
            json!(task_to_pr_fixture_digest(repo, "scope-path", &file_bytes)),
        );
    }
    json!({
        "head":head.trim(),"tree":tree.trim(),"base":base,"merge_base":base,
        "digest":vibe_flow::candidate::snapshot(repo).unwrap(),
        "index":task_to_pr_fixture_digest(repo, "index", index.as_bytes()),"files":files,
    })
}

fn install_draft_review_peer(bin: &Path) {
    common::write_exec(
        &bin.join("gh"),
        "#!/bin/sh\n[ \"$*\" = 'auth token --hostname github.com' ] || exit 10\nprintf 'fixture-token\\n'\n",
    );
    common::write_exec(
        &bin.join("curl"),
        r#"#!/bin/sh
set -eu
remote="$HOME/remote"
for url do :; done
config=$(cat)
case "$url:$config" in
  https://api.github.com/graphql:*query*reviewThreads*) ;;
  https://api.github.com/*:*)
    case "$config" in
      *data-binary*) printf '%s\n' WRITE >> "$remote/calls"; exit 11;;
    esac ;;
  *) exit 12;;
esac
printf '%s\n' "$url" >> "$remote/calls"
case "$url" in
  */user) route=user;;
  */repos/fixture/project) route=repo;;
  */git/ref/heads/main) route=base;;
  */git/ref/heads/topic) route=head;;
  */pulls\?*) route=pulls;;
  */pulls/42) route=draft;;
  */graphql) route=threads;;
  */rules/branches/main\?*|*/rules/branches/main) route=rules;;
  */branches/main) route=branch;;
  */commits/*/check-runs\?*) route=checks;;
  */commits/*/status\?*|*/commits/*/status) route=status;;
  *) exit 13;;
esac
printf 'HTTP/2 200\r\n\r\n'
cat "$remote/$route"
"#,
    );
}
