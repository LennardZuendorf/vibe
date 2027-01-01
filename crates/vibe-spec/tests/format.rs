#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{project, spec, write};

#[test]
fn task_3_standalone_previews_both_rules_without_writing() {
    let dir = project("quality-format");
    let path = "docs/spec/product.md";
    let before = "---\ntype: hub\nunknown: retained # comment\nchildren: [a.md, 'b,c.md']\ncode:\n  - src/a.rs\n  - src/b.rs\n---\n\n\n# Product\n- one  \n  continued\n\n| A | B |\n| - | - |\n\n```\na  \n```\n\nEnd";
    write(&dir, path, before);
    let out = spec(&dir, &["format", "--dry-run", "--json", "--", path], &[]);
    assert_eq!(out.code, 0, "{}{}", out.stderr, out.text());
    assert!(out.text().contains("\"status\":\"changed\""));
    assert_eq!(std::fs::read_to_string(dir.join(path)).unwrap(), before);
    let out = spec(&dir, &["format", "--", path], &[]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("unified vibe spec"));
    assert!(!dir.join(".vibe").exists());
    for args in [
        vec!["format", path],
        vec!["format", "--"],
        vec!["fix", "--", path, path],
    ] {
        assert_eq!(spec(&dir, &args, &[]).code, 2, "{args:?}");
    }
}

#[test]
fn task_3_format_refuses_ambiguous_documents() {
    let dir = project("quality-format-skip");
    let path = "docs/spec/product.md";
    for body in [
        "\u{feff}# Product",
        "---\nkey: [unterminated\n---\n# Product",
        "---\ntype: hub\ntype: tech\n---\n# Product",
        "---\ntype: hub\nunknown: {x: 2}\n---\n# Product",
        "---\ntype: hub\nkey: [one,,two]\n---\n# Product",
        "---\ntype: hub\nkey: \"unterminated\n---\n# Product",
        "---\ntype: hub\nkey: value: invalid\n---\n# Product",
        "---\r\ntype: hub\n---\r\n# Product",
        "# Product\n<!-- vibe-spec: literal-file -->\nText",
        "# Product\n<!-- generated file -->\nText",
        "# Product\n```\nUnterminated",
        "# Product\n<!-- unterminated",
    ] {
        write(&dir, path, body);
        let out = spec(&dir, &["format", "--dry-run", "--json", "--", path], &[]);
        assert_eq!(out.code, 1, "{}: {}", body, out.text());
        assert!(out.text().contains("\"status\":\"skipped\""));
        assert_eq!(std::fs::read_to_string(dir.join(path)).unwrap(), body);
    }
    write(
        &dir,
        path,
        &format!("---\ntype: hub\n---\n# Product\n{}", "line\n".repeat(146)),
    );
    let out = spec(&dir, &["format", "--dry-run", "--", path], &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("line budget"));
}

#[test]
fn task_3_only_normalizes_safe_empty_lines_at_eof() {
    let dir = project("quality-format-final-eol");
    let path = "docs/spec/product.md";
    for (body, status) in [
        ("# Product\n\nBody\n\n\n", "changed"),
        ("# Product\r\n\r\nBody\r\n\r\n", "changed"),
        ("# Product\n\n- Item\n\n", "changed"),
        ("# Product\n\n```\nx\n\n", "skipped"),
        ("# Product\n\n    code\n\n", "skipped"),
        ("# Product\n\nHard break  \n\n", "skipped"),
        ("# Product\n\n```\nx\n```\n\n", "changed"),
    ] {
        write(&dir, path, body);
        let out = spec(&dir, &["format", "--dry-run", "--", path], &[]);
        assert!(
            out.text().starts_with(status),
            "{body:?}: {}{}",
            out.text(),
            out.stderr
        );
    }
}

#[test]
fn task_3_global_first_preview_does_not_refresh_or_change_managed_files() {
    use common::git;
    let dir = project("quality-format-global");
    let store = vibe_core::testscratch::scratch("spec-quality", "global-store");
    let env = [("VIBE_STORE", store.to_str().unwrap())];
    let when = "2026-10-24T11:00:00Z";
    git(&dir, when, &["init", "-qb", "main"]);
    write(&dir, "README.md", "# Code\n");
    git(&dir, when, &["add", "--", "README.md"]);
    git(&dir, when, &["commit", "-qm", "base"]);
    let init = spec(&dir, &["project", "init", "--mode", "global-first"], &env);
    assert_eq!(init.code, 0, "{}{}", init.stderr, init.text());
    let resolved = spec(&dir, &["root", "--json"], &env);
    assert_eq!(resolved.code, 0, "{}", resolved.stderr);
    let root: serde_json::Value = serde_json::from_slice(&resolved.stdout).unwrap();
    let path = std::path::Path::new(root["root"].as_str().unwrap()).join("product.md");
    std::fs::write(&path, "---\ntype: hub\n---\n# Product").unwrap();
    let capture = |root: &std::path::Path| {
        fn walk(
            dir: &std::path::Path,
            files: &mut std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
        ) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    walk(&entry.path(), files);
                } else {
                    files.insert(entry.path(), std::fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut files = std::collections::BTreeMap::new();
        walk(root, &mut files);
        files
    };
    write(&dir, "README.md", "# Changed code\n");
    git(&dir, when, &["add", "--", "README.md"]);
    git(&dir, when, &["commit", "-qm", "second"]);
    let before = capture(&store);
    let out = spec(
        &dir,
        &["format", "--dry-run", "--", path.to_str().unwrap()],
        &env,
    );
    assert_eq!(out.code, 0, "{}{}", out.stderr, out.text());
    assert!(out.text().starts_with("changed"));
    assert_eq!(capture(&store), before);
}
