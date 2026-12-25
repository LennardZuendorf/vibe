#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe flow compound` against the real `vibe-spec`: what it previews, deletes and refuses.
mod common;

use common::{Home, Out};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DESIGN: &str = "docs/superpowers/specs/2026-01-01-demo-design.md";
const PLAN: &str = "docs/superpowers/plans/2026-01-01-demo.md";
const LESSON: &str = "### Read before writing\n**Rule:** Read the file first.\n**Tags:** flow\n**Date:** 2026-01-01\n";

struct Fx {
    home: Home,
    bin: PathBuf,
    root: PathBuf,
}

impl Fx {
    /// A valid spec root on `main`, and on a work branch a committed design and plan.
    fn new(name: &str) -> Fx {
        let home = Home::new(name);
        let bin = home.path("multicall/vibe-spec");
        common::copy_exec(Path::new(env!("CARGO_BIN_EXE_vibe")), &bin);
        let root = home.path("project");
        fs::create_dir_all(&root).expect("project");
        let fx = Fx { home, bin, root };
        fx.git(&["init", "-q", "-b", "main"]);
        fx.put("AGENTS.md", "# Project\n");
        let init = fx.run(&fx.bin, &["init"]);
        assert_eq!(init.code, 0, "{}{}", init.text(), init.stderr);
        fx.commit();
        fx.git(&["checkout", "-q", "-b", "work"]);
        fx.put(DESIGN, "# Demo design\n\n## Shape changes\n\nnone\n");
        fx.put(
            PLAN,
            "# Demo plan\n\n**Spec:** `docs/superpowers/specs/2026-01-01-demo-design.md`\n\n### Task 1: One\n\n- [x] done\n",
        );
        fx.commit();
        fx.put(
            ".vibe/run/flow/state.json",
            "{\"flow\":\"feature\",\"phase\":\"compound\",\"feature\":\"demo\",\"updated\":null}",
        );
        fx
    }

    fn put(&self, path: &str, body: &str) {
        let full = self.root.join(path);
        fs::create_dir_all(full.parent().expect("parent")).expect("dir");
        fs::write(full, body).expect("write");
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_default()
    }

    fn git(&self, args: &[&str]) {
        let mut cmd = Command::new("git");
        cmd.arg("-C")
            .arg(&self.root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args);
        assert!(common::status(&mut cmd).expect("git").success(), "{args:?}");
    }

    fn commit(&self) {
        self.git(&["add", "-A", "--", ".", ":!.vibe"]);
        self.git(&["commit", "-q", "-m", "state"]);
    }

    fn run(&self, bin: &Path, args: &[&str]) -> Out {
        let path = format!(
            "{}:/usr/bin:/bin",
            self.bin.parent().expect("bin").display()
        );
        let mut cmd = Command::new(bin);
        cmd.args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.home.dir)
            .env("LC_ALL", "C");
        let out = common::output(&mut cmd).expect("run");
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn compound(&self, args: &[&str]) -> Out {
        self.put("../lesson.md", LESSON);
        let vibe = Path::new(env!("CARGO_BIN_EXE_vibe"));
        self.run(
            vibe,
            &[&["flow", "compound", "--lesson", "../lesson.md"][..], args].concat(),
        )
    }

    /// A refusal that leaves the lesson file, the documents and the cursor alone.
    fn refused(&self, args: &[&str], needle: &str) {
        let paths = [
            "docs/spec/lessons.md",
            DESIGN,
            PLAN,
            "AGENTS.md",
            ".vibe/run/flow/state.json",
        ];
        let before: Vec<String> = paths.iter().map(|p| self.read(p)).collect();
        let out = self.compound(args);
        assert_eq!(out.code, 1, "{}{}", out.text(), out.stderr);
        assert!(out.stderr.contains(needle), "{needle:?}: {}", out.stderr);
        assert_eq!(paths.map(|p| self.read(p)).to_vec(), before);
    }
}

#[test]
fn compound_removes_the_documents_and_returns_to_idle() {
    let fx = Fx::new("compound-real");
    let dry = fx.compound(&["--no-facts", "a refactor", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}{}", dry.text(), dry.stderr);
    assert!(
        dry.text().contains("NO FACTS a refactor\n"),
        "{}",
        dry.text()
    );
    assert!(
        dry.text().contains(&format!("would delete {DESIGN}\n")),
        "{}",
        dry.text()
    );
    assert!(fx.root.join(DESIGN).exists());

    let out = fx.compound(&["--no-facts", "a refactor"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(
        out.text().contains(&format!("DELETED {PLAN}\n")),
        "{}",
        out.text()
    );
    assert!(!fx.root.join(DESIGN).exists() && !fx.root.join(PLAN).exists());
    assert!(fx.read("docs/spec/lessons.md").ends_with(LESSON));
    assert!(fx.read(".vibe/run/flow/state.json").contains("idle"));
}

#[test]
fn the_lesson_of_this_run_does_not_count_as_a_promotion() {
    let fx = Fx::new("compound-no-facts");
    fx.refused(&[], "promote the durable facts, or pass --no-facts");
    fx.refused(&["--dry-run"], "--no-facts");
}

#[test]
fn an_uncommitted_document_stops_it_before_the_lesson() {
    let fx = Fx::new("compound-uncommitted");
    fx.put(
        PLAN,
        "# Demo plan\n\n**Spec:** `docs/superpowers/specs/2026-01-01-demo-design.md`\n\nedited\n",
    );
    fx.refused(&["--no-facts", "x"], "not committed");
}

#[test]
fn an_invalid_spec_keeps_the_documents_and_a_second_run_finishes() {
    let fx = Fx::new("compound-resume");
    let tech = fx.read("docs/spec/tech.md");
    fx.put("docs/spec/tech.md", "no frontmatter\n");
    let out = fx.compound(&[]);
    assert_eq!(out.code, 1, "{}{}", out.text(), out.stderr);
    assert!(out.stderr.contains("tech.md"), "{}", out.stderr);
    assert!(fx.root.join(PLAN).exists());

    // The spec is as it was: only the lesson of the first run is a change now.
    fx.put("docs/spec/tech.md", &tech);
    let out = fx.compound(&[]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(!fx.root.join(PLAN).exists());
    assert_eq!(
        fx.read("docs/spec/lessons.md")
            .matches("### Read before writing")
            .count(),
        1
    );
}

#[test]
fn a_run_after_the_documents_are_gone_still_reaches_idle() {
    let fx = Fx::new("compound-gone");
    fs::remove_file(fx.root.join(DESIGN)).expect("design");
    fs::remove_file(fx.root.join(PLAN)).expect("plan");
    let out = fx.compound(&[]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(
        out.stderr.contains("no documents of demo are left"),
        "{}",
        out.stderr
    );
}
