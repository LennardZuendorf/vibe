//! The host-neutral hook engine behind `vibe hook <event> --host <id>`.
//!
//! One entry per event. It normalizes the host's stdin into an [`Event`], runs the owners in
//! the D25 order, and renders the combined [`Verdict`] in the host's own output format:
//!
//! - pre-tool: the spec guard, then the flow guard; any block wins.
//! - stop: the flow stop gate, then spec validation. A stop that already blocked once
//!   (`stop_active`) never blocks again.
//! - session-start: the store re-projection notice, the spec router, then the flow content.
//!   Hermes has no global `AGENTS.md`: its session-start hook (the first `pre_llm_call` of a
//!   session) carries the store's instructions alone, and the first turn's prompt hook
//!   carries the spec router and the flow content. Hermes spills one hook's context above
//!   10000 characters, so the two travel in separate hooks.
//! - post-tool: spec validation, then acceptance context for a completed Claude delegate.
//! - prompt: the flow content.
//!
//! At a checkout parent (a root with neither `.git` nor `.vibe`) the engine picks roots itself:
//! a tool hook uses the repo holding its target; prompt, session-start and stop run once per
//! child repo whose cursor is not idle, each answer under a `[<dir>]` heading.
//!
//! Hooks fail open: input the engine cannot read, an owner that panics, or an owner answer it
//! cannot prove is a block all end as exit 0 with no output (D26).
mod event;
mod render;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use serde_json::Value;

pub use event::{Event, Kind, parse};
pub use render::{Rendered, Verdict, render, render_full};

use crate::paths::{Harness, Paths};

/// The largest store `AGENTS.md` the hook injects; a bigger file is left out and named.
const MAX_INSTRUCTIONS: u64 = 256 * 1024;

/// An owner's answer: its verdict, plus the diagnostics it wrote to stderr.
struct Owned {
    verdict: Verdict,
    diag: String,
}

impl Owned {
    /// Reads an owner's exit code and streams: exit 2 is a proven block carrying the stderr
    /// text; any other exit is a pass, its stderr kept as diagnostics.
    fn from_exit(code: u8, context: Option<String>, stderr: &str) -> Owned {
        if code == 2 {
            let reason = stderr.trim();
            let reason = if reason.is_empty() { "blocked" } else { reason };
            return Owned {
                verdict: Verdict::Block(reason.to_string()),
                diag: String::new(),
            };
        }
        Owned {
            verdict: context.map_or(Verdict::Pass, Verdict::Context),
            diag: stderr.to_string(),
        }
    }
}

/// Combines verdicts: the first block wins; otherwise the contexts join, in order.
pub fn merge(parts: impl IntoIterator<Item = Verdict>) -> Verdict {
    let mut context: Vec<String> = Vec::new();
    for part in parts {
        match part {
            Verdict::Block(reason) => return Verdict::Block(reason),
            Verdict::Context(text) => context.push(text),
            Verdict::Pass => {}
        }
    }
    if context.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Context(context.join("\n\n"))
    }
}

/// The model-facing text in a Claude-shaped owner answer (`{}` and anything else: none).
fn context_text(stdout: &[u8]) -> Option<String> {
    let doc: Value = serde_json::from_slice(stdout).ok()?;
    [
        "/hookSpecificOutput/additionalContext",
        "/additional_context",
        "/additionalContext",
        "/systemMessage",
    ]
    .into_iter()
    .find_map(|p| doc.pointer(p).and_then(Value::as_str))
    .filter(|t| !t.is_empty())
    .map(str::to_string)
}

fn absolute(cwd: &Path) -> PathBuf {
    if cwd.is_absolute() {
        return cwd.to_path_buf();
    }
    std::env::current_dir().map_or_else(|_| cwd.to_path_buf(), |here| here.join(cwd))
}

// --- the owners ------------------------------------------------------------------------------

/// The most child repos a checkout parent fans out to.
const MAX_CHILDREN: usize = 16;

/// The child repos of `root` when it is a checkout parent: its immediate, non-symlink
/// subdirectories holding `.git` or `.vibe`, sorted bytewise and capped at 16, with the one
/// stderr line a cap adds. `None` when `root` holds `.git` or `.vibe` itself, or has no child
/// repo: then nothing about the hook changes.
pub fn child_repos(root: &Path) -> Option<(Vec<PathBuf>, Option<String>)> {
    if root.join(".git").exists() || root.join(".vibe").exists() {
        return None;
    }
    let mut repos: Vec<(OsString, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| (entry.file_name(), entry.path()))
        .filter(|(_, dir)| dir.join(".git").exists() || dir.join(".vibe").exists())
        .collect();
    if repos.is_empty() {
        return None;
    }
    repos.sort_by(|a, b| a.0.as_encoded_bytes().cmp(b.0.as_encoded_bytes()));
    let note = (repos.len() > MAX_CHILDREN).then(|| {
        format!(
            "vibe hook: {} has {} repos \u{2014} using the first {MAX_CHILDREN}\n",
            root.display(),
            repos.len()
        )
    });
    repos.truncate(MAX_CHILDREN);
    Some((repos.into_iter().map(|(_, dir)| dir).collect(), note))
}

/// The child repos of the root today's resolution picks for `event`.
fn event_children(event: &Event) -> Option<(Vec<PathBuf>, Option<String>)> {
    child_repos(flow_paths(event, None).root())
}

/// The child repo of `children` that holds the absolute target of a file tool in `event`.
fn target_child(children: &[PathBuf], event: &Event) -> Option<PathBuf> {
    let target = event.tool_input.get("file_path")?.as_str()?;
    let target = absolute_in(&event.cwd, Path::new(target));
    children.iter().find(|c| target.starts_with(c)).cloned()
}

fn absolute_in(cwd: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        absolute(cwd).join(path)
    }
}

/// Runs one `vibe-spec hook <sub>` over the owner payload. With `root`, the owner sees that
/// repo as its project: `CLAUDE_PROJECT_DIR` names it.
fn spec(event: &Event, sub: &str, payload: &[u8], root: Option<&Path>) -> Owned {
    let mut env: BTreeMap<OsString, OsString> = std::env::vars_os().collect();
    if let Some(root) = root {
        env.insert(
            OsString::from("CLAUDE_PROJECT_DIR"),
            root.as_os_str().to_owned(),
        );
    }
    let runtime = vibe_spec::Runtime {
        cwd: absolute(&event.cwd),
        env,
    };
    let argv = [
        OsString::from("vibe-spec"),
        OsString::from("hook"),
        OsString::from(sub),
    ];
    let mut input: &[u8] = payload;
    let out = vibe_spec::run_cli(&argv, &runtime, &mut input);
    Owned::from_exit(
        out.exit,
        context_text(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
    )
}

fn flow_paths(event: &Event, root: Option<&Path>) -> vibe_flow::paths::FlowPaths {
    vibe_flow::paths::FlowPaths::resolve(
        root,
        None,
        &absolute(&event.cwd),
        &vibe_flow::paths::Process,
    )
    .with_embedded(crate::payload::flow_embedding())
}

fn flow_owned(out: vibe_flow::cmd::Outcome) -> Owned {
    Owned::from_exit(out.code, None, &out.stderr)
}

/// A flow owner whose answer is plain model-facing text on stdout (the context hooks):
/// text is context, silence is a pass. These hooks never block, so exit 2 is not read as one.
fn flow_context(out: vibe_flow::cmd::Outcome) -> Owned {
    let text = out.stdout.trim_end();
    Owned {
        verdict: if text.is_empty() || out.code == 2 {
            Verdict::Pass
        } else {
            Verdict::Context(text.to_string())
        },
        diag: out.stderr,
    }
}

/// The flow's prompt content: the level line, the orders on a moved cursor, the warnings
/// relay and the drift nudge. Empty in a repo without flow.
fn flow_prompt(event: &Event, payload: &[u8], root: Option<&Path>) -> Owned {
    flow_context(vibe_flow::hook::prompt(&flow_paths(event, root), payload))
}

/// The flow's session-start content: the doctrine and the `session-start` channel, or only a
/// staleness line on a resumed session. Empty in a repo without flow.
fn flow_session_start(event: &Event, payload: &[u8], root: Option<&Path>) -> Owned {
    flow_context(vibe_flow::hook::session_start(
        &flow_paths(event, root),
        payload,
    ))
}

/// What the store's `AGENTS.md` is introduced with in the first-turn context; `vibe doctor`
/// counts it against Hermes's spill limit.
pub const INSTRUCTIONS_PREFIX: &str = "Global instructions (the vibe store's AGENTS.md):\n\n";

/// The store's `AGENTS.md` as model-facing context: Hermes reads no global `AGENTS.md`, so the
/// first turn of a session carries it. Read at hook time, so an edited store applies at once.
/// Silent when the store has none, or when it cannot be read.
fn store_instructions() -> Owned {
    let pass = |diag: String| Owned {
        verdict: Verdict::Pass,
        diag,
    };
    let Ok(paths) = Paths::from_env(&vibe_core::dirs::Env::from_process()) else {
        return pass(String::new());
    };
    let file = paths.store_agents();
    let Ok(meta) = std::fs::metadata(&file) else {
        return pass(String::new());
    };
    if !meta.is_file() {
        return pass(String::new());
    }
    if meta.len() > MAX_INSTRUCTIONS {
        return pass(format!(
            "vibe hook: {} is larger than {MAX_INSTRUCTIONS} bytes \u{2014} not injected\n",
            file.display()
        ));
    }
    match std::fs::read_to_string(&file) {
        Ok(text) if !text.trim().is_empty() => Owned {
            verdict: Verdict::Context(format!("{INSTRUCTIONS_PREFIX}{}", text.trim_end())),
            diag: String::new(),
        },
        Ok(_) => pass(String::new()),
        Err(e) => pass(format!(
            "vibe hook: {}: {e} \u{2014} skipped\n",
            file.display()
        )),
    }
}

/// The pre-tool owners for one event.
fn pre_tool_owners(
    host: Harness,
    event: &Event,
    payload: &[u8],
    root: Option<&Path>,
) -> (Verdict, String) {
    chain(vec![
        Box::new(|| spec(event, "guard", payload, root)),
        Box::new(|| {
            let paths = flow_paths(event, root);
            flow_owned(if host == Harness::Claude {
                vibe_flow::hook::guard(&paths, payload)
            } else {
                vibe_flow::hook::guard_as(&paths, payload, None)
            })
        }),
    ])
}

/// The pre-tool decision. A patch (Hermes V4A `patch`, OpenCode/OMP patches, Codex `apply_patch`,
/// Droid `ApplyPatch`) can name several files in one call, and the event carries one target:
/// each file is judged on its own and any block wins.
fn pre_tool(host: Harness, event: &Event, stdin: &[u8], payload: &[u8]) -> (Verdict, String) {
    per_file(host, event, stdin, payload, pre_tool_owners)
}

/// A tool-event owner chain; `root` overrides the flow and spec root.
type Owners = fn(Harness, &Event, &[u8], Option<&Path>) -> (Verdict, String);

/// Runs `owners` on `event`. At a checkout parent the target's child repo is the root: the
/// event's cwd and the owners' root both become that repo. A target outside every child, or
/// no target, keeps today's root.
fn targeted(
    host: Harness,
    event: &Event,
    payload: &[u8],
    children: Option<&[PathBuf]>,
    owners: Owners,
) -> (Verdict, String) {
    match children.and_then(|c| target_child(c, event)) {
        Some(child) => {
            let mut one = event.clone();
            one.cwd.clone_from(&child);
            let payload = one.owner_payload(payload);
            owners(host, &one, &payload, Some(&child))
        }
        None => owners(host, event, payload, None),
    }
}

/// Runs `owners` once on `event`, or once per file of a patch with that file as the target.
fn per_file(
    host: Harness,
    event: &Event,
    stdin: &[u8],
    payload: &[u8],
    owners: Owners,
) -> (Verdict, String) {
    let children = event_children(event).map(|(children, _)| children);
    let files = event::event_patch_files(host, event);
    if files.is_empty() {
        return targeted(host, event, payload, children.as_deref(), owners);
    }
    let mut verdicts = Vec::new();
    let mut diag = String::new();
    for file in files {
        let mut one = event.clone();
        one.tool = event::owner_tool(host, event.tool.as_deref());
        if let Value::Object(map) = &mut one.tool_input {
            map.insert("file_path".into(), Value::String(file));
        }
        let (verdict, d) = targeted(
            host,
            &one,
            &one.owner_payload(stdin),
            children.as_deref(),
            owners,
        );
        diag.push_str(&d);
        let blocked = matches!(verdict, Verdict::Block(_));
        verdicts.push(verdict);
        if blocked {
            break;
        }
    }
    (merge(verdicts), diag)
}

fn post_tool_owners(
    _host: Harness,
    event: &Event,
    payload: &[u8],
    root: Option<&Path>,
) -> (Verdict, String) {
    chain(vec![Box::new(|| spec(event, "validate", payload, root))])
}

/// The store re-projection of `vibe hook session-start`: the notice line, when there is one.
fn reprojection() -> (Option<String>, String) {
    match crate::cmd::hook::reprojection_notice() {
        Ok(notice) => (notice, String::new()),
        Err(cause) => (
            None,
            format!(
                "vibe hook: {} \u{2014} skipped\n",
                crate::cmd::common::one_line(&cause)
            ),
        ),
    }
}

/// Runs the owners in order, stopping at the first block.
fn chain(owners: Vec<Box<dyn FnOnce() -> Owned + '_>>) -> (Verdict, String) {
    let mut verdicts = Vec::new();
    let mut diag = String::new();
    for owner in owners {
        let owned = owner();
        diag.push_str(&owned.diag);
        let blocked = matches!(owned.verdict, Verdict::Block(_));
        verdicts.push(owned.verdict);
        if blocked {
            break;
        }
    }
    (merge(verdicts), diag)
}

/// The verdict and diagnostics of the context and stop owners for one repo (`root`), or for the
/// resolved root when `root` is `None`.
fn repo_owners(
    host: Harness,
    kind: Kind,
    event: &Event,
    payload: &[u8],
    root: Option<&Path>,
) -> (Verdict, String) {
    match kind {
        Kind::Stop if event.stop_active => {
            chain(vec![Box::new(|| spec(event, "validate", payload, root))])
        }
        Kind::Stop => chain(vec![
            Box::new(|| flow_owned(vibe_flow::hook::stop(&flow_paths(event, root), payload))),
            Box::new(|| spec(event, "validate", payload, root)),
        ]),
        Kind::Prompt if host == Harness::Hermes && event.first_turn => chain(vec![
            Box::new(|| spec(event, "session-start", payload, root)),
            Box::new(|| flow_session_start(event, payload, root)),
            Box::new(|| flow_prompt(event, payload, root)),
        ]),
        Kind::Prompt => chain(vec![Box::new(|| flow_prompt(event, payload, root))]),
        Kind::SessionStart => chain(vec![
            Box::new(|| spec(event, "session-start", payload, root)),
            Box::new(|| flow_session_start(event, payload, root)),
        ]),
        Kind::PreTool | Kind::PostTool => (Verdict::Pass, String::new()),
    }
}

/// At a checkout parent: today's owners once per child whose cursor is not idle, each answer
/// under a `[<dir>]` heading. A block is the first one in name order, prefixed the same way.
fn fan_out(
    host: Harness,
    kind: Kind,
    event: &Event,
    stdin: &[u8],
    children: &[PathBuf],
) -> (Verdict, String) {
    let mut verdicts = Vec::new();
    let mut diag = String::new();
    for child in children {
        let paths = flow_paths(event, Some(child));
        if vibe_flow::orders::current_state_and_feature(&paths).0 == "idle" {
            continue;
        }
        let mut one = event.clone();
        one.cwd.clone_from(child);
        let (verdict, d) = repo_owners(host, kind, &one, &one.owner_payload(stdin), Some(child));
        diag.push_str(&d);
        let name = child
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        verdicts.push(match verdict {
            Verdict::Context(text) => Verdict::Context(format!("[{name}]\n{text}")),
            Verdict::Block(reason) => Verdict::Block(format!("[{name}] {reason}")),
            Verdict::Pass => Verdict::Pass,
        });
    }
    (merge(verdicts), diag)
}

fn execute(host: Harness, kind: Kind, stdin: &[u8]) -> Rendered {
    let Some(event) = parse(host, kind, stdin) else {
        return Rendered::silent();
    };
    let payload = event.owner_payload(stdin);
    let mut notice = None;
    let mut head = String::new();
    let (verdict, diag) = match kind {
        Kind::PreTool => pre_tool(host, &event, stdin, &payload),
        Kind::PostTool => {
            let (validation, diag) = per_file(host, &event, stdin, &payload, post_tool_owners);
            let returned = if host == Harness::Claude {
                flow_context(vibe_flow::hook::delegate_returned(
                    &flow_paths(&event, None),
                    &payload,
                ))
                .verdict
            } else {
                Verdict::Pass
            };
            (merge([validation, returned]), diag)
        }
        Kind::Prompt | Kind::Stop | Kind::SessionStart => {
            if kind == Kind::SessionStart {
                let (line, diag) = reprojection();
                notice = line;
                head = diag;
            }
            let children = event_children(&event);
            if let Some((_, note)) = &children {
                head.push_str(note.as_deref().unwrap_or_default());
            }
            if kind == Kind::SessionStart && host == Harness::Hermes {
                chain(vec![Box::new(store_instructions)])
            } else if let Some((children, _)) = children {
                fan_out(host, kind, &event, stdin, &children)
            } else {
                repo_owners(host, kind, &event, &payload, None)
            }
        }
    };
    // A stop that already blocked once must not block again, or the turn never ends.
    let verdict = match verdict {
        Verdict::Block(_) if kind == Kind::Stop && event.stop_active => Verdict::Pass,
        other => other,
    };
    let mut out = render_full(host, kind, &verdict, notice.as_deref());
    if out.code != 2 {
        out.stderr.extend_from_slice(head.as_bytes());
        out.stderr.extend_from_slice(diag.as_bytes());
    }
    out
}

/// Runs one hook event for `host` over its stdin, with the streams. Fails open: anything the
/// engine cannot read or finish is exit 0 with no output.
pub fn run_full(host: Harness, kind: Kind, stdin: &[u8]) -> Rendered {
    catch_unwind(AssertUnwindSafe(|| execute(host, kind, stdin)))
        .unwrap_or_else(|_| Rendered::silent())
}

/// [`run_full`]'s exit code and stdout.
pub fn run(host: Harness, kind: Kind, stdin: &[u8]) -> (u8, Vec<u8>) {
    let out = run_full(host, kind, stdin);
    (out.code, out.stdout)
}
