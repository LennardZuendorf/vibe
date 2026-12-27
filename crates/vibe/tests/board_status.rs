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
            "#!/bin/sh\nshift\necho \"$* locks=$GIT_OPTIONAL_LOCKS\" >> '{}'\nexec '{}' -C \"$@\"\n",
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
        .map(|main| format!("{} worktree list --porcelain -z locks=0", main.display()))
        .collect();
    for folder in [&api, &web, &side, &ws.join("api"), &ws.join("web")] {
        for call in [
            "-c core.fsmonitor=false status --porcelain=v2 --branch -z --untracked-files=normal",
            "log -1 --format=%ct",
        ] {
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

/// A checkout in `feature.plan` whose cursor, plan and last commit are weeks old.
fn settled_plan(fx: &Fx, prepare: impl FnOnce(&Path)) -> PathBuf {
    let api = fx.registered_unique("api", "api", false, "repo-first");
    put(&api.join(".gitignore"), ".vibe/run/\n");
    put(&api.join(PLAN), HALF_DONE);
    prepare(&api);
    commit_all_at(&api, "2001-01-01T00:00:00Z");
    touch(&api.join(PLAN), 3_000_000);
    cursor(&api, "feature", "plan", "login", "2025-11-29T10:00:00Z");
    api
}

#[test]
fn a_plan_is_not_ready_while_git_cannot_say_what_changed() {
    let fx = Fx::new("board-corrupt-index");
    let api = settled_plan(&fx, |_| {});
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve plan");
    fs::write(api.join(".git/index"), "broken").unwrap();
    put(&api.join("fresh.rs"), "x");
    let out = status(&fx);
    assert_eq!(cells(&out, "login")[4], "~ Planning");
    assert!(out.stderr.contains("login: api: "), "{}", out.stderr);
}

#[test]
fn a_plan_is_not_ready_when_too_many_files_changed_to_check_them_all() {
    let fx = Fx::new("board-many-files");
    let names: Vec<String> = (0..300).map(|n| format!("f{n:03}.rs")).collect();
    let api = settled_plan(&fx, |api| {
        for name in &names {
            put(&api.join(name), "a");
        }
    });
    for name in &names {
        put(&api.join(name), "changed");
        touch(&api.join(name), 3_000_000);
    }
    touch(&api.join("f299.rs"), 0);
    assert_eq!(cells(&status(&fx), "login")[4], "~ Planning");
}

#[test]
fn a_plan_is_not_ready_while_a_submodule_has_changes_inside() {
    let fx = Fx::new("board-submodule");
    let lib = fx.base.join("code/lib");
    init_repo(&lib);
    let api = settled_plan(&fx, |api| {
        let url = lib.to_str().unwrap();
        let allow = ["-c", "protocol.file.allow=always"];
        git(
            api,
            &[&allow[..], &["submodule", "add", "-q", url, "sub"]].concat(),
        );
    });
    let old = SystemTime::now() - Duration::from_secs(3_000_000);
    let settle = || {
        let folder = fs::File::open(api.join("sub")).unwrap();
        folder.set_modified(old).unwrap();
    };
    settle();
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve plan");
    put(&api.join("sub/README.md"), "changed");
    settle();
    assert_eq!(cells(&status(&fx), "login")[4], "~ Planning");
}

#[test]
fn a_new_commit_inside_a_submodule_is_a_change_until_it_is_old() {
    let fx = Fx::new("board-submodule-commit");
    let lib = fx.base.join("code/lib");
    init_repo(&lib);
    let api = settled_plan(&fx, |api| {
        let url = lib.to_str().unwrap();
        let allow = ["-c", "protocol.file.allow=always"];
        git(
            api,
            &[&allow[..], &["submodule", "add", "-q", url, "sub"]].concat(),
        );
    });
    put(&api.join("sub/README.md"), "changed");
    commit_all_at(&api.join("sub"), "2001-01-01T00:00:00Z");
    let settle = || {
        let folder = fs::File::open(api.join("sub")).unwrap();
        let old = SystemTime::now() - Duration::from_secs(3_000_000);
        folder.set_modified(old).unwrap();
    };
    settle();
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Planning - "), "{row:?}");
    git(&api, &["add", "sub"]);
    settle();
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Planning - "), "staged: {row:?}");
    for file in ["logs/HEAD", "HEAD"] {
        touch(&api.join(".git/modules/sub").join(file), 3_000_000);
    }
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve plan");
}

#[test]
fn a_fresh_deletion_holds_back_quiet_and_approval_and_an_old_one_does_not() {
    let fx = Fx::new("board-deletion");
    let api = settled_plan(&fx, |api| put(&api.join("src/gone.rs"), "a"));
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve plan");
    fs::remove_file(api.join("src/gone.rs")).unwrap();
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Planning - "), "{row:?}");
    cursor(&api, "feature", "impl", "login", "2025-11-29T10:00:00Z");
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Building - "), "{row:?}");

    let old = SystemTime::now() - Duration::from_secs(3_000_000);
    let folder = fs::File::open(api.join("src")).unwrap();
    folder.set_modified(old).unwrap();
    assert_eq!(cells(&status(&fx), "login")[4], "= Quiet 34d");
    cursor(&api, "feature", "plan", "login", "2025-11-29T10:00:00Z");
    assert_eq!(cells(&status(&fx), "login")[4], "! Approve plan");
}

#[test]
fn a_fresh_rename_holds_back_approval() {
    let fx = Fx::new("board-rename");
    let api = settled_plan(&fx, |api| put(&api.join("old.rs"), "a"));
    touch(&api.join("old.rs"), 3_000_000);
    git(&api, &["mv", "old.rs", "new.rs"]);
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Planning - "), "{row:?}");
}

#[test]
fn a_changed_design_is_a_change() {
    let fx = Fx::new("board-design");
    let design = "docs/superpowers/specs/2026-12-20-login-design.md";
    let api = settled_plan(&fx, |api| put(&api.join(design), "# Design\n"));
    touch(&api.join(design), 3_000_000);
    cursor(&api, "feature", "design", "login", "2025-11-29T10:00:00Z");
    assert_eq!(cells(&status(&fx), "login")[4], "= Quiet 34d");
    touch(&api.join(design), 7_300);
    assert_eq!(cells(&status(&fx), "login")[4], "~ Designing - 2h");
}

#[test]
fn a_workspace_shows_a_plan_that_a_member_repository_holds() {
    let fx = Fx::new("board-member-plan");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.registered_unique("web", "web", false, "repo-first");
    fx.start("big", &["--repo", "api", "--repo", "web"]);
    let ws = fx.ws("big");
    write_cursor(&ws, "feature", "impl", "login");
    assert_eq!(cells(&status(&fx), "big")[3], "-");
    let unit = "| Unit | Status |\n|---|---|\n| U1 | done |\n";
    put(&ws.join("api/docs/spec/product.md"), "# P\n");
    put(&ws.join("api/docs/spec/features/login/plan.md"), unit);
    assert_eq!(cells(&status(&fx), "big")[3], "1/1", "the fallback plan");
    put(&ws.join("web").join(PLAN), HALF_DONE);
    assert_eq!(cells(&status(&fx), "big")[3], "1/2", "before a fallback");
    put(&ws.join("api").join(PLAN), &HALF_DONE.replace("[ ]", "[x]"));
    assert_eq!(cells(&status(&fx), "big")[3], "2/2", "the first member");
    put(&ws.join(PLAN), "### Task 1: x\n- [ ] a\n");
    assert_eq!(cells(&status(&fx), "big")[3], "0/1", "the workspace itself");
}

#[test]
fn a_workspace_design_does_not_hide_the_plan_of_a_member() {
    let fx = Fx::new("board-ws-design");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.start("big", &["--repo", "api"]);
    let ws = fx.ws("big");
    write_cursor(&ws, "feature", "plan", "login");
    put(
        &ws.join("docs/superpowers/specs/2026-12-20-login-design.md"),
        "# Design\n",
    );
    assert_eq!(cells(&status(&fx), "big")[3], "no plan yet");
    put(&ws.join("api").join(PLAN), HALF_DONE);
    assert_eq!(cells(&status(&fx), "big")[3], "1/2");
}

#[test]
fn an_unreadable_member_hides_no_plan_of_a_later_one() {
    let fx = Fx::new("board-member-unreadable");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.registered_unique("web", "web", false, "repo-first");
    fx.start("big", &["--repo", "api", "--repo", "web"]);
    let ws = fx.ws("big");
    write_cursor(&ws, "feature", "impl", "login");
    let link = ws.join("api").join(PLAN);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("elsewhere.md", &link).unwrap();
    let out = status(&fx);
    assert_eq!(cells(&out, "big")[3], "unreadable");
    assert_eq!(out.stderr.matches("is a symlink").count(), 1);

    let web = ws.join("web");
    put(&web.join("docs/spec/product.md"), "# P\n");
    put(
        &web.join("docs/spec/features/login/plan.md"),
        "| Unit | Status |\n|---|---|\n| U1 | done |\n",
    );
    for want in ["1/1", "1/2"] {
        let out = status(&fx);
        assert_eq!(cells(&out, "big")[3], want);
        assert!(out.stderr.contains("big: api: plan: "), "{}", out.stderr);
        assert_eq!(out.stderr.matches("is a symlink").count(), 1);
        put(&web.join(PLAN), HALF_DONE);
    }
}

#[test]
fn a_global_first_member_means_plan_in_store_when_nothing_else_is_found() {
    let fx = Fx::new("board-store-member");
    fx.registered_unique("api", "api", false, "global-first");
    fx.registered_unique("web", "web", false, "repo-first");
    fx.start("big", &["--repo", "api", "--repo", "web"]);
    let ws = fx.ws("big");
    write_cursor(&ws, "feature", "plan", "login");
    put(
        &ws.join("docs/superpowers/specs/2026-12-20-login-design.md"),
        "# Design\n",
    );
    put(&ws.join("api").join(PLAN), HALF_DONE);
    assert_eq!(cells(&status(&fx), "big")[3], "plan in store");
    put(&ws.join("web").join(PLAN), &HALF_DONE.replace("[ ]", "[x]"));
    assert_eq!(cells(&status(&fx), "big")[3], "2/2");
}

#[test]
fn an_idle_folder_is_not_known_because_vibe_runs_there() {
    let fx = Fx::new("board-here");
    let here = fx.base.join("code/here");
    init_repo(&here);
    let side = fx.base.join("code/side");
    worktree(&here, &side, "side");
    let bare = fx.vibe(&here, &[]);
    assert_eq!((bare.code, bare.text().as_str()), (2, ""));
    assert!(bare.stderr.starts_with("vibe/kit "), "{}", bare.stderr);
    let out = fx.vibe(&here, &["status"]);
    assert_eq!((out.code, out.text().as_str()), (0, NO_TASK_YET));

    write_cursor(&side, "quick", "fix", "typo");
    let out = fx.vibe(&here, &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(cells(&out, "typo")[2], "quick.fix");
    write_cursor(&side, "idle", "idle", "");
    write_cursor(&here, "quick", "fix", "local");
    assert_eq!(cells(&fx.vibe(&here, &[]), "local")[2], "quick.fix");
}

#[test]
fn an_idle_folder_from_a_list_is_known_also_where_vibe_runs() {
    let fx = Fx::new("board-here-listed");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    for args in [&[][..], &["status"]] {
        let out = fx.vibe(&api, args);
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(out.text(), "Nothing active. 1 idle folder.\n");
    }
    let side = fx.base.join("side");
    worktree(&api, &side, "side");
    let out = fx.vibe(&side, &["status"]);
    assert_eq!(out.text(), "Nothing active. 2 idle folders.\n");
    let stranger = fx.base.join("code/stranger");
    init_repo(&stranger);
    let out = fx.vibe(&stranger, &["status"]);
    assert_eq!(out.text(), "Nothing active. 2 idle folders.\n");
}

#[test]
fn git_variables_of_the_caller_change_nothing_and_write_nothing() {
    let fx = Fx::new("board-git-env");
    settled_plan(&fx, |_| {});
    let trace = fx.base.join("trace");
    let mut cmd = fx.command(&fx.plain_dir());
    cmd.arg("status")
        .env("GIT_ATTR_SOURCE", "no-such-tree")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_GLOB_PATHSPECS", "1");
    for name in ["GIT_TRACE", "GIT_TRACE_SETUP", "GIT_TRACE2_EVENT"] {
        cmd.env(name, &trace);
    }
    let out = common::output(&mut cmd).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("! Approve plan"), "{text}");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert!(!trace.exists());
}

/// Only Linux file systems accept such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_changed_file_whose_name_is_not_utf_8_counts() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let fx = Fx::new("board-bytes");
    let api = settled_plan(&fx, |_| {});
    let odd = api.join(OsStr::from_bytes(b"caf\xe9.rs"));
    put(&odd, "x");
    let row = cells(&status(&fx), "login");
    assert!(row[4].starts_with("~ Planning - "), "{row:?}");
    let _ = fs::remove_file(&odd);
}

#[test]
fn a_pipe_in_place_of_a_flow_file_does_not_hang() {
    let fx = Fx::new("board-fifo");
    let api = fx.registered_unique("api", "api", false, "repo-first");
    cursor(&api, "feature", "verify", "login", "2026-11-29T10:00:00Z");
    let run = api.join(".vibe/run/flow");
    fs::create_dir_all(run.join("evidence")).unwrap();
    for pipe in ["ledger.jsonl", "evidence/feature-login.md"] {
        let made = std::process::Command::new("mkfifo")
            .arg(run.join(pipe))
            .status()
            .unwrap();
        assert!(made.success());
        let mut cmd = fx.command(&fx.plain_dir());
        cmd.arg("status").stdout(std::process::Stdio::null());
        let mut child = common::spawn_guarded(&mut cmd).unwrap();
        let start = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{pipe} hangs vibe status");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if pipe == "ledger.jsonl" {
            let out = status(&fx);
            assert!(out.stderr.contains("not a regular file"), "{}", out.stderr);
            fs::remove_file(run.join(pipe)).unwrap();
        }
    }
    assert!(cells(&status(&fx), "login")[4].starts_with("~ Reviewing"));
}

#[test]
fn a_problem_of_an_idle_folder_is_not_lost() {
    let fx = Fx::new("board-idle-problem");
    fx.registered_unique("api", "api", false, "repo-first");
    fx.start("later", &["--repo", "api"]);
    fs::remove_dir_all(fx.ws("later").join("api")).unwrap();
    let out = status(&fx);
    assert_eq!(out.text(), "Nothing active. 2 idle folders.\n");
    assert!(
        out.stderr.contains("later: api: the worktree is missing"),
        "{}",
        out.stderr
    );
}
