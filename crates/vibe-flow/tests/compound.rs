#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe flow compound`: the wrap-up of a feature or of quick work. `vibe-spec` is a stub on
//! `PATH` that logs its calls; `crates/vibe/tests/cmd_compound.rs` runs the real one.

mod support;

use support::{git, put};

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vibe_core::testscratch::Scratch;

const DESIGN: &str = "superpowers/specs/2026-01-01-demo-design.md";
const PLAN: &str = "superpowers/plans/2026-01-01-demo.md";
const LESSON: &str = "### Read before writing\n**Rule:** Read the file first.\n**Tags:** flow\n";
const NEXT: &str =
    "next: commit the wrap-up. Push, merge or open a pull request only when asked.\n";

const STUB: &str = r#"#!/bin/sh
d="$VIBE_STUB"
echo "$*" >> "$d/calls"
fail() { cat "$1" >&2; exit 1; }
case "$1 $2" in
  "context ") cat "$d/context.json" 2>/dev/null || exit 9 ;;
  "feature status")
    [ "$3" = --json ] && { cat "$d/list.json"; exit 0; }
    [ -f "$d/status.err" ] && fail "$d/status.err"; cat "$d/status.json" ;;
  "feature read") case "$4" in */plans/*) cat "$d/plan.json" ;; *) cat "$d/design.json" ;; esac ;;
  "validate --strict")
    [ -f "$d/validate.fail" ] && { cat "$d/validate.fail"; exit 1; }
    [ -f "$d/validate.late" ] && [ "$(grep -c '^validate' "$d/calls")" -gt 1 ] && { cat "$d/validate.late"; exit 1; }
    exit 0 ;;
  "promote demo")
    case "$*" in
      *--dry-run*) [ -f "$d/race.preview" ] && cp "$d/race.preview" .vibe/run/flow/state.json
        [ -f "$d/preview.fail" ] && fail "$d/preview.fail"
        case "$*" in *--no-facts*) ;; *) [ -f "$d/unchanged" ] && fail "$d/unchanged" ;; esac
        echo "WOULD DELETE docs/superpowers/specs/2026-01-01-demo-design.md" ;;
      *) [ -f "$d/race.done" ] && cp "$d/race.done" .vibe/run/flow/state.json
        rm -f docs/superpowers/specs/2026-01-01-demo-design.md
        echo "DELETED docs/superpowers/specs/2026-01-01-demo-design.md" ;;
    esac ;;
  *) exit 9 ;;
esac
"#;

struct Fx {
    base: Scratch,
    root: PathBuf,
    stub: PathBuf,
}

fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap_or_default()
}

impl Fx {
    /// A work branch with a spec root, a design and a plan, the cursor in `feature.compound`.
    fn new(name: &str) -> Fx {
        let fx = Fx::bare(name);
        put(&fx.root, "docs/spec/lessons.md", "# Lessons\n");
        put(&fx.root, "docs/spec/areas/flow.md", "old\n");
        put(&fx.root, DESIGN_FILE, "design\n");
        fx.commit();
        git(&fx.root, &["branch", "-q", "-f", "main", "HEAD"]);
        fx.cursor("feature", "compound", Some("demo"));
        fx.status(2, 2);
        fx.design("## Shape changes\n\nnone\n");
        fx.plan("### Task 1: One\n\n- [x] a\n- [x] b\n");
        put(
            &fx.stub,
            "list.json",
            r#"{"features":[{"feature":"demo"},{"feature":"other"}]}"#,
        );
        fx
    }

    fn plan(&self, body: &str) {
        let doc = json!({ "content": format!("# Plan\n\n{body}") });
        put(&self.stub, "plan.json", &doc.to_string());
    }

    /// A repository with the machine and `AGENTS.md`, and no spec root.
    fn bare(name: &str) -> Fx {
        let base = support::scratch(name);
        let root = base.join("project");
        let stub = base.join("stub");
        fs::create_dir_all(&stub).expect("stub dir");
        put(&base, "bin/vibe-spec", STUB);
        fs::set_permissions(
            base.join("bin/vibe-spec"),
            fs::Permissions::from_mode(0o755),
        )
        .expect("mode");
        put(
            &root,
            ".agents/flow/state-machine.json",
            &read(&support::manifest(), "../../flow/state-machine.json"),
        );
        put(&root, "AGENTS.md", "# Project\n");
        git(&root, &["init", "-q", "-b", "main"]);
        let fx = Fx { base, root, stub };
        fx.commit();
        git(&fx.root, &["checkout", "-q", "-b", "work"]);
        fx
    }

    fn commit(&self) {
        git(&self.root, &["add", "-A"]);
        git(
            &self.root,
            &["commit", "-q", "--allow-empty", "-m", "state"],
        );
    }

    fn cursor(&self, flow: &str, phase: &str, feature: Option<&str>) {
        let body = json!({"flow": flow, "phase": phase, "feature": feature, "updated": null});
        support::write_cursor(&self.root, &body.to_string());
    }

    fn status(&self, done: usize, total: usize) {
        let doc = json!({
            "store": "repo",
            "docs": [{"kind": "design", "path": DESIGN}, {"kind": "plan", "path": PLAN}],
            "features": [{"feature": "demo", "done": done, "total": total}],
        });
        put(&self.stub, "status.json", &doc.to_string());
    }

    fn design(&self, body: &str) {
        let doc = json!({ "content": format!("# Demo\n\n{body}") });
        put(&self.stub, "design.json", &doc.to_string());
    }

    fn run_with(&self, args: &[&str], stdin: &str) -> (i32, String, String) {
        let path = format!("{}:/usr/bin:/bin", self.base.join("bin").display());
        let mut child = Command::new(env!("CARGO_BIN_EXE_vibe-flow"))
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &*self.base)
            .env("VIBE_STUB", &self.stub)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut pipe = child.stdin.take().expect("stdin");
        let _ = pipe.write_all(stdin.as_bytes());
        drop(pipe);
        let out = child.wait_with_output().expect("wait");
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn compound(&self, args: &[&str]) -> (i32, String, String) {
        self.run_with(&[&["compound"][..], args].concat(), LESSON)
    }

    fn lesson(&self) -> (i32, String, String) {
        self.compound(&["--lesson", "-"])
    }

    fn calls(&self) -> Vec<String> {
        read(&self.stub, "calls")
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// What a refusal must leave alone.
    fn snapshot(&self) -> Vec<String> {
        [
            ".vibe/run/flow/state.json",
            ".vibe/run/flow/ledger.jsonl",
            "docs/spec/lessons.md",
            "AGENTS.md",
            DESIGN_FILE,
        ]
        .iter()
        .map(|p| read(&self.root, p))
        .collect()
    }

    fn last_event(&self) -> Value {
        let ledger = read(&self.root, ".vibe/run/flow/ledger.jsonl");
        serde_json::from_str(ledger.lines().last().expect("an event")).expect("json")
    }

    fn state(&self) -> String {
        let cursor: Value =
            serde_json::from_str(&read(&self.root, ".vibe/run/flow/state.json")).expect("cursor");
        format!(
            "{}.{}",
            cursor["flow"].as_str().unwrap(),
            cursor["phase"].as_str().unwrap()
        )
    }

    /// A refusal: exit 1, `needle` in stderr, nothing written.
    fn refused(&self, args: &[&str], stdin: &str, needle: &str) {
        let before = self.snapshot();
        let (code, out, err) = self.run_with(&[&["compound"][..], args].concat(), stdin);
        assert_eq!(code, 1, "{out}{err}");
        assert!(err.contains(needle), "{needle:?} not in {err}");
        assert_eq!(self.snapshot(), before);
        assert!(
            !self.calls().iter().any(|c| c.ends_with("--done")),
            "{:?}",
            self.calls()
        );
    }
}

const DESIGN_FILE: &str = "docs/superpowers/specs/2026-01-01-demo-design.md";

#[test]
fn it_finishes_a_feature_in_one_run() {
    let fx = Fx::new("compound-run");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with(NEXT), "{out}");
    assert_eq!(
        read(&fx.root, "docs/spec/lessons.md"),
        format!("# Lessons\n\n{LESSON}")
    );
    assert!(read(&fx.root, "AGENTS.md").contains("**Read before writing** — Read the file first."));
    assert!(!fx.root.join(DESIGN_FILE).exists());
    assert_eq!(
        fx.calls(),
        [
            "feature status demo --json",
            "feature read demo superpowers/plans/2026-01-01-demo.md --json",
            "feature read demo superpowers/specs/2026-01-01-demo-design.md --json",
            "promote demo --done --dry-run",
            "validate --strict",
            "validate --strict",
            "promote demo --done",
            // The payload of the move to idle.
            "root --json",
        ]
    );
    assert_eq!(fx.state(), "idle.idle");
    let event = fx.last_event();
    assert_eq!(event["from"], "feature.compound");
    assert_eq!(
        event["compound"],
        json!({"lesson": "Read before writing", "no_lesson": null, "no_facts": null, "open_steps": null})
    );
    assert!(!fx.run_with(&["status"], "").1.contains("unfinished"));
}

#[test]
fn reasons_and_the_base_are_passed_on_and_recorded() {
    let fx = Fx::new("compound-flags");
    let (code, out, err) = fx.compound(&[
        "--no-lesson",
        "nothing new",
        "--no-facts",
        "a refactor",
        "--base",
        "main",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        fx.calls()
            .contains(&"promote demo --done --no-facts a refactor --base main".to_string())
    );
    assert_eq!(read(&fx.root, "docs/spec/lessons.md"), "# Lessons\n");
    let event = fx.last_event();
    assert_eq!(
        event["compound"],
        json!({"lesson": null, "no_lesson": "nothing new", "no_facts": "a refactor", "open_steps": null})
    );
}

#[test]
fn open_steps_stop_it_and_nothing_changes() {
    let fx = Fx::new("compound-open-steps");
    fx.status(1, 4);
    fx.refused(&["--lesson", "-"], LESSON, "3 open plan steps");
}

#[test]
fn a_reason_lets_open_steps_pass() {
    let fx = Fx::new("compound-open-reason");
    fx.status(1, 4);
    let (code, out, err) = fx.compound(&["--lesson", "-", "--open-steps", "dropped"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(fx.last_event()["compound"]["open_steps"], "dropped");
}

#[test]
fn an_empty_reason_is_refused() {
    let fx = Fx::new("compound-empty-reason");
    for args in [
        &["--no-lesson", " "][..],
        &["--no-lesson", "x", "--no-facts", ""],
        &["--no-lesson", "x", "--open-steps", ""],
    ] {
        fx.refused(args, "", "needs a reason");
    }
    let (code, _, _) = fx.compound(&[]);
    assert_eq!(code, 1);
    let (code, _, _) = fx.compound(&["--lesson", "-", "--no-lesson", "x"]);
    assert_eq!(code, 1);
}

#[test]
fn a_declared_shape_change_must_exist() {
    let fx = Fx::new("compound-shape");
    fx.design("## Shape changes\n\n- `areas/flow.md`: the new command\n- `areas/new.md`\n\n## Next\n\n- `areas/ignored.md`\n");
    fx.refused(&["--lesson", "-"], LESSON, "areas/flow.md, areas/new.md");

    // One edited and committed, one untracked: both differ from the branch base.
    put(&fx.root, "docs/spec/areas/flow.md", "new\n");
    fx.commit();
    put(&fx.root, "docs/spec/areas/new.md", "new\n");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn shape_changes_none_is_enough() {
    let fx = Fx::new("compound-shape-none");
    for body in [
        "## Shape changes\n\nnone\n",
        "## Shape changes\n\n<!-- spec files -->\n- None.\n",
        "## Shape changes\n\nnone \u{2014} no shape change\nbecause only code moved.\n",
        "## Shape changes\n\nNone: docs only\n",
    ] {
        fx.design(body);
        let (code, out, err) = fx.compound(&["--no-lesson", "x", "--dry-run"]);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
    }
}

#[test]
fn a_section_that_names_nothing_is_refused() {
    let fx = Fx::new("compound-shape-prose");
    for body in [
        "## Shape changes\n\n",
        "## Shape changes\n\nThe tech note.\n",
        "## Shape changes\n\n- the tech note\n",
    ] {
        fx.design(body);
        fx.refused(&["--lesson", "-"], LESSON, "Shape changes");
    }
}

#[test]
fn a_missing_section_warns() {
    let fx = Fx::new("compound-shape-missing");
    fx.design("```\n## Shape changes\n- `areas/x.md`\n```\n");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("no '## Shape changes' section"), "{err}");
}

#[test]
fn a_shape_path_cannot_leave_the_spec_root() {
    let fx = Fx::new("compound-shape-outside");
    std::os::unix::fs::symlink("../../../AGENTS.md", fx.root.join("docs/spec/areas/out.md"))
        .expect("link");
    for path in ["../../AGENTS.md", "/etc/passwd", "areas/out.md"] {
        fx.design(&format!("## Shape changes\n\n- `{path}`\n"));
        fx.refused(&["--lesson", "-"], LESSON, "outside the spec root");
    }
}

#[test]
fn a_lesson_needs_a_rule_and_tags() {
    let fx = Fx::new("compound-lesson-form");
    for (lesson, needle) in [
        ("**Rule:** r\n**Tags:** t\n", "start with '### '"),
        ("### T\n**Tags:** t\n", "**Rule:**"),
        ("### T\n**Rule:** r\n", "**Tags:**"),
        ("### T\n```\n**Rule:** r\n**Tags:** t\n```\n", "**Rule:**"),
        ("### T\n**Rule:** r\n**Tags:** t\n```\n", "open code fence"),
        ("### T\n**Rule:** r\n**Tags:** t\n### U\n", "one lesson"),
    ] {
        fx.refused(&["--lesson", "-"], lesson, needle);
    }
}

#[test]
fn a_lesson_keeps_the_line_endings_and_one_blank_line() {
    let fx = Fx::new("compound-crlf");
    put(
        &fx.root,
        "docs/spec/lessons.md",
        "# Lessons\r\n\r\n```\r\n### Read before writing\r\n```\r\n\r\n\r\n",
    );
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    // A heading inside a fence is not the lesson.
    assert_eq!(
        read(&fx.root, "docs/spec/lessons.md"),
        format!(
            "# Lessons\r\n\r\n```\r\n### Read before writing\r\n```\r\n\r\n{}",
            LESSON.replace('\n', "\r\n")
        )
    );
}

#[test]
fn an_open_tension_note_stops_it() {
    let fx = Fx::new("compound-tension");
    put(&fx.root, "docs/spec/questions/tension-auth.md", "x\n");
    put(&fx.root, "docs/spec/questions/other.md", "x\n");
    fx.refused(&["--lesson", "-"], LESSON, "tension-auth.md");
}

#[test]
fn a_refused_preview_is_passed_on_and_nothing_changes() {
    let fx = Fx::new("compound-preview");
    put(
        &fx.stub,
        "preview.fail",
        "promote: refused — not committed: plan.md\n",
    );
    fx.refused(
        &["--lesson", "-"],
        LESSON,
        "promote: refused — not committed: plan.md",
    );
}

#[test]
fn a_missing_vibe_spec_is_refused_by_name() {
    let fx = Fx::new("compound-no-tool");
    fs::remove_file(fx.base.join("bin/vibe-spec")).expect("remove");
    fx.refused(
        &["--lesson", "-"],
        LESSON,
        "vibe-spec feature status demo --json",
    );
}

#[test]
fn a_global_spec_store_is_refused() {
    let fx = Fx::new("compound-global");
    put(
        &fx.stub,
        "status.json",
        r#"{"store":"global","docs":[],"features":[]}"#,
    );
    let steps = "each `--expect` takes the revision_token that `vibe spec context` prints at that moment\n  2. vibe spec snapshot --expect <revision_token>\n  3. vibe spec promote demo --done --expect <revision_token>";
    fx.refused(&["--lesson", "-"], LESSON, "global spec store");
    fx.refused(&["--lesson", "-"], LESSON, steps);
    fx.refused(&["--lesson", "-"], LESSON, "4. vibe flow state set idle");
}

/// A global-first project has no spec root in the repository.
#[test]
fn a_global_store_is_named_without_a_spec_root_in_the_repository() {
    let fx = Fx::bare("compound-global-no-root");
    fx.cursor("feature", "compound", Some("demo"));
    put(&fx.stub, "context.json", r#"{"mode":"global-first"}"#);
    fx.refused(&["--lesson", "-"], LESSON, "global spec store");

    put(&fx.stub, "context.json", r#"{"mode":"repo-first"}"#);
    fx.refused(&["--lesson", "-"], LESSON, "no spec root found");
}

#[test]
fn a_root_without_git_is_refused_with_the_manual_steps() {
    let fx = Fx::new("compound-no-git");
    fs::remove_dir_all(fx.root.join(".git")).expect("no git");
    for args in [&["--lesson", "-"][..], &["--lesson", "-", "--dry-run"]] {
        fx.refused(args, LESSON, "is no Git repository");
        fx.refused(args, LESSON, "vibe flow state set idle");
        fx.refused(
            args,
            LESSON,
            "The design and plan stay where they are. Commit your work in its repository.",
        );
        let (_, _, err) = fx.run_with(&[&["compound"][..], args].concat(), LESSON);
        assert!(!err.contains("vibe task"), "{err}");
        assert!(!err.contains("workspace"), "{err}");
    }
}

#[test]
fn an_older_vibe_spec_is_named_when_it_does_not_know_no_facts() {
    let fx = Fx::new("compound-old-tool");
    put(&fx.stub, "preview.fail", "Unknown option: --no-facts\n");
    fx.refused(
        &["--no-lesson", "x", "--no-facts", "y"],
        "",
        "vibe-spec is older than vibe-flow",
    );
}

const OTHER_RUN: &str = r#"{"flow":"idle","phase":"idle","feature":null,"updated":"later"}"#;
const MOVED_ON: &str =
    "the state changed while this ran; another run may have finished it: run vibe flow status";

#[test]
fn the_loser_of_two_runs_hears_that_the_state_changed() {
    let fx = Fx::new("compound-race");
    put(&fx.stub, "race.preview", OTHER_RUN);
    put(&fx.stub, "preview.fail", "promote: ERROR: no artifacts\n");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("no artifacts"), "{err}");
    assert!(err.contains(MOVED_ON), "{err}");
}

#[test]
fn a_cursor_that_moved_during_the_run_is_left_alone() {
    let fx = Fx::new("compound-moved");
    let moved = r#"{"flow":"quick","phase":"fix","feature":null,"updated":"later"}"#;
    put(&fx.stub, "race.done", moved);
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains(MOVED_ON), "{err}");
    assert!(!out.contains("-> idle"), "{out}");
    assert_eq!(read(&fx.root, ".vibe/run/flow/state.json"), moved);
    assert_eq!(read(&fx.root, ".vibe/run/flow/ledger.jsonl"), "");
}

#[test]
fn a_second_run_after_a_failure_adds_no_second_lesson() {
    let fx = Fx::new("compound-second-run");
    put(&fx.stub, "validate.late", "ERROR: tech.md: broken\n");
    let (code, _, err) = fx.lesson();
    assert_eq!(code, 1, "{err}");
    fs::remove_file(fx.stub.join("validate.late")).expect("remove");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        read(&fx.root, "docs/spec/lessons.md")
            .matches("### Read before writing")
            .count(),
        1
    );
}

#[test]
fn a_failing_validation_deletes_nothing() {
    let fx = Fx::new("compound-invalid");
    put(&fx.stub, "validate.late", "ERROR: tech.md: broken\n");
    let (code, _, err) = fx.lesson();
    assert_eq!(code, 1);
    assert!(err.contains("ERROR: tech.md: broken"), "{err}");
    assert!(err.contains("vibe-spec validate --strict"), "{err}");
    assert!(fx.root.join(DESIGN_FILE).exists());
    assert!(!fx.calls().contains(&"promote demo --done".to_string()));
    assert_eq!(fx.state(), "feature.compound");
}

#[test]
fn an_invalid_spec_is_found_before_anything_is_written() {
    let fx = Fx::new("compound-invalid-ahead");
    put(&fx.stub, "validate.fail", "ERROR: tech.md: broken\n");
    fx.refused(&["--lesson", "-"], LESSON, "ERROR: tech.md: broken");
    fx.refused(&["--no-lesson", "x", "--dry-run"], "", "tech.md: broken");
}

#[test]
fn a_feature_that_never_had_documents_is_refused() {
    let fx = Fx::new("compound-typo");
    fx.cursor("feature", "compound", Some("demmo"));
    put(
        &fx.stub,
        "status.err",
        "feature_not_found: no feature demmo\n",
    );
    fx.refused(&["--lesson", "-"], LESSON, "no documents of 'demmo'");
    fx.refused(&["--lesson", "-"], LESSON, "demo, other");
}

#[test]
fn documents_that_git_shows_as_removed_need_no_promotion() {
    for committed in [false, true] {
        let fx = Fx::new("compound-removed");
        // Added on the work branch: the base never held it.
        let plan = "docs/superpowers/plans/2026-01-01-demo.md";
        put(&fx.root, plan, "plan\n");
        fx.commit();
        fs::remove_file(fx.root.join(plan)).expect("remove");
        if committed {
            fx.commit();
        }
        put(
            &fx.stub,
            "status.err",
            "feature_not_found: no feature demo\n",
        );
        let (code, out, err) = fx.lesson();
        assert_eq!(code, 0, "{out}{err}");
        assert!(err.contains("no documents of demo are left"), "{err}");
        assert!(!fx.calls().iter().any(|c| c.starts_with("promote")));
    }
}

#[test]
fn every_fallback_document_shows_the_removal() {
    for doc in ["product", "tech", "design", "plan", "research"] {
        let fx = Fx::new(&format!("compound-removed-{doc}"));
        let path = format!("docs/spec/features/demo/{doc}.md");
        put(&fx.root, &path, "text\n");
        fx.commit();
        fs::remove_file(fx.root.join(path)).expect("remove");
        put(
            &fx.stub,
            "status.err",
            "feature_not_found: no feature demo\n",
        );
        let (code, out, err) = fx.lesson();
        assert_eq!(code, 0, "{doc}: {out}{err}");
    }
}

#[test]
fn a_lesson_with_a_taken_title_and_another_text_is_refused() {
    let fx = Fx::new("compound-same-title");
    for old in [
        "### Read before writing\n**Rule:** Another.\n**Tags:** flow\n",
        "###  Read  before writing ###\n**Rule:** Another.\n**Tags:** flow\n",
    ] {
        put(
            &fx.root,
            "docs/spec/lessons.md",
            &format!("# Lessons\n\n{old}"),
        );
        fx.refused(&["--lesson", "-"], LESSON, "another title");
    }
}

#[test]
fn the_same_lesson_is_recognised_however_its_title_is_spaced() {
    let fx = Fx::new("compound-same-lesson");
    let old = "# Lessons\n\n###  Read  before writing ##\n**Rule:** Read the file first.  \n**Tags:** flow\n\n\n### Next\n**Rule:** n.\n";
    put(&fx.root, "docs/spec/lessons.md", old);
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("is already in"), "{out}");
    assert_eq!(read(&fx.root, "docs/spec/lessons.md"), old);
}

#[test]
fn a_shape_item_must_name_a_file() {
    let fx = Fx::new("compound-shape-folder");
    put(&fx.root, "docs/spec/areas/flow.md", "new\n");
    for body in [
        "## Shape changes\n\n- `areas`\n",
        "## Shape changes\n\n- `areas/`\n",
    ] {
        fx.design(body);
        fx.refused(&["--lesson", "-"], LESSON, "name a file, not a folder");
    }
    fx.design("## Shape changes\n\n- `areas/flow.md`\n- the tech note\n");
    fx.refused(
        &["--lesson", "-"],
        LESSON,
        "line 6 of superpowers/specs/2026-01-01-demo-design.md: expected '- `<path>`' or 'none', found: - the tech note",
    );
    fx.design("## Shape changes\n\nnone, but one moves\n\n- `areas/flow.md`\n");
    fx.refused(&["--lesson", "-"], LESSON, "not both");
}

#[test]
fn boxes_outside_task_headings_are_reported() {
    let fx = Fx::new("compound-loose-boxes");
    fx.plan("- [ ] loose\n\n### Task 1: One\n\n- [x] a\n- [x] b\n\n## After\n\n- [x] also\n\n```\n- [ ] an example\n```\n");
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        err.contains("2 checkboxes in the plan belong to no task and were not checked"),
        "{err}"
    );
}

const UNCHANGED: &str = "promote: refused \u{2014} docs/spec/ is unchanged since 1234567; promote the durable facts, or pass --no-facts \"<reason>\"; nothing deleted\n";
const NONE_DECLARED: &str = "the design declares no shape changes";

#[test]
fn a_design_that_declares_none_needs_no_flag_for_an_unchanged_spec() {
    for body in ["none\n", "none \u{2014} only code moved\n"] {
        let fx = Fx::new("compound-declared-none");
        fx.design(&format!("## Shape changes\n\n{body}"));
        put(&fx.stub, "unchanged", UNCHANGED);
        let (code, out, err) = fx.compound(&["--no-lesson", "x", "--dry-run"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.contains(&format!("passing --no-facts: {NONE_DECLARED}\n")),
            "{out}"
        );

        let (code, out, err) = fx.compound(&["--no-lesson", "x"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.contains(&format!("passing --no-facts: {NONE_DECLARED}\n")),
            "{out}"
        );
        assert!(
            fx.calls()
                .contains(&format!("promote demo --done --no-facts {NONE_DECLARED}")),
            "{:?}",
            fx.calls()
        );
        assert_eq!(fx.last_event()["compound"]["no_facts"], NONE_DECLARED);
    }
}

#[test]
fn a_given_reason_wins_over_the_declaration() {
    let fx = Fx::new("compound-own-reason");
    put(&fx.stub, "unchanged", UNCHANGED);
    let (code, out, err) = fx.compound(&["--no-lesson", "x", "--no-facts", "mine"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("passing --no-facts"), "{out}");
    assert!(!fx.calls().iter().any(|c| c.contains(NONE_DECLARED)));
    assert_eq!(fx.last_event()["compound"]["no_facts"], "mine");
}

#[test]
fn without_the_section_an_unchanged_spec_still_needs_the_flag() {
    let fx = Fx::new("compound-undeclared");
    fx.design("nothing declared\n");
    put(&fx.stub, "unchanged", UNCHANGED);
    fx.refused(&["--no-lesson", "x"], "", "pass --no-facts");
    assert!(!fx.calls().iter().any(|c| c.contains(NONE_DECLARED)));
}

#[test]
fn dry_run_changes_nothing() {
    let fx = Fx::new("compound-dry-run");
    let before = fx.snapshot();
    let (code, out, err) = fx.compound(&["--lesson", "-", "--dry-run"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        "would add the lesson 'Read before writing' to docs/spec/lessons.md\n\
         would render the active rules\n\
         would run vibe-spec validate --strict\n\
         would delete docs/superpowers/specs/2026-01-01-demo-design.md\n\
         would move to idle\n"
    );
    assert_eq!(fx.snapshot(), before);
}

#[test]
fn it_refuses_in_other_states() {
    let fx = Fx::new("compound-state");
    fx.cursor("feature", "verify", Some("demo"));
    fx.refused(&["--no-lesson", "x"], "", "not in 'feature.verify'");
    assert_eq!(fx.calls(), Vec::<String>::new());
    fx.cursor("feature", "compound", None);
    fx.refused(&["--no-lesson", "x"], "", "no feature");
}

#[test]
fn a_skipped_wrap_up_is_visible_in_status() {
    let fx = Fx::new("compound-skipped");
    fx.cursor("feature", "verify", Some("demo"));
    put(
        &fx.root,
        ".vibe/run/flow/ledger.jsonl",
        "{\"ts\":\"2026-01-01T00:00:00Z\",\"kind\":\"transition\",\"from\":\"feature.verify\",\"to\":\"feature.compound\",\"feature\":\"demo\",\"confirm\":true}\n",
    );
    fx.cursor("feature", "compound", Some("demo"));
    assert_eq!(fx.run_with(&["state", "set", "idle"], "").0, 0);
    let line = "unfinished: demo left feature.compound without `vibe flow compound`; nothing is open if it was wrapped up by hand\n";
    let out = fx.run_with(&["status"], "").1;
    assert!(out.ends_with(line), "{out}");
    assert_eq!(fx.run_with(&["state", "set", "quick.triage"], "").0, 0);
    assert!(!fx.run_with(&["status"], "").1.contains("unfinished"));
}

/// `quick.verify` with a change and a passed receipt.
fn quick(fx: &Fx) {
    fx.cursor("idle", "idle", None);
    for target in ["quick.triage", "quick.fix"] {
        assert_eq!(fx.run_with(&["state", "set", target], "").0, 0);
    }
    fx.cursor("quick", "verify", None);
    put(&fx.root, "src/lib.rs", "fn changed() {}\n");
    put(
        &fx.root,
        ".vibe/run/flow/evidence/quick.md",
        "---\nverdict: passed\nindependent: false\n---\ntests pass\n",
    );
}

const RECEIPT: &str = ".vibe/run/flow/evidence/quick.md";

#[test]
fn quick_work_finishes_too() {
    let fx = Fx::new("compound-quick");
    quick(&fx);
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with(NEXT), "{out}");
    assert!(read(&fx.root, "docs/spec/lessons.md").ends_with(LESSON));
    assert!(read(&fx.root, "AGENTS.md").contains("Read before writing"));
    // Only the payload probes of the moves: quick work asks nothing about a feature.
    assert!(
        fx.calls().iter().all(|c| c == "root --json"),
        "{:?}",
        fx.calls()
    );
    assert_eq!(fx.state(), "idle.idle");
    assert_eq!(fx.last_event()["compound"]["lesson"], "Read before writing");
}

#[test]
fn quick_work_needs_its_review_receipt() {
    let fx = Fx::new("compound-quick-unreviewed");
    quick(&fx);
    fs::remove_file(fx.root.join(RECEIPT)).expect("remove");
    fx.refused(&["--lesson", "-"], LESSON, "needs an evidence receipt");
}

/// [`quick`] with a receipt bound to a review run of the tree as it is.
fn bound(fx: &Fx) {
    quick(fx);
    let run = fx.root.join(".vibe/run/flow/reviews/rev-0123456789ab-1");
    let candidate = format!("git-object:{}", "a".repeat(40));
    put(
        &run,
        "verdict.json",
        &format!("{{\"verdict\":\"passed\",\"candidate\":\"{candidate}\"}}\n"),
    );
    vibe_flow::candidate::record_tree(&run, &[fx.root.clone()]).expect("tree");
    put(
        &fx.root,
        RECEIPT,
        &format!(
            "---\nrun: rev-0123456789ab-1\nverdict: passed\ncandidate: {candidate}\n---\nok\n"
        ),
    );
}

const RECORDED: &str = "the lesson is already recorded; finish with: vibe flow state set idle";
const RENDERED: &str =
    "the active rules are already written; finish with: vibe flow state set idle";

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(20));
}

#[test]
fn a_bound_receipt_finishes_in_one_run() {
    for args in [&["--lesson", "-"][..], &["--no-lesson", "nothing new"]] {
        let fx = Fx::new("compound-bound");
        bound(&fx);
        let (code, out, err) = fx.compound(args);
        assert_eq!(code, 0, "{out}{err}");
        assert!(read(&fx.root, "AGENTS.md").contains("Active Rules"));
        assert_eq!(fx.state(), "idle.idle");
    }
}

#[test]
fn a_run_stopped_before_the_cursor_says_how_to_finish() {
    for setup in [quick as fn(&Fx), bound] {
        for (args, hint) in [
            (&["--lesson", "-"][..], RECORDED),
            (&["--no-lesson", "nothing new"], RENDERED),
        ] {
            let fx = Fx::new("compound-stopped");
            setup(&fx);
            pause();
            assert_eq!(fx.compound(args).0, 0);
            // As if the run had stopped between its write and the cursor.
            fx.cursor("quick", "verify", None);
            fx.refused(args, LESSON, hint);
            assert_eq!(fx.run_with(&["state", "set", "idle"], "").0, 0);
        }
    }
}

#[test]
fn another_change_after_the_review_gets_no_such_hint() {
    for setup in [quick as fn(&Fx), bound] {
        let fx = Fx::new("compound-hand-edit");
        setup(&fx);
        pause();
        // The lesson is in the file, but no run of the command wrote it.
        put(
            &fx.root,
            "docs/spec/lessons.md",
            &format!("# Lessons\n\n{LESSON}"),
        );
        put(&fx.root, "AGENTS.md", "# Project\nrules\n");
        let (code, _, err) = fx.lesson();
        assert_eq!(code, 1, "{err}");
        assert!(!err.contains("finish with"), "{err}");

        // Code that changed after a stopped run closes it too.
        let fx = Fx::new("compound-later-code");
        setup(&fx);
        pause();
        assert_eq!(fx.lesson().0, 0);
        fx.cursor("quick", "verify", None);
        pause();
        put(&fx.root, "src/lib.rs", "fn later() {}\n");
        let (code, _, err) = fx.lesson();
        assert_eq!(code, 1, "{err}");
        assert!(!err.contains("finish with"), "{err}");
    }
}

#[test]
fn quick_work_without_a_spec_root_keeps_its_lesson() {
    let fx = Fx::bare("compound-quick-specless");
    quick(&fx);
    let written = fs::metadata(fx.root.join(RECEIPT))
        .and_then(|m| m.modified())
        .expect("mtime");
    std::thread::sleep(std::time::Duration::from_millis(20));
    let (code, out, err) = fx.lesson();
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        read(&fx.root, RECEIPT).ends_with(&format!("tests pass\n\n{LESSON}")),
        "{}",
        read(&fx.root, RECEIPT)
    );
    // The receipt must not look newer than the review it records.
    let now = fs::metadata(fx.root.join(RECEIPT))
        .and_then(|m| m.modified())
        .expect("mtime");
    assert_eq!(now, written);
    assert_eq!(read(&fx.root, "AGENTS.md"), "# Project\n");
}
