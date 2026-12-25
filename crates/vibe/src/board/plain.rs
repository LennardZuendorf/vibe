//! The board as a plain table, for a pipe and for `vibe status --plain`.
use super::rows::{Board, Progress, Row, status_text};
use super::view::cells;
use crate::ui::style::Style;

const HEAD: [&str; 6] = ["TASK", "PROJECT", "FLOW", "PLAN", "STATUS", "FOLDER"];
/// The column that takes a colour.
const STATUS: usize = 4;

/// One line per row under a head line, or one line that says that everything is idle.
pub fn table(board: &Board, style: &Style, now: u64) -> String {
    if board.rows.is_empty() {
        let folders = if board.idle == 1 { "folder" } else { "folders" };
        return format!("Nothing active. {} idle {folders}.\n", board.idle);
    }
    let lines: Vec<[String; 6]> = board
        .rows
        .iter()
        .map(|row| texts(row, style, now))
        .collect();
    let mut widths = HEAD.map(cells);
    for row in &lines {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cells(cell));
        }
    }
    let mut out = line(&HEAD.map(str::to_string), &widths, |_, cell| {
        style.smoke(&cell)
    });
    for (row, texts) in board.rows.iter().zip(&lines) {
        out.push_str(&line(texts, &widths, |column, cell| {
            if column == STATUS {
                style.paint(row.status.tone(), &cell)
            } else {
                cell
            }
        }));
    }
    out
}

/// What could not be read: first that of no row, then per row with its name.
pub fn problems(board: &Board) -> Vec<String> {
    let rows = board.rows.iter().flat_map(Row::problems);
    board.problems.iter().cloned().chain(rows).collect()
}

fn texts(row: &Row, style: &Style, now: u64) -> [String; 6] {
    let project = match row.extra_repos {
        0 => row.group.clone(),
        more => format!("{} +{more}", row.group),
    };
    let text = status_text(row, now).replace('\u{b7}', style.glyphs().mute);
    let status = format!("{} {text}", row.status.symbol(&style.glyphs()));
    [
        style.clean(&row.name),
        style.clean(&project),
        style.clean(&row.state),
        progress(row.progress, style),
        status,
        style.clean(&row.facts.place.path.to_string_lossy()),
    ]
}

/// The progress in words or as a count.
pub(super) fn progress(progress: Progress, style: &Style) -> String {
    match progress {
        Progress::Dash if style.unicode => "\u{2014}".to_string(),
        Progress::Dash => "-".to_string(),
        Progress::NoPlanYet => "no plan yet".to_string(),
        Progress::NoSteps => "no steps found".to_string(),
        Progress::InStore => "plan in store".to_string(),
        Progress::Unreadable => "unreadable".to_string(),
        Progress::Count { done, total } => format!("{done}/{total}"),
    }
}

/// Pads before it paints, so that colour codes do not count. The last cell is not padded.
fn line(
    texts: &[String; 6],
    widths: &[usize; 6],
    paint: impl Fn(usize, String) -> String,
) -> String {
    let last = texts.len() - 1;
    let mut out = String::new();
    for (column, (cell, width)) in texts.iter().zip(widths).enumerate() {
        if column == last {
            out.push_str(&paint(column, cell.clone()));
        } else {
            let fill = " ".repeat(width.saturating_sub(cells(cell)));
            out.push_str(&paint(column, format!("{cell}{fill}")));
            out.push_str("  ");
        }
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::path::PathBuf;

    use super::*;
    use crate::board::facts::Plan;
    use crate::board::facts::{Facts, GitFacts, UNKNOWN};
    use crate::board::places::{Kind, Place};
    use crate::board::rows::board;
    use crate::ui::style::Depth;

    const NOW: u64 = 1_800_000_000;
    const UNICODE: Style = Style {
        unicode: true,
        ..Style::PLAIN
    };

    fn facts(name: &str, state: &str, ago: u64) -> Facts {
        Facts {
            place: Place {
                path: PathBuf::from("/code").join(name),
                kind: Kind::Checkout,
                group: "api".to_string(),
                global_first: false,
            },
            state: state.to_string(),
            feature: Some(name.to_string()),
            moved: Some(NOW - ago),
            plan: Plan::None,
            design: None,
            plan_touched: None,
            design_touched: None,
            verdict: None,
            verdict_at: None,
            moves: Vec::new(),
            git: Some(GitFacts::default()),
            problems: Vec::new(),
        }
    }

    fn show(all: Vec<Facts>, style: &Style) -> String {
        table(&board(all, Vec::new(), NOW, false), style, NOW)
    }

    #[test]
    fn urgent_rows_come_first_in_aligned_columns() {
        let all = || {
            vec![
                facts("typo", "quick.fix", 600),
                facts("search", "feature.design", 16 * 86_400),
                facts("login", UNKNOWN, 60),
            ]
        };
        assert_eq!(
            show(all(), &Style::PLAIN),
            "\
TASK    PROJECT  FLOW            PLAN         STATUS          FOLDER
login   api      unknown         -            x Broken        /code/login
typo    api      quick.fix       -            ~ Fixing - 10m  /code/typo
search  api      feature.design  no plan yet  = Quiet 16d     /code/search
"
        );
        let text = show(all(), &UNICODE);
        assert!(text.contains("~ Fixing \u{b7} 10m"), "{text}");
        assert!(text.contains("\u{2717} Broken"), "{text}");
        assert!(text.contains("  \u{2014}  "), "{text}");
    }

    #[test]
    fn wide_letters_do_not_move_the_columns() {
        let all = vec![
            facts("\u{65e5}\u{672c}\u{8a9e}", "quick.fix", 600),
            facts("typo", "quick.fix", 600),
        ];
        let text = show(all, &UNICODE);
        let at: Vec<usize> = (text.lines().skip(1))
            .map(|line| cells(line.split_once("quick.fix").unwrap().0))
            .collect();
        assert_eq!(at[0], at[1], "{text}");
    }

    #[test]
    fn colour_does_not_move_the_columns() {
        let style = Style {
            depth: Depth::Ansi16,
            ..Style::PLAIN
        };
        let all = || vec![facts("typo", "quick.fix", 600), facts("login", UNKNOWN, 60)];
        let painted = show(all(), &style);
        assert!(painted.contains("\u{1b}[91mx Broken"), "{painted:?}");
        let mut bare = painted;
        for code in ["\u{1b}[0m", "\u{1b}[90m", "\u{1b}[91m", "\u{1b}[92m"] {
            bare = bare.replace(code, "");
        }
        assert_eq!(bare, show(all(), &Style::PLAIN));
    }

    #[test]
    fn idle_folders_are_counted_when_nothing_is_active() {
        let idle = |count| vec![facts("a", "idle", 1); count];
        assert_eq!(
            show(idle(3), &Style::PLAIN),
            "Nothing active. 3 idle folders.\n"
        );
        assert_eq!(
            show(idle(1), &Style::PLAIN),
            "Nothing active. 1 idle folder.\n"
        );
    }

    #[test]
    fn a_name_cannot_break_the_line_or_the_terminal() {
        let odd = "a\nb\u{1b}[2J\u{e9}";
        assert_eq!(Style::PLAIN.clean(odd), "a b\\u{1b}[2J\\u{e9}");
        assert_eq!(UNICODE.clean(odd), "a b\\u{1b}[2J\u{e9}");
        let text = show(vec![facts(odd, "quick.fix", 1)], &Style::PLAIN);
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.is_ascii() && !text.contains('\u{1b}'), "{text:?}");
    }

    #[test]
    fn every_problem_names_its_task() {
        let mut broken = facts("login", "feature.impl", 1);
        broken.problems.push("ledger".to_string());
        broken.plan = Plan::Unreadable("a link".to_string());
        broken.git = Some(GitFacts {
            problems: vec!["no answer".to_string()],
            old: true,
            ..GitFacts::default()
        });
        let board = board(vec![broken], vec!["registry".to_string()], NOW, false);
        assert_eq!(
            problems(&board),
            [
                "registry",
                "login: ledger",
                "login: plan: a link",
                "login: no answer"
            ]
        );
    }
}
