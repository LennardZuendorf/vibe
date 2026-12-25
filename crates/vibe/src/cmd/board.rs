//! `vibe status` and bare `vibe`: every task on this machine.
use std::io::Write;
use std::path::PathBuf;

use vibe_core::dirs::Env;
use vibe_core::exit;

use crate::board::{facts, in_parallel, places, plain, rows};
use crate::paths::Paths;
use crate::ui;
use crate::ui::style::Style;
use crate::workspace::status::now_secs;

const NO_TASK_YET: &str = "vibe knows no task yet. A folder appears here after its first flow move (vibe flow state set) or vibe task start.\n";

/// Prints the table of tasks. `bare` is `vibe` without a command: it shows the help when vibe
/// knows no folder. `_plain` asks for the table in a terminal too, which is all there is so far.
pub fn run(_plain: bool, bare: bool) -> u8 {
    let env = Env::from_process();
    let paths = match Paths::from_env(&env) {
        Ok(paths) => paths,
        Err(_) if bare => return help(),
        Err(e) => {
            eprintln!("vibe: {e}");
            return exit::FINDINGS;
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let known = places::known(&env, &paths, &cwd);
    if known.places.is_empty() {
        report(&known.problems);
        if bare {
            return help();
        }
        print(NO_TASK_YET);
        return exit::OK;
    }
    let known = places::with_worktrees(known);
    let read = in_parallel(&known.places, |place| {
        let mut facts = facts::read(place);
        if !rows::is_idle(&facts) {
            facts.git = Some(facts::read_git(place, None));
        }
        facts
    });
    let now = now_secs();
    let board = rows::board(read, known.problems, now, false);
    print(&plain::table(&board, &Style::stdout(), now));
    report(&plain::problems(&board));
    exit::OK
}

fn help() -> u8 {
    let text = ui::help(&Style::stderr(), env!("CARGO_PKG_VERSION"));
    let _ = std::io::stderr().write_all(text.as_bytes());
    exit::USAGE
}

/// A reader that closes the pipe early is no error.
fn print(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn report(problems: &[String]) {
    let style = Style::stderr();
    for problem in problems {
        let line = format!("{}\n", style.warn(&plain::clean(problem, &style)));
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}
