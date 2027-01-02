#![allow(clippy::unwrap_used, clippy::expect_used)]
// vibe-spec: literal-file
//! `vibe-spec spec for`: which notes cover a path.
mod common;

use common::{Out, project, spec, write};
use serde_json::{Value, json};
use std::path::Path;
use vibe_core::testscratch::Scratch;

fn note(root: &Path, rel: &str, front: &str, body: &str) {
    write(root, rel, &format!("---\n{front}\n---\n{body}"));
}

fn fixture(name: &str) -> Scratch {
    let p = project(name);
    seed(&p, "docs/spec");
    p
}

fn seed(p: &Path, root: &str) {
    let at = |rel: &str| format!("{root}/{rel}");
    note(
        p,
        &at("product.md"),
        "type: hub",
        "# Product\n\n[d](decisions/d2-hub-only.md)\n",
    );
    note(p, &at("tech.md"), "type: hub", "# Tech\n");
    note(
        p,
        &at("contexts/billing/README.md"),
        "type: context\ncode: src/billing, src/shared.rs",
        "```\n# not the title\n```\n# Billing\n\nSee [refunding](../../concepts/refunding.md#why).\n",
    );
    note(
        p,
        &at("contexts/billing/refunds.md"),
        "type: capability",
        "No heading. [money](../../decisions/d1-money.md) `[no](../../decisions/d2-hub-only.md)`\n",
    );
    note(
        p,
        &at("contexts/ledger/README.md"),
        "type: context\ncode: [src/shared.rs]",
        "Ledger words.\n",
    );
    note(
        p,
        &at("areas/money.md"),
        "type: area\ncode: src/billing",
        "# Money\n",
    );
    note(
        p,
        &at("areas/refund-file.md"),
        "type: area\ncode: src/billing/refund.rs",
        "# Refund file\n",
    );
    note(
        p,
        &at("tech/rust.md"),
        "type: tech\napplies: \"**/*.rs\"",
        "# Rust\n",
    );
    note(p, &at("decisions/d1-money.md"), "type: decision", "# D1\n");
    note(
        p,
        &at("decisions/d2-hub-only.md"),
        "type: decision",
        "# D2\n",
    );
    note(
        p,
        &at("concepts/refunding.md"),
        "type: concept",
        "# Refunding\n",
    );
    note(
        p,
        &at("features/demo/tech.md"),
        "type: feature\ncode: src",
        "# Demo\n",
    );
}

fn answer(out: &Out) -> Value {
    assert_eq!(out.code, 0, "{}", out.stderr);
    serde_json::from_slice(&out.stdout).unwrap()
}

fn lookup(cwd: &Path, paths: &[&str]) -> Value {
    let mut args = vec!["for", "--json"];
    args.extend(paths);
    answer(&spec(cwd, &args, &[]))
}

fn paths_of(v: &Value) -> Vec<&str> {
    v["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["path"].as_str().unwrap())
        .collect()
}

#[test]
fn order_is_context_capabilities_then_specificity() {
    let p = fixture("lookup-order");
    let v = lookup(&p, &["src/billing/refund.rs"]);
    assert_eq!(
        paths_of(&v),
        [
            "docs/spec/contexts/billing/README.md",
            "docs/spec/contexts/billing/refunds.md",
            "docs/spec/areas/refund-file.md",
            "docs/spec/areas/money.md",
            "docs/spec/tech/rust.md",
            "docs/spec/product.md",
            "docs/spec/tech.md",
            "docs/spec/concepts/refunding.md",
            "docs/spec/decisions/d1-money.md",
        ]
    );
    let matched: Vec<&Value> = v["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| &n["matched"])
        .collect();
    assert_eq!(*matched[0], json!(["src/billing"]));
    assert_eq!(*matched[1], json!(["src/billing"]));
    assert_eq!(*matched[4], json!(["**/*.rs"]));
    assert_eq!(*matched[5], json!(["always"]));
    assert_eq!(
        *matched[7],
        json!(["linked from docs/spec/contexts/billing/README.md"])
    );
    assert_eq!(
        *matched[8],
        json!(["linked from docs/spec/contexts/billing/refunds.md"])
    );
    assert_eq!(v["unowned"], json!([]));
}

#[test]
fn a_shared_file_lists_both_contexts() {
    let p = fixture("lookup-shared");
    let v = lookup(&p, &["src/shared.rs"]);
    assert_eq!(
        paths_of(&v)[..3],
        [
            "docs/spec/contexts/billing/README.md",
            "docs/spec/contexts/billing/refunds.md",
            "docs/spec/contexts/ledger/README.md",
        ]
    );
}

#[test]
fn an_unmatched_path_says_so() {
    let p = fixture("lookup-unmatched");
    let out = spec(&p, &["for", "src/other.rs", "src/billing/a.rs"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let text = out.text();
    assert!(
        text.contains("no context owns this path: src/other.rs\n"),
        "{text}"
    );
    assert!(!text.contains("path: src/billing/a.rs"), "{text}");
    assert!(text.contains("docs/spec/tech/rust.md — Rust (**/*.rs)\n"));
    let none = project("lookup-no-contexts");
    note(&none, "docs/spec/product.md", "type: hub", "# Product\n");
    assert_eq!(
        spec(&none, &["for", "a.rs"], &[]).text(),
        "docs/spec/product.md — Product (always)\nno context owns this path: a.rs\n"
    );
}

#[test]
fn a_text_line_names_the_note_its_title_and_what_matched() {
    let p = fixture("lookup-text");
    let text = spec(&p, &["for", "src/shared.rs"], &[]).text();
    for line in [
        "docs/spec/contexts/billing/README.md — Billing (src/shared.rs)",
        "docs/spec/contexts/billing/refunds.md — refunds (src/shared.rs)",
        "docs/spec/contexts/ledger/README.md — ledger (src/shared.rs)",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
}

#[test]
fn a_path_that_does_not_exist_is_looked_up() {
    let p = fixture("lookup-paths");
    let want = lookup(&p, &["src/billing/x.rs"]);
    assert_eq!(want["paths"], json!(["src/billing/x.rs"]));
    let absolute = p.join("src/billing/x.rs");
    for spelled in [
        "./src/billing/x.rs",
        "src/billing/x.rs/",
        "src\\billing\\x.rs",
        "src/none/../billing/x.rs",
        absolute.to_str().unwrap(),
    ] {
        assert_eq!(lookup(&p, &[spelled]), want, "{spelled}");
    }
    std::fs::create_dir_all(p.join("src/billing")).unwrap();
    assert_eq!(lookup(&p.join("src"), &["billing/x.rs"]), want);
    for outside in ["../x.rs", "/elsewhere/x.rs", ".", ""] {
        let out = spec(&p, &["for", outside], &[]);
        assert_eq!(out.code, 2, "{outside:?}: {}", out.text());
        assert!(out.stdout.is_empty(), "{outside:?}: {}", out.text());
        assert!(!out.stderr.is_empty(), "{outside:?}");
    }
    assert_eq!(spec(&p, &["for"], &[]).code, 2);
}

#[test]
fn json_answer_has_the_contract_keys() {
    let p = fixture("lookup-json");
    let out = spec(&p, &["for", "--json", "src/other.txt"], &[]);
    let v = answer(&out);
    assert_eq!(v["v"], 1);
    assert_eq!(v["unowned"], json!(["src/other.txt"]));
    assert_eq!(v["notes"][0]["title"], "Product");
    #[cfg(unix)]
    common::assert_spec_json("for", out.text().trim_end());
}

#[test]
fn no_spec_root_exits_3() {
    let p = project("lookup-none");
    let out = spec(&p, &["for", "a.rs"], &[]);
    assert_eq!(out.code, 3, "{}", out.stderr);
}

#[test]
fn a_stored_spec_root_is_looked_up_from_the_code_checkout() {
    let p = vibe_core::testscratch::scratch("vibe-spec-test", "lookup-global");
    let (code, store) = (p.join("code"), p.join("store"));
    std::fs::create_dir_all(&code).unwrap();
    let git = std::process::Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&code)
        .status()
        .unwrap();
    assert!(git.success());
    let env = [("VIBE_STORE", store.to_str().unwrap())];
    let init = spec(&code, &["project", "init", "--mode", "global-first"], &env);
    assert_eq!(init.code, 0, "{}", init.stderr);
    let root = spec(&code, &["root"], &env).text().trim_end().to_owned();
    note(
        Path::new(&root),
        "contexts/billing/README.md",
        "type: context\ncode: src",
        "# Billing\n",
    );
    let v = answer(&spec(&code, &["for", "--json", "src/a.rs"], &env));
    assert_eq!(
        paths_of(&v),
        ["contexts/billing/README.md", "product.md", "tech.md"].map(|n| format!("{root}/{n}"))
    );
}

#[test]
fn from_a_nested_checkout_a_relative_path_starts_at_the_selected_root() {
    let p = fixture("lookup-nested");
    std::fs::create_dir_all(p.join("wt/.git")).unwrap();
    let root = p.to_str().unwrap();
    let out = spec(
        &p.join("wt"),
        &["--checkout", root, "for", "--json", "src/a.rs"],
        &[],
    );
    assert_eq!(answer(&out)["paths"], json!(["src/a.rs"]));
}

#[test]
fn a_spec_root_in_a_subfolder_is_looked_up_from_its_project() {
    let p = vibe_core::testscratch::scratch("vibe-spec-test", "lookup-subroot");
    let app = p.join("app");
    note(
        &app,
        "docs/spec/contexts/billing/README.md",
        "type: context\ncode: src",
        "# Billing\n",
    );
    write(&app, "src/a.rs", "\n");
    common::git(&p, "2026-01-15T12:00:00Z", &["init", "-q"]);
    common::git(&p, "2026-01-15T12:00:00Z", &["add", "-A"]);
    let v = lookup(&app, &["src/a.rs"]);
    assert_eq!(v["paths"], json!(["src/a.rs"]));
    assert_eq!(paths_of(&v), ["docs/spec/contexts/billing/README.md"]);
    assert_eq!(v["unowned"], json!([]));
    assert_eq!(lookup(&app.join("src"), &["a.rs"]), v);
}

#[test]
fn a_folder_is_owned_by_a_glob_over_its_contents() {
    let p = project("lookup-folder-glob");
    note(
        &p,
        "docs/spec/contexts/billing/README.md",
        "type: context\ncode: src/billing/**",
        "# Billing\n",
    );
    write(&p, "src/billing/a.rs", "\n");
    let v = lookup(&p, &["src/billing"]);
    assert_eq!(paths_of(&v), ["docs/spec/contexts/billing/README.md"]);
    assert_eq!(v["unowned"], json!([]));
}

#[cfg(unix)]
#[test]
fn an_in_project_symlink_is_looked_up_as_its_target() {
    let p = fixture("lookup-symlink");
    write(&p, "src/billing/a.rs", "\n");
    std::os::unix::fs::symlink("billing", p.join("src/link")).unwrap();
    let target = lookup(&p, &["src/billing/a.rs"]);
    assert!(
        paths_of(&target).contains(&"docs/spec/contexts/billing/README.md"),
        "{target}"
    );
    let linked = lookup(&p, &["src/link/a.rs"]);
    assert_eq!(
        linked, target,
        "a link inside the project resolves to its target"
    );
    assert_eq!(linked["unowned"], json!([]));
}

#[cfg(unix)]
#[test]
fn a_symlink_that_leaves_the_project_is_refused() {
    let p = fixture("lookup-symlink-out");
    let outside = vibe_core::testscratch::scratch("vibe-spec-test", "lookup-outside");
    write(&outside, "a.rs", "\n");
    write(&p, "src/keep.rs", "\n");
    std::os::unix::fs::symlink(&outside, p.join("src/out")).unwrap();
    for path in ["src/out/a.rs", "../x.rs"] {
        let out = spec(&p, &["for", path], &[]);
        assert_eq!(out.code, 2, "{path}: {}", out.text());
        assert!(
            out.stderr.contains("outside the project"),
            "{path}: {}",
            out.stderr
        );
    }
}
