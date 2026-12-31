#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The simplify pass: the receipt, and the moves that ask for it.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use support::{git, manifest, put, root as data_root, run};
use vibe_core::testscratch::Scratch;

/// A repository on a work branch: the machine and one source file are on `main`.
fn repo(name: &str) -> Scratch {
    let root = data_root(name);
    git(&root, &["init", "-q", "-b", "main"]);
    put(&root, "src/lib.rs", "fn base() {}\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    git(&root, &["checkout", "-q", "-b", "work"]);
    root
}

fn set(root: &Path, args: &[&str]) -> (u8, String, String) {
    run(root, &[&["state", "set"][..], args].concat())
}

/// Walks to `quick.fix`, edits a source file there.
fn fixing(name: &str) -> Scratch {
    let root = repo(name);
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "src/lib.rs", "fn changed() {}\n");
    root
}

fn done(root: &Path) -> (u8, String, String) {
    run(root, &["simplify", "done", "--check", "true"])
}

fn receipt(root: &Path) -> PathBuf {
    root.join(".vibe/run/flow/simplify.json")
}

fn snapshot(root: &Path) -> Vec<Option<String>> {
    [
        ".vibe/run/flow/state.json",
        ".vibe/run/flow/ledger.jsonl",
        ".vibe/run/inject/flow.json",
    ]
    .iter()
    .map(|p| fs::read_to_string(root.join(p)).ok())
    .collect()
}

const REFUSAL: &str = "vibe state: ERROR: 'quick.fix' -> 'quick.verify' needs a simplify pass over the current files.\n  start with: vibe flow simplify\n";

fn verify(root: &Path) -> (u8, String, String) {
    set(root, &["quick.verify"])
}

#[test]
fn code_cannot_go_to_verify_without_a_pass() {
    let root = fixing("simplify-refused");
    let before = snapshot(&root);
    assert_eq!(verify(&root), (1, String::new(), REFUSAL.to_string()));
    assert_eq!(snapshot(&root), before);

    let root = repo("simplify-refused-feature");
    assert_eq!(set(&root, &["feature.design", "demo"]).0, 0);
    assert_eq!(set(&root, &["feature.plan"]).0, 0);
    assert_eq!(set(&root, &["feature.impl", "--confirm"]).0, 0);
    put(&root, "src/new.rs", "fn new() {}\n");
    let (code, _, err) = set(&root, &["feature.verify"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.starts_with("vibe state: ERROR: 'feature.impl' -> 'feature.verify' needs a simplify"),
        "{err}"
    );
}

#[test]
fn a_pass_opens_the_edge() {
    let root = fixing("simplify-open");
    let (code, _, err) = done(&root);
    assert_eq!(code, 0, "{err}");
    let body: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(receipt(&root)).expect("receipt")).expect("json");
    assert_eq!(body["v"], 1);
    assert_eq!(body["check"], "true");
    assert!(body["files"]["src/lib.rs"].is_string(), "{body}");
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
}

#[test]
fn an_edit_after_the_pass_closes_it() {
    let root = fixing("simplify-edit");
    assert_eq!(done(&root).0, 0);
    put(&root, "src/lib.rs", "fn again() {}\n");
    let (code, _, err) = verify(&root);
    assert_eq!(code, 1);
    assert!(
        err.starts_with("vibe state: ERROR: 'quick.fix' -> 'quick.verify' needs a simplify pass over the current files; 1 changed since the last one.\n"),
        "{err}"
    );
}

#[test]
fn a_commit_after_the_pass_does_not() {
    let root = fixing("simplify-commit");
    assert_eq!(done(&root).0, 0);
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-q", "-m", "work"]);
    let (code, _, err) = verify(&root);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn a_committed_change_still_needs_a_pass() {
    let root = fixing("simplify-committed");
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-q", "-m", "work"]);
    assert_eq!(verify(&root).2, REFUSAL);
}

/// A repository with no remote whose work is committed on its base branch.
fn on_the_base(name: &str, branch: &str) -> Scratch {
    let root = repo(name);
    git(&root, &["checkout", "-q", "main"]);
    git(&root, &["branch", "-q", "-D", "work"]);
    git(&root, &["branch", "-q", "-m", branch]);
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "src/lib.rs", "fn changed() {}\n");
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-q", "-m", "work"]);
    root
}

#[test]
fn a_commit_on_the_base_branch_passes_with_a_warning() {
    for branch in ["main", "master", "trunk"] {
        let root = on_the_base(&format!("simplify-on-{branch}"), branch);
        let (code, _, err) = verify(&root);
        assert_eq!(code, 0, "{err}");
        assert!(
            err.contains("committed changes cannot be checked")
                && err.contains("vibe flow simplify --base <ref>"),
            "{branch}: {err}"
        );
    }
}

#[test]
fn a_pass_over_the_current_tree_of_the_base_branch_is_not_warned_of() {
    let root = on_the_base("simplify-on-main-passed", "main");
    assert_eq!(done(&root).0, 0);
    age(&root);
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
}

#[test]
fn a_failing_check_writes_no_receipt() {
    let root = fixing("simplify-failing");
    let (code, _, err) = run(&root, &["simplify", "done", "--check", "exit 3"]);
    assert_eq!(code, 1);
    assert!(err.contains("the check failed"), "{err}");
    assert!(!receipt(&root).exists());
}

#[test]
fn a_check_that_edits_files_writes_no_receipt() {
    let root = fixing("simplify-editing");
    let (code, _, err) = run(
        &root,
        &["simplify", "done", "--check", "echo '// x' >> src/lib.rs"],
    );
    assert_eq!(code, 1);
    assert!(err.contains("the check changed the tree"), "{err}");
    assert!(!receipt(&root).exists());
}

#[test]
fn the_check_runs_in_the_root_and_its_output_passes_through() {
    let root = fixing("simplify-output");
    let out = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
        .arg("--root")
        .arg(&*root)
        .args(["simplify", "done", "--check", "ls src; echo warned >&2"])
        .current_dir(manifest())
        .output()
        .expect("vibe-flow");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(stdout.starts_with("lib.rs\n"), "{stdout}");
    assert!(stderr.contains("warned\n"), "{stderr}");
}

#[test]
fn docs_and_lock_files_need_no_pass() {
    let root = repo("simplify-docs");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    for path in [
        "README.md",
        "docs/notes.txt",
        "guide.rst",
        "docs/example.rs",
        "Cargo.lock",
        "web/package-lock.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "poetry.lock",
        "uv.lock",
        "go.sum",
        "Gemfile.lock",
        "composer.lock",
    ] {
        put(&root, path, "x\n");
    }
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
}

#[test]
fn no_change_needs_no_pass() {
    let root = repo("simplify-clean");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    assert_eq!(verify(&root).0, 0);
}

#[test]
fn requirements_txt_needs_a_pass() {
    for name in ["requirements.txt", "CMakeLists.txt"] {
        let root = repo(&format!("simplify-{name}"));
        assert_eq!(set(&root, &["quick.triage"]).0, 0);
        assert_eq!(set(&root, &["quick.fix"]).0, 0);
        put(&root, name, "x\n");
        assert_eq!(verify(&root).2, REFUSAL, "{name}");
    }
}

fn recorded_roots(root: &Path) -> Vec<PathBuf> {
    let body: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(receipt(root)).expect("receipt")).expect("json");
    serde_json::from_value(body["roots"].clone()).expect("roots")
}

#[test]
fn a_receipt_for_another_tree_does_not_count() {
    let root = fixing("simplify-mine");
    let other = repo("simplify-other");
    let at = other.to_string_lossy().into_owned();
    let elsewhere = ["simplify", "done", "--check", "true", "--worktree", &at];

    // A receipt that covers only another tree, however it got here.
    assert_eq!(done(&other).0, 0);
    fs::copy(receipt(&other), receipt(&root)).expect("copy");
    assert_eq!(verify(&root).2, REFUSAL);

    // A named worktree is added to the project, not put in its place.
    let (code, _, err) = run(&root, &elsewhere);
    assert_eq!(code, 0, "{err}");
    let both = [&*root, &*other].map(|r| fs::canonicalize(r).expect("path"));
    assert_eq!(recorded_roots(&root), both);
    put(&root, "src/lib.rs", "fn later() {}\n");
    assert_eq!(verify(&root).0, 1);

    // A project that is no work tree, as an old task folder, has nothing to add.
    let workspace = data_root("simplify-workspace");
    let (code, _, err) = run(&workspace, &elsewhere);
    assert_eq!(code, 0, "{err}");
    assert_eq!(recorded_roots(&workspace), both[1..]);
}

#[test]
fn a_skill_file_needs_one() {
    let root = repo("simplify-skill");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "docs/demo/SKILL.md", "run this\n");
    assert_eq!(verify(&root).2, REFUSAL);
}

/// A repository on a work branch whose base already holds `files`, so that only
/// what a test edits afterwards is part of the change.
fn holding(name: &str, files: &[&str]) -> Scratch {
    let root = repo(name);
    git(&root, &["checkout", "-q", "main"]);
    for path in files {
        put(&root, path, "base\n");
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "skills"]);
    git(&root, &["checkout", "-q", "work"]);
    git(&root, &["merge", "-q", "--ff-only", "main"]);
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    root
}

#[test]
fn agent_text_needs_one() {
    for (n, path) in [
        "agents/reviewer.md",
        ".claude/commands/git/commit.md",
        "skills/demo/checks.md",
        "skills/demo/reference/templates/plan.md",
        "docs/demo/reference.md",
    ]
    .into_iter()
    .enumerate()
    {
        let root = holding(
            &format!("simplify-agent-{n}"),
            &["skills/demo/SKILL.md", "docs/demo/SKILL.md", path],
        );
        put(&root, path, "changed\n");
        assert_eq!(verify(&root).2, REFUSAL, "{path}");
    }
}

#[test]
fn documents_around_agent_text_need_none() {
    let paths = [
        "agents/README.md",
        "skills/demo/README.md",
        "skills/demo/Cargo.lock",
        "skills/notes.md",
        "docs/notes.md",
        "docs/agents/guide.md",
        "docs/commands/run.md",
    ];
    let root = holding("simplify-around", &["skills/demo/SKILL.md"]);
    for path in paths {
        put(&root, path, "x\n");
    }
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
}

#[test]
fn a_skill_at_the_repository_root_leaves_the_root_documents_alone() {
    let root = holding("simplify-root-skill", &["SKILL.md"]);
    for path in ["CHANGELOG.md", "CONTRIBUTING.md", "docs/notes.md"] {
        put(&root, path, "x\n");
    }
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "reference/checks.md", "x\n");
    assert_eq!(verify(&root).2, REFUSAL);
}

#[test]
fn a_receipt_from_earlier_work_does_not_count() {
    let root = fixing("simplify-old");
    assert_eq!(done(&root).0, 0);
    let mut body: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(receipt(&root)).expect("receipt")).expect("json");
    body["at"] = "2000-01-01T00:00:00Z".into();
    fs::write(receipt(&root), body.to_string()).expect("age");
    assert_eq!(verify(&root).2, REFUSAL);
    let (_, list, _) = run(&root, &["simplify"]);
    assert!(
        list.starts_with("No file changed since the last pass.\n"),
        "{list}"
    );
}

#[test]
fn a_receipt_that_git_tracks_does_not_count() {
    let root = fixing("simplify-tracked");
    assert_eq!(done(&root).0, 0);
    git(&root, &["add", "-f", ".vibe/run/flow/simplify.json"]);
    assert_eq!(verify(&root).0, 1);
}

const CHECKLIST: &str = "Simplify pass. Read the whole change once more and make it smaller, without changing behaviour:
- Reuse: is there already a function, type or test helper for this?
- Delete: dead code, unused options, comments that repeat the code.
- Flatten: needless layers, one-use abstractions, cases that cannot happen.
- Tests: two tests for one behaviour become one.
Use your host's simplify skill when it has one (`simplify` in Claude Code). Run the tests again, then:
  vibe flow simplify done --check \"<the test command>\"
";

#[test]
fn the_second_pass_lists_only_new_changes() {
    let root = fixing("simplify-second");
    put(&root, "src/two.rs", "fn two() {}\n");
    let (code, list, err) = run(&root, &["simplify"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        list,
        format!("Changed files:\n  src/lib.rs\n  src/two.rs\n\n{CHECKLIST}")
    );
    assert!(!receipt(&root).exists(), "listing changes nothing");

    assert_eq!(done(&root).0, 0);
    put(&root, "src/two.rs", "fn three() {}\n");
    let (_, list, _) = run(&root, &["simplify"]);
    assert_eq!(
        list,
        format!("Changed since the last pass:\n  src/two.rs\n\n{CHECKLIST}")
    );
}

#[test]
fn a_named_base_and_worktree_are_used() {
    let root = fixing("simplify-base");
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-q", "-m", "work"]);
    put(&root, "src/two.rs", "fn two() {}\n");
    let at = root.to_string_lossy().into_owned();
    let (code, list, err) = run(&root, &["simplify", "--base", "HEAD", "--worktree", &at]);
    assert_eq!(code, 0, "{err}");
    assert!(
        list.starts_with("Changed files:\n  src/two.rs\n\n"),
        "{list}"
    );

    let args = ["simplify", "done", "--check", "true", "--base", "HEAD"];
    let (code, _, err) = run(&root, &[&args[..], &["--worktree", &at]].concat());
    assert_eq!(code, 0, "{err}");
    let (_, list, _) = run(&root, &["simplify", "--base", "HEAD"]);
    assert!(
        list.starts_with("No file changed since the last pass.\n"),
        "{list}"
    );
    assert_eq!(run(&root, &["simplify", "--base", "nope"]).0, 1);
}

#[test]
fn idle_is_always_open() {
    let root = fixing("simplify-idle");
    let path = root.join(".agents/flow/state-machine.json");
    let mut machine: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("machine")).expect("json");
    machine["requires"]["quick.fix>idle"] = "simplify".into();
    fs::write(&path, machine.to_string()).expect("machine");
    assert_eq!(set(&root, &["idle"]).0, 0);
}

fn edit_machine(root: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let path = root.join(".agents/flow/state-machine.json");
    let mut machine: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("machine")).expect("json");
    edit(&mut machine);
    fs::write(&path, machine.to_string()).expect("machine");
}

#[test]
fn a_machine_without_requires_asks_nothing() {
    let root = fixing("simplify-old-machine");
    edit_machine(&root, |machine| {
        machine.as_object_mut().expect("object").remove("requires");
    });
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));
}

#[test]
fn an_unknown_requirement_is_refused_by_name() {
    let root = fixing("simplify-unknown");
    edit_machine(&root, |machine| {
        machine["requires"]["quick.fix>quick.verify"] = "polish".into();
    });
    let (code, _, err) = verify(&root);
    assert_eq!(code, 1);
    assert!(err.contains("polish"), "{err}");
}

#[test]
fn without_git_it_warns_and_passes() {
    let root = data_root("simplify-no-git");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "src/lib.rs", "fn x() {}\n");
    let (code, _, err) = verify(&root);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.starts_with("vibe state: WARN — the tree cannot be read"),
        "{err}"
    );
}

#[test]
fn a_file_name_with_spaces_and_quotes_is_listed() {
    let root = repo("simplify-names");
    put(&root, "src/a \"quoted\" 'name'.rs", "fn q() {}\n");
    let (code, list, err) = run(&root, &["simplify"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        list.starts_with("Changed files:\n  src/a \"quoted\" 'name'.rs\n\n"),
        "{list}"
    );
}

/// A project in `quick.fix` with no code of its own, and a pass that also covers
/// the edited worktree `other`.
fn beside(project: Scratch, name: &str) -> (Scratch, Scratch) {
    assert_eq!(set(&project, &["quick.triage"]).0, 0);
    assert_eq!(set(&project, &["quick.fix"]).0, 0);
    let other = repo(name);
    put(&other, "src/lib.rs", "fn theirs() {}\n");
    let at = other.to_string_lossy().into_owned();
    let args = ["simplify", "done", "--check", "true", "--worktree", &at];
    let (code, _, err) = run(&project, &args);
    assert_eq!(code, 0, "{err}");
    (project, other)
}

/// Makes the receipt older than the cycle it is asked in.
fn age(root: &Path) {
    let mut body: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(receipt(root)).expect("receipt")).expect("json");
    body["at"] = "2000-01-01T00:00:00Z".into();
    fs::write(receipt(root), body.to_string()).expect("age");
}

#[test]
fn a_stale_worktree_receipt_does_not_exempt_its_worktree() {
    for (project, name) in [
        (repo("simplify-stale"), "simplify-stale-other"),
        (data_root("simplify-stale-space"), "simplify-space-other"),
    ] {
        let (root, other) = beside(project, name);
        assert_eq!(verify(&root).0, 0);
        assert_eq!(set(&root, &["quick.fix"]).0, 0);
        put(&other, "src/lib.rs", "fn later() {}\n");
        let (code, _, err) = verify(&root);
        assert_eq!(code, 1, "{name}: {err}");
        assert!(err.contains("; 1 changed since the last one."), "{err}");
    }
}

#[test]
fn a_second_round_still_looks_at_the_named_worktrees() {
    let (root, other) = beside(repo("simplify-round"), "simplify-round-other");
    age(&root);
    let other = fs::canonicalize(&*other).expect("path");
    let start = format!("vibe flow simplify --worktree {}\n", other.display());
    let refusal = REFUSAL.replace("vibe flow simplify\n", &start);
    assert_eq!(verify(&root).2, refusal);
}

#[test]
fn a_worktree_that_is_gone_refuses_by_name() {
    let (root, other) = beside(repo("simplify-gone"), "simplify-gone-other");
    let gone = fs::canonicalize(&*other).expect("path");
    drop(other);
    fs::remove_dir_all(&gone).ok();
    let (code, _, err) = verify(&root);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(&gone.display().to_string()), "{err}");
    assert!(err.contains("vibe flow simplify done"), "{err}");
    assert!(err.contains("--worktree"), "{err}");
}

#[test]
fn a_done_that_fails_ends_the_last_pass() {
    let root = fixing("simplify-void");
    let lib = root.join("src/lib.rs");
    for check in ["exit 3", "cp src/lib.rs kept; echo >> src/lib.rs"] {
        assert_eq!(done(&root).0, 0);
        let body = fs::read(&lib).expect("lib");
        let (code, _, err) = run(&root, &["simplify", "done", "--check", check]);
        assert_eq!(code, 1, "{check}");
        assert!(err.contains("The last pass no longer holds."), "{err}");
        // Back to the very tree that had passed.
        fs::write(&lib, body).expect("restore");
        fs::remove_file(root.join("kept")).ok();
        assert_eq!(verify(&root).0, 1, "{check}");
        let (_, list, _) = run(&root, &["simplify"]);
        assert!(list.starts_with("No file changed"), "{check}: {list}");
    }

    assert_eq!(done(&root).0, 0);
    let killed = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
        .arg("--root")
        .arg(&*root)
        .args(["simplify", "done", "--check", "kill -9 $PPID"])
        .status()
        .expect("vibe-flow");
    assert!(!killed.success());
    assert_eq!(verify(&root).0, 1, "killed");
}

#[test]
fn done_refuses_what_the_edge_would_not_read() {
    for name in ["simplify.json", "ledger.jsonl"] {
        let root = fixing(&format!("simplify-tracked-{name}"));
        let path = format!(".vibe/run/flow/{name}");
        if name == "simplify.json" {
            assert_eq!(done(&root).0, 0);
        }
        git(&root, &["add", "-f", &path]);
        let (code, out, err) = done(&root);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert!(err.contains(&format!("tracked: {path}")), "{err}");
        assert!(err.contains("git rm"), "{err}");
    }
}

#[test]
fn the_count_uses_the_base_of_the_recorded_pass() {
    let root = fixing("simplify-count");
    put(&root, "src/earlier.rs", "fn earlier() {}\n");
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-q", "-m", "earlier"]);
    put(&root, "src/now.rs", "fn now() {}\n");
    let args = ["simplify", "done", "--check", "true", "--base", "HEAD"];
    assert_eq!(run(&root, &args).0, 0);
    put(&root, "src/now.rs", "fn then() {}\n");
    let (_, _, err) = verify(&root);
    assert!(err.contains("; 1 changed since the last one."), "{err}");
}

#[test]
fn moved_and_deleted_files_are_part_of_the_change() {
    for (name, args, listed) in [
        (
            "simplify-mv",
            &["mv", "src/lib.rs", "src/moved.rs"][..],
            "  src/lib.rs\n  src/moved.rs\n",
        ),
        (
            "simplify-rm",
            &["rm", "-q", "src/lib.rs"][..],
            "  src/lib.rs\n",
        ),
    ] {
        let root = repo(name);
        assert_eq!(set(&root, &["quick.triage"]).0, 0);
        assert_eq!(set(&root, &["quick.fix"]).0, 0);
        git(&root, args);
        assert_eq!(verify(&root).2, REFUSAL, "{name}");
        let (_, list, _) = run(&root, &["simplify"]);
        assert!(
            list.starts_with(&format!("Changed files:\n{listed}\n")),
            "{list}"
        );
        assert_eq!(done(&root).0, 0, "{name}");
        git(&root, &["commit", "-q", "-m", "gone"]);
        let (code, _, err) = verify(&root);
        assert_eq!(code, 0, "{name}: {err}");
    }
}

fn remove(tree: Scratch) -> String {
    let path = fs::canonicalize(&*tree).expect("path");
    fs::remove_dir_all(&path).expect("remove");
    path.display().to_string()
}

#[test]
fn a_removed_worktree_from_earlier_work_does_not_block_later_work() {
    let (root, other) = beside(repo("simplify-past"), "simplify-past-other");
    remove(other);
    age(&root);
    put(&root, "docs/later.md", "later\n");
    let (code, _, err) = verify(&root);
    assert_eq!((code, err), (0, String::new()));

    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "src/lib.rs", "fn later() {}\n");
    assert_eq!(verify(&root).2, REFUSAL);
    assert_eq!(done(&root).0, 0);
    assert_eq!(verify(&root).0, 0);

    let (space, other) = beside(data_root("simplify-past-space"), "simplify-past-theirs");
    remove(other);
    age(&space);
    let (code, _, err) = verify(&space);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn a_workspace_whose_worktrees_are_all_gone_is_not_stuck() {
    let (space, other) = beside(data_root("simplify-emptied"), "simplify-emptied-other");
    let gone = remove(other);
    assert_eq!(verify(&space).0, 1);
    let (code, _, err) = done(&space);
    assert_eq!(code, 1);
    assert!(err.contains(&gone), "{err}");
    assert!(err.contains("receipt is removed"), "{err}");
    assert!(err.contains("--worktree"), "{err}");
    assert!(!receipt(&space).exists());
    let (code, _, err) = verify(&space);
    assert_eq!(code, 0, "{err}");
}

/// A repository with one commit at `path`, on a work branch.
fn tree_at(path: &Path) {
    put(path, "src/lib.rs", "fn base() {}\n");
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["add", "-A"]);
    git(path, &["commit", "-q", "-m", "base"]);
    git(path, &["checkout", "-q", "-b", "work"]);
}

#[test]
fn the_printed_commands_keep_the_worktrees() {
    let root = fixing("simplify-flags");
    let home = support::scratch("simplify-flags-home");
    let odd = home.join("it's here");
    tree_at(&odd);
    let at = odd.to_string_lossy().into_owned();
    let odd = fs::canonicalize(&odd).expect("path").display().to_string();
    let flag = format!(" --worktree '{}'", odd.replace('\'', "'\\''"));
    let checklist = format!("  vibe flow simplify done --check \"<the test command>\"{flag}\n");

    let (_, list, _) = run(&root, &["simplify", "--worktree", &at]);
    assert!(list.ends_with(&checklist), "{list}");

    let args = ["simplify", "done", "--check", "true", "--worktree", &at];
    assert_eq!(run(&root, &args).0, 0);
    put(&root, "src/lib.rs", "fn again() {}\n");
    let (_, _, err) = verify(&root);
    assert!(
        err.ends_with(&format!("  start with: vibe flow simplify{flag}\n")),
        "{err}"
    );
    let (_, list, _) = run(&root, &["simplify"]);
    assert!(list.ends_with(&checklist), "{list}");
}

#[test]
fn an_unreadable_worktree_does_not_hide_the_others() {
    let root = repo("simplify-broken");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    let (broken, fine) = (repo("simplify-broken-one"), repo("simplify-broken-two"));
    let (a, b) = (
        broken.to_string_lossy().into_owned(),
        fine.to_string_lossy().into_owned(),
    );
    let args = ["simplify", "done", "--check", "true"];
    let named = ["--worktree", &a, "--worktree", &b];
    assert_eq!(run(&root, &[&args[..], &named].concat()).0, 0);
    let lost = fs::canonicalize(&*broken)
        .expect("path")
        .display()
        .to_string();
    let kept = fs::canonicalize(&*fine)
        .expect("path")
        .display()
        .to_string();
    fs::remove_dir_all(broken.join(".git")).expect("break");

    // Nothing to simplify in what can be read.
    let (code, _, err) = verify(&root);
    assert_eq!(code, 0, "{err}");
    assert!(err.starts_with("vibe state: WARN"), "{err}");
    assert!(err.contains(&lost), "{err}");

    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    for edited in [&*root, &*fine] {
        put(edited, "src/lib.rs", "fn edited() {}\n");
        let (code, _, err) = verify(&root);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains(&format!("cannot read {lost}")), "{err}");
        assert!(
            err.contains(&format!("vibe flow simplify --worktree {kept}\n")),
            "{err}"
        );
        put(edited, "src/lib.rs", "fn base() {}\n");
    }
}

#[test]
fn a_project_that_can_no_longer_be_read_does_not_trap() {
    let (root, other) = beside(repo("simplify-linked"), "simplify-linked-other");
    // A gitlink has no identity, so no pass can be recorded from here on.
    tree_at(&root.join("vendor"));
    git(&root, &["add", "vendor"]);
    put(&other, "src/lib.rs", "fn later() {}\n");
    let (code, _, err) = verify(&root);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("the tree cannot be read"), "{err}");
}

/// A folder without Git that holds two worktrees and one plain folder, in `quick.fix`.
fn workspace(name: &str) -> Scratch {
    let root = data_root(name);
    for member in ["api", "web"] {
        let at = root.join(member);
        fs::create_dir_all(&at).expect("member");
        git(&at, &["init", "-q", "-b", "main"]);
        put(&at, "src/lib.rs", "fn base() {}\n");
        git(&at, &["add", "-A"]);
        git(&at, &["commit", "-q", "-m", "base"]);
    }
    fs::create_dir_all(root.join("notes")).expect("plain");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    assert_eq!(set(&root, &["quick.fix"]).0, 0);
    put(&root, "api/src/lib.rs", "fn changed() {}\n");
    root
}

#[test]
fn a_root_without_git_is_told_to_name_its_worktrees() {
    let root = workspace("simplify-workspace");
    let real = fs::canonicalize(&*root).expect("root");
    for args in [&["simplify"][..], &["simplify", "done", "--check", "true"]] {
        let (code, _, err) = run(&root, args);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("is no Git repository"), "{err}");
        for member in ["api", "web"] {
            let flag = format!("--worktree {}\n", real.join(member).display());
            assert!(err.contains(&flag), "{flag}: {err}");
        }
        assert!(!err.contains("notes"), "{err}");
    }
}

#[test]
fn a_pass_without_its_worktree_keeps_the_receipt() {
    let root = workspace("simplify-keep");
    let api = root.join("api").display().to_string();
    let (code, _, err) = run(
        &root,
        &["simplify", "done", "--check", "true", "--worktree", &api],
    );
    assert_eq!(code, 0, "{err}");
    let before = fs::read_to_string(receipt(&root)).expect("receipt");

    let (code, _, err) = done(&root);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("--worktree"), "{err}");
    assert!(!err.contains("no longer holds"), "{err}");
    assert_eq!(fs::read_to_string(receipt(&root)).expect("receipt"), before);
    assert_eq!(verify(&root).0, 0);
}

#[test]
fn the_warning_without_git_says_how_to_record_a_pass() {
    let root = workspace("simplify-warning");
    let (code, _, err) = verify(&root);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.starts_with("vibe state: WARN — the tree cannot be read"),
        "{err}"
    );
    assert!(
        err.contains("vibe flow simplify --worktree <repo>"),
        "{err}"
    );
}

#[test]
fn a_blank_check_is_refused() {
    let root = fixing("simplify-blank");
    assert_eq!(done(&root).0, 0);
    let before = fs::read_to_string(receipt(&root)).expect("receipt");
    for check in ["", "  \t"] {
        let (code, _, err) = run(&root, &["simplify", "done", "--check", check]);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("--check needs a command"), "{err}");
        assert_eq!(fs::read_to_string(receipt(&root)).expect("receipt"), before);
    }
}

#[test]
fn shipping_without_git_still_needs_a_review_receipt() {
    let root = data_root("simplify-no-git-ship");
    assert_eq!(set(&root, &["feature.design", "demo"]).0, 0);
    assert_eq!(set(&root, &["feature.plan"]).0, 0);
    assert_eq!(set(&root, &["feature.impl", "--confirm"]).0, 0);
    assert_eq!(set(&root, &["feature.verify"]).0, 0);
    let (code, _, err) = set(&root, &["feature.compound", "--confirm"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("needs an evidence receipt"), "{err}");

    put(
        &root,
        ".vibe/run/flow/evidence/feature-demo.md",
        "ran the tests\n",
    );
    let (code, _, err) = set(&root, &["feature.compound", "--confirm"]);
    assert_eq!((code, err), (0, String::new()));
}
