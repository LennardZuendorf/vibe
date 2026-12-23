#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Cursor isolation across task workspaces (#44 acceptance): one workspace's cursor, ledger
//! and run state are never read or written through another workspace's root.
mod common;
use std::fs;
use std::path::Path;

use common::ws::{Fx, files_under, snapshot};
use serde_json::Value;

fn cursor_path(ws: &Path) -> std::path::PathBuf {
    ws.join(".vibe/run/flow/state.json")
}

fn cursor(ws: &Path) -> Value {
    serde_json::from_slice(&fs::read(cursor_path(ws)).unwrap()).unwrap()
}

#[test]
fn two_workspaces_on_one_repo_hold_independent_cursors() {
    let fx = Fx::new("ti-two");
    let main = fx.registered("api", "api", true);
    fx.start("a", &["--repo", "api", "--brief", "A"]);
    fx.start("b", &["--repo", "api", "--brief", "B"]);
    let (a, b) = (fx.ws("a"), fx.ws("b"));

    // Distinct files with distinct content, both seeded at the first spec state.
    assert_ne!(cursor_path(&a), cursor_path(&b));
    let (a0, b0) = (
        fs::read(cursor_path(&a)).unwrap(),
        fs::read(cursor_path(&b)).unwrap(),
    );
    assert_ne!(a0, b0, "each cursor names its own feature");
    assert_eq!(cursor(&a)["feature"], "a");
    assert_eq!(cursor(&b)["feature"], "b");
    for ws in [&a, &b] {
        assert_eq!(cursor(ws)["flow"], "feature");
        assert_eq!(cursor(ws)["phase"], "design");
    }
    assert_eq!(fs::read_to_string(a.join("brief.md")).unwrap().trim(), "A");
    assert_eq!(fs::read_to_string(b.join("brief.md")).unwrap().trim(), "B");

    // The repository worktrees keep their own empty run dirs: no cursor lives there.
    for ws in [&a, &b] {
        assert!(ws.join("api/.vibe/run").is_dir());
        assert!(!cursor_path(&ws.join("api")).exists());
    }
    assert!(!cursor_path(&main).exists(), "nor in the main checkout");

    // Advance `a`; `b` does not move.
    let b_before = snapshot(&b);
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "flow",
            "--root",
            a.to_str().unwrap(),
            "state",
            "set",
            "feature.plan",
        ],
    );
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert_eq!(cursor(&a)["phase"], "plan");
    assert_eq!(cursor(&a)["feature"], "a");
    assert_ne!(fs::read(cursor_path(&a)).unwrap(), a0);
    assert_eq!(
        fs::read(cursor_path(&b)).unwrap(),
        b0,
        "b's cursor is byte-identical"
    );
    assert_eq!(
        snapshot(&b),
        b_before,
        "nothing under b changed, ledger included"
    );
    assert_eq!(files_under(&b.join("api/.vibe/run")), Vec::<String>::new());

    // And the other way round.
    let a_after = snapshot(&a);
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "flow",
            "--root",
            b.to_str().unwrap(),
            "state",
            "set",
            "feature.plan",
        ],
    );
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert_eq!(cursor(&b)["phase"], "plan");
    assert_eq!(snapshot(&a), a_after, "advancing b leaves a alone");
}

#[test]
fn claude_project_dir_scrubbed_in_fixture() {
    let fx = Fx::new("ti-scrub");
    let cmd = fx.command(&fx.plain_dir());
    let keys: Vec<String> = cmd
        .get_envs()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    for banned in ["CLAUDE_PROJECT_DIR", "VIBE_ROOT"] {
        assert!(
            !keys.iter().any(|k| k == banned),
            "the harness env must not carry {banned}: {keys:?}"
        );
    }
    // `env_clear` means nothing outside the listed keys is inherited either.
    assert!(keys.iter().any(|k| k == "VIBE_WORKSPACES"), "{keys:?}");
}

// Archive rejects a target inside a checkout that another workspace owns.
#[cfg(unix)]
#[test]
fn archive_refuses_a_sibling_checkout_as_destination() {
    use common::{git::git, ws::put};
    use std::os::unix::fs::symlink;
    let fx = Fx::new("archive-sibling-destinations");
    let main = fx.registered_unique("api", "api", true, "global-first");
    fx.start("sibling", &["--repo", "api"]);
    let linked = fx.ws("sibling").join("api");
    for id in ["direct", "alias", "descendant"] {
        fx.start(id, &["--repo", "api"]);
        put(
            &fx.ws(id).join("spec/product.md"),
            "# Keep this residue
",
        );
        let dst = fx.store().join("archive").join(id);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        match id {
            "direct" => symlink(&linked, &dst).unwrap(),
            "alias" => {
                let alias = fx.base.join("alias");
                symlink(&linked, &alias).unwrap();
                symlink(&alias, &dst).unwrap();
            }
            _ => {
                fs::create_dir(linked.join("subdir")).unwrap();
                symlink(linked.join("subdir"), &dst).unwrap();
            }
        }
        let workspace = snapshot(&fx.ws(id));
        let ext = snapshot(&linked);
        let store = snapshot(&fx.store());
        let refs = git(&main, &["show-ref"]);
        let out = fx.vibe(&fx.plain_dir(), &["task", "archive", id]);
        assert_eq!(out.code, 1, "{id}: {}", out.stderr);
        assert!(out.stderr.contains("overlaps"), "{id}: {}", out.stderr);
        assert_eq!(snapshot(&fx.ws(id)), workspace);
        assert_eq!(snapshot(&linked), ext);
        assert_eq!(snapshot(&fx.store()), store);
        assert_eq!(git(&main, &["show-ref"]), refs);
    }
}

// A start cannot claim a repository while another task prunes its worktree list.
#[cfg(unix)]
#[test]
fn start_waits_for_an_admitted_repository_prune() {
    use common::spawn_guarded;
    use std::{
        os::unix::fs::PermissionsExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let fx = Fx::new("cleanup-start-race");
    fx.registered_unique("api", "api", true, "global-first");
    let bin = fx.base.join("shim-bin");
    fs::create_dir(&bin).unwrap();
    let git_exe =
        String::from_utf8(Command::new("which").arg("git").output().unwrap().stdout).unwrap();
    let shim = bin.join("git");
    fs::write(
        &shim,
        r#"#!/bin/sh
if [ "$3" = worktree ] && [ "$4" = prune ]; then
  : > "$VIBE_TEST_MARK"
  for attempt in 1 2 3 4 5 6 7 8 9 10; do
    [ ! -e "$VIBE_TEST_MARK" ] && exec "$VIBE_TEST_GIT" "$@"
    sleep 1
  done
  exit 99
fi
exec "$VIBE_TEST_GIT" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(shim, fs::Permissions::from_mode(0o700)).unwrap();
    fx.start("removes", &["--repo", "api"]);
    fs::rename(fx.ws("removes").join("api"), fx.base.join("missing")).unwrap();
    // The v1 format has no private admin identity for a narrow removal.
    // Exercise the reservation around its repo-wide prune fallback.
    let mut legacy = fx.registry();
    legacy["v"] = 1.into();
    for entry in legacy["workspaces"].as_array_mut().unwrap() {
        let entry = entry.as_object_mut().unwrap();
        for field in ["ownership", "identities", "root_identity"] {
            entry.remove(field);
        }
    }
    fs::write(fx.store().join("workspaces.json"), legacy.to_string()).unwrap();
    let mark = fx.base.join("release");
    let path = std::env::join_paths(
        std::iter::once(bin.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut cmd = fx.command(&fx.plain_dir());
    cmd.args(["task", "remove", "removes"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", path)
        .env("VIBE_TEST_GIT", git_exe.trim())
        .env("VIBE_TEST_MARK", &mark);
    let cleanup = spawn_guarded(&mut cmd).unwrap();
    let started = Instant::now();
    while !mark.exists() && started.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(mark.exists(), "remove never reached the reserved prune");
    let args = ["task", "start", "incoming", "--repo", "api"];
    let rejected = fx.vibe(&fx.plain_dir(), &args);
    fs::remove_file(&mark).unwrap();
    let outcome = cleanup.wait_with_output().unwrap();
    assert_eq!(rejected.code, 1, "{}", rejected.stderr);
    assert!(
        rejected.stderr.contains("cleanup in progress for removes"),
        "{}",
        rejected.stderr
    );
    assert!(
        outcome.status.success(),
        "{}",
        String::from_utf8_lossy(&outcome.stderr)
    );
    let accepted = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(accepted.code, 0, "{}", accepted.stderr);
}

// An archive destination must also resolve ancestor checkout identities.
#[test]
fn archive_refuses_a_moved_sibling_destination() {
    use common::{git::git, ws::put};
    let fx = Fx::new("moved-archive-destination");
    let main = fx.registered_unique("api", "api", true, "global-first");
    fx.start("owned", &["--repo", "api"]);
    fx.start("sibling", &["--repo", "api"]);
    let sibling = fx.ws("sibling").join("api");
    let destination = fx.store().join("archive/owned");
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    git(
        &main,
        &[
            "worktree",
            "move",
            sibling.to_str().unwrap(),
            destination.to_str().unwrap(),
        ],
    );
    put(&fx.ws("owned").join("spec/product.md"), "# Owned residue\n");
    let occupied = snapshot(&destination);
    let workspace = snapshot(&fx.ws("owned"));
    let store = snapshot(&fx.store());
    let out = fx.vibe(&fx.plain_dir(), &["task", "archive", "owned"]);
    assert_eq!(out.code, 1, "{} {}", out.text(), out.stderr);
    assert_eq!(snapshot(&destination), occupied);
    assert_eq!(snapshot(&fx.ws("owned")), workspace);
    assert_eq!(snapshot(&fx.store()), store);
}

// Task 2: owned claims also protect moved members from another owned lifecycle.
#[test]
fn task_to_pr_cleanup_refuses_moved_owned_sibling() {
    use common::{
        git::git,
        ws::{put, worktrees},
    };
    let mut effects = Vec::new();
    for (verb, nested) in [("remove", false), ("archive", false), ("remove", true)] {
        let fx = Fx::new("owned-sibling-replacement");
        let main = fx.registered_unique("api", "api", true, "global-first");
        fx.start("owned", &["--repo", "api"]);
        fx.start("sibling", &["--repo", "api"]);
        let owned = fx.ws("owned").join("api");
        let sibling = fx.ws("sibling").join("api");
        let replacement = if nested {
            fx.ws("owned").join("spec/nested")
        } else {
            owned.clone()
        };
        if !nested {
            git(
                &main,
                &[
                    "worktree",
                    "move",
                    owned.to_str().unwrap(),
                    fx.base.join("aside").to_str().unwrap(),
                ],
            );
        }
        git(
            &main,
            &[
                "worktree",
                "move",
                sibling.to_str().unwrap(),
                replacement.to_str().unwrap(),
            ],
        );
        put(&replacement.join("README.md"), "# protected owned data\n");
        put(&fx.ws("owned").join("spec/product.md"), "# Owned residue\n");
        let workspace = snapshot(&fx.ws("owned"));
        let target = snapshot(&main);
        let store = snapshot(&fx.store());
        let refs = git(&main, &["show-ref"]);
        let trees = worktrees(&main);
        let out = fx.vibe(&fx.plain_dir(), &["task", verb, "owned"]);
        if out.code == 1 {
            assert_eq!(snapshot(&fx.ws("owned")), workspace);
            assert_eq!(snapshot(&main), target);
            assert_eq!(snapshot(&fx.store()), store);
            assert_eq!(git(&main, &["show-ref"]), refs);
            assert_eq!(worktrees(&main), trees);
        } else {
            effects.push((verb, out.code, out.text()));
        }
    }
    assert!(
        effects.is_empty(),
        "owned cleanup touched a sibling: {effects:?}"
    );
}

// Git keeps no backlink that follows a directory moved without `git worktree move`.
#[test]
#[cfg(unix)]
fn cleanup_refuses_a_physically_moved_sibling_in_subtree() {
    use common::ws::put;
    let mut effects = Vec::new();
    for (verb, location) in [("remove", "api/nested"), ("archive", "spec/nested")] {
        let fx = Fx::new("sibling-renamed-under-owned");
        let main = fx.registered_unique("api", "api", true, "global-first");
        fx.start("owned", &["--repo", "api"]);
        fx.start("sibling", &["--repo", "api"]);
        let sibling = fx.ws("sibling").join("api");
        let nested = fx.ws("owned").join(location);
        fs::rename(&sibling, &nested).unwrap();
        put(&nested.join("README.md"), "# protected dirty data\n");
        put(&nested.join(".gitignore"), "private\n");
        put(&nested.join("private"), "ignored data\n");
        put(&fx.ws("owned").join("spec/product.md"), "# Owned residue\n");
        let workspace = snapshot(&fx.ws("owned"));
        let target = snapshot(&main);
        let store = snapshot(&fx.store());
        let out = fx.vibe(&fx.plain_dir(), &["task", verb, "owned"]);
        if out.code == 1 && nested.exists() {
            assert_eq!(snapshot(&fx.ws("owned")), workspace);
            assert_eq!(snapshot(&main), target);
            assert_eq!(snapshot(&fx.store()), store);
        } else {
            effects.push((verb, location, out.code, out.text(), out.stderr));
        }
    }
    assert!(
        effects.is_empty(),
        "owned cleanup touched nested checkout: {effects:?}"
    );
}

// Task 2: archive cannot place the saved files inside the tree it will remove.
#[test]
fn task_to_pr_archive_refuses_its_own_removal_tree() {
    use common::ws::put;
    let fx = Fx::new("archive-self-overlap");
    let main = fx.registered_unique("api", "api", true, "global-first");
    fx.start("owned", &["--repo", "api"]);
    let owned = fx.ws("owned").join("api");
    fs::create_dir_all(fx.store().join("archive")).unwrap();
    std::os::unix::fs::symlink(&owned, fx.store().join("archive/owned")).unwrap();
    put(
        &fx.ws("owned").join("spec/product.md"),
        "# Save this residue\n",
    );
    let workspace = snapshot(&fx.ws("owned"));
    let target = snapshot(&main);
    let store = snapshot(&fx.store());
    let out = fx.vibe(&fx.plain_dir(), &["task", "archive", "owned"]);
    assert_eq!(out.code, 1, "{} {}", out.text(), out.stderr);
    assert!(
        out.stderr.contains("overlaps its removal tree"),
        "{}",
        out.stderr
    );
    assert_eq!(snapshot(&fx.ws("owned")), workspace);
    assert_eq!(snapshot(&main), target);
    assert_eq!(snapshot(&fx.store()), store);
}

// Task 2: retargeting the workspace parent's alias never grants ownership of its replacement.
#[test]
#[cfg(unix)]
fn task_to_pr_owned_lifecycle_refuses_retargeted_workspace_root() {
    use common::{git::git, output, ws::put};
    use std::os::unix::fs::symlink;
    let fx = Fx::new("owned-workspace-root-retargeted");
    let main = fx.registered_unique("api", "api", true, "global-first");
    let old = fx.base.join("old");
    let new = fx.base.join("new");
    let alias = fx.base.join("alias");
    fs::create_dir(&old).unwrap();
    fs::create_dir_all(new.join("owned")).unwrap();
    symlink(&old, &alias).unwrap();
    let run = |args: &[&str]| {
        let mut cmd = fx.command(&fx.plain_dir());
        cmd.env("VIBE_WORKSPACES", &alias).args(args);
        output(&mut cmd).unwrap()
    };
    let out = run(&["task", "start", "owned", "--repo", "api"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::remove_file(&alias).unwrap();
    symlink(&new, &alias).unwrap();
    let original = old.join("owned/api");
    git(&original, &["switch", "-c", "prior-checkout"]);
    let replacement = new.join("owned/api");
    git(
        &main,
        &[
            "worktree",
            "add",
            replacement.to_str().unwrap(),
            "task/owned",
        ],
    );
    put(&replacement.join("README.md"), "# protected replacement\n");
    put(&new.join("owned/spec/product.md"), "# protected draft\n");
    let old_bytes = snapshot(&old);
    let new_bytes = snapshot(&new);
    let store = snapshot(&fx.store());
    let refs = git(&main, &["show-ref"]);
    for args in [
        &["task", "start", "owned", "--repo", "api"][..],
        &["task", "archive", "owned"],
        &["task", "remove", "owned"],
    ] {
        let out = run(args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {err}");
        assert!(err.contains("reserved owned workspace"), "{args:?}: {err}");
        assert_eq!(snapshot(&old), old_bytes);
        assert_eq!(snapshot(&new), new_bytes);
        assert_eq!(snapshot(&fx.store()), store);
        assert_eq!(git(&main, &["show-ref"]), refs);
    }
}

// Task 2: reusing the owned root path cannot grant authority over replacement data.
#[test]
#[cfg(unix)]
fn task_to_pr_owned_cleanup_recognizes_same_path_root_replacements() {
    use common::{git::git, ws::put};
    let mut effects = Vec::new();
    for verb in ["remove", "archive"] {
        let fx = Fx::new("owned-root-replaced");
        let main = fx.registered_unique("api", "api", true, "global-first");
        fx.start("owned", &["--repo", "api"]);
        let backup = fx.base.join("saved-original");
        fs::rename(fx.ws("owned"), &backup).unwrap();
        put(
            &fx.ws("owned").join("spec/product.md"),
            "# replacement data\n",
        );
        let replacement = snapshot(&fx.ws("owned"));
        let target = snapshot(&main);
        let store = snapshot(&fx.store());
        let refs = git(&main, &["show-ref"]);
        let before = snapshot(&backup);
        let out = fx.vibe(&fx.plain_dir(), &["task", verb, "owned"]);
        if out.code == 1 && fx.ws("owned").is_dir() {
            assert!(
                out.stderr.contains("reserved owned workspace"),
                "{}",
                out.stderr
            );
            assert_eq!(snapshot(&fx.ws("owned")), replacement);
            assert_eq!(snapshot(&main), target);
            assert_eq!(snapshot(&fx.store()), store);
            assert_eq!(git(&main, &["show-ref"]), refs);
            assert_eq!(snapshot(&backup), before);

            fs::remove_dir_all(fx.ws("owned")).unwrap();
            let missing = fx.vibe(&fx.plain_dir(), &["task", "remove", "owned"]);
            assert_eq!(missing.code, 0, "{}", missing.stderr);
            assert_eq!(snapshot(&backup), before);
        } else {
            effects.push((verb, out.code, out.text(), out.stderr));
        }
    }
    assert!(
        effects.is_empty(),
        "owned cleanup touched a replacement root: {effects:?}"
    );
}

// Task 2: cleaning an exact missing registration preserves siblings and allows recreation.
#[test]
fn task_to_pr_remove_missing_member_preserves_other_worktree_registrations() {
    use common::{git::git, ws::worktrees};
    for offline in [false, true] {
        let fx = Fx::new("owned-stale-with-sibling");
        let main = fx.registered_unique("api", "api", true, "global-first");
        fx.start("owned", &["--repo", "api"]);
        fx.start("sibling", &["--repo", "api"]);
        git(&main, &["config", "gc.worktreePruneExpire", "now"]);
        let selected = fx.ws("owned").join("api");
        let sibling = fx.ws("sibling").join("api");
        fs::rename(&selected, fx.base.join("offline-owned")).unwrap();
        let sibling_location = if offline {
            let path = fx.base.join("offline-sibling");
            fs::rename(&sibling, &path).unwrap();
            path
        } else {
            sibling.clone()
        };
        let before = snapshot(&sibling_location);
        let removal = fx.vibe(&fx.plain_dir(), &["task", "remove", "owned"]);
        assert_eq!(removal.code, 0, "{}", removal.stderr);
        let trees = worktrees(&main);
        assert!(trees.contains(&sibling.display().to_string()), "{trees:?}");
        assert!(
            !trees.contains(&selected.display().to_string()),
            "{trees:?}"
        );
        let recreated = fx.vibe(
            &fx.plain_dir(),
            &["task", "start", "owned", "--repo", "api"],
        );
        assert_eq!(recreated.code, 0, "{}", recreated.stderr);
        assert!(selected.is_dir());
        assert_eq!(snapshot(&sibling_location), before);
    }
}

/// Starting a task again keeps the claim on its moved checkout, so removing the task the
/// checkout was moved into still refuses.
fn restarting_keeps_a_moved_checkout_claimed(tag: &str, prepare: impl Fn(&Path, &Path, &Path)) {
    let fx = Fx::new(tag);
    let main = fx.registered_unique("api", "api", true, "global-first");
    fx.start("owned", &["--repo", "api"]);
    fx.start("sibling", &["--repo", "api"]);
    let sibling = fx.ws("sibling").join("api");
    let moved = fx.ws("owned").join("api/nested");
    fs::rename(&sibling, &moved).unwrap();
    common::ws::put(&moved.join("README.md"), "# work not committed\n");
    prepare(&main, &sibling, &moved);

    let start = ["task", "start", "sibling", "--repo", "api"];
    let again = fx.vibe(&fx.plain_dir(), &start);
    assert_eq!(again.code, 0, "{}", again.stderr);
    let remove = fx.vibe(&fx.plain_dir(), &["task", "remove", "owned"]);
    assert_ne!(remove.code, 0, "removed a folder that holds another task");
    assert!(remove.stderr.contains("sibling"), "{}", remove.stderr);
    assert!(moved.join("README.md").exists());
}

#[test]
fn restarting_after_a_prune_keeps_the_moved_checkout() {
    restarting_keeps_a_moved_checkout_claimed("ti-prune", |main, _, _| {
        common::git::git(main, &["worktree", "prune"]);
    });
}

#[test]
fn restarting_beside_a_copied_git_file_keeps_the_moved_checkout() {
    restarting_keeps_a_moved_checkout_claimed("ti-gitfile", |_, sibling, moved| {
        fs::create_dir(sibling).unwrap();
        fs::copy(moved.join(".git"), sibling.join(".git")).unwrap();
    });
}
