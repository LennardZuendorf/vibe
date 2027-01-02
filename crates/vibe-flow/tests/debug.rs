#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe debug`: probe markers, and the moves that refuse while one is in the tree.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{
    NoEnv, git, paths_for as paths, put, root as data_root, run, run_argv, run_with, write_cursor,
};
use vibe_core::testscratch::Scratch;
use vibe_flow::debug::markers::{self, Scan};
use vibe_flow::debug::session;
use vibe_flow::paths::FlowPaths;

/// A marker line, built from pieces so this file holds no real marker.
fn marker(comment: &str, which: &str) -> String {
    format!("{comment} vibe-{}:{which} dbg-0a1b2c p1", "debug")
}

fn probed(comment: &str) -> String {
    format!(
        "{}\nprobe();\n{}\n",
        marker(comment, "begin"),
        marker(comment, "end")
    )
}

fn repo(name: &str) -> Scratch {
    let root = data_root(name);
    git(&root, &["init", "-q", "-b", "main"]);
    put(&root, "src/lib.rs", "fn base() {}\n");
    put(&root, ".gitignore", ".vibe/\nlocal/\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    git(&root, &["checkout", "-q", "-b", "work"]);
    root
}

fn set(root: &Path, args: &[&str]) -> (u8, String, String) {
    run(root, &[&["state", "set"][..], args].concat())
}

/// Moves `root` to `quick.fix`.
fn fixing(root: &Path) {
    assert_eq!(set(root, &["quick.triage"]).0, 0);
    assert_eq!(set(root, &["quick.fix"]).0, 0);
}

fn done(root: &Path, more: &[&str]) -> (u8, String, String) {
    run(
        root,
        &[&["simplify", "done", "--check", "true"][..], more].concat(),
    )
}

fn found(scan: Scan) -> Vec<(String, usize)> {
    let Scan::Found(list) = scan else {
        panic!("expected markers, got {scan:?}");
    };
    list.iter()
        .map(|m| {
            let name = m.file.file_name().unwrap().to_string_lossy().into_owned();
            (name, m.line)
        })
        .collect()
}

#[test]
fn a_marker_needs_a_comment_and_a_session_id() {
    for comment in ["//", "#", "--", "/*", "<!--", "    //"] {
        for (which, begin) in [("begin", true), ("end", false)] {
            assert_eq!(
                markers::parse(&marker(comment, which)),
                Some((begin, "dbg-0a1b2c".to_string(), "p1".to_string())),
                "{comment} {which}"
            );
        }
    }
    let word = format!("vibe-{}", "debug");
    for line in [
        format!("{word}:begin dbg-0a1b2c p1"),
        format!("put {word}:begin dbg-0a1b2c p1 above the probe"),
        format!("let s = \"// {word}:begin dbg-0a1b2c p1\";"),
        format!("x(); // {word}:begin dbg-0a1b2c p1"),
        format!("// {word}:begin p1"),
        format!("// {word}:begin dbg-0A1B2C p1"),
        format!("// {word}:begin dbg-0a1b2 p1"),
        format!("// {word}:begin dbg-0a1b2c3 p1"),
        format!("// {word}:begin dbg-0a1b2c p"),
        format!("// {word}:start dbg-0a1b2c p1"),
    ] {
        assert_eq!(markers::parse(&line), None, "{line}");
    }
}

#[test]
fn the_guard_finds_untracked_and_ignored_probe_files() {
    let root = repo("debug-untracked");
    assert_eq!(markers::scan(&root, &[]), Ok(Scan::Clean));
    put(&root, "src/new.rs", &probed("//"));
    put(&root, "local/skipped.py", &probed("#"));
    assert_eq!(
        found(markers::scan(&root, &[]).unwrap()),
        [("new.rs".to_string(), 1), ("new.rs".to_string(), 3)]
    );
    let files = [
        PathBuf::from("local/skipped.py"),
        PathBuf::from("local/gone.py"),
    ];
    assert_eq!(
        found(markers::scan(&root, &files).unwrap()),
        [
            ("skipped.py".to_string(), 1),
            ("skipped.py".to_string(), 3),
            ("new.rs".to_string(), 1),
            ("new.rs".to_string(), 3)
        ]
    );
    let text = markers::guard(&paths(&root), &[], &files)
        .unwrap()
        .expect("a refusal");
    assert!(text.contains("skipped.py:1"), "{text}");
    assert!(text.contains("new.rs:3"), "{text}");
}

#[test]
fn the_guard_finds_a_probe_in_a_tracked_file_that_is_ignored() {
    let root = repo("debug-forced");
    put(&root, "local/kept.py", "pass\n");
    git(&root, &["add", "-f", "local/kept.py"]);
    git(&root, &["commit", "-q", "-m", "kept"]);
    put(&root, "local/kept.py", &probed("#"));
    assert_eq!(found(markers::scan(&root, &[]).unwrap()).len(), 2);
}

#[test]
fn a_git_failure_is_never_read_as_clean() {
    let root = repo("debug-broken");
    put(&root, ".git/index", "not an index");
    assert!(markers::scan(&root, &[]).is_err());
    assert!(markers::guard(&paths(&root), &[], &[]).is_err());

    fixing(&root);
    let (code, _, err) = set(&root, &["quick.verify"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("probes could not be searched"), "{err}");
    let (code, _, err) = set(&root, &["idle"]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("probes could not be searched"), "{err}");
}

/// The `git` here warns about a folder it cannot open after each search, in
/// German unless it runs in the C locale.
#[test]
fn a_search_warning_in_the_users_language_is_never_read_as_clean() {
    use std::os::unix::fs::PermissionsExt;
    let root = repo("debug-translated");
    fixing(&root);
    let bin = data_root("debug-translated-git");
    put(
        &bin,
        "git",
        r#"#!/bin/sh
PATH="$REAL_PATH"
git "$@"
code=$?
case " $* " in
*" grep "*)
    if [ "$LC_ALL" = C ]; then
        echo "warning: could not open directory 'sealed/': Permission denied" >&2
    else
        echo "Warnung: Verzeichnis 'sealed/' konnte nicht geöffnet werden" >&2
    fi
    ;;
esac
exit $code
"#,
    );
    fs::set_permissions(bin.join("git"), fs::Permissions::from_mode(0o755)).unwrap();
    let real = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&real)),
    )
    .unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
        .arg("--root")
        .arg(&*root)
        .args(["state", "set", "quick.verify"])
        .current_dir(&*root)
        .env("PATH", path)
        .env("REAL_PATH", real)
        .env_remove("LC_ALL")
        .env("LANG", "de_DE.UTF-8")
        .env("LANGUAGE", "de")
        .output()
        .expect("vibe-flow");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("probes could not be searched"), "{err}");
}

#[test]
fn without_git_the_guard_says_it_scanned_nothing() {
    let root = data_root("debug-no-git");
    put(&root, "src/new.rs", &probed("//"));
    assert_eq!(markers::scan(&root, &[]), Ok(Scan::NoGit));
    assert_eq!(markers::guard(&paths(&root), &[], &[]), Ok(None));
    assert_eq!(
        found(markers::scan(&root, &[PathBuf::from("src/new.rs")]).unwrap()).len(),
        2
    );
    fixing(&root);
    let (_, _, err) = set(&root, &["quick.verify"]);
    assert!(err.contains("no probe was searched for"), "{err}");
}

#[test]
fn the_guard_covers_a_folder_of_repositories_and_the_last_pass_worktrees() {
    let folder = data_root("debug-folder");
    let member = folder.join("api");
    fs::create_dir_all(&member).unwrap();
    git(&member, &["init", "-q", "-b", "main"]);
    put(&member, "a.rs", &probed("//"));
    let text = markers::guard(&paths(&folder), &[], &[])
        .unwrap()
        .expect("a member repository's probe");
    assert!(text.contains("a.rs:1"), "{text}");

    let root = repo("debug-receipt");
    let other = repo("debug-receipt-other");
    let flag = other.to_str().unwrap();
    let (code, _, err) = done(&root, &["--worktree", flag]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(markers::guard(&paths(&root), &[], &[]), Ok(None));
    put(&other, "src/probe.rs", &probed("//"));
    let text = markers::guard(&paths(&root), &[], &[])
        .unwrap()
        .expect("the receipt's worktree");
    assert!(text.contains("probe.rs:1"), "{text}");
}

#[test]
fn simplify_done_compound_and_both_verify_moves_refuse_a_probe() {
    let refused = |(code, _, err): (u8, String, String)| {
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("src/new.rs:1"), "{err}");
    };

    let root = repo("debug-moves");
    fixing(&root);
    put(&root, "src/new.rs", &probed("//"));
    refused(done(&root, &[]));
    assert!(!root.join(".vibe/run/flow/simplify.json").exists());
    refused(set(&root, &["quick.verify"]));
    for state in [("quick", "verify"), ("feature", "compound")] {
        write_cursor(
            &root,
            &format!(
                "{{\"flow\":\"{}\",\"phase\":\"{}\",\"feature\":\"demo\",\"updated\":null}}\n",
                state.0, state.1
            ),
        );
        refused(run(&root, &["compound", "--no-lesson", "none"]));
        refused(run(
            &root,
            &["compound", "--no-lesson", "none", "--dry-run"],
        ));
    }

    let root = repo("debug-moves-feature");
    assert_eq!(set(&root, &["feature.design", "demo"]).0, 0);
    assert_eq!(set(&root, &["feature.plan"]).0, 0);
    assert_eq!(set(&root, &["feature.impl", "--confirm"]).0, 0);
    put(&root, "src/new.rs", &probed("//"));
    refused(set(&root, &["feature.verify"]));
}

#[test]
fn idle_stays_reachable_and_warns() {
    let root = repo("debug-idle");
    assert_eq!(set(&root, &["quick.triage"]).0, 0);
    put(&root, "src/new.rs", &probed("//"));
    let (code, out, err) = set(&root, &["idle"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("-> idle"), "{out}");
    assert!(err.contains("WARN"), "{err}");
    assert!(err.contains("src/new.rs:1"), "{err}");
}

/// The environment of a user whose state directory is `0`.
struct State(PathBuf);

impl vibe_flow::paths::Env for State {
    fn get(&self, key: &str) -> Option<String> {
        (key == "VIBE_STATE").then(|| self.0.display().to_string())
    }
}

/// [`repo`] that has adopted vibe, so its session lives under `.vibe/run/`.
fn adopted(name: &str) -> Scratch {
    let root = repo(name);
    put(
        &root,
        "AGENTS.md",
        "<!-- vibe:instructions:start -->\n<!-- vibe:instructions:end -->\n",
    );
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "adopt"]);
    root
}

fn debug(root: &Path, args: &[&str]) -> (u8, String, String) {
    run(root, &[&["debug"][..], args].concat())
}

fn ok((code, out, err): (u8, String, String)) -> String {
    assert_eq!(code, 0, "{err}");
    out
}

#[test]
fn a_session_survives_a_new_process() {
    let root = adopted("debug-session");
    let out = ok(debug(&root, &["start", "lost-row"]));
    let first = session::current(&paths(&root)).unwrap().expect("a session");
    assert!(out.contains(first.id()), "{out}");
    assert_eq!(first.dir(), root.join(".vibe/run/debug"));
    assert_eq!(first.id().len(), "dbg-".len() + 6);
    ok(debug(&root, &["note", "the row is lost on retry"]));
    let out = ok(debug(&root, &["note"]));
    assert!(out.contains("the row is lost on retry"), "{out}");
    assert!(out.contains("lost-row"), "{out}");
    let again = session::current(&paths(&root)).unwrap().expect("a session");
    assert_eq!(again.id(), first.id());

    let (code, _, err) = debug(&adopted("debug-no-session"), &["note"]);
    assert_eq!(code, 1);
    assert!(err.contains("vibe debug start"), "{err}");
    for slug in ["", "Lost", "a b", "../x", &"a".repeat(49)] {
        let (code, _, err) = debug(&adopted("debug-slug"), &["start", slug]);
        assert_eq!(code, 1, "{slug}: {err}");
    }
}

#[test]
fn a_second_start_is_refused_and_names_resume() {
    let root = adopted("debug-second");
    ok(debug(&root, &["start", "one"]));
    let id = session::current(&paths(&root)).unwrap().unwrap();
    let (code, _, err) = debug(&root, &["start", "two"]);
    assert_eq!(code, 1);
    assert!(err.contains("vibe debug note"), "{err}");
    assert!(err.contains(id.id()), "{err}");
    assert_eq!(
        session::current(&paths(&root)).unwrap().unwrap().id(),
        id.id()
    );
}

fn listing(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        if path.is_dir() {
            listing(&path, into);
        }
        into.push(path);
    }
}

#[test]
fn a_guest_repository_gets_no_file() {
    let root = repo("debug-guest");
    let home = support::scratch("debug-guest-state");
    let env = State(home.to_path_buf());
    put(&root, "src/lib.rs", "fn changed() {}\n");
    let mut before = Vec::new();
    listing(&root, &mut before);
    for args in [
        &["debug", "start", "guest"][..],
        &["debug", "note", "seen"],
        &[
            "debug",
            "probe",
            "--lang",
            "other",
            "--hypothesis",
            "H1",
            "--file",
            "src/lib.rs",
        ],
        &["debug", "note"],
    ] {
        ok(run_with(&root, args, &env));
    }
    let mut after = Vec::new();
    listing(&root, &mut after);
    before.sort();
    after.sort();
    assert_eq!(before, after);
    let paths = FlowPaths::resolve(Some(&root), None, &root, &env);
    let session = session::current(&paths).unwrap().expect("a session");
    assert!(session.dir().starts_with(home.join("debug")));

    // An adopted repository whose run directory Git would see is not written to either.
    let root = adopted("debug-unignored");
    put(&root, ".gitignore", "local/\n");
    ok(run_with(&root, &["debug", "start", "seen"], &env));
    assert!(!root.join(".vibe/run/debug").exists());
}

#[test]
fn session_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let root = adopted("debug-private");
    put(&root, "src/lib.rs", "fn changed() {}\n");
    ok(debug(&root, &["start", "private"]));
    ok(debug(&root, &["note", "a"]));
    block(&root, "sh", "src/lib.rs");
    let dir = root.join(".vibe/run/debug");
    let mut all = vec![dir.clone()];
    listing(&dir, &mut all);
    for name in [
        "session.json",
        "events.ndjson",
        "runs.json",
        "notes.md",
        "out",
        "dirty",
    ] {
        assert!(all.contains(&dir.join(name)), "{name}");
    }
    assert!(fs::read_dir(dir.join("dirty")).unwrap().count() > 0);
    for path in all {
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let wanted = if path.is_dir() { 0o700 } else { 0o600 };
        assert_eq!(mode, wanted, "{}", path.display());
    }
}

#[test]
fn start_keeps_each_file_that_differs_from_head() {
    let root = adopted("debug-dirty");
    put(&root, "src/lib.rs", "fn changed() {}\n");
    put(&root, "src/new.rs", "fn new() {}\n");
    ok(debug(&root, &["start", "dirty"]));
    let session = session::current(&paths(&root)).unwrap().unwrap();
    let mut kept: Vec<(String, String)> = session
        .dirty()
        .iter()
        .map(|d| {
            let copy = d.copy.as_ref().expect("a copy");
            (d.path.clone(), fs::read_to_string(copy).unwrap())
        })
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            ("src/lib.rs".to_string(), "fn changed() {}\n".to_string()),
            ("src/new.rs".to_string(), "fn new() {}\n".to_string())
        ]
    );
}

#[test]
fn the_counts_stop_at_the_limits() {
    let stops = |name: &str, results: &[&str]| -> Vec<bool> {
        let root = adopted(name);
        ok(debug(&root, &["start", "limits"]));
        results
            .iter()
            .map(|r| ok(debug(&root, &["note", "--result", r])).contains("limit reached: stop"))
            .collect()
    };
    assert_eq!(
        stops(
            "debug-not-found",
            &["NOT_FOUND", "ROOT_CAUSE", "BLOCKED", "NOT_FOUND"]
        ),
        [false, false, false, true]
    );
    assert_eq!(
        stops("debug-failures", &["REFUSED", "NOT_FIXED", "DIED"]),
        [false, false, true]
    );
    assert_eq!(
        stops("debug-asks", &["NEEDS_USER", "NEEDS_USER", "NEEDS_USER"]),
        [false, false, true]
    );

    let root = adopted("debug-counted");
    ok(debug(&root, &["start", "counted"]));
    ok(debug(&root, &["note", "--result", "DIED", "gone"]));
    ok(debug(&root, &["note", "--result", "NEEDS_USER"]));
    let counts = session::current(&paths(&root)).unwrap().unwrap().counts();
    assert_eq!((counts.failures, counts.asks), (1, 1));
    let (code, _, err) = debug(&root, &["note", "--result", "DONE"]);
    assert_eq!(code, 1);
    assert!(err.contains("NOT_FIXED"), "{err}");
}

/// The block that `probe` prints for `lang`.
fn block(root: &Path, lang: &str, file: &str) -> String {
    ok(debug(
        root,
        &[
            "probe",
            "--lang",
            lang,
            "--hypothesis",
            "H1",
            "--file",
            file,
        ],
    ))
}

#[test]
fn a_probe_block_parses_as_one_marker_pair_and_runs() {
    let root = adopted("debug-block");
    ok(debug(&root, &["start", "block"]));
    put(&root, "local/host", "");
    for (lang, program, before, after) in [
        ("sh", "sh", "set -eu\n", "echo done\n"),
        ("py", "python3", "", "print('done')\n"),
        ("js", "node", "", "console.log('done');\n"),
    ] {
        let text = block(&root, lang, "local/host");
        let marks: Vec<_> = text.lines().filter_map(markers::parse).collect();
        assert_eq!(marks.len(), 2, "{text}");
        assert!(marks[0].0 && !marks[1].0, "{text}");
        assert_eq!((&marks[0].1, &marks[0].2), (&marks[1].1, &marks[1].2));
        assert!(
            markers::parse(text.lines().next().unwrap()).is_some(),
            "{text}"
        );
        assert!(
            markers::parse(text.lines().last().unwrap()).is_some(),
            "{text}"
        );

        put(&root, "local/script", &format!("{before}{text}{after}"));
        let events = root.join(format!("local/{lang}.ndjson"));
        let script = root.join("local/script");
        let missing = root.join("local/no/such/dir");
        for target in [Some(&events), Some(&missing), None] {
            let mut command = std::process::Command::new(program);
            command.arg(&script).env_remove("VIBE_DEBUG_EVENTS");
            if let Some(target) = target {
                command.env("VIBE_DEBUG_EVENTS", target);
            }
            let out = command.output().unwrap();
            assert!(out.status.success(), "{lang}: {out:?}");
            assert_eq!(String::from_utf8_lossy(&out.stdout), "done\n", "{lang}");
            assert!(out.stderr.is_empty(), "{lang}: {out:?}");
        }
        let written = fs::read_to_string(&events).unwrap();
        assert_eq!(written.lines().count(), 1, "{lang}: {written}");
        let event: serde_json::Value = serde_json::from_str(written.trim()).unwrap();
        for key in ["v", "p", "h", "at", "msg", "data"] {
            assert!(event.get(key).is_some(), "{lang} {key}: {written}");
        }
        assert_eq!(event["p"], marks[0].2.as_str(), "{lang}");
        assert_eq!(event["h"], "H1", "{lang}");
    }
    assert!(block(&root, "other", "local/host").contains("VIBE_DEBUG_EVENTS"));

    for args in [
        &["--lang", "rb", "--hypothesis", "H1", "--file", "local/host"],
        &[
            "--lang",
            "sh",
            "--hypothesis",
            "H\"1",
            "--file",
            "local/host",
        ],
        &[
            "--lang",
            "sh",
            "--hypothesis",
            "H1",
            "--file",
            "local/absent",
        ],
    ] {
        let (code, out, _) = debug(&root, &[&["probe"][..], args].concat());
        assert_eq!(code, 1, "{out}");
    }
}

#[test]
fn a_probe_outside_the_project_is_refused() {
    let root = adopted("debug-probe-outside");
    ok(debug(&root, &["start", "outside"]));
    let outside = support::scratch("debug-probe-outside-file");
    put(&outside, "note.sh", "echo hi\n");
    let outside_file = outside.join("note.sh");
    let (code, _, err) = debug(
        &root,
        &[
            "probe",
            "--lang",
            "sh",
            "--hypothesis",
            "H1",
            "--file",
            outside_file.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("is outside the project"), "{err}");
    let session = session::current(&paths(&root)).unwrap().unwrap();
    assert!(session.probe_files().is_empty(), "the file was recorded");

    // A file inside the project still works, also below a symlinked directory.
    std::os::unix::fs::symlink("src", root.join("link")).unwrap();
    put(&root, "src/other.rs", "fn other() {}\n");
    for file in ["src/lib.rs", "link/other.rs"] {
        let text = block(&root, "sh", file);
        assert!(text.contains("VIBE_DEBUG_EVENTS"), "{file}: {text}");
    }
    let session = session::current(&paths(&root)).unwrap().unwrap();
    assert_eq!(
        session.probe_files(),
        [PathBuf::from("src/lib.rs"), PathBuf::from("src/other.rs")]
    );
}

#[test]
fn clean_leaves_a_marked_file_outside_the_project_alone() {
    let root = adopted("debug-clean-outside");
    ok(debug(&root, &["start", "outside"]));
    let outside = support::scratch("debug-clean-outside-file");
    put(&outside, "note.sh", &probed("#"));
    let outside_file = outside.join("note.sh");
    let (code, _, err) = debug(
        &root,
        &[
            "probe",
            "--lang",
            "sh",
            "--hypothesis",
            "H1",
            "--file",
            outside_file.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 1, "{err}");
    let before = fs::read_to_string(&outside_file).unwrap();
    let out = ok(debug(&root, &["clean"]));
    assert!(!out.contains("note.sh"), "{out}");
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), before);
}

#[test]
fn clean_leaves_a_file_a_legacy_session_names_outside_the_project_alone() {
    let root = adopted("debug-clean-legacy-outside");
    ok(debug(&root, &["start", "legacy"]));
    let text = block(&root, "sh", "src/lib.rs");
    put(&root, "src/lib.rs", &text);
    // A session written before an out-of-project probe was refused: the old
    // `add_probe` stored an absolute path, and `markers::all` folds the probed
    // files in, so `clean` would have rewritten it.
    let outside = support::scratch("debug-clean-legacy-file");
    put(&outside, "note.sh", &probed("#"));
    let outside_file = outside.join("note.sh");
    let file = root.join(".vibe/run/debug/session.json");
    let json = fs::read_to_string(&file).unwrap();
    let patched = json.replace("\"src/lib.rs\"", &format!("\"{}\"", outside_file.display()));
    assert_ne!(patched, json, "the session did not name the probe");
    fs::write(&file, patched).unwrap();

    let before = fs::read_to_string(&outside_file).unwrap();
    let out = ok(debug(&root, &["clean"]));
    assert!(out.contains("outside the project"), "{out}");
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), before);
    // The file inside the project was cleaned as usual.
    assert!(
        !fs::read_to_string(root.join("src/lib.rs"))
            .unwrap()
            .contains("dbg-0a1b2c")
    );
}

#[test]
fn simplify_done_refuses_a_probe_in_a_probed_ignored_file() {
    let root = adopted("debug-probed");
    put(&root, "local/skipped.py", "pass\n");
    ok(debug(&root, &["start", "ignored"]));
    let text = block(&root, "py", "local/skipped.py");
    assert_eq!(done(&root, &[]).0, 0);
    put(&root, "local/skipped.py", &format!("{text}pass\n"));
    let (code, _, err) = done(&root, &[]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("local/skipped.py:1"), "{err}");

    // A session that cannot be read is not a tree without probes.
    put(&root, ".vibe/run/debug/session.json", "{");
    assert!(markers::guard(&paths(&root), &[], &[]).is_err());
}

#[test]
fn without_git_the_probed_files_are_searched_and_named_as_all_that_was() {
    let root = data_root("debug-no-git-probed");
    let home = support::scratch("debug-no-git-state");
    let env = State(home.to_path_buf());
    put(&root, "src/a.py", "pass\n");
    let file = root.join("src/a.py");
    ok(run_with(&root, &["debug", "start", "plain"], &env));
    let block = ok(run_with(
        &root,
        &[
            "debug",
            "probe",
            "--lang",
            "py",
            "--hypothesis",
            "H1",
            "--file",
            file.to_str().unwrap(),
        ],
        &env,
    ));
    ok(run_with(&root, &["state", "set", "quick.triage"], &env));
    ok(run_with(&root, &["state", "set", "quick.fix"], &env));
    let (code, _, err) = run_with(&root, &["state", "set", "quick.verify"], &env);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("only the probed files were searched"), "{err}");
    put(&root, "src/a.py", &block);
    let (code, _, err) = run_with(&root, &["state", "set", "quick.fix"], &env);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = run_with(&root, &["state", "set", "quick.verify"], &env);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("src/a.py:1"), "{err}");
}

#[test]
fn a_state_directory_that_is_a_file_holds_no_session() {
    let root = repo("debug-state-file");
    let home = support::scratch("debug-state-file-home");
    put(&home, "state", "");
    let env = State(home.join("state"));
    let paths = FlowPaths::resolve(Some(&root), None, &root, &env);
    assert!(session::current(&paths).unwrap().is_none());
    assert_eq!(markers::guard(&paths, &[], &[]), Ok(None));
}

/// `block` pasted in after line `after` of `text`, in the line endings of `text`.
fn pasted(text: &str, after: usize, block: &str) -> String {
    let block = if text.contains("\r\n") {
        block.replace('\n', "\r\n")
    } else {
        block.to_string()
    };
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines.insert(after, &block);
    lines.concat()
}

#[test]
fn clean_restores_the_file_byte_for_byte() {
    use std::os::unix::fs::PermissionsExt;
    let root = adopted("debug-clean");
    put(&root, "src/lf.sh", "one\ntwo\n");
    put(&root, "src/crlf.sh", "one\r\ntwo\r\n");
    put(&root, "src/bare.sh", "one\ntwo");
    put(&root, "src/open.sh", "one\n");
    put(&root, "src/bare_crlf.sh", "one\r\ntwo");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "files"]);
    put(&root, "src/dirty.sh", "not committed\nstill not");
    let run_sh = root.join("src/lf.sh");
    fs::set_permissions(&run_sh, fs::Permissions::from_mode(0o755)).unwrap();
    ok(debug(&root, &["start", "clean"]));

    let block = probed("#");
    let cases = [
        ("src/lf.sh", "one\ntwo\n", pasted("one\ntwo\n", 1, &block)),
        (
            "src/crlf.sh",
            "one\r\ntwo\r\n",
            pasted("one\r\ntwo\r\n", 1, &block),
        ),
        // Appended below a last line that had no newline: with and without one
        // after the block.
        ("src/bare.sh", "one\ntwo", format!("one\ntwo\n{block}")),
        (
            "src/bare_crlf.sh",
            "one\r\ntwo",
            format!("one\r\ntwo\r\n{}", block.trim_end()),
        ),
        // Appended at the end without a newline, below one the file had.
        ("src/open.sh", "one\n", format!("one\n{}", block.trim_end())),
        (
            "src/dirty.sh",
            "not committed\nstill not",
            format!("{block}not committed\nstill not\n{block}"),
        ),
    ];
    for (name, _, probed) in &cases {
        put(&root, name, probed);
    }
    let out = ok(debug(&root, &["clean"]));
    for (name, original, _) in &cases {
        assert!(out.contains(name), "{name}: {out}");
        assert_eq!(
            fs::read_to_string(root.join(name)).unwrap(),
            *original,
            "{name}"
        );
    }
    let mode = fs::metadata(&run_sh).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(ok(debug(&root, &["clean"])).contains("no probe block"));
}

#[test]
fn a_block_without_an_end_changes_nothing_anywhere() {
    for (name, broken) in [
        ("debug-open", marker("#", "begin") + "\nprobe();\n"),
        ("debug-stray", marker("#", "end") + "\n"),
        ("debug-nested", marker("#", "begin") + "\n" + &probed("#")),
        ("debug-mismatched", probed("#").replacen(" p1", " p2", 1)),
    ] {
        let root = adopted(name);
        ok(debug(&root, &["start", "broken"]));
        put(&root, "src/a.sh", &probed("#"));
        put(&root, "src/b.sh", &broken);
        let (code, _, err) = debug(&root, &["clean"]);
        assert_eq!(code, 1, "{name}: {err}");
        assert!(err.contains("src/b.sh:"), "{name}: {err}");
        assert_eq!(
            fs::read_to_string(root.join("src/a.sh")).unwrap(),
            probed("#")
        );
        assert_eq!(fs::read_to_string(root.join("src/b.sh")).unwrap(), broken);
    }
}

#[test]
fn check_lists_and_does_not_write() {
    let root = adopted("debug-check");
    put(&root, "src/kept.rs", "kept\n");
    put(&root, "src/again.rs", "committed\n");
    put(&root, "src/gone.rs", "gone\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "files"]);
    put(&root, "src/kept.rs", "dirty before start\n");
    put(&root, "src/again.rs", "dirty before start\n");
    fs::remove_file(root.join("src/gone.rs")).unwrap();
    ok(debug(&root, &["start", "check"]));
    let out = ok(debug(&root, &["clean", "--check"]));
    for quiet in ["kept.rs", "again.rs", "gone.rs", "lib.rs"] {
        assert!(!out.contains(quiet), "{quiet}: {out}");
    }

    // Back to the committed content is a change since `start` too.
    put(&root, "src/again.rs", "committed\n");
    put(&root, "src/lib.rs", "fn changed() {}\n");
    git(&root, &["commit", "-q", "-m", "since", "src/lib.rs"]);
    put(&root, "src/new.rs", "new\n");
    let out = ok(debug(&root, &["clean", "--check"]));
    for named in ["src/again.rs", "src/lib.rs", "src/new.rs"] {
        assert!(out.contains(named), "{named}: {out}");
    }
    assert!(!out.contains("kept.rs"), "{out}");

    put(&root, "src/new.rs", &probed("//"));
    let (code, out, err) = debug(&root, &["clean", "--check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("src/new.rs:1"), "{out}");
    assert!(out.contains("src/again.rs"), "{out}");
    assert_eq!(
        fs::read_to_string(root.join("src/new.rs")).unwrap(),
        probed("//")
    );
}

#[test]
fn end_refuses_while_a_probe_remains() {
    let root = adopted("debug-end");
    ok(debug(&root, &["start", "end"]));
    put(&root, "src/new.rs", &probed("//"));
    let (code, _, err) = debug(&root, &["end"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("src/new.rs:1"), "{err}");
    assert!(err.contains("vibe debug clean"), "{err}");
    assert!(session::current(&paths(&root)).unwrap().is_some());

    ok(debug(&root, &["clean"]));
    ok(debug(&root, &["end"]));
    assert!(session::current(&paths(&root)).unwrap().is_none());
    assert!(!root.join(".vibe/run/debug").exists());
    let (code, _, err) = debug(&root, &["end"]);
    assert_eq!(code, 1);
    assert!(err.contains("vibe debug start"), "{err}");
}

#[test]
fn clean_reaches_the_trees_the_guard_names() {
    let root = data_root("debug-clean-task");
    let member = root.join("api");
    fs::create_dir_all(&member).unwrap();
    git(&member, &["init", "-q", "-b", "main"]);
    put(&member, "src/a.sh", &probed("#"));
    assert!(ok(debug(&root, &["clean"])).contains("api/src/a.sh"));
    assert_eq!(fs::read_to_string(member.join("src/a.sh")).unwrap(), "");
}

/// An adopted repository with an open session.
fn started(name: &str) -> Scratch {
    let root = adopted(name);
    ok(debug(&root, &["start", "run"]));
    root
}

/// `debug run` with `flags`, then `script` as `sh run.sh`.
fn sh(root: &Path, flags: &[&str], script: &str) -> (u8, String, String) {
    put(root, "local/run.sh", script);
    debug(
        root,
        &[&["run"][..], flags, &["--", "sh", "local/run.sh"]].concat(),
    )
}

/// Fails every fifth call, the first one included.
const ONE_IN_FIVE: &str =
    "n=$(cat local/n 2>/dev/null || echo 0)\necho $((n + 1)) >local/n\ntest $((n % 5)) -ne 0\n";

#[test]
fn a_batch_counts_failures_and_passes() {
    let root = started("debug-batch");
    let out = ok(sh(&root, &["--repeat", "5"], ONE_IN_FIVE));
    assert!(out.contains("b1 fails: 1 failed, 4 passed"), "{out}");
    let script = "echo \"$VIBE_DEBUG_RUN\"\ntest -n \"$VIBE_DEBUG_EVENTS\"\n";
    let out = ok(sh(&root, &["--as", "contrast"], script));
    assert!(out.contains("b2 contrast: 0 failed, 1 passed"), "{out}");
    let log = root.join(".vibe/run/debug/out/r6.log");
    assert_eq!(fs::read_to_string(log).unwrap(), "r6\n");

    ok(sh(&root, &[], "head -c 70000 /dev/zero; echo end\n"));
    let tail = fs::read(root.join(".vibe/run/debug/out/r7.log")).unwrap();
    assert_eq!(tail.len(), 64 * 1024);
    assert!(tail.ends_with(b"end\n"));
}

#[test]
fn a_run_that_cannot_start_counts_for_nothing() {
    let root = started("debug-cannot");
    for code in [125, 126, 127] {
        let (status, out, err) = sh(&root, &["--repeat", "3"], &format!("exit {code}\n"));
        assert_eq!(status, 1, "{out}{err}");
        assert!(out.contains("0 failed, 0 passed, 1 did not run"), "{out}");
    }
    let (status, out, err) = debug(&root, &["run", "--", "./no-such-program"]);
    assert_eq!(status, 1, "{out}{err}");
    assert!(out.contains("0 failed, 0 passed, 1 did not run"), "{out}");
}

#[test]
fn a_timeout_fails_and_leaves_no_child() {
    let root = started("debug-timeout");
    let script = "sleep 20 &\necho $! >local/pid\nwait\n";
    let out = ok(sh(&root, &["--timeout", "1"], script));
    assert!(out.contains("1 failed, 0 passed, 1 timed out"), "{out}");
    let pid = fs::read_to_string(root.join("local/pid")).unwrap();
    // The group is killed; init may take a moment to reap the child.
    assert!(ends(&pid), "the child {pid} is still alive");
}

/// Whether the process `pid` is running; a zombie is not.
fn alive(pid: &str) -> bool {
    let state = fs::read_to_string(format!("/proc/{}/stat", pid.trim()));
    match state {
        Ok(stat) => !stat.contains(") Z "),
        Err(_) if Path::new("/proc/self").exists() => false,
        Err(_) => signal("-0", pid.trim()),
    }
}

/// Whether the process `pid` is gone within two seconds.
fn ends(pid: &str) -> bool {
    for _ in 0..100 {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

fn signal(name: &str, to: &str) -> bool {
    std::process::Command::new("kill")
        .args([name, "--", to])
        .status()
        .unwrap()
        .success()
}

/// What `file` holds, once a whole line is in it.
fn awaited(file: &Path) -> String {
    for _ in 0..500 {
        match fs::read_to_string(file) {
            Ok(text) if text.ends_with('\n') => return text.trim().to_string(),
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    panic!("{} never appeared", file.display());
}

/// Leaves a grandchild whose parent is gone, so only its group leads to it.
const ORPHAN: &str = "(sleep 60 >/dev/null 2>&1 & echo $! >local/orphan)\n";

#[test]
fn an_interrupted_run_leaves_no_reproducer() {
    use std::os::unix::process::CommandExt;
    // Ctrl-C signals vibe's whole group; a plain kill signals vibe alone.
    for (name, how, group) in [
        ("debug-int-group", "-INT", true),
        ("debug-term-pid", "-TERM", false),
        ("debug-kill-pid", "-KILL", false),
    ] {
        let root = started(name);
        let script = format!("{ORPHAN}echo $$ >local/root\nsleep 60\n");
        put(&root, "local/run.sh", &script);
        let mut vibe = std::process::Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
            .arg("--root")
            .arg(&*root)
            .args(["debug", "run", "--", "sh", "local/run.sh"])
            .current_dir(&*root)
            .stdout(std::process::Stdio::null())
            .process_group(0)
            .spawn()
            .expect("vibe-flow");
        let reproducer = awaited(&root.join("local/root"));
        let orphan = awaited(&root.join("local/orphan"));
        let sign = if group { "-" } else { "" };
        assert!(signal(how, &format!("{sign}{}", vibe.id())), "{how}");
        let status = vibe.wait().unwrap();
        assert!(!status.success(), "{how}: {status}");
        let left: Vec<&String> = [&reproducer, &orphan]
            .into_iter()
            .filter(|pid| !ends(pid))
            .collect();
        for pid in &left {
            signal("-KILL", pid);
        }
        assert!(left.is_empty(), "{how}: still alive: {left:?}");
    }
}

#[test]
fn a_run_that_ends_kills_nothing() {
    let root = started("debug-left-running");
    let out = ok(sh(&root, &[], ORPHAN));
    assert!(out.contains("0 failed, 1 passed"), "{out}");
    let orphan = awaited(&root.join("local/orphan"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(alive(&orphan), "the background process {orphan} was killed");
    signal("-KILL", &orphan);
}

#[test]
fn a_steady_failure_is_proven_by_three_clean_runs() {
    let root = started("debug-proven");
    let (code, out, err) = sh(&root, &["--as", "proof"], "exit 0\n");
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("not proven: no failing run recorded"), "{out}");

    ok(sh(&root, &["--repeat", "3"], "exit 1\n"));
    put(&root, "local/run.sh", "exit 0\n");
    // The proof takes the failing command from the record.
    let out = ok(debug(&root, &["run", "--as", "proof"]));
    assert!(out.contains("b2 proof: 0 failed, 3 passed"), "{out}");
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");

    let (code, _, err) = debug(&root, &["run", "--as", "proof", "--", "true"]);
    assert_eq!(code, 1);
    assert!(err.contains("sh local/run.sh"), "{err}");

    let (code, out, _) = debug(&root, &["run", "--as", "proof", "--repeat", "2"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("not proven: 0 failed, 2 passed, 3 needed"),
        "{out}"
    );
}

#[test]
fn a_named_command_that_failed_is_proven_after_a_later_failure() {
    let root = started("debug-proof-named");
    put(&root, "local/sub/run.sh", "exit 1\n");
    let flags = ["--repeat", "3", "--timeout", "7", "--", "sh", "run.sh"];
    ok(run_in(&root, "local/sub", &flags));
    // An exploratory command fails after the reproducer.
    ok(debug(&root, &["run", "--", "false"]));

    put(&root, "local/sub/run.sh", "exit 0\n");
    let out = ok(run_in(&root, "", &["--as", "proof", "--", "sh", "run.sh"]));
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");
    let file = root.join(".vibe/run/debug/runs.json");
    let all: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(all[2]["timeout"], 7, "{all}");

    // With no command named, the latest failing one is repeated.
    let (code, out, err) = debug(&root, &["run", "--as", "proof", "--repeat", "1"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("b4 proof: 1 failed, 0 passed"), "{out}");
    assert!(out.contains(": false"), "{out}");
}

#[test]
fn a_one_in_five_failure_needs_twenty() {
    let root = started("debug-flaky-proof");
    ok(sh(&root, &["--repeat", "5"], ONE_IN_FIVE));
    put(&root, "local/run.sh", "exit 0\n");
    let out = ok(debug(&root, &["run", "--as", "proof"]));
    assert!(out.contains("proven: 20 clean runs, 20 needed"), "{out}");

    // One failure in forty: 120 runs.
    let root = started("debug-rare-proof");
    ok(sh(&root, &[], "exit 1\n"));
    ok(sh(&root, &["--repeat", "39"], "exit 0\n"));
    let out = ok(debug(&root, &["run", "--as", "proof"]));
    assert!(out.contains("proven: 120 clean runs, 120 needed"), "{out}");
}

#[test]
fn a_proof_runs_more_than_a_thousand_times_when_it_needs_to() {
    let root = started("debug-very-rare-proof");
    ok(sh(&root, &[], "exit 1\n"));
    ok(sh(&root, &["--repeat", "334"], "exit 0\n"));
    let out = ok(debug(&root, &["run", "--as", "proof"]));
    assert!(
        out.contains("proven: 1005 clean runs, 1005 needed"),
        "{out}"
    );
}

#[test]
fn a_proof_keeps_the_timeout_of_the_failing_run() {
    let root = started("debug-proof-timeout");
    ok(sh(&root, &["--timeout", "1"], "sleep 3\n"));
    let (code, out, err) = debug(&root, &["run", "--as", "proof", "--repeat", "1"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("1 failed, 0 passed, 1 timed out"), "{out}");

    // A given --timeout wins.
    let flags = ["run", "--as", "proof", "--repeat", "1", "--timeout", "30"];
    let (_, out, _) = debug(&root, &flags);
    assert!(out.contains("0 failed, 1 passed"), "{out}");
}

#[test]
fn a_failure_recorded_by_hand_is_proven_by_hand() {
    let root = started("debug-manual-proof");
    ok(debug(&root, &["run", "--manual", "failed"]));
    let (code, out, err) = debug(&root, &["run", "--as", "proof"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.starts_with("by hand: "), "{out}");
    assert!(out.contains("vibe debug run --manual clean"), "{out}");
    assert!(!out.contains("not proven:"), "{out}");
}

#[test]
fn one_failure_in_the_proof_is_not_proven() {
    let root = started("debug-unproven");
    ok(sh(&root, &["--repeat", "3"], "exit 1\n"));
    put(&root, "local/run.sh", ONE_IN_FIVE);
    let (code, out, err) = debug(&root, &["run", "--as", "proof"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("not proven: 1 failed, 2 passed, 3 needed"),
        "{out}"
    );
}

/// `debug run` with `flags`, started in `dir` below `root`.
fn run_in(root: &Path, dir: &str, flags: &[&str]) -> (u8, String, String) {
    let mut argv: Vec<std::ffi::OsString> = vec!["vibe-flow".into(), "--root".into(), root.into()];
    argv.extend(["debug", "run"].iter().chain(flags).map(Into::into));
    run_argv(&root.join(dir), &argv, &NoEnv)
}

/// Removes `cwd` from every batch, as an older session file has none.
fn forget_directories(root: &Path) {
    let file = root.join(".vibe/run/debug/runs.json");
    let mut all: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for batch in all.as_array_mut().unwrap() {
        batch.as_object_mut().unwrap().remove("cwd");
    }
    fs::write(file, all.to_string()).unwrap();
}

#[test]
fn a_proof_runs_in_the_directory_of_the_failing_run() {
    let root = started("debug-proof-cwd");
    put(&root, "local/sub/run.sh", "exit 1\n");
    put(&root, "run.sh", "exit 0\n");
    ok(run_in(
        &root,
        "local/sub",
        &["--repeat", "3", "--", "sh", "run.sh"],
    ));
    // The same command at the root runs another script, which passes.
    let (code, out, err) = run_in(&root, "", &["--as", "proof"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("not proven: 3 failed, 0 passed"), "{out}");

    put(&root, "local/sub/run.sh", "exit 0\n");
    let out = ok(run_in(&root, "", &["--as", "proof"]));
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");
}

#[test]
fn a_proof_counts_only_the_runs_of_the_failing_directory() {
    let root = started("debug-proof-pool");
    put(&root, "local/a/run.sh", "exit 0\n");
    put(&root, "local/b/run.sh", "exit 1\n");
    ok(run_in(
        &root,
        "local/a",
        &["--repeat", "9", "--", "sh", "run.sh"],
    ));
    ok(run_in(
        &root,
        "local/b",
        &["--repeat", "3", "--", "sh", "run.sh"],
    ));
    put(&root, "local/b/run.sh", "exit 0\n");
    let out = ok(run_in(&root, "", &["--as", "proof"]));
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");
}

#[test]
fn a_proof_fails_when_the_directory_of_the_failing_run_is_gone() {
    let root = started("debug-proof-gone");
    put(&root, "local/sub/run.sh", "exit 1\n");
    ok(run_in(&root, "local/sub", &["--", "sh", "run.sh"]));
    fs::remove_dir_all(root.join("local/sub")).unwrap();
    let (code, out, err) = run_in(&root, "", &["--as", "proof"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("local/sub"), "{err}");
    assert!(err.contains("no longer exists"), "{err}");
    let brief = ok(debug(&root, &["report", "--brief"]));
    assert!(!brief.contains("b2"), "{brief}");
}

#[test]
fn a_batch_without_a_directory_runs_where_the_proof_is_started() {
    let root = started("debug-proof-old");
    put(&root, "local/sub/run.sh", "exit 1\n");
    ok(run_in(
        &root,
        "local/sub",
        &["--repeat", "3", "--", "sh", "run.sh"],
    ));
    forget_directories(&root);
    put(&root, "run.sh", "exit 0\n");
    let out = ok(run_in(&root, "", &["--as", "proof"]));
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");
}

#[test]
fn a_batch_without_a_directory_is_not_counted_with_one_that_has_it() {
    let root = started("debug-proof-mixed");
    put(&root, "run.sh", "exit 0\n");
    ok(run_in(&root, "", &["--repeat", "9", "--", "sh", "run.sh"]));
    forget_directories(&root);
    put(&root, "run.sh", "exit 1\n");
    ok(run_in(&root, "", &["--repeat", "3", "--", "sh", "run.sh"]));
    put(&root, "run.sh", "exit 0\n");
    let out = ok(run_in(&root, "", &["--as", "proof"]));
    assert!(out.contains("proven: 3 clean runs, 3 needed"), "{out}");
}

#[test]
fn brief_report_shows_batches_without_events() {
    let root = started("debug-report");
    let (code, ..) = debug(&root, &["run", "--manual", "failed", "--", "true"]);
    assert_eq!(code, 1);
    let out = ok(debug(&root, &["run", "--manual", "failed"]));
    assert!(out.contains("b1 fails: 1 failed, 0 passed"), "{out}");
    let script = "printf '{\"v\":1,\"p\":\"p1\",\"h\":\"H1\",\"at\":1,\"msg\":\"row gone\",\"data\":\"7\"}\\n' >>\"$VIBE_DEBUG_EVENTS\"\n";
    ok(sh(&root, &["--as", "contrast"], script));
    // A probe in a program the user ran by hand.
    put(
        &root,
        ".vibe/run/debug/events.ndjson",
        "{\"v\":1,\"p\":\"p2\",\"h\":\"H2\",\"at\":2,\"msg\":\"by hand\",\"data\":{\"n\":1}}\nnot json\n",
    );

    let brief = ok(debug(&root, &["report", "--brief"]));
    assert!(
        brief.contains("b1 fails: 1 failed, 0 passed (manual)"),
        "{brief}"
    );
    assert!(
        brief.contains("b2 contrast: 0 failed, 1 passed: sh local/run.sh"),
        "{brief}"
    );
    for hidden in ["H1", "row gone", "by hand"] {
        assert!(!brief.contains(hidden), "{hidden}: {brief}");
    }
    let full = ok(debug(&root, &["report"]));
    assert!(full.starts_with(&brief), "{full}");
    for shown in [
        "H1: 1 event",
        "r2 p1 row gone 7",
        "H2: 1 event",
        "manual p2 by hand {\"n\":1}",
        "1 line is not an event",
    ] {
        assert!(full.contains(shown), "{shown}: {full}");
    }
}
