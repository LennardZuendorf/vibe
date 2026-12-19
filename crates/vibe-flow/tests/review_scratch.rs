#![allow(clippy::unwrap_used, clippy::expect_used)]
//! vibe-review/5: the scratch copy sits outside the builder's tree and reproduces the candidate.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_core::dirs::Env;
use vibe_flow::candidate;
use vibe_flow::review::scratch::{
    Scratch, create_guided_with_overlay_filter, create_with_overlay_filter,
};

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

// Task 4: removing one scratch must not prune a sibling's registration.
#[test]
fn task_to_pr_guided_scratch_cleanup_preserves_offline_external_sibling() {
    let sb = sandbox();
    let sibling = sb._base.join("sibling");
    git(
        &sb.root,
        &[
            "worktree",
            "add",
            "-b",
            "external",
            sibling.to_str().unwrap(),
        ],
    );
    let registration = sb.root.join(".git/worktrees/sibling");
    let refs = sb.root.join(".git/refs/heads/external");
    let registered_path = fs::read(registration.join("gitdir")).unwrap();
    let registered_head = fs::read(registration.join("HEAD")).unwrap();
    let branch = fs::read(&refs).unwrap();
    fs::rename(&sibling, sb._base.join("offline")).unwrap();
    let probe = Command::new("git")
        .current_dir(&sb.root)
        .args([
            "worktree",
            "prune",
            "--dry-run",
            "--verbose",
            "--expire",
            "now",
        ])
        .output()
        .unwrap();
    assert!(probe.status.success());
    assert!(String::from_utf8_lossy(&probe.stderr).contains("sibling"));
    git(&sb.root, &["config", "worktree.useRelativePaths", "true"]);
    dirty(&sb);
    let out = Command::new("git")
        .current_dir(&sb.root)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let head = String::from_utf8(out.stdout).unwrap();
    let residue = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let create = |run, skip: &dyn Fn(&str) -> bool| {
        create_guided_with_overlay_filter(
            &sb.root,
            run,
            "reviewer",
            &sb.env,
            head.trim(),
            residue.clone(),
            skip,
        )
    };
    {
        let _scratch = create("guided-success", &|_| false).unwrap();
    }
    assert_eq!(
        fs::read(registration.join("gitdir")).unwrap(),
        registered_path
    );
    assert_eq!(
        fs::read(registration.join("HEAD")).unwrap(),
        registered_head
    );
    assert_eq!(fs::read(&refs).unwrap(), branch);
    assert!(!sb.root.join(".git/worktrees/reviewer").exists());
    let error = create("guided-fail", &|p| p == "edit.txt").unwrap_err();
    assert!(error.contains("scratch not reproducible"));
    assert!(!sb.root.join(".git/worktrees/reviewer").exists());
    assert_eq!(
        fs::read(registration.join("gitdir")).unwrap(),
        registered_path
    );
    assert_eq!(
        fs::read(registration.join("HEAD")).unwrap(),
        registered_head
    );
    assert_eq!(fs::read(&refs).unwrap(), branch);
    assert!(residue.lock().unwrap().is_empty());

    let scratch = create("guided-lost-ownership", &|_| false).unwrap();
    let admin = sb.root.join(".git/worktrees/reviewer");
    let path = scratch.path().to_path_buf();
    fs::write(admin.join("gitdir"), b"unrelated registration\n").unwrap();
    drop(scratch);
    assert!(path.exists());
    assert_eq!(
        fs::read(admin.join("gitdir")).unwrap(),
        b"unrelated registration\n"
    );
    assert_eq!(residue.lock().unwrap().len(), 1);
}
