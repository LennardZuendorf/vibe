#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The workspace registry under concurrent writers and a held lock.
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;

use vibe::paths::Paths;
use vibe::workspace::registry::{self, Entry, State};
use vibe_core::dirs::Env;
use vibe_core::lock::{Acquired, Lock, STALE};
use vibe_core::testscratch::scratch;

fn paths(root: &std::path::Path) -> Paths {
    let env = Env::new(
        [
            ("HOME".to_string(), root.display().to_string()),
            (
                "VIBE_STORE".to_string(),
                root.join("store").display().to_string(),
            ),
        ],
        false,
    );
    Paths::from_env(&env).unwrap()
}

fn entry(id: &str) -> Entry {
    Entry {
        id: id.to_string(),
        root: PathBuf::from(format!("/w/{id}")),
        branch: format!("task/{id}"),
        created: "2026-11-29T10:00:00Z".to_string(),
        state: State::Creating,
        repos: vec![],
    }
}

#[test]
fn update_is_exclusive() {
    let dir = scratch("vibe", "reg-exclusive");
    let p = Arc::new(paths(&dir));
    let ids = ["t0", "t1", "t2", "t3"];
    let gate = Arc::new(Barrier::new(ids.len()));
    let handles: Vec<_> = ids
        .iter()
        .map(|id| {
            let (p, gate, id) = (Arc::clone(&p), Arc::clone(&gate), (*id).to_string());
            thread::spawn(move || {
                gate.wait();
                registry::update(&p, |r| {
                    r.workspaces.push(entry(&id));
                    Ok(())
                })
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    let reg = registry::load(&p).unwrap();
    assert_eq!(reg.workspaces.len(), ids.len(), "no lost update");
    for id in ids {
        assert!(reg.find(id).is_some(), "{id} missing");
    }
}

#[test]
fn update_fails_when_the_lock_stays_busy() {
    let dir = scratch("vibe", "reg-busy");
    let p = paths(&dir);
    let Acquired::Got(_held) = Lock::acquire(&registry::lock_file(&p), STALE).unwrap() else {
        panic!("lock should be free");
    };
    let mut ran = false;
    let err = registry::update(&p, |_| {
        ran = true;
        Ok(())
    })
    .unwrap_err();
    assert!(err.contains("locked"), "{err}");
    assert!(!ran);
    assert!(!registry::file(&p).exists());
}

mod common;

// Task 2: one reservation per pinned checkout, including a concurrent registration.
#[test]
#[cfg(unix)]
fn task_to_pr_registry_reserves_checkout_and_root() {
    use common::{git::git, ws::Fx};
    use std::{fs, os::unix::fs::symlink};
    let fx = Fx::new("register-checkout");
    let main = fx.registered_unique("api", "api", false, "global-first");
    let linked = fx.base.join("linked-work");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "unusual/topic",
            linked.to_str().unwrap(),
        ],
    );
    let alias = fx.base.join("alias");
    symlink(&linked, &alias).unwrap();
    let register = |id, path: &std::path::Path| {
        fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                id,
                "--checkout",
                path.to_str().unwrap(),
                "--base",
                "main",
                "--feature",
                "alpha",
                "--project",
                "api",
            ],
        )
    };
    let first = register("one", &linked);
    assert_eq!(first.code, 0, "{}", first.stderr);
    let registry = fx.store().join("workspaces.json");
    let bytes = fs::read(&registry).unwrap();
    assert_eq!(register("one", &alias).code, 0);
    assert_eq!(fs::read(&registry).unwrap(), bytes);
    assert_eq!(register("other", &alias).code, 1);
    assert_eq!(fs::read(&registry).unwrap(), bytes);
    let make = |id| {
        let mut cmd = fx.command(&fx.plain_dir());
        cmd.args([
            "task",
            "register",
            id,
            "--checkout",
            main.to_str().unwrap(),
            "--base",
            "main",
            "--feature",
            "alpha",
            "--project",
            "api",
        ]);
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        cmd.spawn().unwrap()
    };
    let a = make("race-a");
    let b = make("race-b");
    let mut codes = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()]
        .map(|o| o.status.code().unwrap());
    codes.sort();
    assert_eq!(codes, [0, 1]);
    assert_eq!(fx.registry()["v"], 2);

    let in_owned = fx.ws("interrupted").join("api");
    fs::create_dir_all(in_owned.parent().unwrap()).unwrap();
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "task/interrupted",
            in_owned.to_str().unwrap(),
        ],
    );
    registry::update(&paths(&fx.base), |registry| {
        let mut interrupted = entry("interrupted");
        interrupted.root = fx.ws("interrupted");
        interrupted.repos.push(vibe::workspace::registry::Repo {
            name: "api".into(),
            project: "api".into(),
            base: "main".into(),
            path: in_owned.clone(),
            spec_mode: "global-first".into(),
            main_checkout: main.clone(),
        });
        registry.workspaces.push(interrupted);
        Ok(())
    })
    .unwrap();
    let before = fs::read(&registry).unwrap();
    assert_eq!(register("collision", &in_owned).code, 1);
    assert_eq!(fs::read(&registry).unwrap(), before);

    let occupied = fx.ws("future").join("elsewhere");
    fs::create_dir_all(occupied.parent().unwrap()).unwrap();
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "external/first",
            occupied.to_str().unwrap(),
        ],
    );
    assert_eq!(register("outside-lifecycle", &occupied).code, 0);
    let before = fs::read(&registry).unwrap();
    let rejected = fx.vibe(
        &fx.plain_dir(),
        &["task", "start", "future", "--repo", "api"],
    );
    assert_eq!(rejected.code, 1, "{}", rejected.stderr);
    assert_eq!(fs::read(&registry).unwrap(), before);
    assert!(!fx.ws("future").join("api").exists());

    // A code ref with a similar name cannot silently stand in for a stored Spec base.
    let uninitialized = fx.base.join("uninitialized");
    git(
        &main,
        &["update-ref", "refs/remotes/origin/main", "refs/heads/main"],
    );
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "uninitialized",
            uninitialized.to_str().unwrap(),
        ],
    );
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "wrong-base",
            "--checkout",
            uninitialized.to_str().unwrap(),
            "--base",
            "origin/main",
            "--feature",
            "alpha",
            "--project",
            "api",
        ],
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(
        out.stderr.contains("exact stored Spec branch"),
        "{}",
        out.stderr
    );
    assert_eq!(fs::read(&registry).unwrap(), before);
}

// Task 2: an owned checkout keeps its physical reservation after moving and switching.
#[test]
fn task_to_pr_moved_owned_checkout_retains_its_reservation() {
    use common::{git::git, ws::Fx};
    for interrupted in [false, true] {
        let fx = Fx::new("moved-owned-reservation");
        let main = fx.registered_unique("api", "api", true, "global-first");
        if interrupted {
            // The tracked file allows Git provisioning but rejects bootstrap's run directory.
            std::fs::write(main.join(".vibe"), "fixture bootstrap obstruction\n").unwrap();
            git(&main, &["add", ".vibe"]);
            git(&main, &["commit", "-m", "obstruct workspace bootstrap"]);
        }
        let start = fx.vibe(
            &fx.plain_dir(),
            &["task", "start", "owned", "--repo", "api"],
        );
        assert_eq!(start.code, i32::from(interrupted), "{}", start.stderr);
        assert_eq!(
            fx.registry()["workspaces"][0]["state"],
            if interrupted { "creating" } else { "ready" }
        );
        let moved = fx.base.join("moved");
        git(
            &main,
            &[
                "worktree",
                "move",
                fx.ws("owned").join("api").to_str().unwrap(),
                moved.to_str().unwrap(),
            ],
        );
        git(&moved, &["switch", "-c", "arbitrary-new-branch"]);
        if interrupted {
            std::fs::remove_file(moved.join(".vibe")).unwrap();
        }
        let before = std::fs::read(fx.store().join("workspaces.json")).unwrap();
        let out = fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                "external",
                "--checkout",
                moved.to_str().unwrap(),
                "--base",
                "main",
                "--feature",
                "alpha",
                "--project",
                "api",
            ],
        );
        assert_eq!(out.code, 1, "{} {}", out.text(), out.stderr);
        assert!(
            out.stderr.contains("overlaps workspace owned"),
            "{}",
            out.stderr
        );
        assert_eq!(
            std::fs::read(fx.store().join("workspaces.json")).unwrap(),
            before
        );
    }
}

// Task 2: a valid path in worktree list cannot validate a copied Git locator.
#[test]
fn task_to_pr_registry_checks_linked_checkout_backlinks() {
    use common::{git::git, ws::Fx};
    use std::fs;
    let fx = Fx::new("register-copied-git-locator");
    let main = fx.registered_unique("api", "api", false, "global-first");
    let old = fx.base.join("stale");
    let another = fx.base.join("actual");
    git(
        &main,
        &["worktree", "add", "-b", "old", old.to_str().unwrap()],
    );
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "another",
            another.to_str().unwrap(),
        ],
    );
    fs::rename(&old, fx.base.join("offline")).unwrap();
    fs::create_dir(&old).unwrap();
    fs::copy(another.join(".git"), old.join(".git")).unwrap();
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "copied",
            "--checkout",
            old.to_str().unwrap(),
            "--base",
            "main",
            "--feature",
            "alpha",
            "--project",
            "api",
        ],
    );
    assert_eq!(out.code, 1, "{} {}", out.text(), out.stderr);
    assert!(!fx.store().join("workspaces.json").exists());
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "actual",
            "--checkout",
            another.to_str().unwrap(),
            "--base",
            "main",
            "--feature",
            "alpha",
            "--project",
            "api",
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);

    let help = std::process::Command::new("git")
        .current_dir(&main)
        .args(["worktree", "add", "-h"])
        .output()
        .unwrap();
    let supports_relative = [help.stdout, help.stderr]
        .iter()
        .any(|text| String::from_utf8_lossy(text).contains("relative-paths"));
    if supports_relative {
        let relative = fx.base.join("relative");
        git(
            &main,
            &[
                "worktree",
                "add",
                "--relative-paths",
                "-b",
                "relative",
                relative.to_str().unwrap(),
            ],
        );
        assert!(
            fs::read_to_string(relative.join(".git"))
                .unwrap()
                .starts_with("gitdir: ../")
        );
        let registered = fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                "relative",
                "--checkout",
                relative.to_str().unwrap(),
                "--base",
                "main",
                "--feature",
                "alpha",
                "--project",
                "api",
            ],
        );
        assert_eq!(registered.code, 0, "{}", registered.stderr);
    }
}

// Task 2: code and Spec must agree about exactly which named base is selected.
#[test]
fn task_to_pr_registry_refuses_ambiguous_short_base() {
    use common::{git::git, ws::Fx};
    let fx = Fx::new("register-ambiguous-base");
    let main = fx.registered_unique("api", "api", false, "global-first");
    git(&main, &["tag", "main"]);
    git(
        &main,
        &["commit", "--allow-empty", "-m", "advance branch main"],
    );
    let selected = fx.base.join("selected");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "selected",
            selected.to_str().unwrap(),
            "refs/heads/main",
        ],
    );
    let register = |base| {
        fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                "selected",
                "--checkout",
                selected.to_str().unwrap(),
                "--base",
                base,
                "--feature",
                "alpha",
                "--project",
                "api",
            ],
        )
    };
    let short = register("main");
    assert_eq!(short.code, 1, "{} {}", short.text(), short.stderr);
    assert!(short.stderr.contains("ambiguous"), "{}", short.stderr);
    assert!(!fx.store().join("workspaces.json").exists());
    let exact = register("refs/heads/main");
    assert_eq!(exact.code, 0, "{}", exact.stderr);
    let branch = git(&main, &["rev-parse", "refs/heads/main"]);
    assert_eq!(
        fx.registry()["workspaces"][0]["registration"]["base_commit"],
        branch.trim()
    );
}
