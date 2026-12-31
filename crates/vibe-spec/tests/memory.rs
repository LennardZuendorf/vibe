#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Lessons as entries: parsing, the three places, `memory learn` and `memory for`.
mod common;

use std::path::{Path, PathBuf};

use common::{git, project, spec, write};
use vibe_spec::memory::{Home, Level, PlaceKind, home, parse};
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
    let out = spec(
        &f.code,
        &["project", "init", "--mode", "global-first"],
        &[("VIBE_STORE", f.store.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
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
