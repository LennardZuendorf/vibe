#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{git, project, spec, write};

const WHEN: &str = "2026-10-24T11:00:00Z";
const NOTE: &str = "docs/spec/tech/guide.md";
const OLD: &str = "docs/spec/tech/old.md";
const NEW: &str = "docs/spec/tech/new.md";

fn fixture() -> vibe_core::testscratch::Scratch {
    let dir = project("quality-fix");
    git(&dir, WHEN, &["init", "-q"]);
    write(&dir, NOTE, "# Guide\n\n[Read](old.md#the-anchor)\n");
    write(&dir, OLD, "# The anchor\n");
    git(&dir, WHEN, &["add", "--", NOTE, OLD]);
    git(&dir, WHEN, &["commit", "-qm", "base"]);
    git(&dir, WHEN, &["mv", OLD, NEW]);
    dir
}

#[test]
fn task_3_fix_requires_an_exact_git_rename_and_anchor() {
    let dir = fixture();
    let args = ["fix", "--dry-run", "--json", "--", NOTE];
    let out = spec(&dir, &args, &[]);
    assert_eq!(out.code, 0, "{}{}", out.stderr, out.text());
    assert!(out.text().contains("\"status\":\"changed\""));
    assert!(
        std::fs::read_to_string(dir.join(NOTE))
            .unwrap()
            .contains("old.md#the-anchor")
    );
    write(&dir, NEW, "# The anchor\nChanged\n");
    let out = spec(&dir, &args, &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("destination is changed"));
    write(&dir, NEW, "# The anchor\n");
    write(&dir, NOTE, "# Guide\n[Read](old.md#different)\n");
    let out = spec(&dir, &args, &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("anchor cannot be proven"));
}

#[test]
fn task_3_fix_does_not_choose_between_identical_moved_targets() {
    let dir = fixture();
    let duplicate = "docs/spec/tech/another.md";
    write(&dir, duplicate, "# The anchor\n");
    git(&dir, WHEN, &["add", "--", duplicate]);
    let out = spec(&dir, &["fix", "--dry-run", "--", NOTE], &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("ambiguous"));
}

#[test]
fn task5_agent_proposal_schema_describes_private_proof() {
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contracts/spec-repair-proposal.schema.json"
    ))
    .unwrap();
    let proposal = &schema["properties"]["proposal"];
    for field in [
        "binding", "review", "target", "edit", "findings", "reason", "diff",
    ] {
        assert!(
            proposal["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry == field)
        );
    }
    assert_eq!(
        schema["x-vibe-compat"],
        "additive-within-major; readers-ignore-unknown-fields"
    );
    let edit = &proposal["properties"]["edit"];
    for proof in ["before", "after", "identity"] {
        assert!(
            edit["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry == proof)
        );
    }
    assert!(
        edit.get("additionalProperties")
            .is_none_or(|value| value == true)
    );
}
