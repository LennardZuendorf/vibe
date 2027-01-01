#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Lessons as entries: parsing, the three places, `memory learn` and `memory for`.
mod common;

use std::path::{Path, PathBuf};

use common::{git, project, spec, write};
use vibe_spec::memory::{Home, Level, PlaceKind, home, parse, read_dir};
use vibe_spec::{ContextSelector, Runtime};

const DATE: &str = "2026-01-01T00:00:00Z";

/// A scratch folder with a store and a committed Git repository `code`.
struct Fixture {
    owner: vibe_core::testscratch::Scratch,
    store: PathBuf,
    code: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let owner = project(name);
    let store = owner.join("store");
    let code = owner.join("code");
    repo(&code);
    Fixture { owner, store, code }
}

fn repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, DATE, &["init", "-b", "main"]);
    git(dir, DATE, &["commit", "--allow-empty", "-m", "initial"]);
}

fn runtime(cwd: &Path, store: &Path) -> Runtime {
    Runtime {
        cwd: cwd.to_path_buf(),
        env: [
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("HOME".into(), cwd.as_os_str().to_owned()),
            ("VIBE_STORE".into(), store.as_os_str().to_owned()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
        .into(),
    }
}

/// Registers `code` as a global-first project in the fixture's store.
fn global_first(f: &Fixture) {
    let out = spec(
        &f.code,
        &["project", "init", "--mode", "global-first"],
        &[("VIBE_STORE", f.store.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
}

fn home_of(cwd: &Path, store: &Path) -> Home {
    home(&runtime(cwd, store), &ContextSelector::default()).unwrap()
}

#[test]
fn a_repo_with_a_spec_uses_its_spec_root() {
    let f = fixture("memory-checkout");
    write(&f.code, "docs/spec/product.md", "# P\n");
    let h = home_of(&f.code, &f.store);
    assert_eq!(h.place, PlaceKind::Checkout);
    assert_eq!(h.dir, f.code.join("docs/spec"));
    assert_eq!(h.project_root, f.code);
}

#[test]
fn a_global_first_project_uses_the_store_spec_root() {
    let f = fixture("memory-global");
    global_first(&f);
    let h = home_of(&f.code, &f.store);
    assert_eq!(h.place, PlaceKind::StoreSpec);
    assert!(h.dir.starts_with(&f.store), "{}", h.dir.display());
    assert!(h.dir.is_dir());
    // A branch without spec storage is an error, not a guest.
    git(&f.code, DATE, &["checkout", "-q", "-b", "other"]);
    let err = home(&runtime(&f.code, &f.store), &ContextSelector::default()).unwrap_err();
    assert_eq!(err.code, "branch_not_found", "{err}");
}

#[test]
fn an_unregistered_repo_without_a_spec_root_is_a_guest() {
    let f = fixture("memory-guest");
    let rt = runtime(&f.code, &f.store);
    // What `context::resolve` says about it, and that asking writes nothing.
    let err = vibe_spec::resolve(&rt, &ContextSelector::default()).unwrap_err();
    assert_eq!(err.code, "no_spec_root", "{err}");
    let h = home_of(&f.code, &f.store);
    assert_eq!(h.place, PlaceKind::Guest);
    assert_eq!(h.project_root, f.code);
    assert!(!h.dir.exists() && !f.store.exists(), "home creates nothing");
    assert_eq!(
        common::git_out(&f.code, &["status", "--porcelain", "--ignored"]),
        ""
    );
    assert!(!f.code.join(".vibe").exists());
    // A spec root that is named but missing is a mistake, not a guest.
    write(&f.code, ".vibe/spec.json", "{\"root\":\"nowhere\"}");
    let err = home(&rt, &ContextSelector::default()).unwrap_err();
    assert_eq!(err.code, "no_spec_root", "{err}");
}

#[test]
fn a_guest_repo_uses_the_store_by_remote() {
    let f = fixture("memory-remote");
    let other = f.owner.join("other");
    repo(&other);
    for (dir, url) in [
        (&f.code, "git@github.com:Org/Repo.git"),
        (&other, "https://github.com/Org/Repo"),
    ] {
        git(dir, DATE, &["remote", "add", "origin", url]);
    }
    let dir = f.store.join("memory/github.com%2FOrg%2FRepo");
    assert_eq!(home_of(&f.code, &f.store).dir, dir);
    assert_eq!(home_of(&other, &f.store).dir, dir);
}

#[test]
fn a_worktree_shares_the_guest_folder() {
    let f = fixture("memory-worktree");
    git(&f.code, DATE, &["worktree", "add", "-q", "../tree"]);
    let main = home_of(&f.code, &f.store);
    let tree = home_of(&f.owner.join("tree"), &f.store);
    assert_eq!(main.dir, tree.dir);
    assert_eq!(tree.project_root, f.owner.join("tree"));
}

#[test]
fn outside_git_the_folder_path_is_the_key() {
    let f = fixture("memory-nogit");
    let plain = vibe_core::testscratch::scratch("vibe-spec-test", "memory-plain");
    let h = home_of(&plain, &f.store);
    assert_eq!(h.place, PlaceKind::Guest);
    let key = plain
        .to_str()
        .unwrap()
        .replace('%', "%25")
        .replace('/', "%2F");
    assert_eq!(h.dir, f.store.join("memory").join(key));
}

#[test]
fn entry_fields_are_read() {
    let text = "---\ntype: lessons\n---\n\n### Quote it, always\n**Rule:** Quote.\n**Level:** must\n**Agents:** a, b\n**Colour:** red\n**Applies:** src/**\n";
    let all = parse("lessons/x.md", text.as_bytes());
    assert_eq!(all.len(), 1);
    let e = &all[0];
    assert_eq!(e.id, "quote-it-always");
    assert_eq!(e.rule.as_deref(), Some("Quote."));
    assert_eq!(e.level, Level::Must);
    assert_eq!(e.agents, ["a", "b"]);
    assert_eq!(e.applies, ["src/**"]);
    assert_eq!(e.unknown, ["Colour"]);
    assert!(e.tags.is_empty());
    assert_eq!(e.file, "lessons/x.md");
    assert!(text[e.block.clone()].starts_with("### Quote it"));
}

#[test]
fn commented_and_fenced_headings_are_not_lessons() {
    let text = "# L\n\n<!--\n### No\n-->\n\n```\n### No\n```\n\n### Yes\n**Rule:** A.\n";
    let all = parse("lessons.md", text.as_bytes());
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].title, "Yes");
}

fn memory(f: &Fixture, cwd: &Path, args: &[&str]) -> common::Out {
    let mut argv = vec!["memory"];
    argv.extend_from_slice(args);
    spec(cwd, &argv, &[("VIBE_STORE", f.store.to_str().unwrap())])
}

fn ids(dir: &Path) -> Vec<String> {
    read_dir(dir).into_iter().map(|e| e.id).collect()
}

fn status(f: &Fixture) -> String {
    common::git_out(&f.code, &["status", "--porcelain", "--untracked-files=all"])
}

/// A repository with a committed spec root.
fn spec_fixture(name: &str) -> Fixture {
    let f = fixture(name);
    write(&f.code, "docs/spec/product.md", "# P\n");
    commit(&f);
    f
}

#[test]
fn learn_appends_an_entry_that_for_returns() {
    let f = spec_fixture("memory-learn");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "# Lessons\n\n### Older\n**Rule:** Keep me.\n",
    );
    commit(&f);
    let text = "Quote every path that a script passes to git, because a space splits it in two";
    let out = memory(
        &f,
        &f.code,
        &["learn", text, "--applies", "scripts/**, a.sh"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    let entries = read_dir(&f.code.join("docs/spec"));
    assert_eq!(entries.len(), 2);
    let new = &entries[1];
    assert_eq!(
        new.title,
        "Quote every path that a script passes to git, because a"
    );
    assert_eq!(new.rule.as_deref(), Some(text));
    assert_eq!(new.applies, ["scripts/**", "a.sh"]);
    assert_eq!(new.date.as_ref().map(String::len), Some(10));
    assert!(out.text().contains(&new.id), "{}", out.text());
    assert!(!common::git_out(&f.code, &["diff", "--numstat"]).is_empty());
    let kept = std::fs::read_to_string(f.code.join("docs/spec/lessons.md")).unwrap();
    assert!(
        kept.starts_with("# Lessons\n\n### Older\n**Rule:** Keep me.\n\n### "),
        "{kept}"
    );
}

#[test]
fn a_learned_lesson_changes_only_the_lessons_file() {
    let f = spec_fixture("memory-only");
    let out = memory(&f, &f.code, &["learn", "Run the checks first"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(status(&f), "?? docs/spec/lessons.md");
}

#[test]
fn a_guest_repo_stays_clean() {
    let f = fixture("memory-learn-guest");
    let out = memory(&f, &f.code, &["learn", "Run the checks first"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(status(&f), "");
    assert!(!f.code.join(".vibe").exists());
    let dir = home_of(&f.code, &f.store).dir;
    assert!(dir.starts_with(&f.store));
    assert_eq!(ids(&dir), ["run-the-checks-first"]);
}

#[test]
fn a_new_topic_file_gets_frontmatter() {
    let f = spec_fixture("memory-topic");
    let out = memory(
        &f,
        &f.code,
        &[
            "learn",
            "Quote paths",
            "--topic",
            "shell",
            "--description",
            "Shell work.",
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    let file = f.code.join("docs/spec/lessons/shell.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.starts_with("---\ntype: lessons\ndescription: Shell work.\nupdated: "),
        "{text}"
    );
    std::fs::write(&file, text.replace("updated: 2", "updated: 1")).unwrap();
    let out = memory(&f, &f.code, &["learn", "Use arrays", "--topic", "shell"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\nupdated: 2"), "{text}");
    assert_eq!(text.matches("type: lessons").count(), 1);
    assert_eq!(
        ids(&f.code.join("docs/spec")),
        ["quote-paths", "use-arrays"]
    );
}

#[test]
fn a_bad_topic_is_refused() {
    let f = spec_fixture("memory-bad-topic");
    for topic in ["../x", "a/b", "A", "-a", ""] {
        let out = memory(&f, &f.code, &["learn", "Text", &format!("--topic={topic}")]);
        assert_eq!(out.code, 2, "{topic:?}: {}", out.stderr);
    }
    assert_eq!(status(&f), "");
    for n in 0..8 {
        write(&f.code, &format!("docs/spec/lessons/t{n}.md"), "");
    }
    let out = memory(&f, &f.code, &["learn", "Text", "--topic", "ninth"]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(!f.code.join("docs/spec/lessons/ninth.md").exists());
    let out = memory(&f, &f.code, &["learn", "Text", "--topic", "t7"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

#[test]
fn text_over_300_characters_is_refused() {
    let f = fixture("memory-long");
    for text in [
        "x".repeat(301),
        "  \n ".into(),
        "hides <!-- the rest".into(),
    ] {
        let out = memory(&f, &f.code, &["learn", &text]);
        assert_eq!(out.code, 2, "{}", out.stderr);
    }
    assert!(!f.store.exists());
    let out = memory(&f, &f.code, &["learn", &"é".repeat(300)]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

#[test]
fn a_duplicate_id_is_refused() {
    let f = fixture("memory-dup");
    assert_eq!(memory(&f, &f.code, &["learn", "Same thing"]).code, 0);
    let out = memory(&f, &f.code, &["learn", "Same thing!", "--topic", "other"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(out.stderr.contains("same-thing"), "{}", out.stderr);
    assert_eq!(ids(&home_of(&f.code, &f.store).dir), ["same-thing"]);
}

#[test]
fn inside_a_flow_learn_still_saves() {
    let f = spec_fixture("memory-flow");
    write(
        &f.code,
        ".vibe/run/flow/state.json",
        "{\"flow\":\"feature\",\"phase\":\"impl\",\"feature\":\"x\"}",
    );
    let out = memory(&f, &f.code, &["learn", "Saved anyway"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ids(&f.code.join("docs/spec")), ["saved-anyway"]);
}

#[test]
fn a_global_first_project_saves_to_the_store_spec_root() {
    let f = fixture("memory-learn-global");
    global_first(&f);
    for text in ["Kept in the store", "And a second"] {
        let out = memory(&f, &f.code, &["learn", text]);
        assert_eq!(out.code, 0, "{}", out.stderr);
    }
    let h = home_of(&f.code, &f.store);
    assert_eq!(ids(&h.dir), ["kept-in-the-store", "and-a-second"]);
    assert_eq!(status(&f), "");
}

/// The ids `memory for --json` returns with these arguments.
fn found(f: &Fixture, args: &[&str]) -> Vec<String> {
    let mut argv = vec!["for", "--json"];
    argv.extend_from_slice(args);
    let out = memory(f, &f.code, &argv);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["v"], 1);
    value["lessons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_guest_repo_learns_then_finds() {
    let f = fixture("memory-for-guest");
    let out = memory(&f, &f.code, &["for"]);
    assert_eq!((out.code, out.text().as_str()), (0, ""), "{}", out.stderr);
    assert!(!f.store.exists());
    assert_eq!(memory(&f, &f.code, &["learn", "Run the checks"]).code, 0);
    let out = memory(&f, &f.code, &["for"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.text(),
        "- [hint] Run the checks: Run the checks (run-the-checks, lessons.md)\n"
    );
    let out = memory(&f, &f.code, &["for", "--json"]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        value["lessons"][0],
        serde_json::json!({"id":"run-the-checks","title":"Run the checks",
            "rule":"Run the checks","level":"hint","file":"lessons.md"})
    );
    assert_eq!(status(&f), "");
    assert!(!f.code.join(".vibe").exists());
}

#[test]
fn state_matches_when_or_tags() {
    let f = spec_fixture("memory-state");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### A\n**When:** feature.impl, quick.fix\n### B\n**Tags:** Quick.Fix, x\n### C\n**Tags:** other\n",
    );
    assert_eq!(found(&f, &["--state", "quick.fix"]), ["a", "b"]);
    assert_eq!(found(&f, &["--state", "feature.impl"]), ["a"]);
    assert_eq!(found(&f, &[]), ["a", "b", "c"]);
}

#[test]
fn agent_and_topic_filter() {
    let f = spec_fixture("memory-agent");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Anyone\n### Review only\n**Agents:** reviewer, lead\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/shell.md",
        "### Shell\n**Agents:** worker\n",
    );
    assert_eq!(
        found(&f, &["--agent", "reviewer"]),
        ["anyone", "review-only"]
    );
    assert_eq!(found(&f, &["--agent", "worker"]), ["anyone", "shell"]);
    assert_eq!(found(&f, &["--topic", "shell"]), ["shell"]);
}

#[test]
fn must_comes_first_then_newest_then_id() {
    let f = spec_fixture("memory-order");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Undated\n### Old\n**Date:** 2026-01-01\n### New b\n**Date:** 2026-02-01\n\
         ### New a\n**Date:** 2026-02-01\n### Law\n**Level:** must\n",
    );
    assert_eq!(found(&f, &[]), ["law", "new-a", "new-b", "old", "undated"]);
}

#[test]
fn at_most_five_and_1500_characters() {
    let f = spec_fixture("memory-budget");
    let entries: String = (0..7).map(|n| format!("### L{n}\n**Rule:** r\n")).collect();
    write(&f.code, "docs/spec/lessons.md", &entries);
    assert_eq!(found(&f, &[]).len(), 5);
    let rule = "x".repeat(300);
    let entries: String = (0..5)
        .map(|n| format!("### L{n}\n**Rule:** {rule}\n"))
        .collect();
    write(&f.code, "docs/spec/lessons.md", &entries);
    assert_eq!(found(&f, &[]), ["l0", "l1", "l2", "l3"]);
}

#[test]
fn a_must_is_never_cut() {
    let f = spec_fixture("memory-must");
    let rule = "x".repeat(300);
    let entries: String = (0..6)
        .map(|n| format!("### M{n}\n**Level:** must\n**Rule:** {rule}\n"))
        .chain(["### Hint\n".to_owned()])
        .collect();
    write(&f.code, "docs/spec/lessons.md", &entries);
    assert_eq!(found(&f, &[]), ["m0", "m1", "m2", "m3", "m4", "m5"]);
}

#[test]
fn a_learned_lesson_keeps_validate_strict_green() {
    let f = fixture("memory-strict");
    assert_eq!(spec(&f.code, &["init"], &[]).code, 0);
    let before = spec(&f.code, &["validate", "--strict"], &[]);
    assert_eq!(before.code, 0, "{}", before.text());
    let out = memory(&f, &f.code, &["learn", "One"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let out = memory(&f, &f.code, &["learn", "Two", "--topic", "shell"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let after = spec(&f.code, &["validate", "--strict"], &[]);
    assert_eq!(after.code, 0, "{}", after.text());
}

#[test]
fn the_closest_path_entry_comes_first() {
    let f = spec_fixture("memory-closest");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Always\n**Date:** 2026-03-01\n\
         ### Any depth\n**Applies:** **/*.rs\n\
         ### Folder\n**Applies:** src\n\
         ### Exact\n**Applies:** src/a.rs\n\
         ### Other\n**Applies:** docs\n\
         ### Law\n**Level:** must\n**Applies:** **/*.rs\n",
    );
    assert_eq!(
        found(&f, &["src/a.rs"]),
        ["law", "exact", "folder", "any-depth", "always"]
    );
}

#[test]
fn an_entry_applies_overrides_its_file() {
    let f = spec_fixture("memory-override");
    write(
        &f.code,
        "docs/spec/lessons/shell.md",
        "---\ntype: lessons\ndescription: d\napplies: [scripts/*.sh, install.sh]\n---\n\
         ### Inherits\n### Own\n**Applies:** src\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/bare.md",
        "---\ntype: lessons\ndescription: d\n---\n### Nothing to match\n",
    );
    assert_eq!(found(&f, &["scripts/x.sh"]), ["inherits"]);
    assert_eq!(found(&f, &["src/lib.rs"]), ["own"]);
    assert_eq!(found(&f, &["install.sh", "src"]).len(), 2);
}

#[test]
fn an_absolute_path_is_made_relative() {
    let f = spec_fixture("memory-absolute");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### A\n**Applies:** src/a.rs\n",
    );
    let absolute = f.code.join("src/a.rs");
    assert_eq!(found(&f, &[absolute.to_str().unwrap()]), ["a"]);
    std::fs::create_dir_all(f.code.join("src")).unwrap();
    let out = memory(&f, &f.code.join("src"), &["for", "./a.rs"]);
    assert!(out.text().contains("(a, "), "{}{}", out.text(), out.stderr);
}

#[test]
fn a_path_outside_the_project_exits_2() {
    let f = spec_fixture("memory-outside");
    write(&f.code, "docs/spec/lessons.md", "### Always\n");
    for path in ["/etc/passwd", "../other/a.rs"] {
        let out = memory(&f, &f.code, &["for", path]);
        assert_eq!((out.code, out.text().as_str()), (2, ""), "{}", out.stderr);
    }
}

#[test]
fn a_path_that_does_not_exist_still_matches() {
    let f = fixture("memory-unbuilt");
    let out = memory(&f, &f.code, &["learn", "Soon", "--applies", "new/**"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(found(&f, &["new/deep/file.rs"]), ["soon"]);
    assert!(found(&f, &["old/file.rs"]).is_empty());
}

#[test]
fn task_paths_select_lessons() {
    let lessons = "### One\n**Applies:** src/a.rs\n### Two\n**Applies:** src/b.rs\n\
                   ### Three\n**Applies:** docs/c.md\n### Four\n**Applies:** src/d.rs\n";
    let plan = "# Plan\n\n### Task 1: first\n\n**Files:**\n- Modify: `src/{a,b}.rs`, `docs/c.md:12-20`\n\n\
                **Interfaces:**\n- Consumes: `src/d.rs`\n\n- [ ] step\n\n### Task 2: none\n\n- [ ] step\n";
    let f = spec_fixture("memory-task");
    write(&f.code, "docs/spec/lessons.md", lessons);
    write(&f.code, "docs/superpowers/plans/2026-01-01-thing.md", plan);
    assert_eq!(
        found(&f, &["--task", "thing", "1"]),
        ["one", "three", "two"]
    );
    assert!(found(&f, &["--task", "thing", "2"]).is_empty());
    for (args, code) in [
        (["thing", "9"], 1),
        (["absent", "1"], 1),
        (["../x", "1"], 2),
    ] {
        let out = memory(&f, &f.code, &["for", "--task", args[0], args[1]]);
        assert_eq!(out.code, code, "{args:?}: {}", out.stderr);
    }
    // A repository without a spec has its plans in the checkout.
    let guest = fixture("memory-task-guest");
    write(
        &guest.code,
        "docs/superpowers/plans/2026-01-01-thing.md",
        plan,
    );
    let out = memory(
        &guest,
        &guest.code,
        &["learn", "Mind a", "--applies", "src/a.rs"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(found(&guest, &["--task", "thing", "1"]), ["mind-a"]);
}

/// Every file under `dir` with its bytes.
fn snapshot(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    out
}

/// The findings of `memory tidy --json` as `kind file ids`.
fn findings(f: &Fixture, cwd: &Path) -> Vec<String> {
    let out = memory(f, cwd, &["tidy", "--json"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["v"], 1);
    value["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            assert!(x["detail"].as_str().is_some_and(|d| !d.is_empty()), "{x}");
            let ids: Vec<&str> = x["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap())
                .collect();
            format!(
                "{} {} {}",
                x["kind"].as_str().unwrap(),
                x["file"].as_str().unwrap(),
                ids.join(",")
            )
        })
        .collect()
}

#[test]
fn tidy_reports_each_kind_and_changes_nothing() {
    let f = spec_fixture("memory-tidy");
    write(&f.code, "src/a.rs", "");
    write(
        &f.code,
        "docs/spec/lessons.md",
        &format!(
            "### Twice\n**Applies:** src/**, gone/**\n\
             ### Said one way\n**Rule:** Run  the Checks\n\
             ### Too long\n**Rule:** {}\n",
            "x".repeat(301)
        ),
    );
    write(
        &f.code,
        "docs/spec/lessons/one.md",
        "---\ntype: lessons\ndescription: d\n---\n### Lonely\n**Rule:** run the checks\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/two.md",
        "---\ntype: lessons\ndescription: d\napplies: [src, old.rs]\n---\n### Twice\n### Fine\n",
    );
    git(&f.code, DATE, &["add", "-A"]);
    let before = snapshot(&f.code.join("docs"));
    assert_eq!(
        findings(&f, &f.code),
        [
            "duplicate lessons.md twice,twice",
            "duplicate lessons.md said-one-way,lonely",
            "dead_glob lessons.md twice",
            "long_rule lessons.md too-long",
            "no_match lessons/one.md lonely",
            "small_topic lessons/one.md lonely",
            "dead_glob lessons/two.md ",
        ]
    );
    let text = memory(&f, &f.code, &["tidy"]);
    assert_eq!(text.code, 0, "{}", text.stderr);
    assert!(text.text().contains("gone/**"), "{}", text.text());
    assert_eq!(snapshot(&f.code.join("docs")), before);
    // Outside Git there is no file list, so no dead glob.
    let plain = vibe_core::testscratch::scratch("vibe-spec-test", "memory-tidy-plain");
    let out = memory(&f, &plain, &["learn", "Soon", "--applies", "new/**"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(findings(&f, &plain).is_empty());
}

fn read(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

fn commit(f: &Fixture) {
    git(&f.code, DATE, &["add", "-A"]);
    git(&f.code, DATE, &["commit", "-qm", "lessons"]);
}

fn run_ok(f: &Fixture, args: &[&str]) {
    let out = memory(f, &f.code, args);
    assert_eq!(out.code, 0, "{args:?}: {}", out.stderr);
}

/// The command is refused with `code` and every file keeps its bytes.
fn refused(f: &Fixture, dir: &Path, args: &[&str], code: i32) {
    let before = snapshot(dir);
    let out = memory(f, &f.code, args);
    assert_eq!(out.code, code, "{args:?}: {}", out.stderr);
    assert_eq!(snapshot(dir), before, "{args:?}");
}

#[test]
fn retire_removes_one_block_only() {
    let f = spec_fixture("memory-retire");
    let head = "# L\r\n\r\n### First\r\n**Rule:** a\r\n\r\n";
    let middle = "### Second\r\n**Rule:** b\r\n\r\n";
    let tail = "### Third\r\n**Rule:** c";
    let file = f.code.join("docs/spec/lessons.md");
    write(
        &f.code,
        "docs/spec/lessons.md",
        &format!("{head}{middle}{tail}"),
    );
    commit(&f);
    run_ok(&f, &["retire", "second"]);
    assert_eq!(read(&file), format!("{head}{tail}"));
    commit(&f);
    run_ok(&f, &["retire", "third"]);
    assert_eq!(read(&file), head);
    assert!(!f.code.join("docs/spec/lessons.md.bak").exists());
}

#[test]
fn move_keeps_the_entry_bytes() {
    let f = spec_fixture("memory-move");
    let entry = "### Moved\r\n**Rule:** b\r\n**Colour:** red\r\n\r\nProse stays.";
    write(
        &f.code,
        "docs/spec/lessons.md",
        &format!("# L\r\n\r\n### Stays\r\n**Rule:** a\r\n\r\n{entry}"),
    );
    commit(&f);
    run_ok(
        &f,
        &["move", "moved", "shell", "--description", "Shell work."],
    );
    let dir = f.code.join("docs/spec");
    let topic = read(&dir.join("lessons/shell.md"));
    assert!(
        topic.starts_with("---\r\ntype: lessons\r\ndescription: Shell work.\r\nupdated: "),
        "{topic}"
    );
    assert!(topic.ends_with(&format!("{entry}\r\n")), "{topic:?}");
    assert_eq!(
        read(&dir.join("lessons.md")),
        "# L\r\n\r\n### Stays\r\n**Rule:** a\r\n\r\n"
    );
    commit(&f);
    // Back into `lessons.md`, after what is there.
    run_ok(&f, &["move", "moved", "lessons"]);
    assert_eq!(
        read(&dir.join("lessons.md")),
        format!("# L\r\n\r\n### Stays\r\n**Rule:** a\r\n\r\n{entry}\r\n")
    );
    assert_eq!(ids(&dir), ["stays", "moved"]);
}

#[test]
fn a_move_that_would_lose_the_entry_is_refused() {
    let f = spec_fixture("memory-move-refused");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### A\n**Rule:** a\n### B\n",
    );
    let front = "---\ntype: lessons\ndescription: d\n---\n";
    write(
        &f.code,
        "docs/spec/lessons/open.md",
        &format!("{front}### In\n<!--\n"),
    );
    write(
        &f.code,
        "docs/spec/lessons/fence.md",
        &format!("{front}```\n"),
    );
    commit(&f);
    let dir = f.code.join("docs/spec");
    // An open comment or fence in the target would hide the moved lesson.
    refused(&f, &dir, &["move", "a", "open"], 2);
    refused(&f, &dir, &["move", "a", "fence"], 2);
    refused(&f, &dir, &["move", "a", "lessons"], 2);
    refused(&f, &dir, &["move", "a", "../x"], 2);
    refused(&f, &dir, &["move", "absent", "shell"], 1);
    for n in 0..6 {
        write(&f.code, &format!("docs/spec/lessons/t{n}.md"), front);
    }
    commit(&f);
    refused(&f, &dir, &["move", "a", "ninth"], 2);
}

#[test]
fn merge_unions_tags_and_applies() {
    let f = spec_fixture("memory-merge");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Keep\n**Rule:** kept\n**Applies:** a.rs\n**Tags:** x\n\n\
         ### Gone\n**Rule:** dropped\n**Applies:** b.rs, a.rs\n**Tags:** y, x\n\n\
         ### Bare\n**Rule:** bare\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/shell.md",
        "---\ntype: lessons\ndescription: d\napplies: [s.sh]\nupdated: 2000-01-01\n---\n\
         ### Topic\n**Rule:** t\n",
    );
    commit(&f);
    let dir = f.code.join("docs/spec");
    refused(&f, &dir, &["merge", "gone", "gone"], 2);
    refused(&f, &dir, &["merge", "gone", "absent"], 1);
    run_ok(&f, &["merge", "gone", "keep"]);
    assert_eq!(
        read(&dir.join("lessons.md")),
        "### Keep\n**Rule:** kept\n**Applies:** a.rs, b.rs\n**Tags:** x, y\n\n\
         ### Bare\n**Rule:** bare\n"
    );
    commit(&f);
    // Into a topic entry: its file's paths stay, and a line is added.
    run_ok(&f, &["merge", "keep", "topic"]);
    let topic = read(&dir.join("lessons/shell.md"));
    assert!(
        topic.ends_with("### Topic\n**Rule:** t\n**Applies:** s.sh, a.rs, b.rs\n**Tags:** x, y\n"),
        "{topic}"
    );
    assert!(!topic.contains("2000-01-01"), "{topic}");
    assert_eq!(ids(&dir), ["bare", "topic"]);
    commit(&f);
    // A lesson that applies everywhere is not narrowed.
    run_ok(&f, &["merge", "topic", "bare"]);
    assert_eq!(
        read(&dir.join("lessons.md")),
        "### Bare\n**Rule:** bare\n**Tags:** x, y\n"
    );
}

#[test]
fn a_dirty_tree_is_refused() {
    let f = spec_fixture("memory-dirty");
    write(&f.code, "docs/spec/lessons.md", "### A\n### B\n");
    commit(&f);
    let dir = f.code.join("docs/spec");
    write(&f.code, "other.txt", "x");
    for args in [
        &["retire", "a"][..],
        &["merge", "a", "b"],
        &["move", "a", "shell"],
    ] {
        refused(&f, &dir, args, 1);
    }
    // A file Git does not keep cannot be brought back.
    std::fs::remove_file(f.code.join("other.txt")).unwrap();
    git(
        &f.code,
        DATE,
        &["rm", "-q", "--cached", "docs/spec/lessons.md"],
    );
    write(&f.code, ".gitignore", "docs/spec/lessons.md\n");
    commit(&f);
    assert_eq!(status(&f), "");
    refused(&f, &dir, &["retire", "a"], 1);
}

#[test]
fn an_ambiguous_id_is_refused() {
    let f = spec_fixture("memory-ambiguous");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Twice\n**Rule:** one\n### Other\n",
    );
    write(&f.code, "docs/spec/lessons/shell.md", "### Twice\n");
    commit(&f);
    let dir = f.code.join("docs/spec");
    for args in [
        &["retire", "twice"][..],
        &["merge", "twice", "other"],
        &["merge", "other", "twice"],
        &["move", "twice", "new"],
    ] {
        refused(&f, &dir, args, 1);
    }
}

#[test]
fn the_store_keeps_a_bak_file() {
    let f = fixture("memory-bak");
    run_ok(&f, &["learn", "One"]);
    run_ok(&f, &["learn", "Two"]);
    let dir = home_of(&f.code, &f.store).dir;
    let before = read(&dir.join("lessons.md"));
    run_ok(&f, &["move", "one", "shell"]);
    assert_eq!(read(&dir.join("lessons.md.bak")), before);
    assert_eq!(ids(&dir), ["two", "one"]);
    let topic = read(&dir.join("lessons/shell.md"));
    run_ok(&f, &["retire", "one"]);
    assert_eq!(read(&dir.join("lessons/shell.md.bak")), topic);
    assert_eq!(ids(&dir), ["two"]);
    assert_eq!(status(&f), "");
}

#[test]
fn a_failed_write_loses_no_entry() {
    let f = fixture("memory-fail");
    run_ok(&f, &["learn", "One"]);
    run_ok(&f, &["learn", "Two"]);
    let dir = home_of(&f.code, &f.store).dir;
    let source = read(&dir.join("lessons.md"));
    // No place for the backup: nothing changes.
    std::fs::create_dir(dir.join("lessons.md.bak")).unwrap();
    let out = memory(&f, &f.code, &["move", "one", "shell"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert_eq!(read(&dir.join("lessons.md")), source);
    assert!(!dir.join("lessons/shell.md").exists());
    std::fs::remove_dir(dir.join("lessons.md.bak")).unwrap();
    // The second file cannot be written: the entry is in both, not in none.
    std::fs::create_dir(dir.join(format!(".lesson.{}.tmp", std::process::id()))).unwrap();
    std::fs::create_dir_all(dir.join("lessons")).unwrap();
    let h = home_of(&f.code, &f.store);
    let err = vibe_spec::memory::relocate(&h, "one", "shell", None).unwrap_err();
    assert_eq!(err.code, "io_error", "{err}");
    assert_eq!(read(&dir.join("lessons.md")), source);
    assert_eq!(ids(&dir), ["one", "two", "one"]);
}

#[test]
fn a_global_first_project_stays_usable_after_cleanup() {
    let f = fixture("memory-clean-global");
    global_first(&f);
    for text in ["One", "Two", "Three"] {
        run_ok(&f, &["learn", text]);
    }
    let dir = home_of(&f.code, &f.store).dir;
    let before = read(&dir.join("lessons.md"));
    run_ok(&f, &["move", "one", "shell"]);
    assert_eq!(read(&dir.join("lessons.md.bak")), before);
    run_ok(&f, &["merge", "two", "three"]);
    run_ok(&f, &["retire", "three"]);
    run_ok(&f, &["learn", "Four"]);
    assert_eq!(ids(&dir), ["four", "one"]);
    let out = memory(&f, &f.code, &["for"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let out = spec(
        &f.code,
        &["validate"],
        &[("VIBE_STORE", f.store.to_str().unwrap())],
    );
    assert!(!out.text().contains(".bak"), "{}", out.text());
}

#[test]
fn learn_refuses_a_file_that_would_hide_the_lesson() {
    let f = spec_fixture("memory-learn-hidden");
    let dir = f.code.join("docs/spec");
    for open in ["```\n", "<!-- draft\n"] {
        write(
            &f.code,
            "docs/spec/lessons.md",
            &format!("### Old\n**Rule:** a\n\n{open}"),
        );
        refused(&f, &dir, &["learn", "New rule"], 2);
        let out = memory(&f, &f.code, &["learn", "New rule"]);
        assert!(out.stderr.contains("lessons.md"), "{}", out.stderr);
    }
}

#[test]
fn parallel_learns_in_a_guest_repo_keep_every_lesson() {
    let f = fixture("memory-parallel");
    let h = home_of(&f.code, &f.store);
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for n in 0..8 {
            let (h, start) = (&h, &start);
            scope.spawn(move || {
                start.wait();
                for m in 0..3 {
                    let note = vibe_spec::memory::Note {
                        text: format!("Rule {n} {m}"),
                        ..Default::default()
                    };
                    vibe_spec::memory::learn(h, &note).unwrap();
                }
            });
        }
    });
    assert_eq!(ids(&h.dir).len(), 24);
    let left: Vec<_> = std::fs::read_dir(&h.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["lessons.md"]);
}

#[test]
fn a_held_guest_lock_stops_learn_and_cleanup() {
    let f = fixture("memory-locked");
    run_ok(&f, &["learn", "One"]);
    let dir = home_of(&f.code, &f.store).dir;
    write(&dir, "memory.lock", "another holder");
    refused(&f, &dir, &["learn", "Two"], 1);
    refused(&f, &dir, &["retire", "one"], 1);
    let out = memory(&f, &f.code, &["learn", "Two"]);
    assert!(out.stderr.contains("memory.lock"), "{}", out.stderr);
}

#[test]
fn a_topic_lesson_no_path_finds_is_saved_with_a_warning() {
    let f = spec_fixture("memory-learn-warning");
    let warns = |args: &[&str]| {
        let out = memory(&f, &f.code, args);
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(out.text().starts_with("saved "), "{}", out.text());
        out.stderr.contains("--applies")
    };
    assert!(warns(&["learn", "One", "--topic", "shell"]));
    assert!(!warns(&[
        "learn",
        "Two",
        "--topic",
        "shell",
        "--applies",
        "a.sh"
    ]));
    assert!(!warns(&["learn", "Three"]));
    write(
        &f.code,
        "docs/spec/lessons/git.md",
        "---\ntype: lessons\ndescription: d\napplies: [g.sh]\n---\n",
    );
    assert!(!warns(&["learn", "Four", "--topic", "git"]));
    assert_eq!(ids(&f.code.join("docs/spec")).len(), 4);
}

#[test]
fn merge_into_a_topic_lesson_without_paths_adds_them() {
    let f = spec_fixture("memory-merge-bare-topic");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Gone\n**Rule:** g\n**Applies:** a.rs\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/shell.md",
        "---\ntype: lessons\ndescription: d\n---\n### Kept\n**Rule:** k\n",
    );
    commit(&f);
    run_ok(&f, &["merge", "gone", "kept"]);
    assert_eq!(found(&f, &["a.rs"]), ["kept"]);
}

#[test]
fn merge_does_not_narrow_a_lesson_that_applies_everywhere() {
    let f = spec_fixture("memory-merge-everywhere");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Everywhere\n**Rule:** e\n\n### Narrow\n**Rule:** n\n**Applies:** a.rs\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/shell.md",
        "---\ntype: lessons\ndescription: d\n---\n### Bare\n**Rule:** b\n",
    );
    commit(&f);
    let dir = f.code.join("docs/spec");
    refused(&f, &dir, &["merge", "everywhere", "narrow"], 2);
    refused(&f, &dir, &["merge", "everywhere", "bare"], 2);
    run_ok(&f, &["merge", "narrow", "everywhere"]);
    assert_eq!(found(&f, &["other.rs"]), ["everywhere"]);
}

#[test]
fn move_keeps_the_paths_a_lesson_had_from_its_topic() {
    let f = spec_fixture("memory-move-scope");
    write(
        &f.code,
        "docs/spec/lessons/git.md",
        "---\ntype: lessons\ndescription: d\napplies: [g.sh, h.sh]\n---\n\
         ### One\n**Rule:** a\n### Two\n**Rule:** b\n### Three\n**Rule:** c\n",
    );
    write(
        &f.code,
        "docs/spec/lessons/same.md",
        "---\ntype: lessons\ndescription: d\napplies: [g.sh, h.sh]\n---\n",
    );
    commit(&f);
    for (id, topic) in [("one", "new"), ("two", "lessons"), ("three", "same")] {
        let out = memory(&f, &f.code, &["move", id, topic]);
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        commit(&f);
    }
    assert_eq!(found(&f, &["g.sh"]).len(), 3);
    assert!(found(&f, &["other.rs"]).is_empty());
    // The target has the same paths already, so the entry keeps its bytes.
    let same = read(&f.code.join("docs/spec/lessons/same.md"));
    assert!(!same.contains("**Applies:**"), "{same}");
}

#[test]
fn a_move_that_leaves_no_path_warns() {
    let f = spec_fixture("memory-move-warning");
    write(&f.code, "docs/spec/lessons.md", "### One\n**Rule:** a\n");
    commit(&f);
    let out = memory(&f, &f.code, &["move", "one", "shell"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.contains("no path finds"), "{}", out.stderr);
}

#[test]
fn the_topic_lessons_is_lessons_md() {
    let f = spec_fixture("memory-topic-lessons");
    let out = memory(
        &f,
        &f.code,
        &[
            "learn",
            "Quote paths",
            "--topic",
            "lessons",
            "--applies",
            "a.sh",
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!f.code.join("docs/spec/lessons").exists());
    let text = std::fs::read_to_string(f.code.join("docs/spec/lessons.md")).unwrap();
    assert!(text.starts_with("# Lessons\n\n### Quote paths\n"), "{text}");
    assert!(!text.contains("**Tags:**"), "{text}");
    let out = memory(&f, &f.code, &["for", "a.sh", "--topic", "lessons"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().contains("quote-paths"), "{}", out.text());
}

#[test]
fn learn_stores_applies_relative_to_the_project_root() {
    let f = spec_fixture("memory-applies-relative");
    write(&f.code, "src/a.rs", "");
    let sub = f.code.join("src");
    let absolute = f.code.join("docs/b.md");
    for (cwd, title, applies) in [
        (&f.code, "Absolute", absolute.to_str().unwrap()),
        (&sub, "From below", "a.rs"),
        (&sub, "Parent", "../top.sh"),
        (&sub, "Any depth", "**/*.toml"),
    ] {
        let out = memory(&f, cwd, &["learn", title, "--applies", applies]);
        assert_eq!(out.code, 0, "{title}: {}", out.stderr);
    }
    let applies: Vec<Vec<String>> = read_dir(&f.code.join("docs/spec"))
        .into_iter()
        .map(|e| e.applies)
        .collect();
    assert_eq!(
        applies,
        [["docs/b.md"], ["src/a.rs"], ["top.sh"], ["**/*.toml"]]
    );
    let out = memory(&f, &sub, &["for", "a.rs"]);
    assert!(out.text().contains("from-below"), "{}", out.text());
    let out = memory(&f, &f.code, &["for", "docs/b.md"]);
    assert!(out.text().contains("absolute"), "{}", out.text());
}

#[test]
fn learn_refuses_applies_outside_the_project() {
    let f = spec_fixture("memory-applies-outside");
    for applies in ["../x.rs", "/etc/passwd"] {
        let out = memory(&f, &f.code, &["learn", "Text", "--applies", applies]);
        assert_ne!(out.code, 0, "{applies}");
        assert!(out.stderr.contains("outside the project"), "{}", out.stderr);
    }
    assert!(!f.code.join("docs/spec/lessons.md").exists());
}

/// A CRLF topic file with an old date and one lesson for each title.
fn crlf_topic(f: &Fixture, topic: &str, titles: &[&str]) -> PathBuf {
    let mut text = "---\ntype: lessons\ndescription: d\nupdated: 2000-01-01\n---\n".to_owned();
    for title in titles {
        text.push_str(&format!("\n### {title}\n**Rule:** {title} rule\n"));
    }
    let name = format!("docs/spec/lessons/{topic}.md");
    write(&f.code, &name, &text.replace('\n', "\r\n"));
    f.code.join(name)
}

/// Every line ends in CRLF and the old date is gone.
fn assert_crlf_and_dated(path: &Path) {
    let text = read(path);
    let bare = text.replace("\r\n", "");
    assert!(!bare.contains(['\r', '\n']), "{text:?}");
    assert!(text.contains("\r\nupdated: 2"), "{text:?}");
    assert!(!text.contains("2000-01-01"), "{text:?}");
}

#[test]
fn learn_keeps_a_crlf_topic_file_crlf_and_dates_it() {
    let f = spec_fixture("memory-crlf-learn");
    let file = crlf_topic(&f, "shell", &["One"]);
    run_ok(
        &f,
        &["learn", "Two", "--topic", "shell", "--applies", "a.sh"],
    );
    assert_crlf_and_dated(&file);
    assert_eq!(ids(&f.code.join("docs/spec")), ["one", "two"]);
}

#[test]
fn learn_keeps_a_crlf_lessons_md_crlf() {
    let f = spec_fixture("memory-crlf-learn-root");
    let old = "# L\r\n\r\n### One\r\n**Rule:** a\r\n";
    write(&f.code, "docs/spec/lessons.md", old);
    run_ok(&f, &["learn", "Two"]);
    let text = read(&f.code.join("docs/spec/lessons.md"));
    assert!(
        text.starts_with(&format!("{old}\r\n### Two\r\n")),
        "{text:?}"
    );
    assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
}

#[test]
fn move_keeps_both_crlf_topic_files_crlf_and_dates_them() {
    let f = spec_fixture("memory-crlf-move");
    let from = crlf_topic(&f, "from", &["One", "Two"]);
    let to = crlf_topic(&f, "to", &["Three"]);
    commit(&f);
    run_ok(&f, &["move", "one", "to"]);
    assert_crlf_and_dated(&from);
    assert_crlf_and_dated(&to);
}

#[test]
fn move_into_a_crlf_file_converts_an_lf_entry() {
    let f = spec_fixture("memory-crlf-move-lf");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Moved\n**Rule:** a\n**Colour:** red\n",
    );
    let to = crlf_topic(&f, "to", &["Three"]);
    commit(&f);
    run_ok(&f, &["move", "moved", "to"]);
    assert_crlf_and_dated(&to);
}

#[test]
fn move_of_a_crlf_entry_makes_a_crlf_topic_file() {
    let f = spec_fixture("memory-crlf-move-new");
    write(
        &f.code,
        "docs/spec/lessons.md",
        "### Moved\r\n**Rule:** a\r\n",
    );
    commit(&f);
    run_ok(&f, &["move", "moved", "shell"]);
    let text = read(&f.code.join("docs/spec/lessons/shell.md"));
    assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
}

#[test]
fn merge_keeps_both_crlf_topic_files_crlf_and_dates_them() {
    let f = spec_fixture("memory-crlf-merge");
    let gone = crlf_topic(&f, "gone", &["One", "Two"]);
    let kept = crlf_topic(&f, "kept", &["Three"]);
    commit(&f);
    run_ok(&f, &["merge", "one", "three"]);
    assert_crlf_and_dated(&gone);
    assert_crlf_and_dated(&kept);
}

#[test]
fn retire_keeps_a_crlf_topic_file_crlf_and_dates_it() {
    let f = spec_fixture("memory-crlf-retire");
    let file = crlf_topic(&f, "shell", &["One", "Two"]);
    commit(&f);
    run_ok(&f, &["retire", "one"]);
    assert_crlf_and_dated(&file);
}

#[test]
fn a_spec_root_in_a_subfolder_sets_the_base_of_every_path() {
    let f = fixture("memory-subroot");
    let sub = f.code.join("sub");
    write(&f.code, "sub/docs/spec/product.md", "# P\n");
    write(&f.code, "sub/src/a.rs", "");
    write(
        &f.code,
        "sub/docs/superpowers/plans/2026-01-01-thing.md",
        "# Plan\n\n### Task 1: first\n\n**Files:**\n- Modify: `src/a.rs`\n",
    );
    commit(&f);
    assert_eq!(home_of(&sub, &f.store).project_root, sub);

    let out = memory(&f, &sub, &["learn", "Mind a", "--applies", "src/a.rs"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let lessons = read(&sub.join("docs/spec/lessons.md"));
    assert!(lessons.contains("**Applies:** src/a.rs\n"), "{lessons}");
    for args in [&["for", "src/a.rs"][..], &["for", "--task", "thing", "1"]] {
        let out = memory(&f, &sub, args);
        assert!(out.text().contains("(mind-a, "), "{args:?}: {}", out.text());
    }
    assert!(findings(&f, &sub).is_empty(), "{:?}", findings(&f, &sub));

    // A change anywhere in the checkout still blocks a cleanup.
    commit(&f);
    write(&f.code, "outside.txt", "x");
    let out = memory(&f, &sub, &["retire", "mind-a"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    std::fs::remove_file(f.code.join("outside.txt")).unwrap();
    let out = memory(&f, &sub, &["retire", "mind-a"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}
