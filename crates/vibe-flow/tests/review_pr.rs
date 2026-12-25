#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The pull request section: what it holds, where it goes and when it is refused.
//! It is written to a public page over a person's text, so each doubt refuses.
mod support;

use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use vibe_flow::paths::FlowPaths;
use vibe_flow::review::finding::StageId;
use vibe_flow::review::gate::{self, Facts, Stage};
use vibe_flow::review::pr::{self, END_MARKER, Refusal, START_MARKER};
use vibe_flow::review::report::{self, Outcome};
use vibe_flow::review::store::{NewRun, RunHandle, Store};
use vibe_flow::review::summary::{Diagram, DiagramEntry, Message, Part, Summary};

const CANDIDATE: &str = "git-object:0123456789abcdef0123456789abcdef01234567";
const HEAD: &str = "b6f391c12c264342a45afc1d810bbe1e2d55ecd8";
const OTHER: &str = "0123456789abcdef0123456789abcdef01234567";

fn diagram(participants: &[&str], messages: &[(usize, usize, &str)]) -> Diagram {
    Diagram {
        participants: participants.iter().map(|p| p.to_string()).collect(),
        messages: messages
            .iter()
            .map(|&(from, to, text)| Message {
                from: participants[from].into(),
                to: participants[to].into(),
                text: text.into(),
            })
            .collect(),
    }
}

fn example() -> Diagram {
    diagram(
        &[
            "Agent host",
            "vibe hook",
            "flow policy",
            "core shell reader",
        ],
        &[
            (0, 1, "shell command"),
            (1, 2, "pre-tool check"),
            (2, 3, "which files does it write"),
            (3, 2, "file list"),
            (2, 0, "warning when a file is protected"),
        ],
    )
}

fn drawn(worktree: &str, commit: Option<&str>) -> DiagramEntry {
    DiagramEntry {
        worktree: worktree.into(),
        commit: commit.map(str::to_string),
        drawing: Ok(example()),
    }
}

fn noted(worktree: &str, note: &str) -> DiagramEntry {
    DiagramEntry {
        worktree: worktree.into(),
        commit: None,
        drawing: Err(note.into()),
    }
}

struct Fx {
    root: vibe_core::testscratch::Scratch,
    paths: FlowPaths,
    run: RunHandle,
}

impl Fx {
    fn open(label: &str) -> Self {
        let root = support::scratch(label);
        let paths = support::paths_for(&root);
        let run = Store::new(&paths)
            .create_run(&NewRun {
                candidate: CANDIDATE,
                base: "a1b2c3d",
                host: "codex",
                feature: Some("x"),
                explicit: true,
                diagram: false,
            })
            .unwrap();
        Self { root, paths, run }
    }

    fn close(&self, diagrams: Option<&[DiagramEntry]>) {
        let stages = [Stage {
            id: StageId::S1,
            outcome: gate::Outcome::Ran,
        }];
        let derived = gate::derive(&Facts {
            reviewed: CANDIDATE,
            live: CANDIDATE,
            stages: &stages,
            findings: &[],
            blocking: &[],
            allow_skip_without_requirements: false,
            human_checks: false,
        });
        let parts = [Part {
            worktree: "secret-label".into(),
            summary: Summary {
                did: "DIDTEXT".into(),
                points: vec!["POINTTEXT".into()],
            },
        }];
        let unrelated = ["UNRELATEDTEXT".to_string()];
        let outcome = Outcome {
            run_id: self.run.id(),
            host: "codex",
            candidate: CANDIDATE,
            base: "a1b2c3d",
            stages: &stages,
            findings: &[],
            rejected: &[],
            settings_ignored: &[],
            ignored_files_not_copied: &[],
            nested_repositories: &[],
            parts: &parts,
            unrelated: Some(&unrelated),
            diagrams,
            several_worktrees: false,
            derived: &derived,
        };
        report::close(&self.run, &self.paths, &outcome, None).unwrap();
    }

    fn closed(label: &str, diagrams: &[DiagramEntry]) -> Self {
        let fx = Self::open(label);
        fx.close(Some(diagrams));
        fx
    }

    fn render(
        &self,
        head: &str,
        worktree: Option<&str>,
        body: Option<&str>,
    ) -> Result<String, Refusal> {
        pr::render(&self.paths, self.run.id(), head, worktree, body)
    }

    fn refused(&self, head: &str, worktree: Option<&str>, body: Option<&str>) -> String {
        match self.render(head, worktree, body) {
            Err(Refusal::Refused(why)) => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&*self.root)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
}

#[test]
fn pr_section_matches_the_golden() {
    let golden = include_str!("fixtures/pr-section.md");
    assert_eq!(format!("{}\n", pr::section(&example(), HEAD)), golden);
    let fx = Fx::closed("pr-golden", &[drawn("vibe", Some(HEAD))]);
    assert_eq!(fx.render(HEAD, None, None).unwrap(), golden);
    assert_eq!(fx.render(HEAD, Some("vibe"), None).unwrap(), golden);
    let spliced = fx.render(HEAD, None, Some("Mine.\n")).unwrap();
    assert_eq!(spliced, format!("Mine.\n\n{golden}"));
}

#[test]
fn pr_section_holds_only_the_diagram() {
    let fx = Fx::closed("pr-only", &[drawn("secret-label", Some(HEAD))]);
    let shown = fx.render(HEAD, None, None).unwrap();
    for private in [
        "DIDTEXT",
        "POINTTEXT",
        "UNRELATEDTEXT",
        "codex",
        "secret-label",
        "a1b2c3d",
        fx.run.id(),
        fx.root.to_str().unwrap(),
    ] {
        assert!(!shown.contains(private), "{private}");
    }
}

#[test]
fn pr_section_refuses() {
    let one = Fx::closed("pr-refuses", &[drawn("vibe", Some(HEAD))]);
    let upper = HEAD.to_uppercase();
    for head in ["b6f391c", upper.as_str(), "", &HEAD.replace('b', "g")] {
        assert_eq!(
            one.refused(head, None, None),
            "--head needs the pull request's full commit id"
        );
    }
    let id = one.run.id().to_string();
    assert_eq!(
        one.refused(OTHER, None, None),
        "the diagram shows b6f391c, not --head 0123456; run `vibe flow review --diagram --continue` on that commit"
    );
    assert_eq!(
        one.refused(HEAD, Some("web"), None),
        format!("{id} has no diagram for \"web\"; labels: \"vibe\"")
    );
    for body in ["", "\n\n", " \r\n", "\u{feff}\n"] {
        assert_eq!(
            one.refused(HEAD, None, Some(body)),
            "the --body file is empty; for a pull request without a description, leave --body out"
        );
    }
    let odd = one.refused(HEAD, None, Some(START_MARKER));
    assert!(odd.ends_with("; fix it by hand"), "{odd}");
    match pr::render(&one.paths, "rev-000000000000-9", HEAD, None, None) {
        Err(Refusal::Refused(why)) => assert!(why.starts_with("no such run: "), "{why}"),
        other => panic!("{other:?}"),
    }

    let open = Fx::open("pr-open");
    let id = open.run.id().to_string();
    assert_eq!(
        open.refused(HEAD, None, None),
        format!("{id} is not finished (state: running)")
    );

    for (label, diagrams) in [("pr-none", None), ("pr-empty", Some(Vec::new()))] {
        let fx = Fx::open(label);
        fx.close(diagrams.as_deref());
        assert_eq!(
            fx.refused(HEAD, None, None),
            format!(
                "{} has no diagram: it was not run with --diagram",
                fx.run.id()
            )
        );
    }

    let two = Fx::closed(
        "pr-two",
        &[drawn("vibe", Some(HEAD)), noted("web", "no flow")],
    );
    let id = two.run.id().to_string();
    assert_eq!(
        two.refused(HEAD, None, None),
        format!("{id} has several diagrams (\"vibe\", \"web\"); pass --worktree <label>")
    );
    assert!(two.render(HEAD, Some("vibe"), None).is_ok());
    assert_eq!(
        two.refused(HEAD, Some("web"), None),
        format!(
            "{id} has no diagram: no flow; run `vibe flow review --diagram --continue` to ask again"
        )
    );

    let twice = Fx::closed(
        "pr-twice",
        &[drawn("vibe", Some(HEAD)), drawn("vibe", Some(HEAD))],
    );
    assert_eq!(
        twice.refused(HEAD, Some("vibe"), None),
        format!(
            "{} has more than one diagram labelled \"vibe\"; review worktrees with different directory names",
            twice.run.id()
        )
    );

    let dirty = Fx::closed("pr-dirty", &[drawn("vibe", None)]);
    assert_eq!(
        dirty.refused(HEAD, None, None),
        "the diagram has no commit: the worktree had uncommitted or untracked files (commit, then run `vibe flow review --diagram --continue`), or it is a sparse checkout, from which a diagram cannot be posted"
    );
}

#[test]
fn pr_section_calls_a_damaged_run_broken() {
    let fx = Fx::closed("pr-broken", &[drawn("vibe", Some(HEAD))]);
    fs::write(fx.run.dir().join("latest.json"), "{").unwrap();
    assert!(matches!(
        fx.render(HEAD, None, None),
        Err(Refusal::Broken(_))
    ));
    fs::remove_file(fx.run.dir().join("latest.json")).unwrap();
    assert!(matches!(
        fx.render(HEAD, None, None),
        Err(Refusal::Broken(_))
    ));
}

#[test]
fn pr_section_tells_a_damaged_status_from_no_run() {
    let fx = Fx::closed("pr-status", &[drawn("vibe", Some(HEAD))]);
    let status = fx.run.dir().join("status.json");
    let broken = |what: &str| match fx.render(HEAD, None, None) {
        Err(Refusal::Broken(why)) => assert!(why.contains("status.json"), "{what}: {why}"),
        other => panic!("{what}: {other:?}"),
    };
    for (what, text) in [("damaged", "{"), ("empty", ""), ("no state", "{}")] {
        fs::write(&status, text).unwrap();
        broken(what);
    }
    fs::remove_file(&status).unwrap();
    broken("missing");
    for id in ["rev-000000000000-9", "../x"] {
        match pr::render(&fx.paths, id, HEAD, None, None) {
            Err(Refusal::Refused(why)) => assert!(why.starts_with("no such run: "), "{why}"),
            other => panic!("{id}: {other:?}"),
        }
    }
}

#[test]
fn pr_section_calls_a_failing_git_broken() {
    let fx = Fx::closed("pr-git", &[drawn("vibe", Some(HEAD))]);
    fx.git(&["init", "-q"]);
    fs::write(fx.root.join(".git/index"), "not an index").unwrap();
    assert!(matches!(
        fx.render(HEAD, None, None),
        Err(Refusal::Broken(_))
    ));
}

#[test]
fn pr_section_refuses_a_tracked_store() {
    let fx = Fx::closed("pr-tracked", &[drawn("vibe", Some(HEAD))]);
    fx.git(&["init", "-q"]);
    assert!(fx.render(HEAD, None, None).is_ok(), "untracked store");
    let file = format!(".vibe/run/flow/reviews/{}/latest.json", fx.run.id());
    fx.git(&["add", "-f", &file]);
    assert_eq!(
        fx.refused(HEAD, None, None),
        format!("Git tracks {file}, under .vibe/run/flow, so the stored run may be forged")
    );
}

#[test]
fn pr_section_escapes_a_hand_edited_result() {
    let fx = Fx::closed("pr-hostile", &[drawn("vibe", Some(HEAD))]);
    let path = fx.run.dir().join("latest.json");
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let name = "```\n<script>";
    doc["diagrams"][0]["participants"] = json!([name, "b"]);
    doc["diagrams"][0]["messages"] = json!([{"from": name, "to": "b", "text": "```<script>"}]);
    fs::write(&path, doc.to_string()).unwrap();
    let shown = fx.render(HEAD, None, None).unwrap();
    assert_eq!(shown.matches("```").count(), 2, "{shown}");
    assert!(!shown.contains("<script"), "{shown}");
}

const NEW: &str = "<!-- vibe-review:start -->\n<details><summary>How it flows (at `fffffff`)</summary>\n\n```mermaid\nsequenceDiagram\n  P1->>P2: NEW\n```\n\nDrawn by a reviewer agent, not verified.\n\n</details>\n<!-- vibe-review:end -->";

fn old(nl: &str) -> String {
    pr::section(&example(), HEAD).replace('\n', nl)
}

#[test]
fn splice_keeps_the_rest() {
    let new_crlf = NEW.replace('\n', "\r\n");
    assert_eq!(pr::splice("", NEW).unwrap(), format!("{NEW}\n"));
    for body in ["Text.", "Text.\n", "Text.\n\n"] {
        assert_eq!(pr::splice(body, NEW).unwrap(), format!("Text.\n\n{NEW}\n"));
    }
    for body in ["Text.", "Text.\r\nMore.\r\n"] {
        let body = body.replace("Text.", "A\r\nText.");
        let shown = pr::splice(&body, NEW).unwrap();
        assert!(shown.starts_with(&body));
        assert!(shown.ends_with(&format!("\r\n\r\n{new_crlf}\r\n")));
        assert!(!shown.replace("\r\n", "").contains('\n'), "{shown:?}");
    }
    for (nl, new) in [("\n", NEW), ("\r\n", new_crlf.as_str())] {
        let before = format!("\u{feff}Intro{nl}{nl}");
        let after = format!("{nl}{nl}Outro, no newline");
        let body = format!("{before}{}{after}", old(nl));
        assert_eq!(
            pr::splice(&body, NEW).unwrap(),
            format!("{before}{new}{after}")
        );
        let first = format!("\u{feff}{}", old(nl));
        let shown = pr::splice(&first, NEW).unwrap();
        assert_eq!(shown, format!("\u{feff}{new}"));
    }
    for quoted in [
        format!("Put `{START_MARKER}` and {END_MARKER} there.\n"),
        format!("    {START_MARKER}\n    {END_MARKER}\n"),
        format!("\t{START_MARKER}\n"),
    ] {
        assert_eq!(
            pr::splice(&quoted, NEW).unwrap(),
            format!("{quoted}\n{NEW}\n")
        );
    }
    // Appending is not affected by an indented fence.
    let listed = "- ```\n  x\n  ```\n```\n```\n";
    assert!(pr::splice(listed, NEW).is_err());
    let listed = "- item\n\n```\ncode\n```\n";
    assert!(pr::splice(listed, NEW).is_ok());
    for body in [
        String::new(),
        "Text.".into(),
        format!("a\n{}\nb", old("\n")),
    ] {
        let once = pr::splice(&body, NEW).unwrap();
        assert_eq!(pr::splice(&once, NEW).unwrap(), once);
    }
}

/// Replacing a section drops its lines, so each must be one vibe wrote.
#[test]
fn splice_refuses_an_edited_section() {
    const EDITED: &str =
        "the description has a vibe-review section with lines vibe did not write; fix it by hand";
    let s = old("\n");
    let lines: Vec<&str> = s.lines().collect();
    let refused = |body: String| {
        assert_eq!(pr::splice(&body, NEW), Err(EDITED.to_string()), "{body}");
    };
    refused(format!("{START_MARKER}\nmine\n{END_MARKER}\n"));
    for at in 1..lines.len() {
        let mut added = lines.clone();
        added.insert(at, "mine");
        refused(added.join("\n"));
    }
    // Every fixed line between the markers: all but the diagram's own.
    for at in (1..lines.len() - 1).filter(|&at| !lines[at].starts_with("  ")) {
        let mut gone = lines.clone();
        gone.remove(at);
        let mut edited = lines.clone();
        edited[at] = "mine";
        // Without one of its fences the body is refused for the open one.
        for body in [gone, edited].map(|body| body.join("\n")) {
            if lines[at].starts_with("```") {
                assert!(pr::splice(&body, NEW).is_err(), "{body}");
            } else {
                refused(body);
            }
        }
    }
    let none: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with("  "))
        .collect();
    refused(none.join("\n"));
    // Text that only starts like a diagram line is the author's.
    for mine in [
        "  Payment retries are NOT shown here, see ADR 7.",
        "  PS: retries are left out",
        "  P1->>P2 without a colon",
        "  P1->>Payments: retries",
        "  P->>P2: retries",
        "  P1->>P2: ",
        "  participant Payments",
        "  participant P1",
        "  participant Px as Payments",
    ] {
        let mut added = lines.clone();
        let at = lines.iter().position(|l| l.starts_with("  ")).unwrap();
        added.insert(at + 1, mine);
        refused(added.join("\n"));
    }
}

/// A fence with a line indented less than its opener may belong to a list, which
/// that line leaves, so a later fence line can open a block instead of closing.
#[test]
fn splice_does_not_append_after_a_fence_with_a_less_indented_line() {
    const DEDENTED: &str = "the description has a code fence with a line indented less than its opening, so it may still be open; fix it by hand";
    for body in [
        "- a\n  ```\n```\n",
        "1. Run:\n\n   ```sh\n   make\n  ```\n",
        "- a\n  ```\n```\n  ```\n  ```\n",
        "  ~~~\n~~~\n",
        "- a\r\n  ```\r\n```\r\n",
        "1. Run:\n\n   ```sh\nmake\n   ```\n",
        "- a\n  ```\nmake\n  ```\n",
        "- a\n\n  ```\n~~~\n  ```\n",
        "  ```\n\tx\n  ```\n",
    ] {
        assert_eq!(pr::splice(body, NEW), Err(DEDENTED.to_string()), "{body:?}");
    }
    for body in [
        "```sh\nls\n  ```\n",
        "- a\n  ```\n  x\n  ```\n",
        "```\nx\n```\n",
        "~~~\nls\n   ~~~\n",
        "  ```\n  x\n  ```\n```\n```\n",
        "- a\n\n  ```\n\n \t\n    x\n  ```\n",
        "  ```\r\n\r\n  x\r\n  ```\r\n",
    ] {
        assert!(pr::splice(body, NEW).is_ok(), "{body:?}");
    }
}

#[test]
fn splice_does_not_replace_beside_a_lone_carriage_return() {
    const LONE_CR: &str = "the description has a carriage return without a line feed, so the old section cannot be found safely; remove the old section; fix it by hand";
    let s = old("\r\n");
    for body in [
        format!("a\rb\r\n{s}"),
        format!("{s}\r\na\rb"),
        format!("{s}\r"),
        format!("a\r\r\n{s}"),
    ] {
        assert_eq!(pr::splice(&body, NEW), Err(LONE_CR.to_string()), "{body:?}");
    }
    assert!(pr::splice("a\rb", NEW).is_ok(), "appending keeps it");
}

#[test]
fn splice_refuses_odd_markers() {
    const MANY: &str = "the description has more than one vibe-review section; fix it by hand";
    const LONE: &str = "the description has a vibe-review marker line without its partner or its <details> lines; fix it by hand";
    const FENCED: &str = "the description has a vibe-review marker line in a code fence, or ends inside an open fence; fix it by hand";
    const LISTED: &str = "the description has a code fence in a list or indented, so the old section cannot be found safely; remove the old section; fix it by hand";
    let s = old("\n");
    let refused = |body: String, why: &str| {
        assert_eq!(pr::splice(&body, NEW), Err(why.to_string()), "{body}");
    };
    refused(format!("{s}\n\n{s}\n"), MANY);
    refused(format!("{START_MARKER}\nmine\n"), LONE);
    refused(format!("mine\n{END_MARKER}\n"), LONE);
    refused(format!("{END_MARKER}\nmine\n{START_MARKER}\n"), LONE);
    refused(format!("{START_MARKER}\n{s}\n"), LONE);
    refused(format!("```\n{START_MARKER}\n```\n"), FENCED);
    refused(format!("~~~~\n~~~\n{END_MARKER}\n~~~~\n"), FENCED);
    refused(format!("~~~~\n~~~\n{END_MARKER}\n"), FENCED);
    refused("text\n```sh\nmine\n".into(), FENCED);
    refused("```\nmine\n``` x\n".into(), FENCED);
    // A list item's own fence: the walk cannot tell its end from an opening.
    refused(format!("- ```\n  x\n  ```\n\n```\n{s}\n```\n"), FENCED);
    refused(format!("- ```\n  x\n\n````\n{s}\n````\n"), FENCED);
    // Here the walk takes the quoted section for a real one.
    refused(
        format!("- ```\n  x\n  ```\n\n```\n{s}\n```\n\n```\n"),
        LISTED,
    );
    for fence in [
        "- ```\nx",
        "1. ~~~\nx",
        "* - ```",
        "12) ```",
        "+\t```",
        "  ```\n  ```",
        "\t```",
    ] {
        refused(format!("{fence}\n\n{s}\n"), LISTED);
        refused(format!("{s}\n\n{fence}\n\n```\n```\n"), LISTED);
    }
}

/// Bodies built from the lines the rules tell apart.
#[test]
fn splice_keeps_every_byte_outside_the_section() {
    let section = old("\n");
    let start = format!("{START_MARKER}\n<details><summary>How it flows (at `abc`)</summary>");
    let end = format!("</details>\n{END_MARKER}");
    let quoted = pr::section(&example(), "QUOTED1");
    let quoted = format!("```````\n{quoted}\n```````");
    // Each may leave a fence open, which the quote's first line would close.
    let fences = ["```", "````md", "~~~", "~~~~", "  ```", "- ```"];
    let pieces = [
        section.as_str(),
        quoted.as_str(),
        &start,
        &end,
        START_MARKER,
        END_MARKER,
        "  <!-- vibe-review:start -->  ",
        "    <!-- vibe-review:end -->",
        "<details><summary>How it flows (at `abc`)</summary>",
        "</details>",
        fences[0],
        fences[1],
        fences[2],
        fences[3],
        fences[4],
        fences[5],
        "- item",
        "a `quoted` line",
        "",
        "\u{feff}",
    ];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let (mut appended, mut replaced, mut refused, mut spared) = (0, 0, 0, 0);
    for _ in 0..30_000 {
        let crlf = next(3) == 0;
        let nl = if crlf { "\r\n" } else { "\n" };
        let mut body = String::new();
        // Whether a quote stands where no earlier line can have opened a fence.
        let (mut loose, mut enclosed) = (false, false);
        for _ in 0..1 + next(6) {
            let piece = pieces[next(pieces.len())];
            loose |= fences.contains(&piece);
            enclosed |= !loose && piece == quoted;
            body.push_str(&piece.replace('\n', nl));
            body.push_str(nl);
        }
        if next(2) == 0 {
            body.truncate(body.len() - nl.len());
        }
        let result = pr::splice(&body, NEW);
        if enclosed {
            assert!(result.is_err(), "{body:?}");
            spared += 1;
        }
        let Ok(shown) = result else {
            refused += 1;
            continue;
        };
        let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
        let new = NEW.replace('\n', nl);
        if let Some(added) = shown.strip_prefix(&body).filter(|a| a.ends_with(nl))
            && let Some(gap) = added.strip_suffix(nl).and_then(|a| a.strip_suffix(&new))
        {
            assert!(gap.replace(nl, "").is_empty(), "{body:?}");
            appended += 1;
        } else {
            let at = shown.find(&new).expect("the new section");
            let (before, after) = (&shown[..at], &shown[at + new.len()..]);
            assert!(
                body.starts_with(before) && body.ends_with(after),
                "{body:?}"
            );
            let gone = &body[before.len()..body.len() - after.len()];
            let lines: Vec<&str> = gone.lines().collect();
            assert_eq!(lines[0].trim(), START_MARKER, "{body:?}");
            assert!(lines[1].starts_with("<details><summary>How it flows (at `"));
            assert_eq!(lines[lines.len() - 2], "</details>", "{body:?}");
            assert_eq!(lines[lines.len() - 1].trim(), END_MARKER, "{body:?}");
            assert_eq!(gone.matches(START_MARKER).count(), 1, "{body:?}");
            assert_eq!(gone.matches(END_MARKER).count(), 1, "{body:?}");
            assert!(!gone.ends_with(['\n', '\r']), "{body:?}");
            replaced += 1;
        }
        if let Ok(again) = pr::splice(&shown, NEW) {
            assert_eq!(again, shown, "{body:?}");
        }
    }
    assert!(
        appended > 500 && replaced > 500 && refused > 500 && spared > 500,
        "{appended} {replaced} {refused} {spared}"
    );
}
