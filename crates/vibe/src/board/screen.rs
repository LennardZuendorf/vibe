//! The status screen in a terminal: keys in, frames out. Files and Git are read on other
//! threads, so a slow Git or a dead mount never stops a key.
//!
//! The keys are read from stdin here, not through `crossterm::event`, which loops for ever when
//! the terminal is gone.
use std::collections::HashMap;
use std::io::{self, BufWriter, ErrorKind, Read};
use std::panic;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::{Hide, Show};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui_core::terminal::Terminal;
use ratatui_crossterm::CrosstermBackend;
use vibe_core::dirs::Env;

use super::facts::{self, Facts, GitFacts};
use super::places::{self, Known, Place};
use super::rows;
use super::view::{Effect, Key, View};
use super::{gather, in_parallel};
use crate::paths::Paths;
use crate::ui::style::Style;
use crate::workspace::status::now_secs;

const FILES_EVERY: Duration = Duration::from_secs(2);
const GIT_EVERY: Duration = Duration::from_secs(10);
/// How often the screen looks for a new size and a new second.
const TICK: Duration = Duration::from_millis(100);

/// Whether the terminal is ours and has to be given back.
static ON_SCREEN: AtomicBool = AtomicBool::new(false);

/// What the other threads tell the screen.
enum Message {
    /// What the files say about every folder.
    Files {
        facts: Vec<Facts>,
        problems: Vec<String>,
    },
    /// What Git says about one folder.
    Git(PathBuf, GitFacts),
    Key(Key),
    /// Stdin ended, or failed with the error.
    InputEnded(Option<io::Error>),
    /// Another thread panicked, so the screen would no longer change.
    Panicked(String),
}

/// What the screen does after a message.
enum Step {
    Draw,
    /// Read the files and Git now.
    Reread,
    Stop(io::Result<()>),
}

/// The newest answers, and the view that shows them.
struct Latest {
    view: View,
    /// `None` until the files are read.
    files: Option<(Vec<Facts>, Vec<String>)>,
    git: HashMap<PathBuf, GitFacts>,
    show_idle: bool,
}

impl Latest {
    fn new(view: View) -> Latest {
        Latest {
            view,
            files: None,
            git: HashMap::new(),
            show_idle: false,
        }
    }

    fn apply(&mut self, message: Message) -> Step {
        match message {
            Message::Files { facts, problems } => self.files = Some((facts, problems)),
            Message::Git(path, git) => {
                self.git.insert(path, git);
            }
            Message::Key(key) => match self.view.key(key) {
                Effect::Quit => return Step::Stop(Ok(())),
                Effect::Refresh => return Step::Reread,
                Effect::ShowIdle(show) => {
                    self.show_idle = show;
                    self.rebuild();
                    return Step::Reread;
                }
                Effect::None => return Step::Draw,
            },
            Message::InputEnded(error) => return Step::Stop(error.map_or(Ok(()), Err)),
            Message::Panicked(why) => return Step::Stop(Err(io::Error::other(why))),
        }
        self.rebuild();
        Step::Draw
    }

    /// Makes the rows from the newest answers. Git can answer before the files are read.
    fn rebuild(&mut self) {
        let Some((facts, problems)) = &self.files else {
            return;
        };
        let facts = facts.iter().cloned().map(|mut facts| {
            facts.git = self.git.get(&facts.place.path).cloned();
            facts
        });
        let board = rows::board(
            facts.collect(),
            problems.clone(),
            now_secs(),
            self.show_idle,
        );
        self.view.update(board);
    }
}

/// The keys in one read of a terminal in raw mode.
fn keys(mut input: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    while let Some((&first, rest)) = input.split_first() {
        input = rest;
        keys.extend(match first {
            0x1b => match rest {
                [b'[' | b'O', sequence @ ..] => {
                    // Parameters, then one byte from `@` to `~` that names the key.
                    let end = sequence.iter().position(|b| (0x40..=0x7e).contains(b));
                    let Some(end) = end else {
                        break;
                    };
                    input = &sequence[end + 1..];
                    special(&sequence[..end], sequence[end])
                }
                _ => Some(Key::Back),
            },
            b'\r' | b'\n' => Some(Key::Open),
            b'q' | 0x03 => Some(Key::Quit),
            b'j' => Some(Key::Down),
            b'k' => Some(Key::Up),
            b'a' => Some(Key::ToggleIdle),
            b'r' => Some(Key::Refresh),
            b'?' => Some(Key::Help),
            _ => None,
        });
    }
    keys
}

/// The key of the sequence `ESC [ <parameters> <name>`.
fn special(parameters: &[u8], name: u8) -> Option<Key> {
    match (name, parameters) {
        (b'A', _) => Some(Key::Up),
        (b'B', _) => Some(Key::Down),
        (b'H', _) | (b'~', b"1" | b"7") => Some(Key::Home),
        (b'F', _) | (b'~', b"4" | b"8") => Some(Key::End),
        (b'~', b"5") => Some(Key::PageUp),
        (b'~', b"6") => Some(Key::PageDown),
        _ => None,
    }
}

/// Shows the screen until a key quits or stdin ends. The terminal is given back on return, on
/// an error and on a panic.
pub fn open(env: Env, paths: Paths, cwd: PathBuf, style: Style) -> io::Result<()> {
    let (sender, inbox) = mpsc::channel();
    let _guard = Guard::enter(sender.clone())?;
    let home = paths.home.clone();
    let readers = Readers::start(Source { env, paths, cwd }, &sender)?;
    spawn(move || read_keys(&sender))?;
    let out = BufWriter::with_capacity(1 << 16, io::stdout());
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;
    show(
        &mut terminal,
        Latest::new(View::new(style, home)),
        &inbox,
        &readers,
    )
}

fn show<W: io::Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    mut latest: Latest,
    inbox: &Receiver<Message>,
    readers: &Readers,
) -> io::Result<()> {
    let mut drawn = None;
    let mut dirty = true;
    loop {
        let now = now_secs();
        let current = (now, terminal.size()?);
        if dirty || drawn != Some(current) {
            terminal.draw(|frame| latest.view.draw(frame, now))?;
            (drawn, dirty) = (Some(current), false);
        }
        let message = match inbox.recv_timeout(TICK) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        match latest.apply(message) {
            Step::Draw => {}
            Step::Reread => readers.reread(latest.show_idle),
            Step::Stop(result) => return result,
        }
        dirty = true;
    }
}

/// Raw mode and the alternate screen, until it is dropped or the thread that owns it panics.
struct Guard;

impl Guard {
    fn enter(panics: Sender<Message>) -> io::Result<Guard> {
        let screen = thread::current().id();
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if thread::current().id() == screen {
                restore();
                before(info);
            } else {
                // Printed now, it would be lost with the alternate screen.
                let _ = panics.send(Message::Panicked(info.to_string()));
            }
        }));
        enable_raw_mode()?;
        ON_SCREEN.store(true, Ordering::SeqCst);
        let guard = Guard;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        restore();
    }
}

fn restore() {
    if ON_SCREEN.swap(false, Ordering::SeqCst) {
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
        let _ = disable_raw_mode();
    }
}

fn spawn(job: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().spawn(job).map(drop)
}

fn read_keys(sender: &Sender<Message>) {
    let mut stdin = io::stdin().lock();
    let mut input = [0; 1024];
    let ended = loop {
        match stdin.read(&mut input) {
            Ok(0) => break None,
            Ok(length) => {
                for key in keys(&input[..length]) {
                    if sender.send(Message::Key(key)).is_err() {
                        return;
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => break Some(e),
        }
    };
    let _ = sender.send(Message::InputEnded(ended));
}

/// What the readers read from.
struct Source {
    env: Env,
    paths: Paths,
    cwd: PathBuf,
}

impl Source {
    fn known(&self) -> Known {
        places::known(&self.env, &self.paths, &self.cwd)
    }
}

/// Two threads, one for the files and one for Git, so that a slow Git holds nothing else up.
/// Both are left behind when the screen closes: one that hangs must not keep vibe running.
struct Readers {
    files: Sender<()>,
    git: Sender<()>,
    show_idle: Arc<AtomicBool>,
}

impl Readers {
    fn start(source: Source, sender: &Sender<Message>) -> io::Result<Readers> {
        let source = Arc::new(source);
        let found = Arc::new(Mutex::new(Known::default()));
        let show_idle = Arc::new(AtomicBool::new(false));
        let (files, files_asked) = mpsc::channel();
        let (git, git_asked) = mpsc::channel();
        let (from, to, answers) = (source.clone(), found.clone(), sender.clone());
        spawn(move || read_files(&from, &to, &answers, &files_asked))?;
        let (poke, idle, answers) = (files.clone(), show_idle.clone(), sender.clone());
        spawn(move || ask_git(&source, &found, &poke, &idle, &answers, &git_asked))?;
        Ok(Readers {
            files,
            git,
            show_idle,
        })
    }

    fn reread(&self, show_idle: bool) {
        self.show_idle.store(show_idle, Ordering::SeqCst);
        let _ = self.files.send(());
        let _ = self.git.send(());
    }
}

/// Waits until `every` has passed or someone asks. `false` when the screen is gone.
fn wait(asked: &Receiver<()>, every: Duration) -> bool {
    let answer = asked.recv_timeout(every);
    while asked.try_recv().is_ok() {}
    answer != Err(RecvTimeoutError::Disconnected)
}

fn read_files(
    source: &Source,
    found: &Mutex<Known>,
    sender: &Sender<Message>,
    asked: &Receiver<()>,
) {
    loop {
        let earlier = found.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (facts, problems) = gather(&source.known().with_found(&earlier), facts::read);
        if sender.send(Message::Files { facts, problems }).is_err() || !wait(asked, FILES_EVERY) {
            return;
        }
    }
}

/// One round after the other: ask about every folder that is shown, then look for worktrees and
/// ask about the new ones. A repository that hangs delays only the worktrees.
fn ask_git(
    source: &Source,
    found: &Mutex<Known>,
    files: &Sender<()>,
    show_idle: &AtomicBool,
    sender: &Sender<Message>,
    asked: &Receiver<()>,
) {
    let mut before: HashMap<PathBuf, GitFacts> = HashMap::new();
    loop {
        let started = Instant::now();
        let idle_too = show_idle.load(Ordering::SeqCst);
        let earlier = found.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let listed = source.known().with_found(&earlier);
        ask(
            listed.places.iter().collect(),
            idle_too,
            &mut before,
            sender,
        );
        let known = places::with_worktrees(source.known());
        {
            let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
            if *found != known {
                found.clone_from(&known);
                let _ = files.send(());
            }
        }
        let new = (known.places.iter())
            .filter(|place| !listed.places.iter().any(|asked| asked.path == place.path));
        ask(new.collect(), idle_too, &mut before, sender);
        if !wait(asked, GIT_EVERY.saturating_sub(started.elapsed())) {
            return;
        }
    }
}

/// Asks Git about each folder and sends every answer as it comes. Idle folders are not shown,
/// so they are not asked about.
fn ask(
    mut places: Vec<&Place>,
    idle_too: bool,
    before: &mut HashMap<PathBuf, GitFacts>,
    sender: &Sender<Message>,
) {
    // A folder that gave no answer goes last, so that it cannot hold the others back.
    places.sort_by_key(|place| before.get(&place.path).is_some_and(|git| git.old));
    let answers = in_parallel(&places, |place| {
        if !idle_too && rows::is_idle(&facts::read(place)) {
            return None;
        }
        let git = facts::read_git(place, before.get(&place.path));
        let _ = sender.send(Message::Git(place.path.clone(), git.clone()));
        Some((place.path.clone(), git))
    });
    before.extend(answers.into_iter().flatten());
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::board::places::Kind;
    use ratatui_core::backend::TestBackend;

    fn folder(name: &str, state: &str) -> Facts {
        let place = Place {
            path: PathBuf::from("/x").join(name),
            kind: Kind::Checkout,
            group: name.to_string(),
            global_first: false,
        };
        Facts {
            state: state.to_string(),
            feature: Some(name.to_string()),
            ..facts::read(&place)
        }
    }

    fn files(folders: Vec<Facts>) -> Message {
        Message::Files {
            facts: folders,
            problems: Vec::new(),
        }
    }

    fn text(latest: &mut Latest) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| latest.view.draw(frame, now_secs()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        buffer.content.iter().map(|cell| cell.symbol()).collect()
    }

    fn screen() -> Latest {
        Latest::new(View::new(Style::PLAIN, PathBuf::new()))
    }

    #[test]
    fn a_git_answer_joins_the_row_of_its_folder() {
        let mut latest = screen();
        let git = GitFacts {
            repos: vec![facts::RepoGit {
                name: "api".to_string(),
                path: PathBuf::from("/x/api"),
                branch: Some("topic".to_string()),
                unsaved: Some(3),
                touched: None,
                old: false,
            }],
            ..GitFacts::default()
        };
        latest.apply(Message::Git(PathBuf::from("/x/api"), git));
        assert!(text(&mut latest).contains("Reading the folders"));
        latest.apply(files(vec![folder("api", "quick.fix")]));
        assert!(text(&mut latest).contains("3 unsaved files"));
    }

    #[test]
    fn idle_folders_show_at_once_and_are_read_again() {
        let mut latest = screen();
        latest.apply(files(vec![
            folder("api", "quick.fix"),
            folder("notes", "idle"),
        ]));
        assert!(!text(&mut latest).contains("Idle"));
        let step = latest.apply(Message::Key(Key::ToggleIdle));
        assert!(matches!(step, Step::Reread) && latest.show_idle);
        assert!(text(&mut latest).contains("Idle"));
    }

    #[test]
    fn a_key_or_the_end_of_input_stops_the_screen() {
        let stops = |message| match screen().apply(message) {
            Step::Stop(result) => Some(result.map_err(|e| e.to_string())),
            _ => None,
        };
        assert_eq!(stops(Message::Key(Key::Quit)), Some(Ok(())));
        assert_eq!(stops(Message::InputEnded(None)), Some(Ok(())));
        let failed = Message::InputEnded(Some(io::Error::other("gone")));
        assert_eq!(stops(failed), Some(Err("gone".to_string())));
        assert!(matches!(
            screen().apply(Message::Key(Key::Refresh)),
            Step::Reread
        ));
    }

    #[test]
    fn a_panic_on_a_reader_thread_ends_the_screen_with_an_error() {
        let step = screen().apply(Message::Panicked("panicked at x".to_string()));
        let Step::Stop(Err(error)) = step else {
            panic!("the screen went on");
        };
        assert_eq!(error.to_string(), "panicked at x");
    }

    #[test]
    fn terminal_bytes_become_keys() {
        use Key::*;
        assert_eq!(
            keys(b"jkar?q\r\n\x03"),
            [Down, Up, ToggleIdle, Refresh, Help, Quit, Open, Open, Quit]
        );
        assert_eq!(keys(b"\x1b[A\x1b[B\x1bOA\x1b[1;5B"), [Up, Down, Up, Down]);
        assert_eq!(
            keys(b"\x1b[5~\x1b[6~\x1b[H\x1b[F\x1b[1~\x1b[4~\x1bOH\x1bOF"),
            [PageUp, PageDown, Home, End, Home, End, Home, End]
        );
        assert_eq!(keys(b"\x1b"), [Back]);
        assert_eq!(keys(b"\x1bq"), [Back, Quit]);
        assert_eq!(keys(b"\x1b\x1b[B"), [Back, Down]);
        // Other keys and other sequences are not keys of the screen.
        assert_eq!(keys(b"xz \x1b[3~\x1b[Z\x1b["), []);
    }
}
