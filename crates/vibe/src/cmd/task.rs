//! `vibe task`: task workspace commands over explicit cwd and environment.
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

use vibe_core::dirs::Env;
use vibe_core::exit;

use crate::paths::Paths;
use crate::workspace::start::{self, StartRequest};
use crate::workspace::status;
use crate::workspace::{archive, delivery, register, remove};

/// The arguments of `vibe task start`.
pub struct StartArgs {
    /// The workspace id.
    pub id: String,
    /// Repository selectors.
    pub repos: Vec<String>,
    /// The base ref.
    pub from: Option<String>,
    /// The branch name.
    pub branch: Option<String>,
    /// The brief text.
    pub brief: Option<String>,
    /// A file holding the brief.
    pub brief_file: Option<PathBuf>,
}

/// The arguments of `vibe task register`.
pub struct RegisterArgs {
    pub id: String,
    pub checkout: PathBuf,
    pub base: String,
    pub feature: String,
    pub project: String,
    pub flow_root: Option<PathBuf>,
    pub outcome: String,
    pub brief_file: Option<PathBuf>,
    pub issue: Option<String>,
}

/// One operation against the registered delivery destination.
#[derive(Debug)]
pub enum PrOperation {
    PrepareCommit,
    ObserveCommit,
    Reconcile,
    Push,
    Draft,
    Summary { run: String },
    Reply { comment: u64 },
}

/// Delivery arguments with separate channels for consent and reply text.
pub struct PrArgs {
    pub operation: PrOperation,
    pub head: Option<String>,
    pub preview: bool,
    pub attestation: Option<String>,
}

/// One `vibe task` verb.
pub enum TaskCommand {
    /// Resolve a current registration at an exact checkout root for Flow orders.
    FlowSelection { root: PathBuf },
    /// Compare-and-swap a guided Flow reference on the registered Task.
    FlowAttach {
        id: String,
        run: Option<String>,
        release: bool,
        reconciled: bool,
    },
    /// Complete a conductor-verified plan unit.
    UnitComplete {
        id: String,
        unit: String,
        attempt: String,
        revision: u64,
    },
    /// Prepare, perform or reconcile one delivery operation.
    Pr { id: String, args: PrArgs },
    /// Register an existing checkout.
    Register(RegisterArgs),
    /// Create or extend a workspace.
    Start(StartArgs),
    /// Show every workspace, one row each.
    List {
        /// Print JSON.
        json: bool,
    },
    /// Show one workspace (or all) with per-repository detail.
    Status {
        /// The workspace id; every workspace when absent.
        id: Option<String>,
        /// Print JSON.
        json: bool,
    },
    /// Remove a workspace.
    Remove {
        /// The workspace id.
        id: String,
    },
    /// Rescue uncommitted spec files, then remove a workspace.
    Archive {
        /// The workspace id.
        id: String,
    },
}

/// Runs a task verb; returns the exit code.
pub fn task(command: TaskCommand, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match command {
        TaskCommand::Pr { id, args } => guided_result(pr(&id, args), out, err),
        TaskCommand::FlowSelection { root } => {
            guided_result(register::selection_at_root(&root), out, err)
        }
        TaskCommand::FlowAttach {
            id,
            run,
            release,
            reconciled,
        } => guided_result(
            register::attach(&id, run.as_deref(), release, reconciled),
            out,
            err,
        ),
        TaskCommand::UnitComplete {
            id,
            unit,
            attempt,
            revision,
        } => guided_result(register::complete(&id, &unit, &attempt, revision), out, err),
        TaskCommand::Start(args) => start(args, out, err),
        TaskCommand::Register(request) => register::run(request, out, err),
        TaskCommand::List { json } => report(None, json, false, out, err),
        TaskCommand::Status { id, json } => report(id.as_deref(), json, true, out, err),
        TaskCommand::Remove { id } => lifecycle(&id, false, out, err),
        TaskCommand::Archive { id } => lifecycle(&id, true, out, err),
    }
}

fn pr(id: &str, args: PrArgs) -> Result<serde_json::Value, String> {
    if !args.preview
        && matches!(
            args.operation,
            PrOperation::Push
                | PrOperation::Draft
                | PrOperation::Summary { .. }
                | PrOperation::Reply { .. }
        )
    {
        vibe_flow::guided::delivery_disposition()?;
    }
    let body = if matches!(args.operation, PrOperation::Reply { .. }) {
        let mut text = String::new();
        std::io::stdin()
            .lock()
            .take(16385)
            .read_to_string(&mut text)
            .map_err(|_| "reply text must be valid UTF-8")?;
        if text.len() > 16384 {
            return Err("reply text exceeds 16384 bytes".into());
        }
        Some(text)
    } else {
        None
    };
    let env = Env::from_process();
    let paths = Paths::from_env(&env).map_err(|e| e.to_string())?;
    delivery::run(&env, &paths, id, args, body.as_deref())
}

fn guided_result(
    result: Result<serde_json::Value, String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match result {
        Ok(value) => {
            if writeln!(out, "{value}").is_ok() {
                exit::OK
            } else {
                exit::FINDINGS
            }
        }
        Err(message) => {
            let _ = writeln!(err, "vibe: {message}");
            exit::FINDINGS
        }
    }
}

fn start(args: StartArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let brief = match (args.brief, args.brief_file) {
        (Some(_), Some(_)) => {
            let _ = writeln!(err, "vibe: --brief and --brief-file cannot be combined");
            return exit::USAGE;
        }
        (text, None) => text,
        (None, Some(file)) => match fs::read_to_string(&file) {
            Ok(text) => Some(text),
            Err(e) => {
                let _ = writeln!(err, "vibe: {}: {e}", file.display());
                return exit::FINDINGS;
            }
        },
    };
    let env = Env::from_process();
    let paths = match Paths::from_env(&env) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "vibe: {e}");
            return exit::FINDINGS;
        }
    };
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "vibe: cannot read the working directory: {e}");
            return exit::FINDINGS;
        }
    };
    let req = StartRequest {
        id: args.id,
        repos: args.repos,
        from: args.from,
        branch: args.branch,
        brief,
    };
    start::run(&env, &paths, &cwd, req, out, err)
}

/// `vibe task list` and `vibe task status`: print the rows; exit 1 when any row has a problem.
fn report(
    id: Option<&str>,
    json: bool,
    detail: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let env = Env::from_process();
    let rows = Paths::from_env(&env)
        .map_err(|e| e.to_string())
        .and_then(|paths| status::collect(&env, &paths, id));
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            let _ = writeln!(err, "vibe: {e}");
            return exit::FINDINGS;
        }
    };
    let text = if json {
        status::render_json(&rows)
    } else {
        status::render_table(&rows, detail)
    };
    let _ = out.write_all(text.as_bytes());
    if status::has_problems(&rows) {
        exit::FINDINGS
    } else {
        exit::OK
    }
}

/// `vibe task remove` and `vibe task archive`: both need the store and nothing else.
fn lifecycle(id: &str, archiving: bool, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let env = Env::from_process();
    let paths = match Paths::from_env(&env) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "vibe: {e}");
            return exit::FINDINGS;
        }
    };
    if archiving {
        archive::run(&env, &paths, id, out, err)
    } else {
        remove::run(&env, &paths, id, out, err)
    }
}
