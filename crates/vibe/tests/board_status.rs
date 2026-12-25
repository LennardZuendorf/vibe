#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! `vibe status` and bare `vibe` through the binary: every task in one plain table.
mod common;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::Out;
use common::git::{git, init_repo};
use common::ws::{Fx, put, write_cursor};

const PLAN: &str = "docs/superpowers/plans/2026-12-20-login.md";
const HALF_DONE: &str = "# Login\n\n### Task 1: One\n- [x] do\n\n### Task 2: Two\n- [ ] do\n";
const NO_TASK_YET: &str = "vibe knows no task yet. A folder appears here after its first flow move (vibe flow state set) or vibe task start.\n";

fn status(fx: &Fx) -> Out {
    fx.vibe(&fx.plain_dir(), &["status"])
}

/// The cells of the row of `task`, split where two or more spaces are.
fn cells(out: &Out, task: &str) -> Vec<String> {
    let text = out.text();
    let line = text
        .lines()
        .find(|line| line.split_whitespace().next() == Some(task))
        .unwrap_or_else(|| panic!("no row for {task} in:\n{text}\n{}", out.stderr));
    line.split("  ")
        .map(str::trim)
        .filter(|cell| !cell.is_empty())
        .map(str::to_string)
        .collect()
}

fn cursor(root: &Path, flow: &str, phase: &str, feature: &str, updated: &str) {
    put(
        &root.join(".vibe/run/flow/state.json"),
        &serde_json::json!({
            "flow": flow, "phase": phase, "feature": feature, "updated": updated
        })
        .to_string(),
    );
}

fn touch(path: &Path, ago: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(ago))
        .unwrap();
}

fn worktree(main: &Path, at: &Path, branch: &str) {
    git(
        main,
        &["worktree", "add", "-q", "-b", branch, at.to_str().unwrap()],
    );
}

/// A registered checkout, a worktree made by hand, a workspace and a corrupt cursor.
fn four_tasks(name: &str) -> (Fx, PathBuf) {
    let fx = Fx::new(name);
    let api = fx.registered_unique("api", "api", false, "repo-first");
    write_cursor(&api, "feature", "impl", "login");
    put(&api.join(PLAN), HALF_DONE);
    let side = fx.base.join("typo-side");
    worktree(&api, &side, "typo-side");
    write_cursor(&side, "quick", "fix", "typo");
    let web = fx.registered_unique("web", "web", false, "repo-first");
    fx.start("search", &["--repo", "web"]);
    write_cursor(&fx.ws("search"), "feature", "design", "search");
    put(&web.join(".vibe/run/flow/state.json"), "{");
    (fx, api)
}

#[test]
fn every_kind_of_task_is_printed() {
    let (fx, api) = four_tasks("board-four");
    let out = status(&fx);
    println!("{}{}", out.text(), out.stderr);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let text = out.text();
    assert_eq!(text.lines().count(), 5, "{text}");
    assert!(text.is_ascii(), "{text}");
    let head: Vec<&str> = text.lines().next().unwrap().split_whitespace().collect();
    assert_eq!(
        head,
        ["TASK", "PROJECT", "FLOW", "PLAN", "STATUS", "FOLDER"]
    );

    let login = cells(&out, "login");
    assert_eq!(login[1..4], ["api", "feature.impl", "1/2"]);
    assert!(login[4].starts_with("~ Building - "), "{login:?}");
    assert_eq!(login[5], api.to_str().unwrap());
    let typo = cells(&out, "typo");
    assert_eq!(typo[1..4], ["api", "quick.fix", "-"]);
    assert!(typo[4].starts_with("~ Fixing - "), "{typo:?}");
    let search = cells(&out, "search");
    assert_eq!(search[1..4], ["web", "feature.design", "no plan yet"]);
    assert!(search[4].starts_with("~ Designing - "), "{search:?}");
    assert_eq!(search[5], fx.ws("search").to_str().unwrap());

    let first = text.lines().nth(1).unwrap();
    assert!(first.starts_with("main"), "named by its branch: {first}");
    assert!(first.contains("x Broken"), "{first}");
    assert!(out.stderr.contains("malformed"), "{}", out.stderr);
}

#[test]
fn an_old_workspace_shows_its_progress() {
    let fx = Fx::new("board-old-ws");
    fx.registered("api", "api", false);
    fx.start("login", &["--repo", "api"]);
    write_cursor(&fx.ws("login"), "feature", "impl", "login");
    put(&fx.ws("login").join("spec").join(PLAN), HALF_DONE);
    assert_eq!(cells(&status(&fx), "login")[3], "1/2");
    put(&fx.ws("login").join(PLAN), &HALF_DONE.replace("[ ]", "[x]"));
    assert_eq!(cells(&status(&fx), "login")[3], "2/2", "the new place wins");
}

#[test]
fn a_repository_named_docs_does_not_lend_its_plans_to_the_workspace() {
    let fx = Fx::new("board-docs-repo");
    fx.registered("docs", "docs", false);
    fx.start("login", &["--repo", "docs"]);
    let ws = fx.ws("login");
    write_cursor(&ws, "feature", "impl", "login");
    put(
        &ws.join("docs/superpowers/plans/2026-12-24-login.md"),
        HALF_DONE,
    );
    assert_eq!(cells(&status(&fx), "login")[3], "-");
    put(
        &ws.join("spec").join(PLAN),
        &HALF_DONE.replace("[ ]", "[x]"),
    );
    assert_eq!(cells(&status(&fx), "login")[3], "2/2");
}

#[test]
fn a_plan_in_the_store_is_named_not_guessed() {
    let fx = Fx::new("board-store");
    let api = fx.registered_unique("api", "api", false, "global-first");
    put(&api.join(PLAN), HALF_DONE);
    cursor(&api, "feature", "plan", "login", "2026-11-29T10:00:00Z");
    touch(&api.join(PLAN), 600);
    commit_all_at(&api, "2001-01-01T00:00:00Z");
    let row = cells(&status(&fx), "login");
    assert_eq!(row[3], "plan in store");
    assert_eq!(row[4], "! Check plan");
}

/// Commits everything with an old date, so that the commit is no recent change.
fn commit_all_at(repo: &Path, date: &str) {
    git(repo, &["add", "-A"]);
    let out = common::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["commit", "-q", "-m", "all"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_COMMITTER_DATE", date)
            .env("GIT_AUTHOR_DATE", date),
    )
    .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn an_invalid_feature_name_is_unreadable_and_hides_no_other_task() {
    let fx = Fx::new("board-feature-name");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    let web = fx.registered_unique("web", "web", false, "repo-first");
    write_cursor(&api, "feature", "impl", "../Odd");
    write_cursor(&web, "quick", "fix", "typo");
    let out = status(&fx);
    assert_eq!(out.code, 0);
    assert_eq!(cells(&out, "../Odd")[3], "unreadable");
    assert!(
        out.stderr.contains("invalid feature name"),
        "{}",
        out.stderr
    );
    assert!(cells(&out, "typo")[4].starts_with("~ Fixing"));
}

#[test]
fn a_receipt_counts_from_the_last_flow_move_on() {
    let fx = Fx::new("board-receipt");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    let receipt = api.join(".vibe/run/flow/evidence/feature-login.md");
    put(&receipt, "---\nverdict: passed\n---\n");
    cursor(&api, "feature", "verify", "login", "2026-11-29T10:00:00Z");
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve ship");
    put(&receipt, "---\nverdict: human_needed\n---\n");
    assert_eq!(cells(&status(&fx), "login")[4], "! Review needs you");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let file = fs::File::options().write(true).open(&receipt).unwrap();
    file.set_modified(old).unwrap();
    assert!(cells(&status(&fx), "login")[4].starts_with("~ Reviewing"));
}

#[test]
fn an_idle_workspace_shows_the_task_of_its_member() {
    let fx = Fx::new("board-member");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.registered_unique("web", "web", false, "repo-first");
    fx.start("big", &["--repo", "api", "--repo", "web"]);
    let member = fx.ws("big").join("web");
    write_cursor(&member, "feature", "impl", "login");
    put(&member.join(PLAN), HALF_DONE);
    let out = status(&fx);
    let row = cells(&out, "big");
    assert_eq!(row[1..4], ["api +1", "feature.impl", "1/2"]);
    assert!(row[4].starts_with("~ Building"), "{row:?}");
    assert_eq!(row[5], fx.ws("big").to_str().unwrap());
    assert_eq!(out.stderr, "");

    put(&member.join(".vibe/run/flow/state.json"), "{");
    let out = status(&fx);
    assert_eq!(cells(&out, "big")[4], "x Broken");
    assert!(out.stderr.contains("malformed"), "{}", out.stderr);
}

#[test]
fn an_active_workspace_names_a_member_with_its_own_task() {
    let fx = Fx::new("board-member-too");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.start("big", &["--repo", "api"]);
    write_cursor(&fx.ws("big"), "feature", "design", "big");
    write_cursor(&fx.ws("big").join("api"), "quick", "fix", "typo");
    let out = status(&fx);
    assert_eq!(cells(&out, "big")[2], "feature.design");
    assert!(
        out.stderr
            .contains("big: api has its own flow state quick.fix"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_missing_workspace_is_broken_and_a_missing_checkout_is_no_row() {
    let fx = Fx::new("board-missing");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    let web = fx.registered_unique("web", "web", false, "repo-first");
    fx.start("gone", &["--repo", "api"]);
    fx.start("half", &["--repo", "api"]);
    fx.edit_entry("half", |entry| entry["state"] = "creating".into());
    write_cursor(&web, "quick", "fix", "typo");
    fs::remove_dir_all(fx.ws("gone")).unwrap();
    fs::remove_dir_all(&web).unwrap();
    let out = status(&fx);
    assert_eq!(out.text().lines().count(), 3, "{}", out.text());
    assert_eq!(cells(&out, "gone")[4], "x Broken");
    assert_eq!(cells(&out, "half")[4], "x Broken");
    assert!(out.stderr.contains("gone: "), "{}", out.stderr);
    assert!(
        out.stderr.contains("vibe task start half"),
        "{}",
        out.stderr
    );
    assert!(api.is_dir());
}

#[test]
fn the_environment_of_the_caller_does_not_redirect_another_folder() {
    let (fx, api) = four_tasks("board-env");
    let other = fx.base.join("other");
    init_repo(&other);
    write_cursor(&other, "strategy", "spec", "wrong");
    fs::create_dir_all(other.join("docs/spec")).unwrap();
    let mut cmd = fx.command(&fx.plain_dir());
    cmd.arg("status")
        .env("VIBE_ROOT", &other)
        .env("CLAUDE_PROJECT_DIR", &other)
        .env("VIBE_SPEC_ROOT", other.join("docs/spec"))
        .env("GIT_DIR", other.join(".git"));
    let o = common::output(&mut cmd).unwrap();
    let out = Out {
        code: o.status.code().unwrap(),
        stdout: o.stdout,
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    };
    let login = cells(&out, "login");
    assert_eq!(login[2..4], ["feature.impl", "1/2"]);
    assert_eq!(login[5], api.to_str().unwrap());
    assert!(!out.text().contains("wrong"), "{}", out.text());
}

#[test]
fn idle_folders_are_only_counted() {
    let fx = Fx::new("board-idle");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.registered_unique("web", "web", false, "repo-first");
    fx.start("later", &["--repo", "api"]);
    for args in [&["status"][..], &["status", "--plain"], &[]] {
        let out = fx.vibe(&fx.plain_dir(), args);
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{args:?}");
        assert_eq!(out.text(), "Nothing active. 3 idle folders.\n", "{args:?}");
    }
}

#[test]
fn bare_vibe_prints_the_same_table_as_status() {
    let (fx, _) = four_tasks("board-bare");
    let bare = fx.vibe(&fx.plain_dir(), &[]);
    assert_eq!(bare.code, 0, "{}", bare.stderr);
    for task in ["login", "typo", "search"] {
        assert_eq!(cells(&bare, task)[..4], cells(&status(&fx), task)[..4]);
    }
}

#[test]
fn bare_vibe_without_any_task_prints_help_and_exits_two() {
    let fx = Fx::new("board-bare-none");
    let out = fx.vibe(&fx.plain_dir(), &[]);
    assert_eq!((out.code, out.text().as_str()), (2, ""));
    let help = fx.vibe(&fx.plain_dir(), &["--help"]);
    assert_eq!(out.stderr, help.text());
}

#[test]
fn status_without_any_task_explains_how_tasks_appear() {
    let fx = Fx::new("board-none");
    let out = status(&fx);
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert_eq!(out.text(), NO_TASK_YET);
    put(&fx.store().join("workspaces.json"), "{");
    let out = status(&fx);
    assert_eq!(out.code, 0);
    assert!(out.stderr.contains("workspaces.json"), "{}", out.stderr);
}

#[test]
fn status_makes_two_git_calls_per_folder_and_one_per_repository() {
    let fx = Fx::new("board-calls");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    let web = fx.registered_unique("web", "web", false, "repo-first");
    let side = fx.base.join("side");
    worktree(&api, &side, "side");
    fx.start("big", &["--repo", "api", "--repo", "web"]);
    for (root, feature) in [(&api, "a"), (&web, "w"), (&side, "s")] {
        write_cursor(root, "quick", "fix", feature);
    }
    write_cursor(&fx.ws("big"), "feature", "impl", "big");

    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .unwrap();
    let log = fx.base.join("calls");
    common::write_exec(
        &fx.base.join("bin/git"),
        &format!(
            "#!/bin/sh\necho \"$2 $3 locks=$GIT_OPTIONAL_LOCKS\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    );
    let mut path = vec![fx.base.join("bin")];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let mut cmd = fx.command(&fx.plain_dir());
    cmd.arg("status")
        .env("PATH", std::env::join_paths(path).unwrap());
    let out = common::output(&mut cmd).unwrap();
    assert!(out.status.success(), "{out:?}");

    let mut calls: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    calls.sort();
    let ws = fx.ws("big");
    let mut want: Vec<String> = [&api, &web]
        .iter()
        .map(|main| format!("{} worktree locks=0", main.display()))
        .collect();
    for folder in [&api, &web, &side, &ws.join("api"), &ws.join("web")] {
        for call in ["status", "log"] {
            want.push(format!("{} {call} locks=0", folder.display()));
        }
    }
    want.sort();
    assert_eq!(calls, want);
}

/// Every path below `dir`, `.git` included, with its bytes and its time.
fn state_of(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = fs::symlink_metadata(&path).unwrap();
        let bytes = if meta.is_file() {
            fs::read(&path).unwrap()
        } else {
            Vec::new()
        };
        if meta.is_dir() {
            all.extend(state_of(&path));
        }
        all.insert(path, (bytes, meta.modified().unwrap()));
    }
    all
}

#[test]
fn status_writes_nothing_in_a_repository() {
    let (fx, api) = four_tasks("board-read-only");
    // The index is stale now, so a Git call that may take locks would refresh it.
    touch(&api.join("README.md"), 500);
    let folders = [
        api.clone(),
        fx.base.join("typo-side"),
        fx.base.join("main/web"),
        fx.ws("search"),
    ];
    let before: Vec<_> = folders.iter().map(|dir| state_of(dir)).collect();
    assert!(before[0].contains_key(&api.join(".git/index")));
    assert_eq!(cells(&status(&fx), "login")[3], "1/2");
    let after: Vec<_> = folders.iter().map(|dir| state_of(dir)).collect();
    assert_eq!(before, after);
}
