//! The house rules: one page vibe keeps in a managed region of the store's `AGENTS.md`
//! (D58). Every host gets it with the rest of that file. Text outside the region is the
//! user's and never changes.
use std::fs;

use vibe_core::markers::{self, Style};

use super::Store;
use crate::paths::{Harness, Paths};
use crate::plan::{Note, PlanItem, Projection};

/// The marker owner of the region.
pub const OWNER: &str = "house";

/// The page itself.
pub const RULES: &str = include_str!("house-rules.md");

/// `text` with the current rules in their region.
pub fn apply(text: &str) -> Result<String, String> {
    markers::upsert(text, Style::Html, OWNER, RULES).map_err(|e| e.to_string())
}

fn write(paths: &Paths, text: String) -> PlanItem {
    let path = paths.store_agents();
    PlanItem::FileWrite {
        harness: Harness::Claude,
        show: path.display().to_string(),
        path,
        bytes: text.into_bytes(),
    }
}

fn is_link(paths: &Paths) -> bool {
    fs::symlink_metadata(paths.store_agents()).is_ok_and(|m| m.file_type().is_symlink())
}

/// Brings the region up to date in the loaded `store`, and plans the write when the file
/// differs. A linked file is a read-only input: its text gets the rules in memory, so the
/// hosts that take a copy have them, and a note names the hosts that read the file itself.
pub fn refresh(paths: &Paths, store: &mut Store) -> Projection {
    let mut p = Projection::default();
    let file = paths.store_agents();
    let Ok(current) = String::from_utf8(store.raw.0[1].clone()) else {
        // `load` already noted it.
        return p;
    };
    let next = match apply(&current) {
        Ok(next) => next,
        Err(e) => {
            p.notes
                .push(Note::Refused(format!("{}: {e}", file.display())));
            return p;
        }
    };
    if next == current {
        return p;
    }
    store.instructions = Some(next.clone());
    if is_link(paths) {
        store.notes.push(format!(
            "{} is a link, so vibe does not write the house rules into it; OpenCode reads that file and will not have them",
            file.display()
        ));
        return p;
    }
    if let Ok(Some(old)) = markers::find(&current, Style::Html, OWNER)
        && !markers::intact(&old)
    {
        p.notes.push(Note::Info(format!(
            "{}: edited inside the house rules \u{2014} replaced; write your own rules outside the markers",
            file.display()
        )));
    }
    store.raw.0[1] = next.clone().into_bytes();
    p.items.push(write(paths, next));
    p
}

/// Plans the removal of the region; the user's text stays. A linked, missing or unreadable
/// file is left alone.
pub fn remove(paths: &Paths) -> Projection {
    let mut p = Projection::default();
    if is_link(paths) {
        return p;
    }
    let Ok(text) = fs::read_to_string(paths.store_agents()) else {
        return p;
    };
    match markers::remove(&text, Style::Html, OWNER) {
        Ok(next) if next != text => p.items.push(write(paths, next)),
        Ok(_) => {}
        Err(e) => p.notes.push(Note::Refused(format!(
            "{}: {e}",
            paths.store_agents().display()
        ))),
    }
    p
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn the_page_stays_within_its_budget() {
        let words = RULES
            .lines()
            .filter(|l| !l.starts_with("<!--"))
            .flat_map(str::split_whitespace)
            .count();
        assert!((150..=300).contains(&words), "{words} words");
    }

    #[test]
    fn the_region_leaves_the_users_text_alone() {
        for mine in ["", "# Mine\n\nUse tabs.\n", "one\r\ntwo\r\n"] {
            let with = apply(mine).unwrap();
            assert!(with.starts_with(mine) && with.contains("House rules"));
            assert_eq!(apply(&with).unwrap(), with, "stable");
            assert_eq!(markers::remove(&with, Style::Html, OWNER).unwrap(), mine);
        }
    }
}
