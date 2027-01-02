//! `vibe-flow doctor`.
//!
//! Warn-only, read-only, ALWAYS exit 0 — including on missing files, broken
//! symlinks and unreadable JSON. A broken install must still be able to report
//! on itself.
//!
//! - the `tool.jq` check really runs `jq --version`, and jq's *absence* gates
//!   the machine and deps checks onto their lenient, no-jq shortcuts;
//! - a same-named regular file where a directory is expected reports
//!   "is absent".

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::cmd::Outcome;
use crate::machine::Machine;

/// The hook scripts an old vendored install put in `.claude/hooks`.
const HOOK_SCRIPTS: [&str; 4] = [
    "session-start-doctrine.sh",
    "user-prompt-submit-inject.sh",
    "pre-tool-use-guard.sh",
    "stop-gate.sh",
];

/// The `vibe hook` events a `.claude/settings.json` of a repository wires.
const HOOK_EVENTS: [&str; 5] = ["session-start", "prompt", "pre-tool", "post-tool", "stop"];

/// Injectable environment for tests; production reads the process.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `$HOME`, or `None` to read the process environment.
    pub home: Option<String>,
    /// Override the `jq --version` probe: `(present, version)`.
    pub jq: Option<(bool, String)>,
}

fn ok(id: &str, message: &str) -> String {
    format!("ok   {id} {message}\n")
}

fn warn(id: &str, message: &str) -> String {
    format!("warn {id} {message}\n")
}

fn is_regular_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file())
}

fn is_directory(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The `core.spec` / `core.vibe` check: a real directory passes, a resolving
/// symlink passes and names its target, a broken link is called out.
fn check_link_or_dir(id: &str, path: &Path) -> String {
    let show = path.display();
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return warn(id, &format!("{show} is absent"));
    };
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(path)
            .map(|target| target.display().to_string())
            .unwrap_or_else(|_| "?".to_string());
        if path.exists() {
            return ok(id, &format!("{show} -> {target} (symlink resolves)"));
        }
        return warn(id, &format!("{show} -> {target} is a BROKEN symlink"));
    }
    if meta.is_dir() {
        return ok(id, &format!("{show} is a real directory"));
    }
    warn(id, &format!("{show} is absent"))
}

/// `(present, version)` from actually running `<tool> --version`.
fn tool_version(tool: &str) -> (bool, String) {
    let output = Command::new(tool)
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => (
            true,
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        ),
        _ => (false, String::new()),
    }
}

fn check_tool_jq(jq: &(bool, String)) -> String {
    if jq.0 {
        ok("tool.jq", &format!("jq present ({})", jq.1))
    } else {
        warn(
            "tool.jq",
            "jq not installed (recommended, not required) — machine + manifest checks unverified",
        )
    }
}

fn check_machine(vibe_dir: &Path, jq_present: bool) -> String {
    let path = vibe_dir.join("state-machine.json");
    if !is_regular_file(&path) {
        return warn(
            "machine",
            &format!(
                "state-machine.json missing at {} — flow harness incomplete",
                path.display()
            ),
        );
    }
    if jq_present && Machine::load(vibe_dir).is_err() {
        return warn(
            "machine",
            "state-machine.json is present but not valid JSON",
        );
    }
    ok("machine", "state-machine.json present")
}

/// A warning for each state whose skill has no orders block to print.
fn check_orders(paths: &crate::paths::FlowPaths) -> String {
    let Ok(machine) = Machine::load_paths(paths) else {
        return String::new();
    };
    let text = |value: Option<&serde_json::Value>| {
        value
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    machine
        .state_keys()
        .iter()
        .filter(|state| text(machine.inject(state)).is_none())
        .filter_map(|state| Some((state, text(machine.skill(state))?)))
        .filter(|(state, skill)| crate::orders::block(paths, skill, state).is_none())
        .map(|(state, skill)| {
            warn(
                "orders",
                &format!("{state}: no orders block in the `{skill}` skill"),
            )
        })
        .collect()
}

/// The core checks for a repository whose flow data is the binary's own: there is no data
/// home to look at, so the data, the machine and the cursor are read the way the hooks read
/// them (in-process, through [`crate::paths::FlowPaths`]).
fn check_embedded(paths: &crate::paths::FlowPaths) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let mut lines = String::new();
    if paths.embedded_skill("spec").is_some() {
        lines.push_str(&ok(
            "core.spec",
            &format!("flow data: embedded (vibe {version})"),
        ));
    } else {
        lines.push_str(&warn("core.spec", "the embedded spec skill is missing"));
    }
    lines.push_str(&ok(
        "core.vibe",
        &format!("flow data: embedded (vibe {version})"),
    ));
    let machine = Machine::load_paths(paths);
    lines.push_str(&match &machine {
        Ok(_) => ok("machine", "state-machine.json embedded"),
        Err(_) => warn("machine", "the embedded state-machine.json is not valid"),
    });
    lines.push_str(&check_orders(paths));
    lines.push_str(&check_cursor(paths));
    lines
}

/// jq's `.feature // "none"` interpolation: a string raw, anything else
/// compact JSON.
fn jq_feature_or_none(feature: &serde_json::Value) -> String {
    match feature {
        serde_json::Value::Null | serde_json::Value::Bool(false) => "none".to_string(),
        serde_json::Value::String(text) => text.clone(),
        other => serde_json::to_string(other).unwrap_or_else(|_| "none".to_string()),
    }
}

fn check_cursor(paths: &crate::paths::FlowPaths) -> String {
    let has_cursor = paths.cursor_path().exists()
        || paths.legacy_cursor_path().exists()
        || paths.root().join(".agents/flow/state.json").exists();
    if !has_cursor {
        return ok("cursor", "no flow cursor (idle) — normal when not mid-flow");
    }
    match crate::cursor::read_cursor(paths) {
        Ok(cursor) => ok(
            "cursor",
            &format!(
                "flow cursor valid ({} feature={})",
                cursor.state,
                jq_feature_or_none(&cursor.feature)
            ),
        ),
        Err(reason) => warn(
            "cursor",
            &format!(
                "flow cursor present but invalid — {reason}; `vibe flow state set idle` resets it"
            ),
        ),
    }
}

struct Adapter {
    lines: String,
    settings_present: bool,
    settings_text: String,
}

fn wires(settings: &str, event: &str) -> bool {
    settings.contains(&format!("hook {event} --host claude"))
}

fn check_adapter(root: &Path) -> Adapter {
    let settings_path = root.join(".claude").join("settings.json");
    let settings = std::fs::read_to_string(&settings_path).unwrap_or_default();
    let has_scripts = HOOK_SCRIPTS
        .iter()
        .any(|script| is_regular_file(&root.join(".claude").join("hooks").join(script)));
    if !has_scripts {
        return check_binary_adapter(settings_path.exists(), settings);
    }
    let mut lines = String::new();
    let mut all_present = true;
    for script in HOOK_SCRIPTS {
        let path = root.join(".claude").join("hooks").join(script);
        if is_regular_file(&path) {
            lines.push_str(&ok(
                &format!("adapter.script.{script}"),
                &format!(".claude/hooks/{script} present"),
            ));
        } else {
            lines.push_str(&warn(
                &format!("adapter.script.{script}"),
                &format!(".claude/hooks/{script} missing — run vibe install"),
            ));
            all_present = false;
        }
    }
    let settings_path = root.join(".claude").join("settings.json");
    let settings_present = is_regular_file(&settings_path);
    let settings_text = if settings_present {
        std::fs::read_to_string(&settings_path).unwrap_or_default()
    } else {
        String::new()
    };
    if settings_present {
        let unwired: Vec<&str> = HOOK_SCRIPTS
            .iter()
            .copied()
            .filter(|script| !settings_text.contains(script))
            .collect();
        if unwired.is_empty() {
            lines.push_str(&ok(
                "adapter.activation",
                &format!(
                    "all {} vibe hooks wired in .claude/settings.json",
                    HOOK_SCRIPTS.len()
                ),
            ));
        } else {
            lines.push_str(&warn(
                "adapter.activation",
                &format!(
                    "hooks present but NOT wired in .claude/settings.json (issue #12 gap: {}) — run vibe install",
                    unwired.join(" ")
                ),
            ));
        }
    } else if all_present {
        lines.push_str(&warn(
            "adapter.activation",
            ".claude/settings.json absent — hooks not activated (issue #12 gap) — run vibe install",
        ));
    } else {
        lines.push_str(&warn(
            "adapter.activation",
            ".claude/settings.json absent and hook scripts missing — run vibe install",
        ));
    }
    lines.push_str(&check_delegate_returned(
        root,
        settings_present,
        &settings_text,
    ));
    Adapter {
        lines,
        settings_present,
        settings_text,
    }
}

/// The hooks of a repository without old hook scripts: `vibe hook <event>` in its own
/// settings, else the installed plugin's.
fn check_binary_adapter(settings_present: bool, settings_text: String) -> Adapter {
    let missing: Vec<&str> = HOOK_EVENTS
        .into_iter()
        .filter(|event| !wires(&settings_text, event))
        .collect();
    let mut lines = if missing.is_empty() {
        ok(
            "adapter.activation",
            "all 5 vibe hook events wired in .claude/settings.json",
        )
    } else if missing.len() == HOOK_EVENTS.len() {
        "info adapter.activation no hooks in .claude/settings.json; run vibe doctor --claude to check the installed plugin\n".to_string()
    } else {
        warn(
            "adapter.activation",
            &format!(
                ".claude/settings.json does not wire: {} — run vibe install",
                missing.join(" ")
            ),
        )
    };
    if wires(&settings_text, "post-tool") {
        lines.push_str(&ok(
            "adapter.delegate-returned",
            "PostToolUse Agent|Task wired in .claude/settings.json",
        ));
    }
    lines.push_str(&hosts_without_delegate_hook());
    Adapter {
        lines,
        settings_present,
        settings_text,
    }
}

fn hosts_without_delegate_hook() -> String {
    HOSTS_WITHOUT_DELEGATE_HOOK
        .iter()
        .map(|host| format!("info adapter.delegate-returned.{host} skipped (no equivalent hook)\n"))
        .collect()
}

/// The delegate-returned hook is wired as PostToolUse (Agent|Task) on Claude
/// only; hosts without an equivalent hook get an informational line.
const DELEGATE_HOOK: &str = "delegate-returned.sh";
const HOSTS_WITHOUT_DELEGATE_HOOK: [&str; 3] = ["opencode", "codex", "droid"];

fn check_delegate_returned(root: &Path, settings_present: bool, settings_text: &str) -> String {
    let mut lines = String::new();
    let script = root.join(".claude").join("hooks").join(DELEGATE_HOOK);
    if !is_regular_file(&script) {
        lines.push_str(&warn(
            "adapter.delegate-returned",
            &format!(".claude/hooks/{DELEGATE_HOOK} missing — run vibe install"),
        ));
    } else if settings_present && settings_text.contains(DELEGATE_HOOK) {
        lines.push_str(&ok(
            "adapter.delegate-returned",
            "PostToolUse Agent|Task wired in .claude/settings.json",
        ));
    } else {
        lines.push_str(&warn(
            "adapter.delegate-returned",
            "hook present but NOT wired in .claude/settings.json (PostToolUse Agent|Task) — run vibe install",
        ));
    }
    lines.push_str(&hosts_without_delegate_hook());
    lines
}

/// `find <dir> -maxdepth N -type f -name plugin.json -path '*vibe*'` — the
/// starting point is never descended when it is a symlink (find's default
/// `-P`).
fn find_plugin_json(start: &Path, max_depth: u32) -> bool {
    if is_symlink(start) {
        return false;
    }
    fn visit(dir: &Path, level: u32, max_depth: u32) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        let child_level = level + 1;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file()
                && entry.file_name() == "plugin.json"
                && path.to_string_lossy().contains("vibe")
            {
                return true;
            }
            if kind.is_dir() && child_level < max_depth && visit(&path, child_level, max_depth) {
                return true;
            }
        }
        false
    }
    visit(start, 0, max_depth)
}

/// `find <dir> -maxdepth N -iname <name>`; the starting point's own basename
/// counts.
fn find_iname_below(start: &Path, name: &str, max_depth: u32) -> bool {
    let target = name.to_lowercase();
    let base = start
        .file_name()
        .map(|value| value.to_string_lossy().to_lowercase());
    if base.as_deref() == Some(target.as_str()) {
        return true;
    }
    if is_symlink(start) {
        return false;
    }
    fn visit(dir: &Path, level: u32, target: &str, max_depth: u32) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        let child_level = level + 1;
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().to_lowercase() == target {
                return true;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && child_level < max_depth
                && visit(&entry.path(), child_level, target, max_depth)
            {
                return true;
            }
        }
        false
    }
    visit(start, 0, &target, max_depth)
}

fn dep_present(home: &str, name: &str) -> bool {
    if is_directory(Path::new(&format!("{home}/.claude/skills/{name}"))) {
        return true;
    }
    let plugins = PathBuf::from(format!("{home}/.claude/plugins"));
    if !is_directory(&plugins) {
        return false;
    }
    find_iname_below(&plugins, name, 5)
}

fn check_instruction_coverage(vibe_dir: &Path, adapter: &Adapter, home: &str) -> String {
    let skill_md = vibe_dir.join("SKILL.md");
    let doctrine_block = std::fs::read_to_string(&skill_md)
        .map(|text| text.contains("<!-- vibe:doctrine -->"))
        .unwrap_or(false);
    let session_start_wired = adapter.settings_present
        && (adapter.settings_text.contains("session-start-doctrine.sh")
            || wires(&adapter.settings_text, "session-start"));
    let plugins = PathBuf::from(format!("{home}/.claude/plugins"));
    let plugin_installed = is_directory(&plugins) && find_plugin_json(&plugins, 6);
    if doctrine_block || session_start_wired || plugin_installed {
        let mut carriers = Vec::new();
        if doctrine_block {
            carriers.push("doctrine block");
        }
        if session_start_wired {
            carriers.push("SessionStart hook");
        }
        if plugin_installed {
            carriers.push("per-user plugin");
        }
        return ok(
            "instruction.coverage",
            &format!("doctrine reaches the agent via: {}", carriers.join(", ")),
        );
    }
    warn(
        "instruction.coverage",
        "no doctrine coverage — no <!-- vibe:doctrine --> block, no wired SessionStart hook, no per-user plugin; run vibe install (--local or --global) / setup.apply",
    )
}

fn check_deps(vibe_dir: &Path, jq_present: bool, home: &str) -> String {
    let path = vibe_dir.join("reference").join("deps.json");
    if !is_regular_file(&path) {
        return warn(
            "deps.manifest",
            &format!("deps.json missing at {}", path.display()),
        );
    }
    if !jq_present {
        return warn(
            "deps.manifest",
            "deps.json present but jq unavailable — cannot read dependency list",
        );
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return warn("deps.manifest", "deps.json is not valid JSON");
    };
    let Ok(raw) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return warn("deps.manifest", "deps.json is not valid JSON");
    };
    if raw.is_null() || raw == serde_json::Value::Bool(false) {
        return warn("deps.manifest", "deps.json is not valid JSON");
    }
    let mut lines = ok(
        "deps.manifest",
        &format!("dependency manifest valid ({})", path.display()),
    );
    let deps = raw
        .get("deps")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    for dep in deps {
        let Some(name) = dep
            .get("name")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
        else {
            continue;
        };
        let kind = dep
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let degrade = dep
            .get("degrade")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if dep_present(home, name) {
            lines.push_str(&ok(
                &format!("dep.{name}"),
                &format!("{kind} '{name}' present on disk"),
            ));
        } else {
            lines.push_str(&warn(
                &format!("dep.{name}"),
                &format!("{kind} '{name}' not found — degrade: {degrade}"),
            ));
        }
    }
    lines
}

/// The root the report names: three levels up when `skills_dir` really is
/// `<root>/.agents/skills`, else the project root.
fn root_for_report(paths: &crate::paths::FlowPaths) -> PathBuf {
    let skills = crate::orders::skills_dir(paths);
    if let Some(agents) = skills.parent()
        && agents.file_name().is_some_and(|name| name == ".agents")
        && let Some(root) = agents.parent()
    {
        return root.to_path_buf();
    }
    paths.root().to_path_buf()
}

/// Why the flow of a repository that has a cursor would do nothing, or `None` when its data
/// resolves: the state machine loads and the write policy loads with rules. A repository without a cursor has no flow to check.
pub fn data_problem(paths: &crate::paths::FlowPaths) -> Option<String> {
    if !paths.repo_has_flow() {
        return None;
    }
    if let Err(err) = crate::machine::Machine::load_paths(paths) {
        return Some(err);
    }
    let policy = crate::policy::load_policy_paths(paths);
    if let Some(first) = policy.errors.first() {
        return Some(first.clone());
    }
    if policy.policy.rules.is_empty() {
        return Some("the write policy has no rules".to_string());
    }
    None
}

/// `doctor`: the report, exit 0.
pub fn run(paths: &crate::paths::FlowPaths, options: &Options) -> Outcome {
    let home = options.home.clone().unwrap_or_else(|| {
        std::env::var("HOME")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_default()
    });
    let jq = options.jq.clone().unwrap_or_else(|| tool_version("jq"));
    let vibe_dir = paths.data_dir();
    let skills_dir = crate::orders::skills_dir(paths);
    let root = root_for_report(paths);

    let mut stdout = format!("# vibe doctor — {}\n", root.display());
    stdout.push_str(&check_tool_jq(&jq));
    stdout.push_str("info tool.node the hooks do not require Node\n");
    if paths.uses_embedded() {
        stdout.push_str(&check_embedded(paths));
        stdout.push_str("info adapter.activation bundled hooks; run vibe doctor --claude to check the installed plugin\n");
        stdout.push_str("info adapter.delegate-returned bundled Claude PostToolUse Agent|Task uses vibe hook post-tool --host claude\n");
        stdout.push_str(&hosts_without_delegate_hook());
        return Outcome::new(0, stdout, String::new());
    }
    stdout.push_str(&check_link_or_dir("core.spec", &skills_dir.join("spec")));
    stdout.push_str(&check_link_or_dir("core.vibe", vibe_dir));
    stdout.push_str(&check_machine(vibe_dir, jq.0));
    stdout.push_str(&check_orders(paths));
    stdout.push_str(&check_cursor(paths));
    let adapter = check_adapter(&root);
    stdout.push_str(&adapter.lines);
    stdout.push_str(&check_instruction_coverage(vibe_dir, &adapter, &home));
    stdout.push_str(&check_deps(vibe_dir, jq.0, &home));
    Outcome::new(0, stdout, String::new())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{Options, run};
    use crate::paths::{Env, FlowPaths};
    use std::fs;
    use std::path::Path;

    struct NoEnv;

    impl Env for NoEnv {
        fn get(&self, _key: &str) -> Option<String> {
            None
        }
    }

    fn scratch(name: &str) -> vibe_core::testscratch::Scratch {
        vibe_core::testscratch::scratch("vibe-flow", name)
    }

    fn copy(src: &str, dest: &Path) {
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).expect("dir");
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join(src);
        // The committed bytes are the fixture. A Windows checkout hands the
        // same file back with CRLF, and the marker grammar reads differently
        // under it, so normalise to the bytes git actually stores.
        let text = fs::read_to_string(&source).expect("read");
        fs::write(dest, text.replace("\r\n", "\n")).expect("copy");
    }

    fn options() -> Options {
        Options {
            home: Some(scratch("home").display().to_string()),
            jq: Some((true, "jq-1.7".to_string())),
        }
    }

    #[test]
    fn a_complete_old_install_reports_ok_lines_in_order() {
        let root = scratch("ok");
        copy("flow/SKILL.md", &root.join(".agents/skills/vibe/SKILL.md"));
        copy("tasks/SKILL.md", &root.join(".agents/skills/task/SKILL.md"));
        for name in ["quick", "strategy", "config"] {
            copy(
                &format!("{name}/SKILL.md"),
                &root.join(format!(".agents/skills/{name}/SKILL.md")),
            );
        }
        copy(
            "flow/state-machine.json",
            &root.join(".agents/skills/vibe/state-machine.json"),
        );
        copy(
            "flow/content/policy.json",
            &root.join(".agents/skills/vibe/content/policy.json"),
        );
        copy(
            "flow/reference/deps.json",
            &root.join(".agents/skills/vibe/reference/deps.json"),
        );
        fs::write(
            root.join(".agents/skills/vibe/state.json"),
            "{\"flow\":\"idle\",\"phase\":\"idle\",\"feature\":null,\"updated\":\"2026-01-01T00:00:00Z\"}\n",
        )
        .expect("cursor");
        for script in super::HOOK_SCRIPTS
            .iter()
            .copied()
            .chain([super::DELEGATE_HOOK])
        {
            fs::create_dir_all(root.join(".claude/hooks")).expect("hooks");
            fs::write(root.join(".claude/hooks").join(script), "#!/bin/sh\n").expect("hook");
        }
        let settings = format!(
            "{{\"hooks\":\"{} {}\"}}\n",
            super::HOOK_SCRIPTS.join(" "),
            super::DELEGATE_HOOK
        );
        fs::write(root.join(".claude/settings.json"), settings).expect("settings");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let out = run(&paths, &options());
        assert_eq!(out.code, 0);
        assert!(out.stderr.is_empty());
        let ids: Vec<&str> = out
            .stdout
            .lines()
            .skip(1)
            .map(|line| line.split_whitespace().nth(1).unwrap_or(""))
            .collect();
        assert_eq!(
            &ids[..17],
            [
                "tool.jq",
                "tool.node",
                "core.spec",
                "core.vibe",
                "machine",
                "cursor",
                "adapter.script.session-start-doctrine.sh",
                "adapter.script.user-prompt-submit-inject.sh",
                "adapter.script.pre-tool-use-guard.sh",
                "adapter.script.stop-gate.sh",
                "adapter.activation",
                "adapter.delegate-returned",
                "adapter.delegate-returned.opencode",
                "adapter.delegate-returned.codex",
                "adapter.delegate-returned.droid",
                "instruction.coverage",
                "deps.manifest",
            ]
        );
        assert!(ids[17..].iter().all(|id| id.starts_with("dep.")), "{ids:?}");
        assert!(
            out.stdout
                .contains("ok   machine state-machine.json present")
        );
        assert!(
            out.stdout
                .contains("ok   cursor flow cursor valid (idle feature=none)"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn a_repo_that_wires_the_binary_is_fully_wired() {
        let root = scratch("binary-hooks");
        fs::create_dir_all(root.join(".claude")).expect("claude");
        let wire = |events: &[&str]| {
            let text: String = events
                .iter()
                .map(|event| format!("vibe hook {event} --host claude;"))
                .collect();
            fs::write(root.join(".claude/settings.json"), text).expect("settings");
            let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
            run(&paths, &options()).stdout
        };
        let all = wire(&super::HOOK_EVENTS);
        for line in [
            "ok   adapter.activation all 5 vibe hook events wired in .claude/settings.json\n",
            "ok   adapter.delegate-returned PostToolUse Agent|Task wired in .claude/settings.json\n",
            "ok   instruction.coverage doctrine reaches the agent via: SessionStart hook\n",
        ] {
            assert!(all.contains(line), "{line}\n{all}");
        }
        let some = wire(&["session-start", "prompt", "stop"]);
        assert!(
            some.contains(
                "warn adapter.activation .claude/settings.json does not wire: pre-tool post-tool — run vibe install\n"
            ),
            "{some}"
        );
        let none = wire(&[]);
        assert!(
            none.contains("info adapter.activation no hooks in"),
            "{none}"
        );
    }

    #[test]
    fn task_4_3_delegate_returned_reports_wired_unwired_and_absent() {
        let root = scratch("delegate");
        let hooks = root.join(".claude/hooks");
        fs::create_dir_all(&hooks).expect("hooks");
        fs::write(hooks.join("stop-gate.sh"), "#!/bin/sh\n").expect("old install");
        let line = |root: &Path| {
            let paths = FlowPaths::resolve(Some(root), None, root, &NoEnv);
            let out = run(&paths, &options());
            assert_eq!(out.code, 0);
            out.stdout
                .lines()
                .filter(|l| l.contains("adapter.delegate-returned"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let skipped = [
            "info adapter.delegate-returned.opencode skipped (no equivalent hook)",
            "info adapter.delegate-returned.codex skipped (no equivalent hook)",
            "info adapter.delegate-returned.droid skipped (no equivalent hook)",
        ];
        let absent = line(&root);
        assert_eq!(
            absent[0],
            "warn adapter.delegate-returned .claude/hooks/delegate-returned.sh missing — run vibe install"
        );
        assert_eq!(&absent[1..], skipped);
        fs::write(hooks.join("delegate-returned.sh"), "#!/bin/sh\n").expect("script");
        let unwired = line(&root);
        assert_eq!(
            unwired[0],
            "warn adapter.delegate-returned hook present but NOT wired in .claude/settings.json (PostToolUse Agent|Task) — run vibe install"
        );
        fs::write(
            root.join(".claude/settings.json"),
            "{\"hooks\":\"delegate-returned.sh\"}\n",
        )
        .expect("settings");
        let wired = line(&root);
        assert_eq!(
            wired[0],
            "ok   adapter.delegate-returned PostToolUse Agent|Task wired in .claude/settings.json"
        );
        assert_eq!(&wired[1..], skipped);
    }

    #[test]
    fn an_empty_tree_warns_everywhere_and_still_exits_zero() {
        let root = scratch("empty");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let out = run(&paths, &options());
        assert_eq!(out.code, 0);
        assert!(out.stdout.contains("warn core.spec "));
        assert!(out.stdout.contains("warn core.vibe "));
        assert!(out.stdout.contains("warn machine "));
        assert!(
            out.stdout
                .contains("ok   cursor no flow cursor (idle) — normal when not mid-flow"),
            "{}",
            out.stdout
        );
        assert!(out.stdout.contains("warn instruction.coverage "));
        // #156: the fix advice names the installer that exists today. The
        // retired `install.sh --local|--global` form exits 1, so a warning that
        // still advises it sends the user into a failing command.
        assert!(
            out.stdout.contains(
                "warn instruction.coverage no doctrine coverage — no <!-- vibe:doctrine --> block, no wired SessionStart hook, no per-user plugin; run vibe install (--local or --global) / setup.apply"
            ),
            "{}",
            out.stdout
        );
        assert!(out.stdout.contains("warn deps.manifest "));
    }

    #[test]
    fn dependencies_are_found_where_the_host_installs_them() {
        let root = scratch("deps");
        let data = root.join(".agents/skills/vibe");
        fs::create_dir_all(data.join("reference")).expect("reference");
        fs::write(
            data.join("reference/deps.json"),
            r#"{"deps":[
                {"name":"a-skill","kind":"skill","degrade":"do it inline"},
                {"name":"deep","kind":"plugin","degrade":"skip it"},
                {"name":"too-deep","kind":"plugin","degrade":"skip it"},
                {"kind":"nameless"}]}"#,
        )
        .expect("deps");
        let home = scratch("deps-home");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let report = || {
            let mut opts = options();
            opts.home = Some(home.display().to_string());
            let out = run(&paths, &opts).stdout;
            let lines = out.lines();
            let wanted = |l: &&str| l.contains(" dep.") || l.contains(" instruction.coverage ");
            lines.filter(wanted).map(str::to_owned).collect::<Vec<_>>()
        };
        let before = report();
        assert!(
            before[0].starts_with("warn instruction.coverage "),
            "{before:?}"
        );
        assert_eq!(
            &before[1..],
            [
                "warn dep.a-skill skill 'a-skill' not found — degrade: do it inline",
                "warn dep.deep plugin 'deep' not found — degrade: skip it",
                "warn dep.too-deep plugin 'too-deep' not found — degrade: skip it",
            ]
        );
        let claude = home.join(".claude");
        fs::create_dir_all(claude.join("skills/a-skill")).expect("skill");
        fs::create_dir_all(claude.join("plugins/1/2/3/4/DEEP")).expect("plugin");
        fs::create_dir_all(claude.join("plugins/1/2/3/4/5/too-deep")).expect("plugin");
        assert_eq!(
            &report()[1..],
            [
                "ok   dep.a-skill skill 'a-skill' present on disk",
                "ok   dep.deep plugin 'deep' present on disk",
                "warn dep.too-deep plugin 'too-deep' not found — degrade: skip it",
            ]
        );
    }

    #[test]
    fn a_corrupt_machine_is_reported_as_invalid_json() {
        let root = scratch("bad-machine");
        copy("flow/SKILL.md", &root.join(".agents/skills/vibe/SKILL.md"));
        fs::write(
            root.join(".agents/skills/vibe/state-machine.json"),
            "{ nope",
        )
        .expect("machine");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let out = run(&paths, &options());
        assert!(
            out.stdout
                .contains("warn machine state-machine.json is present but not valid JSON"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn an_absent_jq_skips_the_manifest_check() {
        let root = scratch("no-jq");
        copy(
            "flow/state-machine.json",
            &root.join(".agents/skills/vibe/state-machine.json"),
        );
        copy(
            "flow/reference/deps.json",
            &root.join(".agents/skills/vibe/reference/deps.json"),
        );
        fs::create_dir_all(root.join(".agents/skills/vibe")).expect("vibe");
        fs::write(root.join(".agents/skills/vibe/state.json"), "{ not json").expect("cursor");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let mut opts = options();
        opts.jq = Some((false, String::new()));
        let out = run(&paths, &opts);
        assert!(out.stdout.contains("warn tool.jq "));
        // The cursor is read in process, so it is judged with or without jq.
        assert!(
            out.stdout
                .contains("warn cursor flow cursor present but invalid — "),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains("warn deps.manifest deps.json present but jq unavailable")
        );
    }

    #[test]
    fn a_same_named_regular_file_where_a_dir_is_expected_is_absent() {
        let root = scratch("file-not-dir");
        fs::create_dir_all(root.join(".agents/skills")).expect("skills");
        fs::write(root.join(".agents/skills/vibe"), "not a dir").expect("file");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let out = run(&paths, &options());
        // The path spelling is host-specific (`\` on Windows); the verdict and
        // the reason are not.
        let line = out
            .stdout
            .lines()
            .find(|line| line.starts_with("warn core.vibe "))
            .unwrap_or_default();
        assert!(line.ends_with("is absent"), "{:?}", out.stdout);
    }

    #[test]
    fn a_broken_symlink_is_named_as_broken() {
        #[cfg(unix)]
        {
            let root = scratch("broken-link");
            fs::create_dir_all(root.join(".agents/skills")).expect("skills");
            std::os::unix::fs::symlink("missing", root.join(".agents/skills/vibe")).expect("link");
            let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
            let out = run(&paths, &options());
            assert!(
                out.stdout.contains("warn core.vibe ")
                    && out.stdout.contains("is a BROKEN symlink"),
                "{}",
                out.stdout
            );
        }
    }
}
