//! The keys of the screen: the help page and the line of hints.
use ratatui_core::style::{Modifier, Style as Look};
use ratatui_core::text::{Line, Span};

use super::rows::{Board, Status};
use super::view::{Pen, cells};
use crate::ui::style::{SMOKE, VOLT, WARN};

/// A key with what it does.
pub(super) type Hint = (&'static str, String);

impl Pen<'_> {
    /// The keys, how a folder gets into the list, and what could not be read.
    pub(super) fn help(&self, board: Option<&Board>) -> Vec<Line<'static>> {
        let glyphs = self.style.glyphs();
        let mut lines = vec![self.rail("Keys", "")];
        for (key, does) in [
            (
                self.pick("\u{2191} \u{2193}  j k", "Up Down j k"),
                "Select a task",
            ),
            ("Enter", "Show all steps of the task"),
            ("Esc", "Go back"),
            ("PgUp PgDn", "Move or scroll a page"),
            ("Home End", "Go to the first or the last line"),
            ("a", "Show or hide idle folders"),
            ("r", "Read everything again now"),
            ("?", "Show or hide this page"),
            ("q  Ctrl-C", "Quit"),
        ] {
            let key = format!("{:1$}{key:<13}", "", self.mark());
            let does = self.cut(does, self.width.saturating_sub(cells(&key)));
            lines.push(vec![Span::raw(key), self.paint(SMOKE, does)].into());
        }
        lines.push(Line::default());
        lines.push(self.rail("Signs", ""));
        for (sign, tone, means) in [
            (glyphs.warn, WARN, "waits for you"),
            (
                Status::Broken.symbol(&glyphs),
                Status::Broken.tone(),
                "broken, waits for you",
            ),
            ("~", VOLT, "active, with the time since the last change"),
            ("=", SMOKE, "no change for a day or more"),
            (self.pending(), SMOKE, "Git has not answered yet"),
            (
                "old",
                SMOKE,
                "Git gave no new answer; the value is from before",
            ),
        ] {
            let sign = format!("{:1$}{sign:<5}", "", self.mark());
            let means = self.cut(means, self.width.saturating_sub(cells(&sign)));
            lines.push(vec![self.paint(tone, sign), Span::raw(means)].into());
        }
        lines.push(Line::default());
        lines.push(self.rail("Folders", ""));
        lines.extend(self.how_folders_get_in());
        let problems = board.map_or(&[][..], |board| &board.problems);
        if !problems.is_empty() {
            lines.push(Line::default());
            lines.push(self.rail("Problems", &problems.len().to_string()));
            for problem in problems {
                lines.extend(self.problem(problem));
            }
        }
        lines
    }

    pub(super) fn how_folders_get_in(&self) -> Vec<Line<'static>> {
        let mut lines = self.paragraph(
            "vibe does not search the disk. It knows the workspaces of `vibe task`, the registered \
             projects, the folders where a flow moved, the folder where you started vibe, and \
             their other Git worktrees.",
        );
        lines.extend(self.paragraph("A missing folder appears after its next flow move."));
        lines
    }

    /// The hints of each page, from the longest to the shortest version.
    pub(super) fn list_keys(&self, show_idle: bool, idle: usize) -> Vec<Vec<Hint>> {
        let arrows = self.pick("\u{2191}\u{2193}", "j k");
        let enter = self.pick("\u{21b5}", "Enter");
        let long = if show_idle {
            "Hide idle".to_string()
        } else {
            format!("Show idle ({idle})")
        };
        let toggle = |text: String| (idle > 0 || show_idle).then_some(("a", text));
        let both = |select: &str, open: &str, idle: Option<Hint>| {
            let mut hints = vec![(arrows, select.to_string()), (enter, open.to_string())];
            hints.extend(idle);
            hints.extend(self.always());
            hints
        };
        vec![
            both("Select", "All steps", toggle(long)),
            both("Select", "Steps", toggle("Idle".to_string())),
            both("", "Steps", toggle("Idle".to_string())),
            self.always().to_vec(),
        ]
    }

    pub(super) fn details_keys(&self) -> Vec<Vec<Hint>> {
        let back = ("Esc", "Back".to_string());
        let other = self.pick("\u{2191}\u{2193}", "j k");
        let mut long = vec![
            back.clone(),
            (other, "Other task".to_string()),
            ("PgUp PgDn", "Scroll".to_string()),
        ];
        let mut short = vec![back.clone()];
        long.extend(self.always());
        short.extend(self.always());
        vec![long, short, vec![back, ("q", "Quit".to_string())]]
    }

    pub(super) fn help_keys(&self) -> Vec<Vec<Hint>> {
        let (back, quit) = (("Esc", "Back".to_string()), ("q", "Quit".to_string()));
        let scroll = ("PgUp PgDn", "Scroll".to_string());
        vec![vec![back.clone(), scroll, quit.clone()], vec![back, quit]]
    }

    fn always(&self) -> [Hint; 2] {
        [("?", "Keys".to_string()), ("q", "Quit".to_string())]
    }

    /// The first version of the hints that leaves room for `note` at the right edge.
    pub(super) fn key_line(&self, versions: Vec<Vec<Hint>>, note: &str) -> Line<'static> {
        let bold = Look::new().add_modifier(Modifier::BOLD);
        let line = |hints: &Vec<Hint>| {
            let mut spans = Vec::new();
            for (key, does) in hints {
                let space = if spans.is_empty() { "" } else { "  " };
                spans.push(Span::styled(format!("{space}{key}"), bold));
                if !does.is_empty() {
                    spans.push(self.paint(SMOKE, format!(" {does}")));
                }
            }
            spans
        };
        let note_width = if note.is_empty() { 0 } else { cells(note) + 2 };
        let mut lines: Vec<_> = versions.iter().map(line).collect();
        let size = |spans: &Vec<Span>| spans.iter().map(|s| cells(&s.content)).sum::<usize>();
        let fits = lines
            .iter()
            .position(|spans| size(spans) + note_width <= self.width);
        let last = lines.len().saturating_sub(1);
        let chosen = lines.swap_remove(fits.unwrap_or(last));
        self.spread(chosen, self.paint(SMOKE, note))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::path::PathBuf;

    use crate::board::rows::board;
    use crate::board::view::tests::{MONO, NOW, frame, invented};
    use crate::board::view::{Key, View};

    #[test]
    fn the_help_page_lists_keys_folders_and_problems() {
        let problems = vec!["registry: broken".to_string(), "seen: broken".to_string()];
        let mut view = View::new(MONO, PathBuf::new());
        view.update(board(invented(), problems, NOW, false));
        let list = frame(&mut view, 80, 24);
        assert!(
            list.contains("!  registry: broken  +1, ? for all"),
            "{list}"
        );
        view.key(Key::Help);
        let text = frame(&mut view, 80, 44);
        for want in ["Ctrl-C", "after its next flow move", "!  seen: broken"] {
            assert!(text.contains(want), "{want}: {text}");
        }
    }
}
