//! `plan_progress`, `feature_design` and `known_projects`: file reads for the status screen.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

use common::{project, write};
use serde_json::{Value, json};
use vibe_spec::{
    PlanProgress, PlanTask, Runtime, TaskStatus, feature_design, known_projects, plan_progress,
};

const HEADINGS: &str = "# Plan\n\n### Task 1: One\n\n- [x] a\n- [ ] b\n\n```md\n### Task 9: Fake\n- [x] no\n```\n\n### Task 2\n\n- [x] c\n\n### Task 3: Three\n\n- [ ] d\n";
const TABLE: &str = "# Plan\n\n| Unit | Status |\n|---|---|\n| f/1 | done |\n| f/2 | in-progress |\n| f/3 | todo |\n";
const UNITS: &str = "# Plan\n\n### f/1 - One\n\n- [x] a\n\n### f/2\n\n- [ ] b\n- [x] c\n";

fn progress(project: &Path, feature: &str) -> Option<PlanProgress> {
    plan_progress(project, &project.join("docs/superpowers"), feature).unwrap()
}

fn status_rows(project: &Path, feature: &str) -> Vec<Value> {
    let store = project.join("store");
    let out = common::spec(
        project,
        &["feature", "status", feature, "--json"],
        &[("VIBE_STORE", store.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    data["rows"].as_array().unwrap().clone()
}

fn as_rows(tasks: &[PlanTask]) -> Vec<Value> {
    tasks
        .iter()
        .map(|t| {
            let status = match t.status {
                TaskStatus::Todo => "todo",
                TaskStatus::InProgress => "in-progress",
                TaskStatus::Done => "done",
            };
            let mut row = json!({"id": t.id, "status": status, "done": t.done, "total": t.total});
            if let Some(title) = &t.title {
                row["title"] = json!(title);
            }
            row
        })
        .collect()
}

#[test]
fn progress_equals_feature_status() {
    for (name, rel, text, count) in [
        (
            "headings",
            "docs/superpowers/plans/2026-01-01-f.md",
            HEADINGS,
            3,
        ),
        ("table", "docs/spec/features/f/plan.md", TABLE, 3),
        ("units", "docs/spec/features/f/plan.md", UNITS, 2),
    ] {
        let p = project(&format!("progress-parity-{name}"));
        std::fs::create_dir_all(p.join("docs/spec")).unwrap();
        write(&p, rel, text);
        let got = progress(&p, "f").unwrap();
        assert_eq!(got.plan, p.join(rel), "{name}");
        assert_eq!(got.tasks.len(), count, "{name}");
        assert_eq!(as_rows(&got.tasks), status_rows(&p, "f"), "{name}");
    }
}

#[test]
fn the_newest_plan_counts_and_the_others_are_named() {
    let p = project("progress-newest");
    let dir = p.join("docs/superpowers");
    write(&dir, "plans/2026-01-01-f.md", "### Task 1: Old\n");
    write(&dir, "plans/2026-03-01-f.md", "### Task 1: New\n");
    write(&dir, "plans/2026-02-01-f.md", "### Task 1: Mid\n");
    write(&dir, "plans/2026-04-01-other-f.md", "### Task 1: Other\n");
    write(&dir, "specs/2026-01-01-f-design.md", "# Old\n");
    write(&dir, "specs/2026-02-01-f-design.md", "# New\n");
    let got = progress(&p, "f").unwrap();
    assert_eq!(got.plan, dir.join("plans/2026-03-01-f.md"));
    assert_eq!(
        got.others,
        [
            dir.join("plans/2026-02-01-f.md"),
            dir.join("plans/2026-01-01-f.md")
        ]
    );
    assert_eq!(got.tasks[0].title.as_deref(), Some("New"));
    assert_eq!(got.design, Some(dir.join("specs/2026-02-01-f-design.md")));
}

#[test]
fn no_plan_is_not_an_error() {
    let p = project("progress-none");
    assert_eq!(progress(&p, "f"), None);
    let dir = p.join("docs/superpowers");
    assert_eq!(feature_design(&p, &dir, "f"), None);
    write(&dir, "specs/2026-01-01-f-design.md", "# Design\n");
    assert_eq!(progress(&p, "f"), None);
    assert_eq!(
        feature_design(&p, &dir, "f"),
        Some(dir.join("specs/2026-01-01-f-design.md"))
    );
}

#[test]
fn the_plan_is_read_from_the_folder_the_caller_names() {
    let p = project("progress-artifacts");
    write(&p, "old/plans/2026-01-01-f.md", "### Task 1: Kept\n");
    let got = plan_progress(&p, &p.join("old"), "f").unwrap().unwrap();
    assert_eq!(got.plan, p.join("old/plans/2026-01-01-f.md"));
}

#[test]
fn the_fallback_layer_can_be_forced() {
    let p = project("progress-layer");
    let superpowers = "docs/superpowers/plans/2026-01-01-f.md";
    let fallback = "docs/spec/features/f/plan.md";
    write(&p, superpowers, "### Task 1: One\n");
    write(&p, fallback, UNITS);
    assert_eq!(progress(&p, "f").unwrap().plan, p.join(superpowers));

    write(&p, ".vibe/spec.json", "{\"featureLayer\": \"vibe\"}");
    let got = progress(&p, "f").unwrap();
    assert_eq!(got.plan, p.join(fallback));
    assert_eq!(got.others, Vec::<std::path::PathBuf>::new());

    write(&p, ".vibe/spec.json", "{\"featureLayer\": \"superpowers\"}");
    assert_eq!(progress(&p, "f").unwrap().plan, p.join(superpowers));
    std::fs::remove_file(p.join(superpowers)).unwrap();
    assert_eq!(progress(&p, "f"), None);
}

#[test]
fn a_broken_config_is_an_error_not_a_default() {
    let p = project("progress-broken-config");
    write(&p, "docs/superpowers/plans/2026-01-01-f.md", HEADINGS);
    write(&p, ".vibe/spec.json", "{ nope");
    let error = plan_progress(&p, &p.join("docs/superpowers"), "f").unwrap_err();
    assert!(error.contains("spec.json"), "{error}");
}

#[test]
fn a_feature_name_cannot_leave_the_folder() {
    let p = project("progress-escape");
    let dir = p.join("docs/superpowers");
    write(&p, "docs/spec/features/x/plan.md", UNITS);
    for name in ["../x", "/etc/passwd"] {
        assert!(plan_progress(&p, &dir, name).is_err(), "{name}");
        assert_eq!(feature_design(&p, &dir, name), None, "{name}");
    }
}

fn runtime(cwd: &Path, store: &Path) -> Runtime {
    Runtime {
        cwd: cwd.to_path_buf(),
        env: BTreeMap::from([
            (OsString::from("PATH"), OsString::new()),
            (OsString::from("VIBE_STORE"), store.as_os_str().to_owned()),
        ]),
    }
}

/// The process runs with an empty `PATH`, so any Git call would fail.
#[test]
fn reading_progress_runs_no_git() {
    if std::env::var_os("PROGRESS_WITHOUT_GIT").is_some() {
        let p = std::env::current_dir().unwrap();
        assert_eq!(progress(&p, "f").unwrap().tasks.len(), 2);
        assert_eq!(
            known_projects(&runtime(&p, &p.join("store")))
                .unwrap()
                .len(),
            1
        );
        return;
    }
    let p = vibe_core::testscratch::scratch("vibe-spec-test", "progress-no-git");
    write(&p, "docs/spec/features/f/plan.md", UNITS);
    write(&p, "store/spec/registry.json", &registry(&p));
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "reading_progress_runs_no_git"])
        .current_dir(&*p)
        .env_clear()
        .env("PATH", "")
        .env("PROGRESS_WITHOUT_GIT", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn registry(root: &Path) -> String {
    let main = root.join("main");
    let linked = root.join("linked");
    json!({"v": 1, "projects": [{
        "id": "p1",
        "name": "api",
        "mode": "global-first",
        "main_checkout": main,
        "checkouts": [
            {"path": main, "common_dir": null},
            {"path": linked, "common_dir": null},
        ],
        "remote_aliases": [],
    }]})
    .to_string()
}

#[test]
fn a_missing_registry_is_an_empty_list() {
    let p = project("progress-no-registry");
    assert_eq!(
        known_projects(&runtime(&p, &p.join("store"))).unwrap(),
        Vec::new()
    );
}

#[test]
fn known_projects_reports_mode_and_checkouts() {
    let p = project("progress-registry");
    write(&p, "store/spec/registry.json", &registry(&p));
    let got = known_projects(&runtime(&p, &p.join("store"))).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "api");
    assert!(got[0].global_first);
    assert_eq!(got[0].main_checkout, p.join("main"));
    assert_eq!(got[0].checkouts, [p.join("main"), p.join("linked")]);

    let repo_first = registry(&p).replace("global-first", "repo-first");
    write(&p, "store/spec/registry.json", &repo_first);
    assert!(!known_projects(&runtime(&p, &p.join("store"))).unwrap()[0].global_first);

    write(&p, "store/spec/registry.json", "{ nope");
    assert!(known_projects(&runtime(&p, &p.join("store"))).is_err());
}

#[cfg(unix)]
mod links_and_special_files {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    const PLAN: &str = "docs/superpowers/plans/2026-01-01-f.md";
    const DESIGN: &str = "docs/superpowers/specs/2026-01-01-f-design.md";
    const FALLBACK: &str = "docs/spec/features/f/plan.md";

    /// Fails instead of hanging when the read blocks.
    fn refused(project: &Path) -> String {
        let (send, receive) = mpsc::channel();
        let project = project.to_path_buf();
        std::thread::spawn(move || {
            send.send(plan_progress(
                &project,
                &project.join("docs/superpowers"),
                "f",
            ))
        });
        receive
            .recv_timeout(Duration::from_secs(10))
            .expect("the read blocked")
            .unwrap_err()
    }

    fn linked(name: &str, at: &str) -> (vibe_core::testscratch::Scratch, PathBuf) {
        let p = project(name);
        write(&p, "elsewhere/2026-01-01-f.md", HEADINGS);
        write(&p, "elsewhere/plan.md", UNITS);
        let link = p.join(at);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        (p, link)
    }

    #[test]
    fn a_linked_plan_is_refused() {
        for (name, at, target) in [
            ("plan", PLAN, "elsewhere/2026-01-01-f.md"),
            ("dangling", PLAN, "elsewhere/gone.md"),
            ("plans", "docs/superpowers/plans", "elsewhere"),
            ("fallback", FALLBACK, "elsewhere/plan.md"),
            ("feature", "docs/spec/features/f", "elsewhere"),
            ("features", "docs/spec/features", "elsewhere"),
        ] {
            let (p, link) = linked(&format!("progress-link-{name}"), at);
            symlink(p.join(target), &link).unwrap();
            let error = refused(&p);
            assert!(error.contains(&link.display().to_string()), "{error}");
        }
    }

    #[test]
    fn a_linked_design_is_refused() {
        for (name, at, target) in [
            ("design", DESIGN, "elsewhere/2026-01-01-f.md"),
            ("specs", "docs/superpowers/specs", "elsewhere"),
        ] {
            let (p, link) = linked(&format!("progress-link-{name}"), at);
            write(&p, "elsewhere/2026-01-01-f-design.md", "# Design\n");
            write(&p, PLAN, HEADINGS);
            symlink(p.join(target), &link).unwrap();
            assert_eq!(feature_design(&p, &p.join("docs/superpowers"), "f"), None);
            let error = refused(&p);
            assert!(error.contains(&link.display().to_string()), "{error}");
        }
    }

    #[test]
    fn a_linked_folder_above_the_documents_is_refused() {
        for at in ["docs/superpowers", "docs"] {
            let name = at.replace('/', "-");
            let p = project(&format!("progress-link-above-{name}"));
            let real = p.join("elsewhere");
            let rest = "docs/superpowers".strip_prefix(at).unwrap();
            let home = real.join(rest.trim_start_matches('/'));
            write(&home, "plans/2026-01-01-f.md", HEADINGS);
            write(&home, "specs/2026-01-01-f-design.md", "# Design\n");
            let _ = std::fs::remove_dir_all(p.join(at));
            std::fs::create_dir_all(p.join(at).parent().unwrap()).unwrap();
            symlink(&real, p.join(at)).unwrap();
            assert_eq!(feature_design(&p, &p.join("docs/superpowers"), "f"), None);
            let error = refused(&p);
            assert!(error.contains(&p.join(at).display().to_string()), "{error}");
        }
    }

    #[test]
    fn a_special_file_is_refused_without_blocking() {
        for (name, rel) in [("plan", PLAN), ("fallback", FALLBACK)] {
            let p = project(&format!("progress-fifo-{name}"));
            let fifo = p.join(rel);
            std::fs::create_dir_all(fifo.parent().unwrap()).unwrap();
            let made = std::process::Command::new("mkfifo").arg(&fifo).status();
            assert!(made.unwrap().success());
            let error = refused(&p);
            assert!(error.contains(&fifo.display().to_string()), "{error}");
        }
    }

    #[test]
    fn links_above_the_anchor_are_followed() {
        let p = project("progress-link-above");
        write(&p, "real/.git/keep", "");
        write(&p, "real/docs/superpowers/plans/2026-01-01-f.md", HEADINGS);
        write(&p, "real/docs/spec/features/g/plan.md", "### g/1\n");
        let alias = p.join("alias");
        symlink(p.join("real"), &alias).unwrap();
        assert_eq!(progress(&alias, "f").unwrap().tasks.len(), 3);
        assert_eq!(progress(&alias, "g").unwrap().tasks.len(), 1);
    }
}
