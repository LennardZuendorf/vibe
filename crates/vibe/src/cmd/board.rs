//! `vibe status` and bare `vibe`: every task on this machine.
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use vibe_core::dirs::Env;
use vibe_core::exit;

use crate::board::places::{ANSWER_LIMIT, Known};
use crate::board::{Limited, facts, gather, in_parallel, places, plain, rows, screen};
use crate::paths::Paths;
use crate::ui;
use crate::ui::style::Style;
use crate::workspace::status::now_secs;

const NO_TASK_YET: &str = "vibe knows no task yet. A folder appears here after its first flow move (vibe flow state set) or vibe task start.\n";

/// How long vibe looks for a folder before it opens the screen without knowing of one.
const DECIDE: Duration = Duration::from_secs(1);

/// Opens the status screen in a terminal and prints the table of tasks elsewhere, or with
/// `plain`. `bare` is `vibe` without a command: it shows the help when vibe knows no folder.
pub fn run(plain: bool, bare: bool) -> u8 {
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
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if !plain && terminal && env.var("TERM") != Some("dumb") {
        screen(env, paths, cwd, bare)
    } else {
        table(&env, &paths, &cwd, bare)
    }
}

fn screen(env: Env, paths: Paths, cwd: PathBuf, bare: bool) -> u8 {
    if let Some(problems) = no_folder(env.clone(), paths.clone(), cwd.clone()) {
        return nothing(&problems, bare);
    }
    match screen::open(env, paths, cwd, Style::stdout()) {
        Ok(()) => exit::OK,
        Err(e) => {
            // The terminal can be gone, where `eprintln!` would panic.
            let _ = writeln!(std::io::stderr(), "vibe: the screen stopped: {e}");
            exit::FINDINGS
        }
    }
}

/// The problems met, when vibe knows no folder. `None` when it knows one, or cannot tell within
/// [`DECIDE`]: a dead mount must not hold the screen back.
fn no_folder(env: Env, paths: Paths, cwd: PathBuf) -> Option<Vec<String>> {
    let (sender, answer) = mpsc::channel();
    let look = move || {
        let known = places::known(&env, &paths, &cwd);
        let listed = (known.places.iter()).any(|place| !known.is_visited(&place.path));
        let reads = Limited::new();
        let read = |known: &Known| gather(known, &reads, facts::read, ANSWER_LIMIT);
        let none = !listed && read(&known).0.is_empty();
        let problems = none.then(|| read(&places::with_worktrees(known)));
        let _ = sender.send(problems.and_then(|(found, lines)| found.is_empty().then_some(lines)));
    };
    thread::Builder::new().spawn(look).ok()?;
    answer.recv_timeout(DECIDE).ok().flatten()
}

fn table(env: &Env, paths: &Paths, cwd: &Path, bare: bool) -> u8 {
    let known = places::with_worktrees(places::known(env, paths, cwd));
    let (mut read, problems) = gather(&known, &Limited::new(), facts::read, ANSWER_LIMIT);
    // A folder whose files did not answer is not asked about with Git either.
    let answers = in_parallel(&read, |facts| {
        let unanswered = facts.problems.iter().any(|line| line == facts::NO_ANSWER);
        (!unanswered && !rows::is_idle(facts)).then(|| facts::read_git(&facts.place, None))
    });
    for (facts, git) in read.iter_mut().zip(answers) {
        facts.git = git;
    }
    if read.is_empty() {
        return nothing(&problems, bare);
    }
    let now = now_secs();
    let board = rows::board(read, problems, now, false);
    print(&plain::table(&board, &Style::stdout(), now));
    report(&plain::problems(&board));
    exit::OK
}

/// vibe knows no folder.
fn nothing(problems: &[String], bare: bool) -> u8 {
    report(problems);
    if bare {
        return help();
    }
    print(NO_TASK_YET);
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
        let line = format!("{}\n", style.warn(&style.clean(problem)));
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}
