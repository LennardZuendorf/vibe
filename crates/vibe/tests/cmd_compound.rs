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
        self.compound_with(LESSON, args)
    }

    fn compound_with(&self, lesson: &str, args: &[&str]) -> Out {
        self.put("../lesson.md", lesson);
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
    fx.put(DESIGN, "# Demo design\n");
    fx.commit();
    fx.refused(&[], "promote the durable facts, or pass --no-facts");
    fx.refused(
        &[],
        "add the reason to this command: vibe flow compound --no-facts \"<reason>\"",
    );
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
fn an_invalid_spec_is_refused_before_the_lesson() {
    let fx = Fx::new("compound-invalid-spec");
    fx.put("docs/spec/tech.md", "no frontmatter\n");
    fx.refused(&["--no-facts", "x"], "tech.md");
}

#[test]
fn a_run_after_the_promotion_still_reaches_idle() {
    let fx = Fx::new("compound-again");
    let cursor = fx.read(".vibe/run/flow/state.json");
    assert_eq!(fx.compound(&["--no-facts", "x"]).code, 0);
    fx.put(".vibe/run/flow/state.json", &cursor);
    let out = fx.compound(&["--no-facts", "x"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(
        out.stderr.contains("no documents of demo are left"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_mistyped_feature_is_refused_and_the_others_are_named() {
    let fx = Fx::new("compound-mistyped");
    let cursor = fx.read(".vibe/run/flow/state.json");
    fx.put(
        ".vibe/run/flow/state.json",
        &cursor.replace("\"demo\"", "\"demmo\""),
    );
    fx.refused(&["--no-facts", "x"], "no documents of 'demmo'");
    fx.refused(&["--no-facts", "x"], "features with documents: demo");
}

#[test]
fn a_design_that_declares_none_closes_an_unchanged_spec() {
    let fx = Fx::new("compound-declared-none");
    let dry = fx.compound(&["--dry-run"]);
    assert_eq!(dry.code, 0, "{}{}", dry.text(), dry.stderr);
    let out = fx.compound(&[]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    for text in [dry.text(), out.text()] {
        assert!(
            text.contains("NO FACTS the design declares no shape changes\n"),
            "{text}"
        );
    }
    assert!(!fx.root.join(PLAN).exists());
    assert!(
        fx.read(".vibe/run/flow/ledger.jsonl")
            .contains("\"no_facts\":\"the design declares no shape changes\"")
    );
}

#[test]
fn a_changed_spec_gets_no_reason_of_its_own() {
    let fx = Fx::new("compound-changed-spec");
    let tech = fx.read("docs/spec/tech.md");
    fx.put("docs/spec/tech.md", &format!("{tech}\nA new fact.\n"));
    fx.commit();
    let out = fx.compound(&[]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(!out.text().contains("NO FACTS"), "{}", out.text());
}

/// Fallback documents on the work branch, and `.vibe/spec.json` naming that layer.
fn fallback(name: &str, docs: &[&str]) -> Fx {
    let fx = Fx::new(name);
    fx.git(&["rm", "-q", DESIGN, PLAN]);
    for kind in docs {
        fx.put(&format!("docs/spec/features/demo/{kind}.md"), "# Demo\n");
    }
    fx.put(".vibe/spec.json", "{\"featureLayer\": \"vibe\"}\n");
    fx.commit();
    fx
}

#[test]
fn a_fallback_folder_removed_by_hand_ends_in_compound() {
    for docs in [&["product", "tech", "plan"][..], &["product", "tech"]] {
        let fx = fallback(&format!("compound-forced-fallback-{}", docs.len()), docs);
        fx.git(&["rm", "-rq", "docs/spec/features/demo"]);
        fx.commit();
        let out = fx.compound(&[]);
        assert_eq!(out.code, 0, "{docs:?}: {}{}", out.text(), out.stderr);
        assert!(
            out.stderr.contains("no documents of demo are left"),
            "{}",
            out.stderr
        );
        assert!(fx.read(".vibe/run/flow/state.json").contains("idle"));
    }
}

#[test]
fn a_forced_superpowers_layer_reruns_after_the_promotion() {
    let fx = Fx::new("compound-forced-again");
    fx.put(".vibe/spec.json", "{\"featureLayer\": \"superpowers\"}\n");
    let cursor = fx.read(".vibe/run/flow/state.json");
    let first = fx.compound(&["--no-facts", "x"]);
    assert_eq!(first.code, 0, "{}{}", first.text(), first.stderr);
    fx.put(".vibe/run/flow/state.json", &cursor);
    let out = fx.compound(&["--no-facts", "x"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert!(fx.read(".vibe/run/flow/state.json").contains("idle"));
}

#[test]
fn a_forced_layer_that_is_empty_beside_the_other_still_refuses() {
    let fx = Fx::new("compound-forced-other");
    fx.put(".vibe/spec.json", "{\"featureLayer\": \"vibe\"}\n");
    fx.refused(&["--no-facts", "x"], "layer_empty");
}

#[test]
fn a_lesson_already_in_a_topic_file_is_not_written_again() {
    let fx = Fx::new("compound-topic-same");
    let topic =
        format!("---\ntype: lessons\ndescription: flow\nupdated: 2026-01-01\n---\n\n{LESSON}");
    fx.put("docs/spec/lessons/flow.md", &topic);
    fx.commit();
    let main = fx.read("docs/spec/lessons.md");
    let out = fx.compound(&["--no-facts", "x"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert_eq!(fx.read("docs/spec/lessons.md"), main);
    assert_eq!(fx.read("docs/spec/lessons/flow.md"), topic);
}

#[test]
fn a_topic_lesson_with_the_same_title_and_another_text_is_refused() {
    let fx = Fx::new("compound-topic-other");
    let other = LESSON.replace("Read the file first.", "Read it twice.");
    fx.put(
        "docs/spec/lessons/flow.md",
        &format!("---\ntype: lessons\ndescription: flow\nupdated: 2026-01-01\n---\n\n{other}"),
    );
    fx.commit();
    fx.refused(
        &["--no-facts", "x"],
        "flow.md already has a lesson 'Read before writing' with another text",
    );
}

fn topic_file(lesson: &str) -> String {
    format!("---\ntype: lessons\ndescription: flow\nupdated: 2026-01-01\n---\n\n{lesson}")
}

#[test]
fn a_title_with_the_same_id_is_the_same_lesson_in_either_file() {
    for (name, path) in [
        ("compound-id-topic", "docs/spec/lessons/flow.md"),
        ("compound-id-main", "docs/spec/lessons.md"),
    ] {
        let fx = Fx::new(name);
        let text = if path.ends_with("flow.md") {
            topic_file(LESSON)
        } else {
            format!("{}\n{LESSON}", fx.read(path))
        };
        fx.put(path, &text);
        fx.commit();
        let main = fx.read("docs/spec/lessons.md");
        let again = LESSON.replace("before writing", "before writing!");

        let other = again.replace("Read the file first.", "Read it twice.");
        let out = fx.compound_with(&other, &["--no-facts", "x"]);
        assert_eq!(out.code, 1, "{name}: {}{}", out.text(), out.stderr);
        assert!(out.stderr.contains("with another text"), "{}", out.stderr);

        let out = fx.compound_with(&again, &["--no-facts", "x"]);
        assert_eq!(out.code, 0, "{name}: {}{}", out.text(), out.stderr);
        assert_eq!(fx.read("docs/spec/lessons.md"), main, "{name}");
        assert_eq!(fx.read(path), text, "{name}");
    }
}

#[test]
fn a_title_that_starts_with_a_dash_is_looked_up_as_a_title() {
    let fx = Fx::new("compound-dash-title");
    let lesson = LESSON.replace("Read before writing", "--no-verify skips the checks");
    let topic = topic_file(&lesson);
    fx.put("docs/spec/lessons/flow.md", &topic);
    fx.commit();
    let main = fx.read("docs/spec/lessons.md");
    let out = fx.compound_with(&lesson, &["--no-facts", "x"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    assert_eq!(fx.read("docs/spec/lessons.md"), main);
}
