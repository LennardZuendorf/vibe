//! `vibe-flow debug`: the session of a diagnosis and its probes.

use std::path::Path;

use crate::cmd::Outcome;
use crate::debug::{clean, probe, report, run as runs, session};
use crate::hook::diagnostic_value;
use crate::paths::FlowPaths;

#[derive(clap::Subcommand, Debug)]
pub enum Verb {
    /// Open the one session of this checkout.
    Start {
        /// 1 to 48 of a-z, 0-9 and '-'.
        slug: String,
    },
    /// Add a line and print the counts; without arguments print the notes.
    Note {
        /// ROOT_CAUSE, NEEDS_USER, NOT_FOUND, BLOCKED, DIED, REFUSED or NOT_FIXED.
        #[arg(long)]
        result: Option<String>,
        text: Vec<String>,
    },
    /// Record a file as probed and print a marked block to paste into it.
    Probe {
        /// sh, py, js or other.
        #[arg(long)]
        lang: String,
        /// The hypothesis the probe tests, e.g. H1.
        #[arg(long)]
        hypothesis: String,
        #[arg(long, value_name = "PATH")]
        file: std::path::PathBuf,
    },
    /// Run the reproducer and record the batch.
    Run(runs::Args),
    /// Print the batches and their counts, and the events per hypothesis.
    Report {
        /// The batches only.
        #[arg(long)]
        brief: bool,
    },
    /// Remove every marked block from the tree.
    Clean {
        /// Change nothing: list the blocks and the files changed since
        /// `start`, and exit 1 when a block remains.
        #[arg(long)]
        check: bool,
    },
    /// Delete the session. Refused while a probe remains.
    End,
}

fn open_session(paths: &FlowPaths) -> Result<session::Session, String> {
    session::current(paths)?
        .ok_or_else(|| "no session is open: vibe debug start <slug>".to_string())
}

fn counts(session: &session::Session) -> String {
    let counts = session.counts();
    let mut out = format!(
        "failures: {}  questions: {}\n",
        counts.failures, counts.asks
    );
    if session.limit_reached() {
        out.push_str("limit reached: stop\n");
    }
    out
}

fn perform(paths: &FlowPaths, cwd: &Path, verb: Verb) -> Result<String, String> {
    match verb {
        // It has an exit code of its own: see `run`.
        Verb::Run(_) => Err("not handled here".to_string()),
        Verb::Report { brief } => report::report(&open_session(paths)?, brief),
        Verb::Clean { .. } => clean::remove(paths),
        Verb::End => {
            let session = open_session(paths)?;
            clean::end(paths, &session)?;
            Ok(format!("session {} closed\n", session.id()))
        }
        Verb::Start { slug } => {
            let session = session::open(paths, &slug)?;
            Ok(format!(
                "session {} ({slug}) opened in {}\n",
                session.id(),
                diagnostic_value(&session.dir().display().to_string())
            ))
        }
        Verb::Note { result, text } => {
            let mut session = open_session(paths)?;
            let mut out = String::new();
            if result.is_some() || !text.is_empty() {
                session.note(result.as_deref(), &text.join(" "))?;
            } else {
                out = format!(
                    "session {} ({})\n{}",
                    session.id(),
                    diagnostic_value(session.slug()),
                    session.notes()?
                );
            }
            Ok(out + &counts(&session))
        }
        Verb::Probe {
            lang,
            hypothesis,
            file,
        } => {
            let plain = (1..=32).contains(&hypothesis.len())
                && hypothesis
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if !plain {
                return Err("a hypothesis is 1 to 32 letters, digits, '-' or '_'".to_string());
            }
            let mut session = open_session(paths)?;
            // A wrong language must not record the file.
            probe::block(&lang, session.id(), "p0", &hypothesis)?;
            let id = session.add_probe(&cwd.join(file), &hypothesis)?;
            probe::block(&lang, session.id(), &id, &hypothesis)
        }
    }
}

pub fn run(paths: &FlowPaths, cwd: &Path, verb: Verb) -> Outcome {
    let done = match verb {
        Verb::Clean { check: true } => clean::check(paths),
        Verb::Run(args) => open_session(paths).and_then(|s| runs::record(&s, cwd, &args)),
        verb => perform(paths, cwd, verb).map(|out| (0, out)),
    };
    match done {
        Ok((code, out)) => Outcome::new(code, out, String::new()),
        Err(why) => Outcome::new(1, String::new(), format!("vibe debug: {why}\n")),
    }
}
