//! `vibe-flow orders`.
//!
//! D12 resolution chain: cursor → the state's `skill` link in the machine →
//! the `<!-- vibe:orders:<state> -->` block in that skill's `SKILL.md` → the
//! machine's inline `inject` string (idle's only carrier) → a hardcoded generic
//! one-liner. `<feature>` is the only interpolation. Always exits 0: orders are
//! read-only and a missing machine, skill or block is a degrade, never a
//! session-ending failure.
//!
//! [`enrichment`] is the spec half of the same answer: a soft `vibe-spec` probe
//! that appends the spec root and its state-tagged lessons to the *payload's*
//! edge, or a bare path pointer when the tool or the tree is absent. It is not
//! on the `orders` stdout: that output is the block and nothing else.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::blocks::{extract, strip_trailing_newlines};
use crate::cmd::Outcome;
use crate::cursor::read_cursor;
use crate::machine::Machine;
use crate::paths::FlowPaths;

/// The last-resort line: still valid guidance, still byte-stable.
pub const GENERIC_FALLBACK: &str = "state=unknown · read .agents/skills/vibe/state-machine.json and pick the matching vibe phase · transition via vibe flow state set";

/// The degrade line when no spec peer answers: a path pointer and nothing else.
pub const PATH_POINTER: &str = "spec: docs/spec/ — read plan.md there; vibe-spec is unavailable, so search lessons.md for your area instead of reading it whole.";

/// What one directory in the discovery walk says.
enum Step {
    /// A root-directory check hit, here.
    Root(PathBuf),
    /// No check hit; walk further up.
    None,
    /// The config is unreadable or names no directory: an error, not an absence.
    Broken,
}

/// One directory of the discovery order: the config `root`, then `docs/spec/`,
/// then `.spec/`. The mirror of `vibe-spec`'s `at` (`root.rs`). // literal
fn step(dir: &Path) -> Step {
    let config = dir.join(".vibe").join("spec.json");
    if config.is_file() {
        let parsed = std::fs::read_to_string(&config)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        match parsed {
            Some(Value::Object(map)) => match map.get("root") {
                None => {}
                Some(Value::String(rel)) if !rel.is_empty() => {
                    return if dir.join(rel).is_dir() {
                        Step::Root(dir.join(rel))
                    } else {
                        Step::Broken
                    };
                }
                Some(_) => return Step::Broken,
            },
            _ => return Step::Broken,
        }
    }
    [dir.join("docs").join("spec"), dir.join(".spec")] // literal
        .into_iter()
        .find(|root| root.is_dir())
        .map_or(Step::None, Step::Root)
}

/// What discovery finds for the repository. The mirror of `vibe-spec`'s order:
/// `$VIBE_SPEC_ROOT`, then the config `root`, `docs/spec/` and `.spec/` per // literal
/// directory up to the one holding `.git`.
fn discover(paths: &FlowPaths) -> Step {
    if let Some(root) = paths.spec_root_env() {
        return Step::Root(root.to_path_buf());
    }
    let mut dir = paths.root().to_path_buf();
    loop {
        match step(&dir) {
            Step::None => {}
            found => return found,
        }
        if dir.join(".git").exists() {
            return Step::None;
        }
        match dir.parent() {
            Some(up) => dir = up.to_path_buf(),
            None => return Step::None,
        }
    }
}

/// True only when discovery finds nothing. A configured root that is missing or
/// a config that will not parse is an error, never a healthy spec-less repo, so
/// routing must not claim the mode.
pub fn spec_less(paths: &FlowPaths) -> bool {
    matches!(discover(paths), Step::None)
}

/// The spec root, when discovery finds one.
pub fn spec_root(paths: &FlowPaths) -> Option<PathBuf> {
    match discover(paths) {
        Step::Root(root) => Some(root),
        Step::None | Step::Broken => None,
    }
}

fn line(text: &str) -> String {
    format!("{text}\n")
}

/// `orders [<state>]`: the block for the cursor's state (or the argument).
pub fn run(paths: &FlowPaths, arg: Option<&str>) -> Outcome {
    if arg.is_none_or(str::is_empty)
        && let Some(note) = crate::cursor::v2_leftover(paths)
    {
        return Outcome::new(0, line(&note), String::new());
    }
    let (cursor_state, feature) = current_state_and_feature(paths);
    let state = arg.filter(|text| !text.is_empty()).unwrap_or(&cursor_state);
    Outcome::new(0, line(&orders_text(paths, state, &feature)), String::new())
}

/// The orders block for `state`, from the first copy of `skill` that has one.
pub fn block(paths: &FlowPaths, skill: &str, state: &str) -> Option<String> {
    let disk = |name: &str| {
        let skills = skills_dir(paths);
        // The source checkout names the sibling directory tasks/. Respect
        // installed task/ overrides and never search outside this skill set.
        let dir = if name == "task"
            && paths.data_dir().parent() == Some(skills.as_path())
            && !skills.join("task").exists()
        {
            "tasks"
        } else {
            name
        };
        std::fs::read_to_string(skills.join(dir).join("SKILL.md")).ok()
    };
    let copies = if skill == "vibe" {
        // Some supported installs split the machine and legacy flow skill.
        // A router has no orders block, so it cannot impersonate flow here.
        let data = paths.read_data("SKILL.md").ok();
        [
            data.and_then(|bytes| String::from_utf8(bytes).ok()),
            disk("vibe"),
        ]
    } else if paths.uses_embedded() {
        [paths.embedded_skill(skill), disk(skill)]
    } else {
        [disk(skill), paths.embedded_skill(skill)]
    };
    let found = copies.into_iter().flatten().find_map(|text| {
        let block = extract(&text, &format!("vibe:orders:{state}"))?;
        let block = strip_trailing_newlines(&block);
        (!block.is_empty()).then(|| block.to_string())
    });
    // Old machines called Flow "vibe". Keep local procedures first, including
    // custom inline orders. Only the seven transferred states have successors.
    if found.is_some() || skill != "vibe" {
        return found;
    }
    let owner = match state {
        "feature.design" | "feature.plan" | "feature.impl" | "feature.verify"
        | "feature.compound" => "task",
        "setup.detect" | "setup.apply" => "config",
        _ => return None,
    };
    let machine = Machine::load_paths(paths).ok()?;
    if machine
        .inject(state)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        return None;
    }
    block(paths, owner, state)
}

/// The resolved orders text for `state`, without a trailing newline.
pub fn orders_text(paths: &FlowPaths, state: &str, feature: &Value) -> String {
    let machine = Machine::load_paths(paths).ok();
    if let Some(machine) = &machine {
        if state == "idle"
            && spec_less(paths)
            && let Some(inline) = machine.inject_spec_less("idle").and_then(Value::as_str)
        {
            return interpolate(strip_trailing_newlines(inline), feature);
        }
        let skill = machine
            .skill(state)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty());
        if let Some(found) = skill.and_then(|skill| block(paths, skill, state)) {
            return interpolate(&found, feature);
        }
        let inline = machine
            .inject(state)
            .and_then(Value::as_str)
            .map(strip_trailing_newlines)
            .unwrap_or("");
        if !inline.is_empty() {
            return interpolate(inline, feature);
        }
    }
    GENERIC_FALLBACK.to_string()
}

/// The cursor's state and feature. An absent cursor is idle; a *corrupt* one
/// also degrades to idle here — orders paper over it,
/// unlike `state get`, whose job is to surface the damage.
pub fn current_state_and_feature(paths: &FlowPaths) -> (String, Value) {
    match read_cursor(paths) {
        Ok(cursor) => (cursor.state, cursor.feature),
        Err(_) => ("idle".to_string(), Value::Null),
    }
}

/// Where sibling skills live: the data home's parent when it already holds
/// `vibe/SKILL.md` (the installed layout), else `<root>/.agents/skills`.
pub fn skills_dir(paths: &FlowPaths) -> PathBuf {
    let data = paths.data_dir();
    if let Some(parent) = data.parent()
        && parent.join("vibe").join("SKILL.md").is_file()
    {
        return parent.to_path_buf();
    }
    paths.root().join(".agents").join("skills")
}

/// `<feature>` is the only interpolation. A feature-less cursor leaves the
/// literal placeholder in place: still valid guidance, still byte-stable.
fn interpolate(text: &str, feature: &Value) -> String {
    let feature = jq_alt_raw(feature);
    if feature.is_empty() {
        text.to_string()
    } else {
        text.replace("<feature>", &feature)
    }
}

/// `jq -r '.feature // empty'`: `false`/`null` are empty; a string is raw;
/// any other value prints as pretty JSON (jq's default for non-scalars).
fn jq_alt_raw(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// Spec enrichment (the payload's edge only — see the module note)
// ---------------------------------------------------------------------------

/// The spec lines appended to the payload's edge.
///
/// A reachable `vibe-spec` gives the root and the lessons tagged for this state.
/// A repo with no spec root gets no lines. Anything else — absent binary,
/// unreadable JSON — degrades to [`PATH_POINTER`] alone, so the edge still tells
/// the agent where to look.
pub fn enrichment(paths: &FlowPaths, state: &str) -> Vec<String> {
    let root = paths.root();
    let Some(raw_root) = probe(root, &["root", "--json"]) else {
        // No spec root at all: say nothing about specs.
        return if spec_less(paths) {
            Vec::new()
        } else {
            vec![PATH_POINTER.to_string()]
        };
    };
    let Ok(answer) = serde_json::from_str::<Value>(&raw_root) else {
        return vec![PATH_POINTER.to_string()];
    };
    let Some(spec_root) = answer
        .get("root")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
    else {
        return vec![PATH_POINTER.to_string()];
    };
    let mut lines = vec![format!("spec: {spec_root}")];
    let Some(raw_lessons) = probe(root, &["lessons-for", "--tag", state, "--json"]) else {
        return lines;
    };
    let Ok(answer) = serde_json::from_str::<Value>(&raw_lessons) else {
        return lines;
    };
    let lessons = answer
        .get("lessons")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|lesson| {
                    let title = lesson.get("title").and_then(Value::as_str)?;
                    let rule = lesson.get("rule").and_then(Value::as_str)?;
                    Some(format!("- {title}: {rule}"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !lessons.is_empty() {
        lines.push(format!("lessons ({state}):"));
        lines.extend(lessons);
    }
    lines
}

/// A soft peer call: `vibe-spec <args>` run at the project root, stdout only,
/// bounded at 500 ms. `None` for an absent binary, a refusal, a timeout or
/// non-UTF-8 output — every one of them is the degrade branch.
fn probe(root: &Path, args: &[&str]) -> Option<String> {
    let mut child = Command::new("vibe-spec")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let output = child.wait_with_output().ok()?;
                return String::from_utf8(output.stdout).ok();
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{GENERIC_FALLBACK, PATH_POINTER, enrichment, run};
    use crate::paths::{Env, FlowPaths};
    use serde_json::json;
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
        // same file back with CRLF, and the marker grammar — like the JS
        // original's — matches whole lines, so a CRLF copy would read as "no
        // block at all" and fail the test for a reason the product does not
        // have on a LF tree.
        let text = fs::read_to_string(&source).expect("read");
        let permissions = fs::metadata(&source).expect("meta").permissions();
        fs::write(dest, text.replace("\r\n", "\n")).expect("copy");
        fs::set_permissions(dest, permissions).expect("perms");
    }

    /// A project whose data home is the legacy skill dir.
    fn installed(name: &str) -> (vibe_core::testscratch::Scratch, FlowPaths) {
        let root = scratch(name);
        fs::create_dir_all(root.join("docs/spec")).expect("spec root");
        copy(
            "flow/state-machine.json",
            &root.join(".agents/skills/vibe/state-machine.json"),
        );
        copy("flow/SKILL.md", &root.join(".agents/skills/vibe/SKILL.md"));
        copy(
            "quick/SKILL.md",
            &root.join(".agents/skills/quick/SKILL.md"),
        );
        copy("tasks/SKILL.md", &root.join(".agents/skills/task/SKILL.md"));
        let content = root.join(".agents/skills/vibe/content");
        fs::create_dir_all(&content).expect("content dir");
        fs::write(
            content.join("policy.json"),
            "{\"version\":1,\"rules\":[]}\n",
        )
        .expect("policy");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        (root, paths)
    }

    fn write_cursor(root: &Path, state: &str, feature: &str) {
        let dir = root.join(".vibe/run/flow");
        fs::create_dir_all(&dir).expect("cursor dir");
        let (flow, phase) = state.split_once('.').unwrap_or((state, state));
        let feature = if feature.is_empty() {
            "null".to_string()
        } else {
            format!("\"{feature}\"")
        };
        fs::write(
            dir.join("state.json"),
            format!(
                "{{\"flow\":\"{flow}\",\"phase\":\"{phase}\",\"feature\":{feature},\"updated\":\"2026-01-01T00:00:00Z\"}}\n"
            ),
        )
        .expect("cursor");
    }

    #[test]
    fn tooling_skill_reliability_5_orders_use_flow_data_not_router() {
        let root = scratch("router-and-flow");
        copy(
            "flow/state-machine.json",
            &root.join(".agents/flow/state-machine.json"),
        );
        copy("flow/SKILL.md", &root.join(".agents/flow/SKILL.md"));
        copy("vibe/SKILL.md", &root.join(".agents/skills/vibe/SKILL.md"));
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        copy(
            "config/SKILL.md",
            &root.join(".agents/skills/config/SKILL.md"),
        );
        let out = run(&paths, Some("setup.detect"));
        assert!(out.stdout.starts_with("skill=config"), "{}", out.stdout);
        assert_ne!(out.stdout.trim(), GENERIC_FALLBACK);
    }

    #[test]
    fn idle_prints_the_machines_inline_inject() {
        let (root, paths) = installed("idle");
        write_cursor(&root, "idle", "");
        let out = run(&paths, None);
        assert_eq!(out.code, 0);
        assert_eq!(
            out.stdout,
            "state=idle · do: quick.triage | plan: feature.design | rules: strategy.brainstorm | setup: setup.detect → vibe flow state set <state>\n"
        );
        assert!(out.stderr.is_empty());
    }

    #[test]
    fn a_skill_state_prints_its_orders_block_and_interpolates_the_feature() {
        let (root, paths) = installed("feature");
        write_cursor(&root, "feature.verify", "auth");
        let out = run(&paths, None);
        assert_eq!(out.code, 0);
        assert!(out.stdout.starts_with("skill=task"), "{}", out.stdout);
        assert!(out.stdout.contains("feature-auth.md"), "{}", out.stdout);
        assert!(!out.stdout.contains("<feature>"), "{}", out.stdout);
    }

    #[test]
    fn an_explicit_state_argument_wins_over_the_cursor() {
        let (root, paths) = installed("arg");
        write_cursor(&root, "idle", "");
        let out = run(&paths, Some("quick.fix"));
        assert!(out.stdout.starts_with("skill=quick"), "{}", out.stdout);
    }

    #[test]
    fn a_corrupt_cursor_degrades_to_idle_instead_of_failing() {
        let (root, paths) = installed("corrupt");
        let dir = root.join(".vibe/run/flow");
        fs::create_dir_all(&dir).expect("cursor dir");
        fs::write(dir.join("state.json"), "{ nope").expect("cursor");
        let out = run(&paths, None);
        assert_eq!(out.code, 0);
        assert!(out.stdout.starts_with("state=idle"), "{}", out.stdout);
    }

    #[test]
    fn a_missing_machine_falls_back_to_the_generic_line() {
        let root = scratch("no-machine");
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let out = run(&paths, None);
        assert_eq!(out.code, 0);
        assert_eq!(out.stdout, format!("{GENERIC_FALLBACK}\n"));
    }

    #[test]
    fn a_missing_closer_never_leaks_the_file_tail() {
        let (root, paths) = installed("unclosed");
        fs::write(
            root.join(".agents/skills/task/SKILL.md"),
            "<!-- vibe:orders:feature.verify -->\nsecret tail\n",
        )
        .expect("skill");
        write_cursor(&root, "feature.verify", "");
        let out = run(&paths, None);
        assert!(!out.stdout.contains("secret tail"), "{}", out.stdout);
        assert_eq!(out.stdout, format!("{GENERIC_FALLBACK}\n"));
    }

    #[test]
    fn a_non_string_feature_prints_as_pretty_json() {
        let (root, paths) = installed("numeric");
        let dir = root.join(".vibe/run/flow");
        fs::create_dir_all(&dir).expect("cursor dir");
        fs::write(
            dir.join("state.json"),
            "{\"flow\":\"feature\",\"phase\":\"verify\",\"feature\":{\"b\":2,\"a\":1}}\n",
        )
        .expect("cursor");
        let out = run(&paths, None);
        // serde_json has no `preserve_order` in this workspace, so a non-string
        // feature renders with sorted keys; JS keeps insertion order. Cursors
        // carry `feature` as a string, so this edge is pinned here only.
        assert!(
            out.stdout.contains("{\n  \"a\": 1,\n  \"b\": 2\n}"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn a_repo_without_a_spec_root_gets_no_spec_lines() {
        let (root, paths) = installed("probe-no-root");
        fs::create_dir_all(root.join(".git")).expect("boundary");
        fs::remove_dir_all(root.join("docs")).expect("no root");
        assert_eq!(enrichment(&paths, "feature.impl"), Vec::<String>::new());
    }

    #[test]
    fn an_unanswered_probe_with_a_spec_root_keeps_the_path_pointer() {
        let (root, paths) = installed("probe-absent");
        fs::create_dir_all(root.join("docs/spec")).expect("root");
        // The ambient PATH may or may not carry vibe-spec. Pin the contract,
        // not the machine's install state.
        let lines = enrichment(&paths, "feature.impl");
        assert!(
            lines == vec![PATH_POINTER.to_string()] || lines[0].starts_with("spec: "),
            "{lines:?}"
        );
    }

    #[test]
    fn the_feature_value_is_the_only_interpolation() {
        let text = super::interpolate("go <feature> now", &json!("auth"));
        assert_eq!(text, "go auth now");
        let text = super::interpolate("go <feature> now", &json!(null));
        assert_eq!(text, "go <feature> now");
        let text = super::interpolate("go <feature> now", &json!(false));
        assert_eq!(text, "go <feature> now");
    }
}
