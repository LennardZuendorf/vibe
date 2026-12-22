#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! The house rules (D58): in every supported agent after an install, current after an
//! upgrade, gone after an uninstall, and never at the cost of the user's own text.
mod cmd_support;
mod common;
use std::fs;

use cmd_support::*;
use common::{Home, Out};
use vibe::store::house::RULES;

const STORE: &str = ".config/vibe/AGENTS.md";
const MINE: &str = "# Mine\n\nUse tabs.\n";
/// Claude and Codex take a copy; OpenCode reads the store's file.
const PLACES: [&str; 3] = [".claude/CLAUDE.md", ".codex/AGENTS.md", STORE];

fn assert_ok(out: &Out) {
    assert_eq!(out.code, 0, "{}\n{}", out.text(), out.stderr);
}

fn text(home: &Home, rel: &str) -> String {
    fs::read_to_string(home.path(rel)).unwrap()
}

fn installed(name: &str) -> Home {
    let home = Home::real_shaped(name);
    common::fake_claude(&home);
    common::fake_host(&home, "codex");
    fs::create_dir_all(home.path(".config/vibe")).unwrap();
    fs::write(home.path(STORE), MINE).unwrap();
    let kit = toolkit(&home);
    assert_ok(&install(&home, &kit, &[]));
    home
}

fn assert_everywhere(home: &Home) {
    for rel in PLACES {
        let t = text(home, rel);
        assert_eq!(t.matches(RULES).count(), 1, "{rel}:\n{t}");
        assert_eq!(t.matches(MINE).count(), 1, "{rel}:\n{t}");
    }
}

#[test]
fn an_install_delivers_them_and_an_uninstall_removes_them() {
    let home = installed("house-install");
    assert_everywhere(&home);
    // The first sync also serves an agent whose program is absent; the second has no news.
    assert_ok(&home.vibe(&["config", "sync"], &[]));
    let out = home.vibe(&["config", "sync"], &[]);
    assert_ok(&out);
    assert!(!out.text().contains("AGENTS.md"), "{}", out.text());
    let dry = home.vibe(&["uninstall", "--dry-run"], &[]);
    assert!(dry.text().contains(STORE), "{}", dry.text());
    assert_everywhere(&home);
    assert_ok(&home.vibe(&["uninstall"], &[]));
    assert_eq!(text(&home, STORE), MINE);
    for rel in &PLACES[..2] {
        let left = fs::read_to_string(home.path(rel)).unwrap_or_default();
        assert!(!left.contains("House rules"), "{rel}:\n{left}");
    }
}

#[test]
fn removing_one_agent_keeps_them_for_the_others() {
    let home = installed("house-one");
    assert_everywhere(&home);
    assert_ok(&home.vibe(&["uninstall", "--codex"], &[]));
    assert!(text(&home, STORE).contains(RULES));
    assert!(text(&home, ".claude/CLAUDE.md").contains(RULES));
    assert!(
        !fs::read_to_string(home.path(".codex/AGENTS.md"))
            .unwrap_or_default()
            .contains("House rules")
    );
}

/// What an older vibe left: its own rules in the region, or no region at all.
#[test]
fn the_next_session_or_sync_updates_an_older_page() {
    for (old, how) in [
        (
            Some("# House rules\n\nOld.\n"),
            &["hook", "session-start"][..],
        ),
        (None, &["hook", "session-start"]),
        (Some("# House rules\n\nOld.\n"), &["config", "sync"]),
        (None, &["config", "sync"]),
    ] {
        let home = installed("house-upgrade");
        let before = match old {
            Some(body) => {
                vibe_core::markers::upsert(MINE, vibe_core::markers::Style::Html, "house", body)
                    .unwrap()
            }
            None => MINE.to_string(),
        };
        fs::write(home.path(STORE), before).unwrap();
        assert_ok(&home.vibe(how, &[]));
        assert_everywhere(&home);
        assert!(!text(&home, STORE).contains("Old."));
        let again = home.vibe(&["hook", "session-start"], &[]);
        assert_eq!(again.text(), "", "the next session has nothing to say");
    }
}

#[test]
fn an_edit_inside_the_page_is_replaced_and_said() {
    let home = installed("house-edit");
    replace_in(&home, STORE, "Read first", "Read last");
    let out = home.vibe(&["config", "sync"], &[]);
    assert_ok(&out);
    assert!(
        out.text().contains("write your own rules outside"),
        "{}",
        out.text()
    );
    assert_everywhere(&home);
}

#[test]
fn a_linked_store_file_is_never_written() {
    let home = installed("house-link");
    let dotfile = home.path("dotfiles.md");
    fs::write(&dotfile, MINE).unwrap();
    fs::remove_file(home.path(STORE)).unwrap();
    std::os::unix::fs::symlink(&dotfile, home.path(STORE)).unwrap();
    let out = home.vibe(&["config", "sync"], &[]);
    assert_ok(&out);
    assert!(out.text().contains("is a link"), "{}", out.text());
    assert_eq!(fs::read_to_string(&dotfile).unwrap(), MINE);
    for rel in &PLACES[..2] {
        assert!(text(&home, rel).contains(RULES), "{rel}");
    }
    assert_ok(&home.vibe(&["uninstall"], &[]));
    assert_eq!(fs::read_to_string(&dotfile).unwrap(), MINE);
}

#[test]
fn broken_markers_are_refused_and_nothing_is_lost() {
    let home = installed("house-broken");
    replace_in(&home, STORE, "<!-- vibe:house:end -->\n", "");
    let before = text(&home, STORE);
    let out = home.vibe(&["config", "sync"], &[]);
    assert_eq!(out.code, 1, "{}", out.text());
    assert!(out.text().contains("has no end marker"), "{}", out.text());
    assert_eq!(text(&home, STORE), before);
}
