#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! Which folders the status screen knows: registries, remembered flow moves and Git worktrees.
mod common;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::Out;
use common::git::{git, init_repo};
use common::ws::{Fx, put, snapshot};
use serde_json::Value;
use vibe::board::places::{self, Kind, Known, Place};
use vibe::paths::Paths;
use vibe::workspace::git::{run_within, worktrees};
use vibe_core::dirs::Env;

/// The environment [`Fx::command`] gives the binary.
fn env(fx: &Fx) -> Env {
    let text = |path: PathBuf| path.to_str().unwrap().to_string();
    Env::new(
        [
            ("HOME".to_string(), text(fx.base.clone())),
            ("VIBE_STORE".to_string(), text(fx.store())),
        ],
        false,
    )
}

fn paths(fx: &Fx) -> Paths {
    Paths::from_env(&env(fx)).unwrap()
}

fn known(fx: &Fx, cwd: &Path) -> Known {
    places::known(&env(fx), &paths(fx), cwd)
}

fn folders(known: &Known) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = known.places.iter().map(|p| p.path.clone()).collect();
    all.sort();
    all
}

fn sorted(mut all: Vec<PathBuf>) -> Vec<PathBuf> {
    all.sort();
    all
}

fn place<'a>(known: &'a Known, path: &Path) -> &'a Place {
    known
        .places
        .iter()
        .find(|p| p.path == path)
        .unwrap_or_else(|| panic!("{} is not a place", path.display()))
}

/// The folders in `<state>/seen`, each checked for the shape of its file.
fn remembered(fx: &Fx) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(paths(fx).seen_dir()) else {
        return Vec::new();
    };
    let found = entries.map(|entry| {
        let file = entry.unwrap().path();
        let value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let path = value["path"].as_str().unwrap();
        assert_eq!(value["v"], 1);
        assert!(value["seen"].as_str().unwrap().ends_with('Z'), "{value}");
        assert_eq!(
            file.file_name().unwrap().to_str().unwrap(),
            format!("{}.json", vibe_core::markers::hash_bytes(path.as_bytes()))
        );
        PathBuf::from(path)
    });
    sorted(found.collect())
}

fn repo(fx: &Fx, name: &str) -> PathBuf {
    let dir = fx.base.join("code").join(name);
    init_repo(&dir);
    dir
}

/// A worktree made with plain Git, as another tool would.
fn worktree(main: &Path, at: &Path, branch: &str) {
    git(
        main,
        &["worktree", "add", "-q", "-b", branch, at.to_str().unwrap()],
    );
}

fn run(mut cmd: Command) -> Out {
    let o = common::output(&mut cmd).unwrap();
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: o.stdout,
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

#[test]
fn a_flow_move_is_remembered_and_a_refused_one_is_not() {
    let fx = Fx::new("places-move");
    let (a, b, c) = (repo(&fx, "a"), repo(&fx, "b"), repo(&fx, "c"));

    for args in [
        &["flow", "state", "set", "no.such"][..],
        &["flow", "state", "set", "--help"],
        &["flow", "state", "get"],
        &["flow", "status"],
    ] {
        fx.vibe(&a, args);
        assert_eq!(remembered(&fx), Vec::<PathBuf>::new(), "{args:?}");
    }

    fs::create_dir_all(a.join("deep/er")).unwrap();
    let out = fx.vibe(
        &a.join("deep/er"),
        &["flow", "state", "set", "quick.triage"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(remembered(&fx), [a.clone()]);

    let link = fx.base.join("vibe-flow");
    symlink(env!("CARGO_BIN_EXE_vibe"), &link).unwrap();
    let like = fx.command(&b);
    let mut cmd = Command::new(&link);
    cmd.args(["state", "set", "quick.triage"])
        .current_dir(&b)
        .env_clear()
        .envs(like.get_envs().filter_map(|(k, v)| Some((k, v?))));
    let out = run(cmd);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(remembered(&fx), [a.clone(), b.clone()]);

    let root = c.to_str().unwrap();
    let joined = format!("--root={root}");
    for args in [
        &["flow", "--root", root, "state", "set", "quick.triage"][..],
        &["flow", &joined, "--json", "state", "set", "quick.triage"],
        &["flow", "state", "--root", root, "set", "quick.triage"],
        &["flow", "state", "set", "quick.triage", "--root", root],
    ] {
        let _ = fs::remove_dir_all(paths(&fx).seen_dir());
        let out = fx.vibe(&fx.plain_dir(), args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.stderr);
        assert_eq!(remembered(&fx), [c.clone()], "{args:?}");
        fs::remove_dir_all(c.join(".vibe")).unwrap();
    }
}

#[test]
fn a_flow_move_succeeds_when_the_state_dir_is_read_only() {
    if vibe_core::testpriv::delegated() {
        return;
    }
    let fx = Fx::new("places-readonly");
    let (a, b) = (repo(&fx, "a"), repo(&fx, "b"));
    let args = ["flow", "state", "set", "quick.triage"];
    let normal = fx.vibe(&a, &args);
    fs::remove_dir_all(paths(&fx).seen_dir()).unwrap();
    let state = paths(&fx).state_dir;
    fs::set_permissions(&state, fs::Permissions::from_mode(0o555)).unwrap();
    let out = fx.vibe(&b, &args);
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!((out.text(), out.stderr), (normal.text(), normal.stderr));
    assert_eq!(remembered(&fx), Vec::<PathBuf>::new());
}

/// A note as an earlier flow move wrote it.
fn old_note(fx: &Fx, folder: &Path, seen: &str) {
    let path = folder.to_str().unwrap();
    let name = format!("{}.json", vibe_core::markers::hash_bytes(path.as_bytes()));
    put(
        &paths(fx).seen_dir().join(name),
        &serde_json::json!({"v": 1, "path": path, "seen": seen}).to_string(),
    );
}

#[test]
fn a_flow_move_forgets_old_notes_but_not_missing_folders() {
    let fx = Fx::new("places-forget");
    let (a, b, old) = (repo(&fx, "a"), repo(&fx, "b"), repo(&fx, "old"));
    places::note(&paths(&fx), &a);
    old_note(&fx, &old, "2001-01-01T00:00:00Z");
    fs::remove_dir_all(&a).unwrap();
    places::note(&paths(&fx), &b);
    assert_eq!(remembered(&fx), [a, b.clone()]);
    assert_eq!(folders(&known(&fx, &fx.plain_dir())), [b]);
}

#[test]
fn a_flow_move_leaves_foreign_files_alone() {
    let fx = Fx::new("places-foreign");
    let (a, b) = (repo(&fx, "a"), repo(&fx, "b"));
    let seen = paths(&fx).seen_dir();
    let text = r#"{"v":1,"path":"/no/such","seen":"2001-01-01T00:00:00Z"}"#;
    put(&seen.join("foreign.json"), text);
    put(&seen.join("photos/a.jpg"), "photo");
    fs::write(
        seen.join("stray.json"),
        serde_json::json!({"v": 1, "path": b, "seen": "2026-12-25T00:00:00Z"}).to_string(),
    )
    .unwrap();
    places::note(&paths(&fx), &a);
    assert_eq!(fs::read_to_string(seen.join("foreign.json")).unwrap(), text);
    assert!(seen.join("photos/a.jpg").is_file() && seen.join("stray.json").is_file());
    let found = known(&fx, &fx.plain_dir());
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!(folders(&found), [a], "a misnamed file is not a note");
}

#[test]
fn a_linked_seen_directory_is_not_used() {
    let fx = Fx::new("places-linked");
    let (a, b) = (repo(&fx, "a"), repo(&fx, "b"));
    old_note(&fx, &a, "2001-01-01T00:00:00Z");
    let (seen, target) = (paths(&fx).seen_dir(), fx.base.join("target"));
    fs::rename(&seen, &target).unwrap();
    symlink(&target, &seen).unwrap();
    let before = snapshot(&target);
    places::note(&paths(&fx), &b);
    assert_eq!(snapshot(&target), before);
    let found = known(&fx, &fx.plain_dir());
    assert_eq!(folders(&found), Vec::<PathBuf>::new());
    assert_eq!(found.problems, Vec::<String>::new());
}

#[test]
fn registered_noted_and_workspace_folders_are_found_once() {
    let fx = Fx::new("places-once");
    let api = fx.registered("api", "service", true);
    fx.start("login", &["--repo", "service"]);
    let noted = repo(&fx, "noted");
    let link = fx.base.join("link");
    symlink(fx.base.join("code"), &link).unwrap();
    places::note(&paths(&fx), &link.join("noted"));
    places::note(&paths(&fx), &api);
    places::note(&paths(&fx), &fx.ws("login"));
    let here = repo(&fx, "here");
    fs::create_dir_all(here.join("src")).unwrap();

    let found = known(&fx, &link.join("here/src"));
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!(
        folders(&found),
        sorted(vec![
            api.clone(),
            fx.ws("login"),
            noted.clone(),
            here.clone()
        ])
    );
    let workspace = place(&found, &fx.ws("login"));
    assert!(matches!(&workspace.kind, Kind::Workspace(entry) if entry.id == "login"));
    assert_eq!(workspace.group, "api");
    assert!(matches!(place(&found, &api).kind, Kind::Checkout));
    assert_eq!(place(&found, &api).group, "api");
    assert!(
        !remembered(&fx).contains(&here),
        "looking remembers nothing"
    );

    let all = places::with_worktrees(found);
    assert_eq!(all.problems, Vec::<String>::new());
    assert_eq!(
        folders(&all),
        sorted(vec![api, fx.ws("login"), noted, here])
    );
}

#[test]
fn worktrees_made_by_hand_are_found() {
    let fx = Fx::new("places-worktrees");
    let api = fx.registered_unique("api", "api", false, "global-first");
    let web = repo(&fx, "web");
    let (api_side, web_side) = (fx.base.join("api-side"), fx.base.join("web-side"));
    worktree(&api, &api_side, "api-side");
    worktree(&web, &web_side, "web-side");
    places::note(&paths(&fx), &web_side);

    let before = known(&fx, &api_side);
    assert_eq!(
        folders(&before),
        sorted(vec![api.clone(), api_side.clone(), web_side.clone()])
    );
    assert_eq!(place(&before, &web_side).group, "web");
    assert_eq!(place(&before, &api_side).group, "api");
    assert!(place(&before, &api_side).global_first);

    let all = places::with_worktrees(known(&fx, &fx.plain_dir()));
    assert_eq!(all.problems, Vec::<String>::new());
    assert_eq!(
        folders(&all),
        sorted(vec![api, api_side.clone(), web.clone(), web_side])
    );
    assert_eq!(place(&all, &api_side).group, "api");
    assert!(place(&all, &api_side).global_first);
    assert!(!place(&all, &web).global_first);
}

#[test]
fn deleted_and_bare_worktrees_are_skipped() {
    let fx = Fx::new("places-gone");
    let web = repo(&fx, "web");
    let (kept, gone, locked) = (
        fx.base.join("kept"),
        fx.base.join("gone"),
        fx.base.join("locked"),
    );
    worktree(&web, &kept, "kept");
    worktree(&web, &gone, "gone");
    worktree(&web, &locked, "locked");
    git(&web, &["worktree", "lock", locked.to_str().unwrap()]);
    fs::remove_dir_all(&gone).unwrap();
    fs::remove_dir_all(&locked).unwrap();

    let bare = fx.base.join("tool.git");
    git(
        &fx.base,
        &[
            "clone",
            "-q",
            "--bare",
            web.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    let from_bare = fx.base.join("from-bare");
    worktree(&bare, &from_bare, "from-bare");

    places::note(&paths(&fx), &web);
    places::note(&paths(&fx), &from_bare);
    assert_eq!(worktrees(&from_bare).unwrap(), [from_bare.clone()]);
    let all = places::with_worktrees(known(&fx, &fx.plain_dir()));
    assert_eq!(all.problems, Vec::<String>::new());
    assert_eq!(folders(&all), sorted(vec![web, kept, from_bare.clone()]));
    assert_eq!(place(&all, &from_bare).group, "tool");
}

#[test]
fn a_submodule_is_a_place_but_its_git_directory_is_not() {
    let fx = Fx::new("places-submodule");
    let (lib, app) = (repo(&fx, "lib"), repo(&fx, "app"));
    git(
        &app,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            lib.to_str().unwrap(),
            "lib",
        ],
    );
    places::note(&paths(&fx), &app.join("lib"));
    let all = places::with_worktrees(known(&fx, &fx.plain_dir()));
    assert_eq!(all.problems, Vec::<String>::new());
    assert_eq!(folders(&all), [app.join("lib")]);
    assert_eq!(all.places[0].group, "lib");
}

#[test]
fn workspace_members_are_not_places() {
    let fx = Fx::new("places-members");
    let api = fx.registered("api", "api", true);
    fx.start("login", &["--repo", "api"]);
    let member = fx.ws("login").join("api");
    places::note(&paths(&fx), &member);
    let found = known(&fx, &member);
    let want = sorted(vec![api, fx.ws("login")]);
    assert_eq!(folders(&found), want);
    assert_eq!(folders(&places::with_worktrees(found)), want);
}

#[test]
fn a_workspace_whose_folder_is_missing_stays_visible() {
    let fx = Fx::new("places-missing");
    fx.registered("api", "api", true);
    fx.start("login", &["--repo", "api"]);
    fs::remove_dir_all(fx.ws("login")).unwrap();
    let found = known(&fx, &fx.plain_dir());
    assert!(matches!(
        place(&found, &fx.ws("login")).kind,
        Kind::Workspace(_)
    ));
}

#[test]
fn the_home_directory_is_never_a_place() {
    let fx = Fx::new("places-home");
    git(&fx.base, &["init", "-q", "-b", "main"]);
    git(
        &fx.base,
        &["commit", "-q", "--allow-empty", "-m", "dotfiles"],
    );
    let side = fx.base.join("side");
    worktree(&fx.base, &side, "side");
    places::note(&paths(&fx), &fx.base);
    assert_eq!(folders(&known(&fx, &fx.plain_dir())), Vec::<PathBuf>::new());
    let all = places::with_worktrees(known(&fx, &side));
    assert_eq!(all.problems, Vec::<String>::new());
    assert_eq!(folders(&all), [side]);
}

#[test]
fn a_corrupt_registry_is_a_problem_and_hides_nothing_else() {
    let fx = Fx::new("places-corrupt");
    let api = fx.registered("api", "api", true);
    fx.start("login", &["--repo", "api"]);
    let noted = repo(&fx, "noted");
    places::note(&paths(&fx), &noted);
    fs::write(paths(&fx).seen_dir().join("broken.json"), "{").unwrap();
    let (workspaces, projects) = (
        fx.store().join("workspaces.json"),
        fx.store().join("spec/registry.json"),
    );
    let good = fs::read(&projects).unwrap();

    fs::write(&projects, "{").unwrap();
    let found = known(&fx, &fx.plain_dir());
    assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
    assert!(
        found.problems[0].contains("registry"),
        "{:?}",
        found.problems
    );
    assert_eq!(folders(&found), sorted(vec![fx.ws("login"), noted.clone()]));
    assert!(folders(&places::with_worktrees(found)).contains(&api));

    fs::write(&projects, good).unwrap();
    fs::write(&workspaces, "{").unwrap();
    let found = known(&fx, &fx.plain_dir());
    assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
    assert!(
        found.problems[0].contains("workspaces.json"),
        "{:?}",
        found.problems
    );
    let all = folders(&found);
    assert!(all.contains(&api) && all.contains(&noted), "{all:?}");
}

#[test]
fn a_repository_git_cannot_read_is_a_problem_and_hides_nothing_else() {
    let fx = Fx::new("places-broken-repo");
    let (good, broken) = (repo(&fx, "good"), repo(&fx, "broken"));
    let side = fx.base.join("side");
    worktree(&good, &side, "side");
    fs::write(broken.join(".git/config"), "[core\n").unwrap();
    places::note(&paths(&fx), &good);
    places::note(&paths(&fx), &broken);
    let all = places::with_worktrees(known(&fx, &fx.plain_dir()));
    assert_eq!(all.problems.len(), 1, "{:?}", all.problems);
    assert!(
        all.problems[0].contains(broken.to_str().unwrap()),
        "{:?}",
        all.problems
    );
    assert_eq!(folders(&all), sorted(vec![good, broken, side]));
}

/// A hand-made worktree of a remembered repository, as one good round finds it.
fn found_side(name: &str) -> (Fx, PathBuf, PathBuf, Known) {
    let fx = Fx::new(name);
    let web = repo(&fx, "web");
    let side = fx.base.join("side");
    worktree(&web, &side, "side");
    places::note(&paths(&fx), &web);
    let found = round(&fx, &Known::default());
    assert_eq!(folders(&found), sorted(vec![web.clone(), side.clone()]));
    (fx, web, side, found)
}

/// One round of the status screen's look for worktrees.
fn round(fx: &Fx, earlier: &Known) -> Known {
    places::with_worktrees_after(known(fx, &fx.plain_dir()), earlier)
}

/// Makes every `git worktree list` of `repo` fail; gives what repairs it.
fn break_git(repo: &Path) -> impl Fn() + use<> {
    let config = repo.join(".git/config");
    let good = fs::read(&config).unwrap();
    fs::write(&config, "[core\n").unwrap();
    move || fs::write(&config, &good).unwrap()
}

#[test]
fn a_git_that_fails_keeps_the_worktrees_until_it_answers() {
    let (fx, web, side, found) = found_side("places-git-fails");
    let repair = break_git(&web);
    let failed = round(&fx, &found);
    assert_eq!(failed.places, found.places);
    assert_eq!(failed.problems.len(), 1, "{:?}", failed.problems);
    assert!(failed.problems[0].contains(web.to_str().unwrap()));
    assert_eq!(round(&fx, &failed), failed, "no line or row twice");
    repair();
    assert_eq!(round(&fx, &failed), found, "no stale problem");

    let repair = break_git(&web);
    fs::remove_dir_all(&side).unwrap();
    assert_eq!(folders(&round(&fx, &found)), [web]);
    repair();
}

#[test]
fn a_removed_worktree_goes_after_the_next_good_answer() {
    let (fx, web, side, found) = found_side("places-removed");
    let repair = break_git(&web);
    let failed = round(&fx, &found);
    assert_eq!(folders(&failed), sorted(vec![web.clone(), side.clone()]));
    repair();
    git(&web, &["worktree", "remove", side.to_str().unwrap()]);
    let after = round(&fx, &failed);
    assert_eq!(folders(&after), [web]);
    assert_eq!(after.problems, Vec::<String>::new());
}

#[test]
fn a_silent_main_checkout_keeps_the_worktrees() {
    let (fx, web, side, found) = found_side("places-silent-main");
    let commondir = web.join(".git/commondir");
    let made = Command::new("mkfifo").arg(&commondir).status().unwrap();
    assert!(made.success());
    let silent = round(&fx, &found);
    assert!(silent.is_silent(&web));
    assert_eq!(folders(&silent), sorted(vec![web, side]));
    assert_eq!(silent.problems, Vec::<String>::new());
}

#[test]
fn the_worktrees_of_a_repository_that_left_every_list_go_too() {
    let (fx, web, _, found) = found_side("places-forgotten");
    let repair = break_git(&web);
    fs::remove_dir_all(paths(&fx).seen_dir()).unwrap();
    assert_eq!(folders(&round(&fx, &found)), Vec::<PathBuf>::new());
    repair();

    places::note(&paths(&fx), &web);
    fs::remove_dir_all(&web).unwrap();
    assert_eq!(folders(&round(&fx, &found)), Vec::<PathBuf>::new());
}

/// The test runs itself again with the shim first on `PATH`: a process cannot change its own
/// `PATH` without `unsafe`. The shim's `sleep` outlives it and keeps the pipes open.
#[test]
fn a_git_call_that_hangs_is_stopped() {
    const CHILD: &str = "VIBE_TEST_HANGING_GIT";
    if let Some(pid_file) = std::env::var_os(CHILD) {
        let start = Instant::now();
        let err = run_within(Path::new("/"), &["status"], Duration::from_millis(200)).unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(2), "{err}");
        assert!(err.contains("no answer"), "{err}");
        let pid = fs::read_to_string(pid_file).unwrap();
        let alive = || {
            Command::new("kill")
                .args(["-0", pid.trim()])
                .output()
                .unwrap()
                .status
                .success()
        };
        while alive() {
            assert!(start.elapsed() < Duration::from_secs(10), "not reaped");
            std::thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    let fx = Fx::new("places-hang");
    let pid_file = fx.base.join("pid");
    common::write_exec(
        &fx.base.join("bin/git"),
        &format!(
            "#!/bin/sh\necho $$ > '{}'\nsleep 60\nexit 0\n",
            pid_file.display()
        ),
    );
    let mut dirs = vec![fx.base.join("bin")];
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "a_git_call_that_hangs_is_stopped"])
        .env("PATH", std::env::join_paths(dirs).unwrap())
        .env(CHILD, &pid_file);
    let out = run(cmd);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(out.text().contains("1 passed"), "{}", out.text());
}
