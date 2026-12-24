//! Host profiles: one per host id.
//!
//! A profile claims a capability only when a documented flag or the engine
//! enforces it, and a probe saw it.
//! Anything unverified stays unclaimed, and a profile missing a required
//! capability makes the run `could_not_run` naming it, before any process
//! starts.
use super::codex;
use super::opencode;
use super::spawn::{
    Answer, SpawnError, SpawnRequest, Step, StepCap, resolve_program, scrubbed, spawn,
};
use crate::paths::Env;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    /// Read-only tools only.
    ToolRestriction,
    /// One machine-readable answer on stdout.
    StructuredAnswer,
    TurnLimit,
    /// Does not load AGENTS.md, CLAUDE.md or skills from the working directory.
    NoAutoloadedInstructions,
}

/// Every capability a host must enforce, in the order a gap is reported.
pub const REQUIRED: [Capability; 4] = [
    Capability::ToolRestriction,
    Capability::StructuredAnswer,
    Capability::TurnLimit,
    Capability::NoAutoloadedInstructions,
];

impl Capability {
    pub fn name(self) -> &'static str {
        match self {
            Self::ToolRestriction => "tool restriction",
            Self::StructuredAnswer => "structured answer",
            Self::TurnLimit => "turn limit",
            Self::NoAutoloadedInstructions => "no auto-loaded instructions",
        }
    }
}

/// How a host receives the prompt. Argv is bounded by ARG_MAX (E2BIG), so a
/// host that reads stdin must use `Stdin`; `Arg` appends the prompt to the
/// prepared arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptVia {
    Arg,
    Stdin,
}

/// What a profile is given to start, or to prove, one agent.
pub struct RunContext<'a> {
    pub cwd: &'a Path,
    /// This agent's own directory (mode 0700), outside every agent's working
    /// directory and removed when the agent ends.
    pub private: &'a Path,
    /// The reviewed worktrees themselves, which no agent may be given.
    pub repos: &'a [PathBuf],
    /// The host program resolved against `PATH`.
    pub binary: &'a Path,
    /// A model name or tier alias; `None` keeps the host default. A host
    /// without these names ignores it.
    pub model: Option<&'a str>,
    pub turns: u64,
    /// The parent environment, not scrubbed: read it, do not forward it.
    pub env: &'a dyn Env,
}

/// The child's arguments, and variables set on top of the scrubbed environment.
pub struct Prepared {
    pub args: Vec<String>,
    pub set_env: Vec<(String, String)>,
    /// Where the child starts; `None` is the agent's working directory.
    pub cwd: Option<PathBuf>,
}

/// A profile's proof that its restriction holds.
pub type Preflight = fn(&RunContext) -> Result<(), String>;

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    pub binary: &'static str,
    pub capabilities: &'static [Capability],
    /// Environment variables set inside a session of this host.
    pub markers: &'static [&'static str],
    /// Credentials passed through to the child.
    pub auth_env: &'static [&'static str],
    pub verified_against: &'static str,
    pub prompt_via: PromptVia,
    /// Arguments and variables for one child; may write files under `private`.
    /// An error is a failed answer and no process starts.
    pub prepare: fn(&RunContext) -> Result<Prepared, String>,
    /// The answer text inside the child's stdout.
    pub answer: fn(stdout: &str) -> Result<String, String>,
    /// Counts one step of the stream, so the engine stops the child past
    /// `turns`; `None` when the host limits turns itself.
    pub is_step: Option<fn(&str) -> Step>,
    /// Proves the restriction holds, once per run and before any model call.
    pub preflight: Option<Preflight>,
    /// Text on stderr that voids an answer, such as a fallback to another agent.
    pub stderr_refusals: &'static [&'static str],
    /// Names the host loads as instructions or code whatever it is told, which
    /// the engine renames in every scratch copy.
    pub reserved_files: &'static [&'static str],
    /// The host takes the nearest git work tree as its project, so the engine
    /// makes each agent's working directory one.
    pub needs_git_root: bool,
}

fn claude_prepare(c: &RunContext) -> Result<Prepared, String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "json",
        "--max-turns",
        &c.turns.to_string(),
        "--tools=Read,Grep,Glob",
        "--permission-mode",
        "dontAsk",
        "--safe-mode",
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--no-session-persistence",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    if let Some(m) = c.model {
        args.push("--model".into());
        args.push(m.into());
    }
    Ok(Prepared {
        args,
        set_env: Vec::new(),
        cwd: None,
    })
}

/// `--output-format json` prints an object, or a list of events ending in one,
/// whose `result` string holds the answer.
fn claude_answer(stdout: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("the host output is not JSON: {e}"))?;
    let obj = match v {
        Value::Array(items) => items
            .into_iter()
            .rev()
            .find(|e| e["type"] == "result")
            .ok_or("the host output has no result event")?,
        other => other,
    };
    if obj["is_error"] == true {
        let why = obj["subtype"].as_str().unwrap_or("error");
        return Err(format!("the host reported an error: {why}"));
    }
    obj["result"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "the host output has no result string".into())
}

fn bare(args: &[&str]) -> Result<Prepared, String> {
    Ok(Prepared {
        args: args.iter().map(|s| (*s).to_string()).collect(),
        set_env: Vec::new(),
        cwd: None,
    })
}

fn exec_prepare(_: &RunContext) -> Result<Prepared, String> {
    bare(&["exec"])
}

fn plain_answer(stdout: &str) -> Result<String, String> {
    Ok(stdout.to_string())
}

static PROFILES: [Profile; 4] = [
    Profile {
        id: "claude",
        binary: "claude",
        // Pinned against `claude --help` of 2.1.336: -p/--print and
        // --output-format json (StructuredAnswer), --tools (ToolRestriction),
        // --safe-mode (NoAutoloadedInstructions: CLAUDE.md, skills, plugins,
        // hooks off). --max-turns is accepted and enforced (error_max_turns
        // observed) but is absent from --help: TurnLimit rests on that
        // observation, not a listed flag. With no prompt argument `-p` reads
        // the prompt from stdin (probed live), so no brief rides on argv.
        capabilities: &REQUIRED,
        markers: &["CLAUDECODE"],
        auth_env: &[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_BASE_URL",
            "CLAUDE_CODE_OAUTH_TOKEN",
        ],
        verified_against: "claude 2.1.336 `claude --help` (--max-turns unlisted, probed live); https://docs.claude.com/en/docs/claude-code/plugins",
        prompt_via: PromptVia::Stdin,
        prepare: claude_prepare,
        answer: claude_answer,
        is_step: None,
        preflight: None,
        stderr_refusals: &[],
        reserved_files: &[],
        needs_git_root: false,
    },
    Profile {
        id: "opencode",
        binary: "opencode",
        // Probed against a mock model on Linux (the `review_providers_7_canary`
        // tests): deny-all permissions at both levels, a git root of the copy's
        // own and a behaviour pre-flight (ToolRestriction), `--format json`
        // (StructuredAnswer), the engine's `step_start` count (TurnLimit, as
        // `steps` is only advice), and project config off, a start outside the
        // copy, a private HOME and config directory and the renamed files
        // (NoAutoloadedInstructions).
        capabilities: &REQUIRED,
        markers: &["OPENCODE"],
        auth_env: &[],
        verified_against: "opencode 1.19.6 (Linux, mock model); no other version or OS",
        prompt_via: PromptVia::Stdin,
        prepare: opencode::prepare,
        answer: opencode::answer,
        is_step: Some(opencode::is_step),
        preflight: Some(opencode::preflight),
        stderr_refusals: &["Falling back to default agent"],
        // What 1.19.6 takes from the copy under every `OPENCODE_DISABLE_*`
        // variable and `--pure`, as far as probed: a second loader imports the
        // plugins of `.opencode` and `opencode.json`; its runtime applies
        // `tsconfig.json` and `jsconfig.json` paths to its own imports; `read`
        // attaches the nearest instruction file; and ignore files hide code
        // from `grep` and `glob`.
        reserved_files: &[
            ".opencode",
            "opencode.json",
            "opencode.jsonc",
            "tsconfig.json",
            "jsconfig.json",
            ".ignore",
            ".rgignore",
            ".gitignore",
            "AGENTS.md",
            "CLAUDE.md",
            "CONTEXT.md",
        ],
        needs_git_root: true,
    },
    Profile {
        id: "codex",
        binary: "codex",
        // Probed against a mock model on Linux (`review_providers_4_canary`):
        // a deny-all permission profile (ToolRestriction), `--json`
        // (StructuredAnswer), the engine's step count (TurnLimit, as codex has
        // no flag) and an empty CODEX_HOME (NoAutoloadedInstructions).
        capabilities: &REQUIRED,
        markers: &["CODEX_THREAD_ID"],
        auth_env: &["CODEX_API_KEY"],
        verified_against: "codex 0.180.0 (Linux, API key, mock model); macOS unverified",
        prompt_via: PromptVia::Stdin,
        prepare: codex::prepare,
        answer: codex::answer,
        is_step: Some(codex::is_step),
        preflight: Some(codex::preflight),
        stderr_refusals: &[],
        reserved_files: &[],
        needs_git_root: false,
    },
    Profile {
        id: "droid",
        binary: "droid",
        capabilities: &[],
        markers: &[],
        auth_env: &["FACTORY_API_KEY"],
        verified_against: "unverified: https://docs.factory.ai/cli/configuration/plugins (headless flags not confirmed)",
        prompt_via: PromptVia::Arg,
        prepare: exec_prepare,
        answer: plain_answer,
        is_step: None,
        preflight: None,
        stderr_refusals: &[],
        reserved_files: &[],
        needs_git_root: false,
    },
];

pub fn profiles() -> &'static [Profile] {
    &PROFILES
}

pub fn ids() -> Vec<&'static str> {
    PROFILES.iter().map(|p| p.id).collect()
}

/// A usage error: the caller named an unknown host, or none could be inferred.
#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    Unknown {
        given: String,
        ids: Vec<&'static str>,
    },
    Undetermined {
        ids: Vec<&'static str>,
        /// The markers of different hosts that are set; empty when none is.
        markers: Vec<&'static str>,
    },
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown { given, ids } => {
                write!(f, "unknown host '{given}'; hosts: {}", ids.join(", "))
            }
            Self::Undetermined { ids, markers } => {
                let why = if markers.is_empty() {
                    "no host given and none inferred".to_string()
                } else {
                    format!(
                        "no host given and markers of several hosts are set ({})",
                        markers.join(", ")
                    )
                };
                write!(f, "{why}; pass --host <{}>", ids.join("|"))
            }
        }
    }
}

impl std::error::Error for ResolveError {}

/// `--host` wins; otherwise the one profile whose marker is set. Markers of two
/// hosts (one CLI started inside another) infer nothing.
pub fn resolve(flag: Option<&str>, env: &dyn Env) -> Result<&'static Profile, ResolveError> {
    if let Some(id) = flag {
        return PROFILES
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| ResolveError::Unknown {
                given: id.to_string(),
                ids: ids(),
            });
    }
    let set: Vec<(&'static Profile, &'static str)> = PROFILES
        .iter()
        .filter_map(|p| {
            let marker = p.markers.iter().find(|m| env.get(m).is_some())?;
            Some((p, *marker))
        })
        .collect();
    match set.as_slice() {
        [(only, _)] => Ok(only),
        _ => Err(ResolveError::Undetermined {
            ids: ids(),
            markers: set.iter().map(|(_, marker)| *marker).collect(),
        }),
    }
}

/// `Err` names the first required capability the profile does not claim.
pub fn check_capabilities(profile: &Profile) -> Result<(), String> {
    for cap in REQUIRED {
        if !profile.capabilities.contains(&cap) {
            return Err(format!(
                "host '{}' cannot enforce {}",
                profile.id,
                cap.name()
            ));
        }
    }
    Ok(())
}

pub struct HostRun<'a> {
    pub prompt: &'a str,
    pub model: Option<&'a str>,
    pub turns: u64,
    pub cwd: &'a Path,
    pub private: &'a Path,
    pub repos: &'a [PathBuf],
    pub deadline: Duration,
    pub parent_env: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum RunError {
    /// A capability gap: the run is `could_not_run` and no process started.
    CouldNotRun(String),
    /// The profile refused to prepare or prove the child; no model started.
    Prepare(String),
    Spawn(SpawnError),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CouldNotRun(m) | Self::Prepare(m) => write!(f, "{m}"),
            Self::Spawn(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RunError {}

struct Vars<'a>(&'a [(String, String)]);

impl Env for Vars<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0
            .iter()
            .find(|(k, v)| k == key && !v.is_empty())
            .map(|(_, v)| v.clone())
    }
}

/// The host program on the child's `PATH`, made absolute so a relative entry
/// can never reach into the agent's working directory.
fn binary(profile: &Profile, run: &HostRun<'_>) -> Result<PathBuf, RunError> {
    let auth: Vec<String> = profile.auth_env.iter().map(|s| (*s).to_string()).collect();
    let found = resolve_program(profile.binary, &scrubbed(&run.parent_env, &auth))
        .ok_or_else(|| RunError::Spawn(SpawnError::NotFound(profile.binary.to_string())))?;
    std::path::absolute(&found).map_err(|e| RunError::Spawn(SpawnError::Io(e.to_string())))
}

fn context<'a>(run: &HostRun<'a>, binary: &'a Path, env: &'a dyn Env) -> RunContext<'a> {
    RunContext {
        cwd: run.cwd,
        private: run.private,
        repos: run.repos,
        binary,
        model: run.model,
        turns: run.turns,
        env,
    }
}

/// Run the profile's pre-flight, if it has one. `run.prompt` is not used.
pub fn preflight(profile: &Profile, run: &HostRun<'_>) -> Result<(), RunError> {
    let Some(check) = profile.preflight else {
        return Ok(());
    };
    let binary = binary(profile, run)?;
    let vars = Vars(&run.parent_env);
    check(&context(run, &binary, &vars)).map_err(RunError::Prepare)
}

/// Check the capabilities, then spawn the host headless. Fails closed.
pub fn run_host(profile: &Profile, run: &HostRun<'_>) -> Result<Answer, RunError> {
    check_capabilities(profile).map_err(RunError::CouldNotRun)?;
    let binary = binary(profile, run)?;
    let vars = Vars(&run.parent_env);
    let mut prepared =
        (profile.prepare)(&context(run, &binary, &vars)).map_err(RunError::Prepare)?;
    if profile.prompt_via == PromptVia::Arg {
        prepared.args.push(run.prompt.to_string());
    }
    spawn(&SpawnRequest {
        program: binary.to_string_lossy().into_owned(),
        args: prepared.args,
        cwd: prepared.cwd.unwrap_or_else(|| run.cwd.to_path_buf()),
        deadline: run.deadline,
        parent_env: run.parent_env.clone(),
        auth_env: profile.auth_env.iter().map(|s| (*s).to_string()).collect(),
        stdin_text: (profile.prompt_via == PromptVia::Stdin).then(|| run.prompt.to_string()),
        set_env: prepared.set_env,
        step_cap: profile.is_step.map(|is_step| StepCap {
            max: run.turns,
            is_step,
        }),
    })
    .map_err(RunError::Spawn)
}
