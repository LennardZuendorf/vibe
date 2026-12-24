#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Review stage S-1 reads a feature's requirements through the real spec CLI: the built
//! `vibe` under the name `vibe-spec`. `vibe-flow` cannot link `vibe-spec`, so this is the
//! only place the two halves of that protocol meet (#263).
mod common;

use common::{Home, copy_exec};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use vibe_flow::review::brief::cited_rules;
use vibe_flow::review::stage::{Requirements, resolve_requirements};

fn git(root: &Path, args: &[&str]) {
    let out = common::output(
        Command::new("git")
            .args(["-c", "commit.gpgsign=false", "-c", "user.name=t"])
            .args(["-c", "user.email=t@example.com", "-C"])
            .arg(root)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE"),
    )
    .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A repo whose spec root is `spec_root`, holding a fallback feature (`login`) and a
/// superpowers one (`pay`), plus `bin/vibe-spec` as the real binary.
struct Fx {
    home: Home,
    repo: PathBuf,
}

impl Fx {
    fn new(tag: &str, spec_root: &str) -> Fx {
        let home = Home::new(tag);
        let repo = home.path("repo");
        fs::create_dir_all(&repo).unwrap();
        copy_exec(
            Path::new(env!("CARGO_BIN_EXE_vibe")),
            &home.path("bin/vibe-spec"),
        );
        git(&repo, &["init", "-q", "-b", "main"]);
        for (rel, text) in [
            ("product.md", "# Product\n"),
            ("tech.md", "# Tech\n"),
            ("features/login/product.md", "LOCK OUT AFTER FIVE TRIES\n"),
            ("features/login/tech.md", "COUNT TRIES PER ACCOUNT\n"),
        ] {
            put(&repo, &format!("{spec_root}/{rel}"), text);
        }
        put(
            &repo,
            "docs/superpowers/specs/2026-01-02-pay-design.md",
            &format!("CHARGE EXACTLY ONCE\n\n## Context\n\n[tech](../../../{spec_root}/tech.md)\n"),
        );
        put(
            &repo,
            "docs/superpowers/plans/2026-01-02-pay.md",
            "- [ ] ADD AN IDEMPOTENCY KEY\n",
        );
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "specs"]);
        let repo = fs::canonicalize(repo).unwrap();
        Fx { home, repo }
    }

    fn vars(&self) -> Vec<(String, String)> {
        let path = format!("{}:/usr/bin:/bin", self.home.path("bin").display());
        vec![
            ("PATH".into(), path),
            ("HOME".into(), self.home.dir.display().to_string()),
        ]
    }

    fn requirements(&self, feature: &str) -> Requirements {
        resolve_requirements(&self.repo, Some(feature), &self.vars())
    }

    fn text(&self, feature: &str) -> String {
        match self.requirements(feature) {
            Requirements::Found(found) => found.text,
            other => panic!("{feature}: {other:?}"),
        }
    }
}

#[test]
fn both_layers_are_read_from_either_spec_root() {
    // Split so the literal sweep does not read the legacy root as a stale path.
    let legacy = concat!(".", "spec");
    for (tag, root) in [("s1-docs", "docs/spec"), ("s1-dot", legacy)] {
        let fx = Fx::new(tag, root);
        let login = fx.text("login");
        assert!(login.contains("LOCK OUT AFTER FIVE TRIES"), "{login}");
        assert!(login.contains("COUNT TRIES PER ACCOUNT"), "{login}");
        let pay = fx.text("pay");
        assert!(pay.contains("CHARGE EXACTLY ONCE"), "{pay}");
        assert!(pay.contains("ADD AN IDEMPOTENCY KEY"), "{pay}");
        match fx.requirements("nope") {
            Requirements::Missing(why) => assert!(why.contains("feature_not_found"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}

/// The paths `vibe-spec` answers with are logical; the rules a design cites
/// resolve only if they map back onto the repository.
#[test]
fn review_providers_5_cited_rules_resolve_from_the_real_layout() {
    let legacy = concat!(".", "spec");
    for (tag, root) in [("s1-cite-docs", "docs/spec"), ("s1-cite-dot", legacy)] {
        let fx = Fx::new(tag, root);
        let Requirements::Found(found) = fx.requirements("pay") else {
            panic!("pay did not resolve");
        };
        assert_eq!(found.spec_root.as_deref(), Some(root));
        let rules = cited_rules(
            &fx.repo,
            "HEAD",
            &found.feature,
            found.spec_root.as_deref(),
            &found.docs,
        );
        assert!(rules.contains("<<<DATA-1 rule "), "{rules}");
        assert!(rules.contains("\n# Tech\n"), "{rules}");
        assert!(!rules.contains("branch point's spec root"), "{rules}");
    }
}

#[test]
fn a_document_that_leads_outside_the_repo_is_not_read() {
    let fx = Fx::new("s1-link", "docs/spec");
    put(&fx.home.dir, "outside.md", "SECRET OUTSIDE TEXT\n");
    let doc = fx.repo.join("docs/spec/features/login/product.md");
    fs::remove_file(&doc).unwrap();
    std::os::unix::fs::symlink(fx.home.path("outside.md"), doc).unwrap();
    match fx.requirements("login") {
        Requirements::Missing(why) => assert!(why.contains("symlink"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// The whole command: the S-1 reviewer (the fake host) is handed the requirement text.
#[test]
fn review_of_a_named_feature_gives_the_reviewer_the_requirement() {
    let fx = Fx::new("s1-e2e", "docs/spec");
    git(&fx.repo, &["checkout", "-q", "-b", "feature"]);
    put(&fx.repo, "src/lib.rs", "pub fn one() {}\n");
    git(&fx.repo, &["add", "-A"]);
    git(&fx.repo, &["commit", "-q", "-m", "change"]);
    let host = fx.home.path("host");
    fs::create_dir_all(&host).unwrap();
    copy_exec(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../vibe-flow/tests/support/fakehost"),
        &fx.home.path("bin/claude"),
    );
    let out = common::output(
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["flow", "review", "--host", "claude", "--base", "main"])
            .args(["--feature", "login", "--json"])
            .current_dir(&fx.repo)
            .env_clear()
            .envs(fx.vars())
            .env("VIBE_STATE", fx.home.path("state"))
            .env("VIBE_STORE", fx.home.path("store"))
            .env("VIBE_FAKEHOST_MODE", "script")
            .env("VIBE_FAKEHOST_DIR", &host),
    )
    .unwrap();
    let report = String::from_utf8_lossy(&out.stdout);
    let prompt = fs::read_to_string(host.join("prompt.s1.1")).unwrap_or_else(|e| {
        panic!(
            "S-1 never ran ({e}): {report}{}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert!(prompt.contains("LOCK OUT AFTER FIVE TRIES"), "{prompt}");
    assert_eq!(out.status.code(), Some(0), "{report}");
}
