#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The shipped state machine agrees with itself and with the orders in the skill each state names.
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

mod support;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn machine() -> Value {
    let machine = json("flow/state-machine.json");
    assert!(states(&machine).len() >= 13, "states went missing");
    machine
}

fn states(machine: &Value) -> Vec<&str> {
    let map = machine["states"].as_object().unwrap();
    map.keys().map(String::as_str).collect()
}

fn strings(value: &Value) -> Vec<&str> {
    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
    items.iter().map(|v| v.as_str().unwrap()).collect()
}

fn next<'a>(machine: &'a Value, state: &str) -> Vec<&'a str> {
    strings(&machine["states"][state]["next"])
}

/// The states that a human gate leaves from.
fn gate_sources(machine: &Value) -> BTreeSet<&str> {
    let gates = machine["gates"].as_object().unwrap();
    gates
        .keys()
        .map(|edge| edge.split_once('>').unwrap().0)
        .collect()
}

/// The lines between an opening marker and its closing marker.
fn block(text: &str, open: &str, close: &str) -> String {
    let body = text.lines().skip_while(|l| *l != open).skip(1);
    body.take_while(|l| *l != close)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `SKILL.md` that a state's machine entry names; `vibe` and `null` mean the flow skill.
fn skill_text(machine: &Value, state: &str) -> String {
    match machine["states"][state]["skill"].as_str() {
        None | Some("vibe") => read("flow/SKILL.md"),
        Some("task") => read("tasks/SKILL.md"),
        Some(name) => read(&format!("{name}/SKILL.md")),
    }
}

/// A state's orders: its block in the owning skill; idle's sit in the machine.
fn orders(machine: &Value, state: &str) -> String {
    if state == "idle" {
        return machine["states"]["idle"]["inject"].as_str().unwrap().into();
    }
    let open = format!("<!-- vibe:orders:{state} -->");
    block(&skill_text(machine, state), &open, "<!-- /vibe:orders -->")
}

/// A skill's text without its orders blocks, on one line.
fn prose(skill: &str) -> String {
    let mut inside = false;
    let mut out = Vec::new();
    for line in read(&format!("{skill}/SKILL.md")).lines() {
        if line.starts_with("<!-- vibe:orders:") {
            inside = true;
        } else if line == "<!-- /vibe:orders -->" {
            inside = false;
        } else if !inside {
            out.extend(line.split_whitespace().map(str::to_string));
        }
    }
    out.join(" ")
}

#[test]
fn every_edge_and_gate_names_a_known_state() {
    let m = machine();
    let known = states(&m);
    for state in &known {
        for to in next(&m, state) {
            assert!(known.contains(&to), "{state} -> {to}: unknown state");
        }
    }
    for edge in m["gates"].as_object().unwrap().keys() {
        let (from, to) = edge.split_once('>').unwrap();
        assert!(known.contains(&from), "gate {edge}: unknown state");
        assert!(next(&m, from).contains(&to), "gate {edge} is not an edge");
    }
}

#[test]
fn every_flow_state_can_abort_to_idle() {
    let m = machine();
    for state in states(&m).into_iter().filter(|s| *s != "idle") {
        assert!(
            next(&m, state).contains(&"idle"),
            "{state} has no edge to idle"
        );
    }
}

#[test]
fn task_owns_all_feature_states() {
    let m = machine();
    let feature_states: Vec<_> = states(&m)
        .into_iter()
        .filter(|state| state.starts_with("feature."))
        .collect();
    assert_eq!(feature_states.len(), 5);
    for state in feature_states {
        assert_eq!(m["states"][state]["skill"], "task", "{state}");
        assert!(orders(&m, state).starts_with("skill=task"), "{state}");
    }
}

#[test]
fn resuming_a_feature_after_review_keeps_its_task_owner() {
    for (state, expected) in [
        ("feature.plan", "*-offline-sync.md"),
        ("feature.impl", "builder ticks its steps"),
    ] {
        let root = support::root(state);
        support::seed_skill(&root, "task");
        support::write_cursor(
            &root,
            r#"{"flow":"feature","phase":"verify","feature":"offline-sync","updated":"2026-01-01T00:00:00Z"}"#,
        );
        let (code, verify, stderr) = support::run(&root, &["orders"]);
        assert_eq!(code, 0, "{stderr}");
        assert!(verify.starts_with("skill=task"), "{verify}");
        assert!(verify.contains("feature-offline-sync.md"), "{verify}");

        let (code, _, stderr) = support::run(&root, &["state", "set", state]);
        assert_eq!(code, 0, "{stderr}");
        let (code, resumed, stderr) = support::run(&root, &["orders"]);
        assert_eq!(code, 0, "{stderr}");
        assert!(resumed.starts_with("skill=task"), "{resumed}");
        assert!(resumed.contains(expected), "{resumed}");
    }
}

#[test]
fn every_linked_skill_and_delegate_exists() {
    let m = machine();
    let skill = read("flow/SKILL.md");
    for state in states(&m) {
        if let Some(name) = m["states"][state]["skill"].as_str() {
            let path = repo().join(".agents/skills").join(name).join("SKILL.md");
            assert!(path.is_file(), "{state}: no skill `{name}`");
        }
        let owner = skill_text(&m, state);
        for delegate in strings(&m["states"][state]["delegates"]) {
            assert!(
                owner.contains(delegate),
                "{state}: SKILL.md omits `{delegate}`"
            );
        }
        if let Some((flow, _)) = state.split_once('.') {
            let heading = format!("## {flow}");
            assert!(
                skill.lines().any(|l| l == heading),
                "no `{heading}` section"
            );
        }
    }
}

#[test]
fn every_state_has_orders_that_follow_the_machine() {
    let m = machine();
    let gated = gate_sources(&m);
    let mut targets = 0;
    for state in states(&m) {
        let orders = orders(&m, state);
        assert!(!orders.is_empty(), "{state} has no orders");
        assert_eq!(
            m["states"][state]["inject"].is_null(),
            state != "idle",
            "{state}: only idle keeps its orders in the machine"
        );
        for (_, after) in orders
            .match_indices("vibe flow state set ")
            .map(|(at, hit)| (at, &orders[at + hit.len()..]))
        {
            let to: String = after
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '.')
                .collect();
            let to = to.trim_end_matches('.');
            targets += usize::from(!to.is_empty());
            // A `<placeholder>` target names no state.
            assert!(
                to.is_empty() || next(&m, state).contains(&to),
                "{state} orders `{to}`, which is not in its next"
            );
        }
        assert_eq!(
            orders.contains("confirm"),
            gated.contains(state),
            "{state}: `confirm` belongs in the orders of gated states only"
        );
    }
    assert!(targets >= 8, "only {targets} ordered transitions examined");
    for dir in [
        "flow", "vibe", "strategy", "quick", "spec", "review", "tasks", "config", "debug", "memory",
    ] {
        let owner = match dir {
            "flow" => "vibe",
            "tasks" => "task",
            _ => dir,
        };
        for line in read(&format!("{dir}/SKILL.md")).lines() {
            if let Some(rest) = line.strip_prefix("<!-- vibe:orders:") {
                let state = rest.trim_end_matches(" -->");
                assert_eq!(
                    m["states"][state]["skill"], owner,
                    "{dir} holds orders for {state}"
                );
            }
        }
    }
}

/// D68: an agent that loaded only the workflow skill can take every step its orders name.
#[test]
fn a_workflow_skill_is_complete_without_its_orders() {
    let m = machine();
    // State moves along an edge come from the machine; these are the other commands,
    // among them the entry moves and the ways out that go through `idle`.
    let workflows: [(&str, &[&str]); 3] = [
        (
            "task",
            &[
                "vibe flow state set feature.design <feature>",
                "vibe spec validate --strict",
                "vibe flow simplify",
                "vibe flow review --record",
                "vibe flow compound --lesson <file>",
                "vibe memory tidy",
                "vibe reflect answer",
                "vibe flow status",
                "vibe flow orders",
            ],
        ),
        (
            "quick",
            &[
                "vibe flow state set quick.triage",
                "vibe flow state set strategy.brainstorm",
                "vibe spec for",
                "vibe memory for",
                "vibe memory tidy",
                "vibe flow simplify",
                "vibe flow review --record",
                "vibe flow compound --lesson <file>",
                "--no-lesson",
                "vibe reflect answer",
                "vibe flow status",
                "vibe flow orders",
            ],
        ),
        (
            "strategy",
            &[
                "vibe spec validate --strict",
                "vibe flow render active-rules --write",
                "vibe memory learn",
                "vibe memory tidy",
                "vibe reflect answer",
                "vibe flow status",
                "vibe flow orders",
                "Approval is the user's own words",
            ],
        ),
    ];
    for (name, commands) in workflows {
        let text = prose(if name == "task" { "tasks" } else { name });
        for command in commands {
            assert!(text.contains(command), "{name} omits `{command}`");
        }
        let owned: Vec<_> = states(&m)
            .into_iter()
            .filter(|s| m["states"][*s]["skill"] == name)
            .collect();
        assert!(!owned.is_empty(), "{name} owns no state");
        for state in owned {
            for to in next(&m, state) {
                let gated = m["gates"].get(format!("{state}>{to}")).is_some();
                let confirm = if gated { " --confirm" } else { "" };
                let command = format!("vibe flow state set {to}{confirm}");
                assert!(
                    text.contains(&command),
                    "{name} omits `{command}` ({state})"
                );
            }
            for delegate in strings(&m["states"][state]["delegates"]) {
                assert!(text.contains(delegate), "{name} omits `{delegate}`");
            }
        }
    }
}

#[test]
fn the_reference_table_lists_every_edge_and_gate() {
    let m = machine();
    let skill = read("docs/flow.md");
    let gated = gate_sources(&m);
    let mut rows = BTreeSet::new();
    for line in skill.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let state = cells[1].trim_matches('`');
        if !states(&m).contains(&state) {
            continue;
        }
        assert_eq!(
            cells[2].split(", ").collect::<Vec<_>>(),
            next(&m, state),
            "{state}"
        );
        assert_eq!(
            cells[3] != "—",
            gated.contains(state),
            "{state}: gate column"
        );
        rows.insert(state);
    }
    assert_eq!(rows, states(&m).into_iter().collect(), "table rows");
}

#[test]
fn idle_says_what_each_state_is_for() {
    let m = machine();
    let idle = &m["states"]["idle"];
    let full = idle["inject"].as_str().unwrap();
    for offer in [
        "do: quick.triage",
        "plan: feature.design",
        "rules: strategy.brainstorm",
        "setup: setup.detect",
    ] {
        assert!(full.contains(offer), "{offer}: {full}");
    }
    let less = idle["injectSpecLess"].as_str().unwrap();
    for offer in [
        "do: quick.triage",
        "setup: setup.detect",
        "plan and rules need: vibe spec init",
    ] {
        assert!(less.contains(offer), "{offer}: {less}");
    }
    assert!(!less.contains("feature.design"), "{less}");
}

#[test]
fn the_build_order_says_who_ticks() {
    let impl_orders = orders(&machine(), "feature.impl");
    assert!(
        impl_orders.contains("builder ticks its steps"),
        "{impl_orders}"
    );
}

#[test]
fn the_orders_name_simplify_and_compound() {
    let m = machine();
    for state in ["feature.impl", "quick.fix"] {
        let orders = orders(&m, state);
        assert!(
            orders.contains("simplify: vibe flow simplify · done →"),
            "{state}: {orders}"
        );
    }
    for state in ["feature.compound", "quick.verify"] {
        let orders = orders(&m, state);
        assert!(
            orders.contains("vibe flow compound --lesson <file> | --no-lesson <why>"),
            "{state}: {orders}"
        );
    }
}

/// Orders and doctrine are injected into the model's context, so their size is a cost.
#[test]
fn injected_text_stays_within_its_budget() {
    let m = machine();
    let skill = read("flow/SKILL.md");
    let sizes: Vec<(&str, usize)> = states(&m)
        .into_iter()
        .map(|s| (s, orders(&m, s).len()))
        .collect();
    for (state, size) in &sizes {
        assert!(*size <= 400, "{state}: orders are {size} bytes");
    }
    let average = sizes.iter().map(|(_, n)| n).sum::<usize>() / sizes.len();
    assert!(average <= 275, "average orders block is {average} bytes");
    let doctrine = block(&skill, "<!-- vibe:doctrine -->", "<!-- /vibe:doctrine -->");
    assert!(!doctrine.is_empty());
    assert!(
        doctrine.len() <= 1120,
        "doctrine is {} bytes",
        doctrine.len()
    );
    assert!(
        doctrine.lines().count() <= 11,
        "doctrine has too many lines"
    );
    let style = read("flow/content/blocks/style/ste100.md");
    let summary = block(&style, "<!-- vibe:summary -->", "<!-- /vibe:summary -->");
    assert!(!summary.is_empty());
    assert!(
        summary.len() <= 220,
        "style summary is {} bytes",
        summary.len()
    );
    // Every install target gets the template in its context.
    let template = read("flow/reference/templates/AGENTS.md");
    let lines = template.lines().count();
    assert!(lines <= 110, "the AGENTS.md template is {lines} lines");
    // The managed block stays short: comments and indented lines do not count.
    let managed = block(
        &template,
        "<!-- vibe:instructions:start -->",
        "<!-- vibe:instructions:end -->",
    );
    let words: usize = managed
        .lines()
        .filter(|l| !l.starts_with("<!--") && !l.starts_with(' '))
        .map(|l| l.split_whitespace().count())
        .sum();
    assert!(
        words > 0 && words <= 200,
        "the managed block is {words} words"
    );
    // The commands live in the skills, not in every repository's context.
    assert!(!template.contains("## Commands"));
}

#[test]
fn every_declared_dependency_says_how_to_get_it() {
    let deps = json("flow/reference/deps.json");
    let deps = deps["deps"].as_array().unwrap();
    assert!(!deps.is_empty());
    for dep in deps {
        for key in ["name", "kind", "source", "required_by", "degrade"] {
            assert!(!dep[key].is_null(), "{dep}: no `{key}`");
        }
    }
}

#[test]
fn config_owns_setup_and_detect_is_read_only() {
    let m = machine();
    for state in ["setup.detect", "setup.apply"] {
        assert_eq!(m["states"][state]["skill"], "config");
        assert!(orders(&m, state).starts_with("skill=config"));
    }
    assert!(strings(&m["states"]["setup.detect"]["writes"]).is_empty());
    let config = prose("config");
    for command in [
        "vibe flow state set setup.detect",
        "vibe flow state set setup.apply",
        "vibe flow state set idle",
        "vibe flow render active-rules --write",
    ] {
        assert!(config.contains(command), "missing {command}");
    }
}

#[test]
fn the_recovery_skill_defers_to_the_owner() {
    let flow = read("flow/SKILL.md");
    assert!(!flow.contains("<!-- vibe:orders:"));
    for owner in ["task", "config", "quick", "strategy"] {
        assert!(flow.contains(&format!("`{owner}`")));
    }
    for cmd in [
        "vibe flow status",
        "vibe flow orders",
        "vibe doctor",
        "vibe flow state get",
    ] {
        assert!(flow.contains(cmd));
    }
}
