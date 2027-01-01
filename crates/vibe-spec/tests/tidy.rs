// vibe-spec: literal-file
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe spec tidy`: what is stale in the tree. It reports and writes nothing.
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{assert_spec_json, project, spec, write};
use serde_json::{Value, json};

fn note(path: &Path, rel: &str, extra: &str, body: &str) {
    write(
        path,
        rel,
        &format!("---\ntype: concept\n{extra}updated: 2026-01-15\n---\n\n{body}"),
    );
}

const LONG: &str = "one\ntwo\nthree\nfour\nfive\nsix\n";

fn clean(name: &str) -> vibe_core::testscratch::Scratch {
    let p = project(name);
    note(&p, "docs/spec/product.md", "", "# Product\n");
    note(
        &p,
        "docs/spec/concepts/money.md",
        "code: src/a.rs\n",
        &format!("# Money\n\n{LONG}\n### Requirement: Charges\n"),
    );
    write(&p, "src/a.rs", "\n");
    common::git(&p, "2026-01-15T12:00:00Z", &["init", "-q"]);
    common::git(&p, "2026-01-15T12:00:00Z", &["add", "-A"]);
    p
}

fn snapshot(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            snapshot(&path, out);
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
}

fn tidy(p: &Path) -> Value {
    let out = spec(p, &["tidy", "--json"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_spec_json("tidy", &out.text());
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn each_stale_thing_is_listed_once_and_nothing_is_written() {
    let p = clean("tidy-stale");
    note(
        &p,
        "docs/spec/concepts/small.md",
        "",
        "# Small\n\nOne.\n\nTwo.\n",
    );
    for name in ["refunds", "returns"] {
        note(
            &p,
            &format!("docs/spec/concepts/{name}.md"),
            "",
            &format!("# {name}\n\n{LONG}\n### Requirement: Refunds\n"),
        );
    }
    note(
        &p,
        "docs/spec/decisions/d1.md",
        "",
        &format!("- **D1 — Old, superseded by D9.** Text.\n{LONG}"),
    );
    note(
        &p,
        "docs/spec/decisions/d2.md",
        "",
        &format!("# D2 — New\n\n## Superseded alternatives\n\n{LONG}two\n"),
    );
    note(
        &p,
        "docs/spec/concepts/gone.md",
        "applies: src/gone\n",
        &format!("# Gone\n\n{LONG}"),
    );
    let mut before = BTreeMap::new();
    snapshot(&p.join("docs"), &mut before);

    let v = tidy(&p);
    assert_eq!(v["v"], 1);
    assert_eq!(
        v["folders"],
        json!([
            {"folder": ".", "files": 1},
            {"folder": "concepts", "files": 5},
            {"folder": "decisions", "files": 2},
        ])
    );
    assert_eq!(v["tiny"], json!(["docs/spec/concepts/small.md"]));
    assert_eq!(
        v["duplicates"],
        json!([{
            "what": "### Requirement: Refunds",
            "files": ["docs/spec/concepts/refunds.md", "docs/spec/concepts/returns.md"],
        }])
    );
    assert_eq!(v["superseded"], json!(["docs/spec/decisions/d1.md"]));
    assert_eq!(
        v["dead"],
        json!([{"note": "docs/spec/concepts/gone.md", "key": "applies", "entry": "src/gone"}])
    );

    let text = spec(&p, &["tidy"], &[]);
    assert_eq!(text.code, 0, "{}", text.stderr);
    for line in [
        "tiny\tdocs/spec/concepts/small.md\n",
        "superseded\tdocs/spec/decisions/d1.md\n",
        "dead\tdocs/spec/concepts/gone.md\tapplies\tsrc/gone\n",
    ] {
        assert!(text.text().contains(line), "{}", text.text());
    }
    let mut after = BTreeMap::new();
    snapshot(&p.join("docs"), &mut after);
    assert_eq!(before, after);
}

#[test]
fn two_notes_with_the_same_body_are_duplicates() {
    let p = clean("tidy-body");
    for name in ["a", "b"] {
        note(&p, &format!("docs/spec/concepts/{name}.md"), "", LONG);
    }
    assert_eq!(
        tidy(&p)["duplicates"],
        json!([{
            "what": "same body",
            "files": ["docs/spec/concepts/a.md", "docs/spec/concepts/b.md"],
        }])
    );
}

#[test]
fn a_clean_tree_gives_empty_lists() {
    let v = tidy(&clean("tidy-clean"));
    for key in ["tiny", "duplicates", "superseded", "dead"] {
        assert_eq!(v[key], json!([]), "{key}: {v}");
    }
    assert!(v.get("diagnostics").is_none(), "{v}");
}

#[test]
fn without_git_tidy_says_dead_paths_were_not_checked() {
    let p = project("tidy-nogit");
    note(&p, "docs/spec/concepts/a.md", "code: src/gone\n", LONG);
    let v = tidy(&p);
    assert_eq!(v["dead"], json!([]));
    assert_eq!(v["diagnostics"][0]["code"], "dead_paths_skipped", "{v}");
    let text = spec(&p, &["tidy"], &[]).text();
    assert!(text.contains("Dead path check skipped"), "{text}");
}

#[test]
fn a_spec_root_in_a_subfolder_has_the_dead_entries_check_drift_has() {
    let p = vibe_core::testscratch::scratch("vibe-spec-test", "tidy-subroot");
    let app = p.join("app");
    note(&app, "docs/spec/concepts/live.md", "code: src\n", LONG);
    note(&app, "docs/spec/concepts/gone.md", "code: src/gone\n", LONG);
    write(&app, "src/a.rs", "\n");
    common::git(&p, "2026-01-15T12:00:00Z", &["init", "-q"]);
    common::git(&p, "2026-01-15T12:00:00Z", &["add", "-A"]);
    assert_eq!(
        tidy(&app)["dead"],
        json!([{"note": "docs/spec/concepts/gone.md", "key": "code", "entry": "src/gone"}])
    );
    let drift = spec(&app, &["check-drift"], &[]);
    let said = format!("{}{}", drift.text(), drift.stderr);
    assert!(said.contains("src/gone"), "{said}");
    assert!(!said.contains("live.md"), "{said}");
}

#[test]
fn a_stored_branch_without_its_code_skips_the_dead_path_check() {
    let p = vibe_core::testscratch::scratch("vibe-spec-test", "tidy-off-branch");
    let (code, store) = (p.join("code"), p.join("store"));
    write(&code, "src/a.rs", "\n");
    let at = "2026-01-15T12:00:00Z";
    common::git(&code, at, &["init", "-q", "-b", "main"]);
    common::git(&code, at, &["add", "-A"]);
    common::git(&code, at, &["commit", "-qm", "one"]);
    common::git(&code, at, &["branch", "topic"]);
    let env = [("VIBE_STORE", store.to_str().unwrap())];
    let init = spec(&code, &["project", "init", "--mode", "global-first"], &env);
    assert_eq!(init.code, 0, "{}", init.stderr);
    common::git(&code, at, &["checkout", "-q", "topic"]);
    let init = spec(&code, &["branch", "init", "topic", "--from", "main"], &env);
    assert_eq!(init.code, 0, "{}", init.stderr);
    let root = spec(&code, &["root"], &env).text().trim_end().to_owned();
    note(
        Path::new(&root),
        "concepts/a.md",
        "code: src/only-on-topic\n",
        LONG,
    );
    common::git(&code, at, &["checkout", "-q", "main"]);

    let out = spec(&code, &["--branch", "topic", "tidy", "--json"], &env);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["dead"], json!([]), "{v}");
    assert_eq!(v["diagnostics"][0]["code"], "dead_paths_skipped", "{v}");
}
