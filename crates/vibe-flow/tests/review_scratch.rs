#![allow(clippy::unwrap_used, clippy::expect_used)]
//! vibe-review/5: the scratch copy sits outside the builder's tree and reproduces the candidate.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_core::dirs::Env;
use vibe_flow::candidate;
use vibe_flow::review::scratch::{Scratch, create_with_overlay_filter, finish_copy};
use vibe_flow::review::{brief, settings};

fn tmp(tag: &str) -> vibe_core::testscratch::Scratch {
    vibe_core::testscratch::scratch("vibe-scratch", tag)
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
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

struct Sandbox {
    /// Held only to keep the scratch owner alive; paths are derived into the fields below.
    _base: vibe_core::testscratch::Scratch,
    root: PathBuf,
    state: PathBuf,
    env: Env,
}

fn sandbox() -> Sandbox {
    let base = tmp("sb");
    let root = base.join("repo");
    let state = base.join("state");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&state).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.com"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    fs::write(root.join(".gitignore"), "ignored.txt\nbuild/\n").unwrap();
    fs::write(root.join("keep.txt"), "keep\n").unwrap();
    fs::write(root.join("edit.txt"), "old\n").unwrap();
    fs::write(root.join("gone.txt"), "gone\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    let env = Env::new(
        [("VIBE_STATE".to_string(), state.display().to_string())],
        false,
    );
    Sandbox {
        _base: base,
        root,
        state,
        env,
    }
}

fn dirty(sb: &Sandbox) {
    fs::write(sb.root.join("edit.txt"), "new\n").unwrap();
    fs::write(sb.root.join("fresh.txt"), "fresh\n").unwrap();
    fs::remove_file(sb.root.join("gone.txt")).unwrap();
    fs::write(sb.root.join("ignored.txt"), "secret\n").unwrap();
    fs::create_dir_all(sb.root.join("build")).unwrap();
    fs::write(sb.root.join("build/out.o"), "o\n").unwrap();
}

#[test]
fn scratch_path_is_under_state_dir_not_repo() {
    let sb = sandbox();
    let s = Scratch::create(&sb.root, "run1", "builder", &sb.env).unwrap();
    let p = fs::canonicalize(s.path()).unwrap();
    assert!(p.starts_with(fs::canonicalize(&sb.state).unwrap()));
    assert!(!p.starts_with(&sb.root));
    assert!(p.ends_with("run1/builder"));
    assert!(p.to_string_lossy().contains("review"));
}

#[test]
fn scratch_has_modified_untracked_and_no_deleted() {
    let sb = sandbox();
    dirty(&sb);
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert_eq!(
        fs::read_to_string(s.path().join("edit.txt")).unwrap(),
        "new\n"
    );
    assert_eq!(
        fs::read_to_string(s.path().join("fresh.txt")).unwrap(),
        "fresh\n"
    );
    assert_eq!(
        fs::read_to_string(s.path().join("keep.txt")).unwrap(),
        "keep\n"
    );
    assert!(!s.path().join("gone.txt").exists());
}

#[test]
fn scratch_staged_change_is_present() {
    let sb = sandbox();
    fs::write(sb.root.join("edit.txt"), "staged\n").unwrap();
    git(&sb.root, &["add", "edit.txt"]);
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert_eq!(
        fs::read_to_string(s.path().join("edit.txt")).unwrap(),
        "staged\n"
    );
}

#[test]
fn scratch_ignored_files_absent_and_recorded() {
    let sb = sandbox();
    dirty(&sb);
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert!(!s.path().join("ignored.txt").exists());
    assert!(!s.path().join("build").exists());
    let rec = s.ignored_files_not_copied();
    assert!(rec.iter().any(|f| f == "ignored.txt"), "{rec:?}");
    assert!(rec.iter().any(|f| f == "build/"), "{rec:?}");
}

#[test]
fn scratch_digest_equals_live_tracked_untracked() {
    let sb = sandbox();
    dirty(&sb);
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert_eq!(
        candidate::snapshot_tracked_untracked(&sb.root).unwrap(),
        candidate::snapshot_tracked_untracked(s.path()).unwrap()
    );
}

/// The live tree can carry a mode the index does not hold, and Git writes a
/// tracked file as `0666 & ~umask`, so a scratch checkout under `002` lands on
/// `664` where the live file is `644`. The digest frames the mode; the copy
/// must reproduce it rather than call itself unreproducible.
#[cfg(unix)]
#[test]
fn scratch_reproduces_file_modes_the_index_does_not_hold() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    dirty(&sb);
    // A checkout on a share that ignores modes (`core.fileMode=false`) leaves
    // the tree as the host wrote it while Git calls the file unmodified.
    git(&sb.root, &["config", "core.fileMode", "false"]);
    fs::set_permissions(sb.root.join("keep.txt"), fs::Permissions::from_mode(0o700)).unwrap();
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert_eq!(
        candidate::snapshot_tracked_untracked(&sb.root).unwrap(),
        candidate::snapshot_tracked_untracked(s.path()).unwrap()
    );
    let mode = fs::metadata(s.path().join("keep.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700, "scratch must carry the live mode");
}

#[test]
fn scratch_planted_mismatch_refuses_not_reproducible() {
    let sb = sandbox();
    dirty(&sb);
    let err = create_with_overlay_filter(&sb.root, "run1", "r", &sb.env, &|p| p == "fresh.txt")
        .expect_err("must refuse");
    assert!(err.contains("scratch not reproducible"), "{err}");
    assert!(!sb.state.join("review").read_dir().is_ok_and(|mut d| {
        d.any(|e| e.map(|e| e.path().join("run1/r").exists()).unwrap_or(false))
    }));
}

#[test]
fn scratch_planted_mismatch_leaves_no_worktree_registered() {
    let sb = sandbox();
    dirty(&sb);
    let _ = create_with_overlay_filter(&sb.root, "run1", "r", &sb.env, &|p| p == "edit.txt");
    let out = Command::new("git")
        .arg("-C")
        .arg(&sb.root)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout)
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn scratch_live_candidate_digest_unchanged() {
    let sb = sandbox();
    dirty(&sb);
    let before = candidate::snapshot(&sb.root).unwrap();
    {
        let _s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        assert_eq!(before, candidate::snapshot(&sb.root).unwrap());
    }
    assert_eq!(before, candidate::snapshot(&sb.root).unwrap());
}

#[test]
fn scratch_dir_gone_after_drop() {
    let sb = sandbox();
    dirty(&sb);
    let p;
    {
        let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        p = s.path().to_path_buf();
        assert!(p.exists());
    }
    assert!(!p.exists());
    let out = Command::new("git")
        .arg("-C")
        .arg(&sb.root)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("run1"));
}

#[test]
fn scratch_bad_names_refused() {
    let sb = sandbox();
    for (run, role) in [
        ("../x", "r"),
        ("a/b", "r"),
        ("", "r"),
        ("ok", ""),
        ("ok", "a b"),
        ("ok", ".."),
        ("..", "r"),
    ] {
        assert!(
            Scratch::create(&sb.root, run, role, &sb.env).is_err(),
            "{run:?} {role:?}"
        );
    }
}

#[test]
fn scratch_two_roles_coexist() {
    let sb = sandbox();
    let a = Scratch::create(&sb.root, "run1", "a", &sb.env).unwrap();
    let b = Scratch::create(&sb.root, "run1", "b", &sb.env).unwrap();
    assert_ne!(a.path(), b.path());
}

#[test]
fn scratch_excludes_flow_runtime_and_target() {
    let sb = sandbox();
    fs::create_dir_all(sb.root.join(".vibe/run/flow")).unwrap();
    fs::write(sb.root.join(".vibe/run/flow/state.json"), "{}").unwrap();
    fs::create_dir_all(sb.root.join("target")).unwrap();
    fs::write(sb.root.join("target/x"), "x").unwrap();
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert!(!s.path().join(".vibe/run/flow/state.json").exists());
    assert!(!s.path().join("target/x").exists());
    assert!(
        s.ignored_files_not_copied()
            .iter()
            .all(|f| !f.starts_with("target") && !f.starts_with(".vibe/run/flow"))
    );
}

#[test]
fn scratch_leaves_nested_repositories_out_and_still_reproduces() {
    let sb = sandbox();
    dirty(&sb);
    fs::create_dir_all(sb.root.join("other")).unwrap();
    git(&sb.root.join("other"), &["init", "-q", "-b", "main"]);
    fs::write(sb.root.join("other/inner.txt"), "x\n").unwrap();
    let wt = sb.root.join(".claude/worktrees/agent-x");
    fs::create_dir_all(wt.parent().unwrap()).unwrap();
    git(
        &sb.root,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &wt.display().to_string(),
        ],
    );
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert!(!s.path().join("other").exists());
    assert!(!s.path().join(".claude/worktrees").exists());
    assert_eq!(
        fs::read_to_string(s.path().join("fresh.txt")).unwrap(),
        "fresh\n"
    );
    assert_eq!(
        candidate::snapshot_tracked_untracked(&sb.root).unwrap(),
        candidate::snapshot_tracked_untracked(s.path()).unwrap()
    );
}

fn copy_commit(sb: &Sandbox) -> Option<String> {
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    s.commit().map(str::to_string)
}

#[test]
fn scratch_names_its_commit_only_without_an_overlay() {
    type Change = fn(&Sandbox);
    let unchanged: [(&str, Change); 3] = [
        ("clean", |_| {}),
        ("engine output", |sb| {
            fs::create_dir_all(sb.root.join(".vibe/run/flow")).unwrap();
            fs::write(sb.root.join(".vibe/run/flow/state.json"), "{}").unwrap();
        }),
        ("nested repository", |sb| {
            fs::create_dir_all(sb.root.join("other")).unwrap();
            git(&sb.root.join("other"), &["init", "-q", "-b", "main"]);
            fs::write(sb.root.join("other/inner.txt"), "x\n").unwrap();
        }),
    ];
    for (what, change) in unchanged {
        let sb = sandbox();
        change(&sb);
        let head = settings::branch_point(&sb.root, "HEAD").unwrap();
        assert_eq!(copy_commit(&sb), Some(head), "{what}");
    }
    let changed: [(&str, Change); 4] = [
        ("modified", |sb| {
            fs::write(sb.root.join("edit.txt"), "new\n").unwrap();
        }),
        ("untracked", |sb| {
            git(&sb.root, &["config", "status.showUntrackedFiles", "no"]);
            fs::write(sb.root.join("fresh.txt"), "fresh\n").unwrap();
        }),
        ("deleted", |sb| {
            fs::remove_file(sb.root.join("gone.txt")).unwrap();
        }),
        ("staged", |sb| {
            fs::write(sb.root.join("edit.txt"), "staged\n").unwrap();
            git(&sb.root, &["add", "edit.txt"]);
        }),
    ];
    for (what, change) in changed {
        let sb = sandbox();
        change(&sb);
        assert_eq!(copy_commit(&sb), None, "{what}");
    }
}

#[test]
fn scratch_names_no_commit_for_a_sparse_checkout() {
    let sb = sandbox();
    fs::create_dir(sb.root.join("left-out")).unwrap();
    fs::write(sb.root.join("left-out/a.txt"), "a\n").unwrap();
    git(&sb.root, &["add", "-A"]);
    git(&sb.root, &["commit", "-q", "-m", "dir"]);
    git(
        &sb.root,
        &["sparse-checkout", "set", "--no-cone", "/*", "!/left-out/"],
    );
    assert!(!sb.root.join("left-out").exists());
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert!(!s.path().join("left-out").exists());
    assert_eq!(s.commit(), None);
}

/// Such a tree gets no copy at all, so no commit can be vouched for.
#[test]
fn scratch_names_no_commit_when_a_repository_replaces_a_tracked_file() {
    for staged in [true, false] {
        let sb = sandbox();
        if staged {
            git(&sb.root, &["rm", "-q", "--cached", "edit.txt"]);
        }
        fs::remove_file(sb.root.join("edit.txt")).unwrap();
        fs::create_dir(sb.root.join("edit.txt")).unwrap();
        git(&sb.root.join("edit.txt"), &["init", "-q", "-b", "main"]);
        fs::write(sb.root.join("edit.txt/inner"), "x\n").unwrap();
        let err = Scratch::create(&sb.root, "run1", "r", &sb.env).expect_err("must refuse");
        assert!(err.contains("unsupported entry"), "staged={staged}: {err}");
    }
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    fn outside(sb: &Sandbox) -> PathBuf {
        let dir = sb._base.join("outside");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("secret.txt"), "secret\n").unwrap();
        dir
    }

    fn link(sb: &Sandbox, target: impl AsRef<Path>, name: &str) {
        symlink(target, sb.root.join(name)).unwrap();
    }

    fn commit(sb: &Sandbox) {
        git(&sb.root, &["add", "-A"]);
        git(&sb.root, &["commit", "-q", "-m", "links"]);
    }

    fn assert_replaced(copy: &Path, name: &str, target: impl AsRef<Path>) {
        let at = copy.join(name);
        assert!(fs::symlink_metadata(&at).unwrap().is_file(), "{name}");
        assert_eq!(
            fs::read_to_string(&at).unwrap(),
            format!(
                "symlink to {} (not followed by review)",
                target.as_ref().display()
            ),
            "{name}"
        );
    }

    fn assert_kept(copy: &Path, name: &str, target: &str) {
        assert_eq!(
            fs::read_link(copy.join(name)).unwrap(),
            Path::new(target),
            "{name}"
        );
    }

    #[test]
    fn review_providers_2_links_leaving_the_copy_become_plain_files() {
        let sb = sandbox();
        let out = outside(&sb);
        let secret = out.join("secret.txt");
        link(&sb, &secret, "abs");
        link(&sb, "../../../../../../../../etc/hostname", "up");
        link(&sb, "abs", "chain");
        link(&sb, &out, "dirlink");
        link(&sb, "dirlink/secret.txt", "through");
        commit(&sb);
        // The overlay carries untracked links too.
        link(&sb, &secret, "untracked");
        let before = candidate::snapshot(&sb.root).unwrap();
        let mut s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        assert_replaced(s.path(), "abs", &secret);
        assert_replaced(s.path(), "up", "../../../../../../../../etc/hostname");
        assert_replaced(s.path(), "chain", "abs");
        assert_replaced(s.path(), "dirlink", &out);
        assert_replaced(s.path(), "through", "dirlink/secret.txt");
        assert_replaced(s.path(), "untracked", &secret);
        assert_eq!(before, candidate::snapshot(&sb.root).unwrap());
        assert_eq!(fs::read_link(sb.root.join("abs")).unwrap(), secret);
        let p = s.path().to_path_buf();
        s.remove();
        assert!(!p.exists());
        assert_eq!(fs::read_to_string(&secret).unwrap(), "secret\n");
    }

    #[test]
    fn review_providers_2_links_inside_the_copy_stay() {
        let sb = sandbox();
        fs::create_dir_all(sb.root.join("sub/deep")).unwrap();
        fs::write(sb.root.join("sub/deep/f"), "f\n").unwrap();
        link(&sb, "keep.txt", "file");
        link(&sb, "sub", "dir");
        link(&sb, "dir/deep/f", "through");
        link(&sb, "../../keep.txt", "sub/deep/up");
        commit(&sb);
        let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        assert_kept(s.path(), "file", "keep.txt");
        assert_kept(s.path(), "dir", "sub");
        assert_kept(s.path(), "through", "dir/deep/f");
        assert_kept(s.path(), "sub/deep/up", "../../keep.txt");
    }

    #[test]
    fn review_providers_2_dangling_and_looping_links_are_replaced() {
        let sb = sandbox();
        link(&sb, "nothing-here", "dangling");
        link(&sb, "loop-b", "loop-a");
        link(&sb, "loop-a", "loop-b");
        link(&sb, "self", "self");
        link(&sb, "keep.txt/..", "notdir");
        commit(&sb);
        let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        for (name, target) in [
            ("dangling", "nothing-here"),
            ("loop-a", "loop-b"),
            ("loop-b", "loop-a"),
            ("self", "self"),
            ("notdir", "keep.txt/.."),
        ] {
            assert_replaced(s.path(), name, target);
        }
    }

    #[test]
    fn review_providers_2_chain_passing_outside_is_replaced() {
        let sb = sandbox();
        let out = outside(&sb);
        // Learn where the copy will sit, then plant a hop that leads back into it.
        let copy = Scratch::create(&sb.root, "run1", "r", &sb.env)
            .unwrap()
            .path()
            .to_path_buf();
        symlink(copy.join("keep.txt"), out.join("hop")).unwrap();
        link(&sb, out.join("hop"), "via");
        link(&sb, "../r/keep.txt", "out-and-back");
        commit(&sb);
        let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
        assert_replaced(s.path(), "via", out.join("hop"));
        assert_replaced(s.path(), "out-and-back", "../r/keep.txt");
    }

    #[test]
    fn review_providers_2_symlinked_state_parent_keeps_inside_links() {
        let sb = sandbox();
        let alias = sb._base.join("alias");
        symlink(&sb.state, &alias).unwrap();
        let env = Env::new(
            [("VIBE_STATE".to_string(), alias.display().to_string())],
            false,
        );
        link(&sb, "keep.txt", "file");
        commit(&sb);
        let s = Scratch::create(&sb.root, "run1", "r", &env).unwrap();
        assert_kept(s.path(), "file", "keep.txt");
    }

    /// The overlay must not reach through a link: here it would delete the
    /// outside file that shares a name with a file the change removed.
    #[test]
    fn review_providers_2_directory_turned_link_leaves_outside_files_alone() {
        for staged in [true, false] {
            let sb = sandbox();
            let out = outside(&sb);
            fs::create_dir_all(sb.root.join("d")).unwrap();
            fs::write(sb.root.join("d/secret.txt"), "tracked\n").unwrap();
            commit(&sb);
            fs::remove_dir_all(sb.root.join("d")).unwrap();
            link(&sb, &out, "d");
            if staged {
                git(&sb.root, &["add", "-A"]);
            }
            let made = Scratch::create(&sb.root, "run1", "r", &sb.env);
            assert_eq!(
                fs::read_to_string(out.join("secret.txt")).unwrap(),
                "secret\n",
                "staged={staged}"
            );
            // The digest refuses a tracked path below a link: no copy is handed out.
            let err = made.expect_err("must refuse");
            assert!(err.contains("ancestor is not a directory"), "{err}");
        }
    }

    /// The change commits a link to an outside folder, then has a real folder
    /// there: writing its file into the copy would go through the link.
    #[test]
    fn review_providers_9_an_overlay_write_through_a_link_is_refused() {
        for hidden in [true, false] {
            let sb = sandbox();
            let out = outside(&sb);
            link(&sb, &out, "d");
            commit(&sb);
            if hidden {
                git(&sb.root, &["update-index", "--assume-unchanged", "d"]);
            }
            fs::remove_file(sb.root.join("d")).unwrap();
            fs::create_dir(sb.root.join("d")).unwrap();
            fs::write(sb.root.join("d/secret.txt"), "from the change\n").unwrap();
            let err = create_with_overlay_filter(&sb.root, "run1", "r", &sb.env, &|p| p == "d")
                .expect_err("must refuse");
            assert!(err.contains("through a link"), "hidden={hidden}: {err}");
            assert_eq!(
                fs::read_to_string(out.join("secret.txt")).unwrap(),
                "secret\n",
                "hidden={hidden}"
            );
        }
    }
}

#[test]
#[cfg(unix)]
fn review_providers_7_no_hook_from_the_change_runs_when_a_copy_is_made() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    let marker = sb.state.join("hook-ran");
    let hook = sb.root.join("hooks/post-checkout");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&sb.root, &["add", "hooks"]);
    git(&sb.root, &["commit", "-q", "-m", "hook"]);
    git(&sb.root, &["config", "core.hooksPath", "hooks"]);
    // The control: a relative hooks path runs the hook of the new work tree.
    let control = sb.state.join("control").display().to_string();
    git(&sb.root, &["worktree", "add", "-q", "--detach", &control]);
    assert!(marker.exists(), "git ran no post-checkout hook");
    fs::remove_file(&marker).unwrap();

    let scratch = Scratch::create(&sb.root, "r1", "s1", &sb.env).unwrap();
    assert!(scratch.path().join("hooks/post-checkout").is_file());
    assert!(!marker.exists(), "a hook from the change ran");
}

/// Tracked files under engine-output folders are part of the change; only the
/// untracked and ignored ones there are the engine's and the build's.
#[test]
fn review_providers_8_tracked_engine_paths_reach_digest_diff_and_copy() {
    let sb = sandbox();
    let put = |p: &str, text: &str| {
        fs::create_dir_all(sb.root.join(p).parent().unwrap()).unwrap();
        fs::write(sb.root.join(p), text).unwrap();
    };
    for p in [
        "target/edited.py",
        "target/removed.py",
        "target/staged_removal.py",
        "target/unindexed.py",
        ".vibe/run/flow/removed.py",
    ] {
        put(p, "base\n");
        git(&sb.root, &["add", "-f", p]);
    }
    git(&sb.root, &["commit", "-q", "-m", "tracked"]);
    let base = settings::branch_point(&sb.root, "HEAD").unwrap();
    put("target/added.py", "added\n");
    git(&sb.root, &["add", "-f", "target/added.py"]);
    put("target/debug/big.o", "untracked build output\n");
    let before = candidate::snapshot(&sb.root).unwrap();
    put("target/debug/big.o", "rebuilt\n");
    assert_eq!(before, candidate::snapshot(&sb.root).unwrap());

    put("target/edited.py", "edited\n");
    let edited = candidate::snapshot(&sb.root).unwrap();
    assert_ne!(before, edited);
    fs::remove_file(sb.root.join("target/removed.py")).unwrap();
    fs::remove_file(sb.root.join(".vibe/run/flow/removed.py")).unwrap();
    let removed = candidate::snapshot(&sb.root).unwrap();
    assert_ne!(edited, removed);
    git(&sb.root, &["rm", "-q", "target/staged_removal.py"]);
    git(&sb.root, &["rm", "-q", "--cached", "target/unindexed.py"]);
    assert_ne!(removed, candidate::snapshot(&sb.root).unwrap());

    let changed = brief::changed_files(&sb.root, &base).unwrap();
    let diff = brief::change_diff(&sb.root, &base, "").unwrap().text;
    for p in [
        "target/added.py",
        "target/edited.py",
        "target/removed.py",
        "target/staged_removal.py",
        "target/unindexed.py",
        ".vibe/run/flow/removed.py",
    ] {
        assert!(changed.iter().any(|c| c == p), "{p}: {changed:?}");
        assert!(diff.contains(&format!("b/{p}")), "{p}: {diff}");
    }
    assert!(!changed.iter().any(|c| c.contains("big.o")), "{changed:?}");

    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    let read = |p: &str| fs::read_to_string(s.path().join(p)).ok();
    assert_eq!(read("target/added.py").as_deref(), Some("added\n"));
    assert_eq!(read("target/edited.py").as_deref(), Some("edited\n"));
    assert_eq!(read("target/unindexed.py").as_deref(), Some("base\n"));
    assert_eq!(read("target/removed.py"), None);
    assert_eq!(read("target/staged_removal.py"), None);
    assert_eq!(read(".vibe/run/flow/removed.py"), None);
    assert_eq!(read("target/debug/big.o"), None);
}

/// Committing the tree that was reviewed must not make its verdict stale.
#[test]
fn review_providers_9_committing_a_staged_deletion_keeps_the_digest() {
    let sb = sandbox();
    fs::create_dir(sb.root.join("dir")).unwrap();
    fs::write(sb.root.join("dir/a.txt"), "a\n").unwrap();
    git(&sb.root, &["add", "-A"]);
    git(&sb.root, &["commit", "-q", "-m", "more"]);
    let both = || {
        (
            candidate::snapshot(&sb.root).unwrap(),
            candidate::snapshot_tracked_untracked(&sb.root).unwrap(),
        )
    };
    let whole = both();
    git(&sb.root, &["rm", "-q", "gone.txt", "dir/a.txt"]);
    let staged = both();
    assert_ne!(whole.0, staged.0);
    assert_ne!(whole.1, staged.1);
    let s = Scratch::create(&sb.root, "run1", "r", &sb.env).unwrap();
    assert!(!s.path().join("gone.txt").exists());
    drop(s);
    git(&sb.root, &["commit", "-q", "-m", "remove"]);
    assert_eq!(staged, both());
}

#[test]
fn review_providers_8_reserved_name_collision_refuses_the_copy() {
    let base = tmp("collide");
    let root = base.join("copy");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("AGENTS.md"), "real\n").unwrap();
    fs::write(root.join("AGENTS.md.vibe-data"), "decoy\n").unwrap();
    let err = finish_copy(&root, &["AGENTS.md"]).expect_err("must refuse");
    assert!(err.contains("AGENTS.md.vibe-data"), "{err}");
    let decoy = fs::read_to_string(root.join("AGENTS.md.vibe-data")).unwrap();
    assert_eq!(decoy, "decoy\n");
}

/// No review, candidate or hook code may start git except through the one helper that
/// turns hooks and the fsmonitor off. Every mention of `Command` or `"git"` is
/// pinned by file and line, whatever the spelling around it.
#[test]
fn review_providers_8_git_runs_only_through_the_hardened_helper() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("candidate.rs"), src.join("hook.rs")];
    files.extend(
        fs::read_dir(src.join("review"))
            .unwrap()
            .map(|e| e.unwrap().path()),
    );
    files.sort();
    assert!(files.len() >= 10, "examined too little: {files:?}");
    let mut found = Vec::new();
    for file in &files {
        let name = file.strip_prefix(&src).unwrap().display().to_string();
        for line in fs::read_to_string(file).unwrap().lines() {
            let code = line.trim();
            let mentions = code.contains("\"git\"")
                || code
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| word == "Command");
            if mentions && !code.starts_with("//") {
                found.push(format!("{name}: {code}"));
            }
        }
    }
    assert_eq!(
        found,
        [
            "candidate.rs: process::{Command, Stdio},",
            "candidate.rs: pub(crate) fn git_command(root: &Path) -> Command {",
            "candidate.rs: let mut command = Command::new(\"git\");",
            "hook.rs: use std::process::{Command, Stdio};",
            "hook.rs: let output = Command::new(\"bash\")",
            "review/spawn.rs: use std::process::{Child, Command, Stdio};",
            "review/spawn.rs: let out = Command::new(program)",
            "review/spawn.rs: let spawned = Command::new(&program)",
        ]
    );
}
