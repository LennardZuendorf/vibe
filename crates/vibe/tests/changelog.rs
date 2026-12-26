//! The changelog's standing `## [Unreleased]` heading (vibe#255).
//!
//! `docs/release.md` §1 says twice to keep it: a new `## [<NEW>] — YYYY-MM-DD` section
//! goes *directly under* `## [Unreleased]`, and the heading stays above it. Two cuts
//! broke that the same way — v0.7.0 and v0.9.0 both shipped without the heading, so the
//! next PR that needed an `[Unreleased]` entry had nowhere to write one, and the stale
//! `[Unreleased]:` compare ref made the unreleased diff point at a release four versions
//! old. A runbook step is a note, not a gate; these tests are the gate.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn changelog() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} readable: {e}", path.display()))
}

/// The `## [x]` section titles, in file order, without the brackets.
fn headings(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("## [")?;
            Some(rest[..rest.find(']')?].to_string())
        })
        .collect()
}

/// A section title's version: the first word, when it looks like one.
fn version(title: &str) -> Option<&str> {
    let first = title.split_whitespace().next()?;
    let parts: Vec<&str> = first.split('.').collect();
    let numeric = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    numeric.then_some(first)
}

/// The link definitions at the foot of the file: `[x]: url`.
fn refs(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix('[')?;
            let (label, url) = rest.split_once("]: ")?;
            Some((label.to_string(), url.trim().to_string()))
        })
        .collect()
}

#[test]
fn the_first_section_is_unreleased() {
    let titles = headings(&changelog());
    assert_eq!(
        titles.first().map(String::as_str),
        Some("Unreleased"),
        "CHANGELOG.md must open with `## [Unreleased]` above every released section \
         (docs/release.md §1): a cut that replaces the heading leaves the next PR \
         with nowhere to write its entry"
    );
}

#[test]
fn the_unreleased_ref_compares_the_newest_release_to_head() {
    let text = changelog();
    let newest = match headings(&text).iter().find_map(|title| version(title)) {
        Some(v) => v.to_string(),
        None => panic!("a released section, e.g. `## [0.9.0] — YYYY-MM-DD`"),
    };
    let url = match refs(&text).get("Unreleased").cloned() {
        Some(u) => u,
        None => panic!("a `[Unreleased]:` link definition at the foot of CHANGELOG.md"),
    };
    let want = format!("compare/v{newest}...HEAD");
    assert!(
        url.ends_with(&want),
        "`[Unreleased]:` must compare the newest release to HEAD (`…{want}`), \
         it reads {url:?} — a stale ref shows the unreleased diff against an old tag"
    );
}

#[test]
fn every_version_section_has_a_link_definition() {
    let text = changelog();
    let refs = refs(&text);
    let missing: Vec<String> = headings(&text)
        .iter()
        .filter_map(|title| version(title))
        .filter(|v| !refs.contains_key(*v))
        .map(|v| format!("[{v}]"))
        .collect();
    assert!(
        missing.is_empty(),
        "every `## [x.y.z]` section needs its `[x.y.z]:` link definition; missing {}",
        missing.join(", ")
    );
}
