#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Where a state's orders come from: the source of the machine first, then the other.
mod support;

use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{NoEnv, scratch};
use vibe_flow::orders::{GENERIC_FALLBACK, orders_text};
use vibe_flow::paths::{Embedded, FlowPaths};

const MACHINE: &str = r#"{"states":{"quick.fix":{"skill":"quick","inject":null,"next":["idle"]}}}"#;

fn binary(rel: &str) -> Option<&'static [u8]> {
    match rel {
        "flow/state-machine.json" => Some(MACHINE.as_bytes()),
        "quick/SKILL.md" => {
            Some(b"<!-- vibe:orders:quick.fix -->\nfrom-binary\n<!-- /vibe:orders -->\n")
        }
        _ => None,
    }
}

const ON_DISK: &str = "<!-- vibe:orders:quick.fix -->\nfrom-disk\n<!-- /vibe:orders -->\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn orders(root: &Path, vibe_dir: Option<&Path>) -> String {
    let paths =
        FlowPaths::resolve(Some(root), vibe_dir, root, &NoEnv).with_embedded(Embedded(binary));
    orders_text(&paths, "quick.fix", &Value::Null)
}

#[test]
fn a_repository_without_flow_data_reads_the_binary() {
    let root = scratch("orders-binary");
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn a_stale_skill_on_disk_does_not_override_the_binarys_machine() {
    let root = scratch("orders-stale");
    write(&root, ".agents/skills/quick/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn a_repositorys_machine_reads_its_own_skill_first() {
    let root = scratch("orders-disk");
    write(&root, ".agents/flow/state-machine.json", MACHINE);
    write(&root, ".agents/skills/quick/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-disk");
}

#[test]
fn a_repositorys_machine_without_the_skill_falls_back_to_the_binary() {
    let root = scratch("orders-no-skill");
    write(&root, ".agents/flow/state-machine.json", MACHINE);
    assert_eq!(orders(&root, None), "from-binary");
    // A copy that has no block is skipped too.
    write(&root, ".agents/skills/quick/SKILL.md", "no orders here\n");
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn an_old_machine_still_reads_the_flow_skill() {
    let root = scratch("orders-old");
    write(
        &root,
        ".agents/flow/state-machine.json",
        &MACHINE.replace("\"quick\"", "\"vibe\""),
    );
    write(&root, ".agents/flow/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-disk");
}

#[test]
fn a_named_data_home_is_used_as_given() {
    let root = scratch("orders-pinned");
    write(&root, "pinned/state-machine.json", MACHINE);
    assert_eq!(orders(&root, Some(&root.join("pinned"))), GENERIC_FALLBACK);
}

#[test]
fn doctor_names_a_state_whose_orders_are_gone() {
    let root = scratch("orders-doctor");
    write(
        &root,
        ".agents/flow/state-machine.json",
        &MACHINE.replace("\"quick\"", "\"vibe\""),
    );
    write(&root, ".agents/flow/SKILL.md", "no orders here\n");
    let (code, stdout, _) = support::run(&root, &["doctor"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("warn orders quick.fix: "), "{stdout}");
    write(&root, ".agents/flow/SKILL.md", ON_DISK);
    let (_, stdout, _) = support::run(&root, &["doctor"]);
    assert!(!stdout.contains("warn orders"), "{stdout}");
}

#[test]
fn legacy_builtin_rows_resume_with_the_new_owner_only_after_local_overrides() {
    for (state, owner) in [("feature.plan", "task"), ("setup.detect", "config")] {
        let root = scratch(state);
        let machine = MACHINE
            .replace("quick.fix", state)
            .replace("\"quick\"", "\"vibe\"");
        write(&root, ".agents/flow/state-machine.json", &machine);
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        let block =
            |body: &str| format!("<!-- vibe:orders:{state} -->\n{body}\n<!-- /vibe:orders -->\n");
        let read = || orders_text(&paths, state, &Value::Null);
        assert_eq!(read(), GENERIC_FALLBACK);
        write(
            &root,
            &format!(".agents/skills/{owner}/SKILL.md"),
            &block(owner),
        );
        assert_eq!(read(), owner);
        write(&root, ".agents/skills/vibe/SKILL.md", &block("local"));
        assert_eq!(read(), "local");
        write(&root, ".agents/flow/SKILL.md", &block("custom"));
        assert_eq!(read(), "custom");
    }
}

#[test]
fn legacy_setup_can_resume_from_embedded_orders_unless_pinned_or_customized() {
    fn config(rel: &str) -> Option<&'static [u8]> {
        (rel == "config/SKILL.md")
            .then_some(b"<!-- vibe:orders:setup.apply -->\nembedded setup\n<!-- /vibe:orders -->\n")
    }
    let root = scratch("orders-setup");
    let machine = MACHINE
        .replace("quick.fix", "setup.apply")
        .replace("\"quick\"", "\"vibe\"");
    let dir = root.join(".agents/flow");
    let file = ".agents/flow/state-machine.json";
    write(&root, file, &machine);
    let read = |pinned| {
        let paths =
            FlowPaths::resolve(Some(&root), pinned, &root, &NoEnv).with_embedded(Embedded(config));
        orders_text(&paths, "setup.apply", &Value::Null)
    };
    assert_eq!(read(None), "embedded setup");
    assert_eq!(read(Some(&dir)), GENERIC_FALLBACK);
    write(&root, file, &machine.replace("null", "\"custom inline\""));
    assert_eq!(read(None), "custom inline");
}

#[test]
fn pinned_source_tree_resolves_task_orders_without_overriding_installed_task() {
    let root = scratch("orders-source-task");
    let flow = root.join("source/flow");
    write(
        &root,
        "source/flow/state-machine.json",
        include_str!("../../../flow/state-machine.json"),
    );
    write(&root, "source/vibe/SKILL.md", "router");
    let paths = FlowPaths::resolve(Some(&root), Some(&flow), &root, &NoEnv);
    let read = |state| orders_text(&paths, state, &Value::Null);
    assert_eq!(read("feature.plan"), GENERIC_FALLBACK);
    write(
        &root,
        "source/tasks/SKILL.md",
        include_str!("../../../tasks/SKILL.md"),
    );
    for state in [
        "feature.design",
        "feature.plan",
        "feature.impl",
        "feature.verify",
        "feature.compound",
    ] {
        assert!(read(state).starts_with("skill=task "), "{state}");
    }
    write(
        &root,
        "source/task/SKILL.md",
        "<!-- vibe:orders:feature.plan -->\ncustom\n<!-- /vibe:orders -->\n",
    );
    assert_eq!(read("feature.plan"), "custom");
}
