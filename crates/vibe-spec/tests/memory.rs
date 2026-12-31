#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Lessons as entries: parsing, the three places, `memory learn` and `memory for`.
mod common;

use vibe_spec::memory::{Level, parse};

#[test]
fn entry_fields_are_read() {
    let text = "---\ntype: lessons\n---\n\n### Quote it, always\n**Rule:** Quote.\n**Level:** must\n**Agents:** a, b\n**Colour:** red\n**Applies:** src/**\n";
    let all = parse("lessons/x.md", text.as_bytes());
    assert_eq!(all.len(), 1);
    let e = &all[0];
    assert_eq!(e.id, "quote-it-always");
    assert_eq!(e.rule.as_deref(), Some("Quote."));
    assert_eq!(e.level, Level::Must);
    assert_eq!(e.agents, ["a", "b"]);
    assert_eq!(e.applies, ["src/**"]);
    assert_eq!(e.unknown, ["Colour"]);
    assert!(e.tags.is_empty());
    assert_eq!(e.file, "lessons/x.md");
    assert!(text[e.block.clone()].starts_with("### Quote it"));
}

#[test]
fn commented_and_fenced_headings_are_not_lessons() {
    let text = "# L\n\n<!--\n### No\n-->\n\n```\n### No\n```\n\n### Yes\n**Rule:** A.\n";
    let all = parse("lessons.md", text.as_bytes());
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].title, "Yes");
}
