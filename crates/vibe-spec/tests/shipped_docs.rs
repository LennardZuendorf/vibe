#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A spec root written the way the shipped spec skill teaches must pass the validator.
mod common;
use common::{project, repo, spec, write};
use std::fs;
use std::path::Path;
use vibe_core::testscratch::Scratch;

fn doc(rel: &str) -> String {
    fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn root(name: &str) -> Scratch {
    let p = project(name);
    let out = spec(&p, &["init"], &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    p
}

/// The first `fence` block after the line `heading`.
fn fenced(text: &str, heading: &str, fence: &str) -> String {
    let mut lines = text.lines().skip_while(|l| !l.contains(heading)).skip(1);
    let open = lines
        .find(|l| l.starts_with(fence))
        .unwrap_or_else(|| panic!("no {fence} block under {heading}"));
    assert!(
        !open[fence.len()..].starts_with('`'),
        "{heading}: longer fence"
    );
    let close = fence.trim_end_matches(|c: char| c != '`');
    let body: Vec<&str> = lines.take_while(|l| *l != close).collect();
    assert!(!body.is_empty(), "{heading}: empty example");
    body.join("\n") + "\n"
}

/// Replaces every `open…close` placeholder with `word`.
fn fill(text: &str, open: char, close: char, word: &str) -> String {
    let mut parts = text.split(open);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        match part.split_once(close) {
            Some((inner, rest)) if !inner.contains('\n') => {
                out.push_str(word);
                out.push_str(rest);
            }
            _ => {
                out.push(open);
                out.push_str(part);
            }
        }
    }
    out
}

fn assert_clean(p: &Path) {
    let out = spec(p, &["validate"], &[]);
    let report = format!("{}{}", out.text(), out.stderr);
    assert_eq!(out.code, 0, "{report}");
    assert!(
        !report.contains("WARN") && !report.contains("ERROR"),
        "{report}"
    );
}

#[test]
fn the_lesson_example_validates_and_is_found_by_its_tag() {
    for (name, heading) in [
        ("memory/SKILL.md", "## Format"),
        ("spec/reference/lessons.md", "## Template"),
    ] {
        let p = root("lesson-example");
        let example = fenced(&doc(name), heading, "```");
        let filled: String = example
            .lines()
            .map(|l| match l.starts_with("**Tags:**") {
                true => "**Tags:** roundtrip".to_string(),
                false => fill(&l.replace("YYYY-MM-DD", "2026-10-24"), '<', '>', "filled"),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let lessons = p.join("docs/spec/lessons.md");
        let before = fs::read_to_string(&lessons).unwrap();
        fs::write(&lessons, format!("{before}\n{filled}\n")).unwrap();
        let report = spec(&p, &["validate"], &[]).text();
        assert!(!report.contains("roundtrip"), "{report}");
        assert!(!report.contains("lessons"), "{report}");
        let found = spec(&p, &["lessons-for", "roundtrip"], &[]);
        assert!(
            found.text().contains("**Tags:** roundtrip"),
            "{}",
            found.text()
        );
    }
}

#[test]
fn a_root_built_from_the_templates_and_examples_validates_clean() {
    let p = root("templates");
    let template = |name: &str, feature: &str| {
        let text = doc(&format!("spec/reference/templates/{name}.md"))
            .replace("{name}", feature)
            .replace("{Name}", "Demo")
            .replace("{topic}", "demo")
            .replace("{YYYY-MM-DD}", "2026-10-24");
        fill(&text, '{', '}', "filled")
    };
    for kind in ["product", "tech", "plan"] {
        let demo = template(&format!("feature-{kind}"), "demo");
        write(&p, &format!("docs/spec/features/demo/{kind}.md"), &demo);
        let other = demo.replace("demo", "example").replace("filled", "other");
        write(&p, &format!("docs/spec/features/example/{kind}.md"), &other);
    }
    write(
        &p,
        "docs/spec/features/demo/research.md",
        &template("research", "demo"),
    );
    let plan = fenced(
        &doc("spec/reference/feature-docs.md"),
        "## Example (feature plan)",
        "````",
    );
    write(&p, "docs/spec/features/example/plan.md", &plan);
    assert_clean(&p);
    assert_eq!(spec(&p, &["check-drift"], &[]).code, 0);
    // A merge block left live in a template would be promoted from every new feature.
    let merges = spec(&p, &["scan-merges", "demo"], &[]).text();
    assert!(!merges.contains("features/demo"), "{merges}");

    let tokens = fenced(
        &doc("spec/reference/design.md"),
        "Example — token",
        "```yaml",
    );
    write(
        &p,
        "docs/spec/design.md",
        &format!("{tokens}\n# Design\n\nProse.\n"),
    );
    assert_clean(&p);
}

#[test]
fn the_layered_example_validates_strictly() {
    let p = root("layered-example");
    let (mut target, mut block, mut written) = (None::<(String, bool)>, None::<String>, 0);
    for line in doc("spec/reference/layered.md").lines() {
        if let Some(body) = &mut block {
            if line != "```" {
                body.push_str(line);
                body.push('\n');
                continue;
            }
            let (path, append) = target.take().unwrap();
            let rel = format!("docs/spec/{path}");
            let before = append.then(|| fs::read_to_string(p.join(&rel)).unwrap());
            write(
                &p,
                &rel,
                &(before.unwrap_or_default() + &block.take().unwrap()),
            );
            written += 1;
        } else if let Some((head, rest)) = line.split_once("`<root>/") {
            if head.is_empty() || head == "Add to " {
                let path = rest.split('`').next().unwrap();
                target = Some((path.to_string(), !head.is_empty()));
            }
        } else if line == "```markdown" && target.is_some() {
            block = Some(String::new());
        }
    }
    assert!(written >= 3, "only {written} examples written");
    let out = spec(&p, &["validate", "--strict", "--json"], &[]);
    assert_eq!(out.code, 0, "{}", out.text());
    // Strict mode exits 0 only without findings.
    assert!(out.text().contains("\"findings\":[]"), "{}", out.text());
    // Control: the validator does see a topic file placed at the root.
    let topic = "---\ntype: tech-topic\nupdated: 2026-10-24\n---\n# Storage\n";
    write(&p, "docs/spec/tech-storage.md", topic);
    let out = spec(&p, &["validate", "--strict", "--json"], &[]);
    let report = out.text();
    let findings = report.split("\"findings\":").nth(1).unwrap_or_default();
    assert!(
        findings
            .split("\"layout\"")
            .next()
            .unwrap_or_default()
            .contains("SF30"),
        "{report}"
    );
}

fn assert_strictly_clean(p: &Path) {
    let out = spec(p, &["validate", "--strict", "--json"], &[]);
    assert_eq!(out.code, 0, "{}", out.text());
    assert!(out.text().contains("\"findings\":[]"), "{}", out.text());
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn the_example_tree_validates_strictly() {
    let p = project("example-tree");
    copy_tree(&repo().join("spec/reference/example"), &p.join("docs/spec"));
    assert_strictly_clean(&p);
}

fn headings(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("## ")).collect()
}

#[test]
fn each_guide_template_validates_when_filled() {
    let p = root("guide-templates");
    let template = |guide: &str, heading: &str| {
        let text = doc(&format!("spec/reference/{guide}.md"));
        let block = fenced(&text, heading, "```").replace("{YYYY-MM-DD}", "2026-10-24");
        fill(&block, '{', '}', "filled")
    };
    for hub in ["product", "tech", "plan", "design"] {
        let rel = format!("docs/spec/{hub}.md");
        let seeded = fs::read_to_string(p.join(&rel)).unwrap();
        let filled = template(hub, "## Template");
        assert_eq!(headings(&filled), headings(&seeded), "{hub}");
        write(&p, &rel, &filled);
    }
    let notes = [
        ("contexts", "## Template", "contexts/billing/README.md"),
        (
            "contexts",
            "## Capability template",
            "contexts/billing/refunds.md",
        ),
        ("decisions", "## Template", "decisions/use-sqlite.md"),
    ];
    let tech = p.join("docs/spec/tech.md");
    let mut links = fs::read_to_string(&tech).unwrap();
    for (guide, heading, rel) in notes {
        write(&p, &format!("docs/spec/{rel}"), &template(guide, heading));
        links.push_str(&format!("\n- [{rel}]({rel})\n"));
    }
    fs::write(&tech, links).unwrap();
    assert_strictly_clean(&p);
}
