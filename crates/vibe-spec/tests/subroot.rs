#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A repo-first spec root below the Git top level: the typed API reads its
//! project from the folder that owns the root, as the CLI does.
mod common;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use vibe_spec::{
    ContextSelector, DriftRequest, FeatureOp, FeatureOpRequest, Runtime, SpecApi, SpecRequest,
    TraceRequest, ValidateRequest, ValidationScope,
};

fn api(cwd: &Path) -> SpecApi {
    SpecApi::new(Runtime {
        cwd: cwd.to_owned(),
        env: BTreeMap::from([
            ("HOME".into(), cwd.as_os_str().to_owned()),
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("VIBE_STORE".into(), cwd.join("../store").into_os_string()),
            ("LC_ALL".into(), "C".into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]),
    })
    .unwrap()
}

/// `app/` owns the spec root; the Git repository starts one level above it.
fn subroot(name: &str, files: &[(&str, &str)]) -> vibe_core::testscratch::Scratch {
    let p = vibe_core::testscratch::scratch("vibe-spec-test", name);
    let app = p.join("app");
    common::write(&app, "docs/spec/product.md", "# Product\n");
    common::write(&app, "src/a.rs", "\n");
    for (rel, text) in files {
        common::write(&app, rel, text);
    }
    common::git(&p, "2026-01-15T12:00:00Z", &["init", "-q"]);
    common::git(&p, "2026-01-15T12:00:00Z", &["add", "-A"]);
    common::git(&p, "2026-01-15T12:00:00Z", &["commit", "-qm", "init"]);
    p
}

const LIVE: &str = "---\ntype: concept\ncode: src\nupdated: 2026-01-15\n---\n\n# Live\n";
const PLAN: (&str, &str) = (
    "docs/superpowers/plans/2026-01-15-alpha.md",
    "# Alpha plan\n\n### Task 1: First\n- [ ] one\n",
);

fn messages(data: &Value) -> String {
    data["findings"].to_string()
}

fn drift(app: &Path) -> Value {
    api(app)
        .execute(SpecRequest::Drift(DriftRequest {
            selector: ContextSelector::default(),
            scope: ValidationScope::WithCode,
            pre_merge: false,
        }))
        .unwrap()
        .data
}

#[test]
fn typed_drift_finds_live_paths_and_the_readme_in_the_owning_folder() {
    let p = subroot(
        "subroot-drift",
        &[
            ("docs/spec/concepts/live.md", LIVE),
            ("README.md", "12 passed.\n"),
        ],
    );
    let said = messages(&drift(&p.join("app")));
    assert!(!said.contains("dead path"), "{said}");
    assert!(
        said.contains("hand-written test count in README.md"),
        "{said}"
    );
}

#[test]
fn the_feature_check_finds_live_paths_in_the_owning_folder() {
    let p = subroot(
        "subroot-check",
        &[("docs/spec/concepts/live.md", LIVE), PLAN],
    );
    let data = api(&p.join("app"))
        .execute(SpecRequest::FeatureOp(FeatureOpRequest {
            selector: ContextSelector::default(),
            op: FeatureOp::Check {
                feature: "alpha".into(),
            },
        }))
        .unwrap()
        .data;
    assert!(!data.to_string().contains("dead path"), "{data}");
}

#[test]
fn typed_trace_reads_the_tests_of_the_owning_folder() {
    let p = subroot(
        "subroot-trace",
        &[
            (
                "docs/spec/features/beta/plan.md",
                "# Beta\n\n### beta/1 - Unit\n- [ ] a\n",
            ),
            ("tests/beta.rs", "// beta/1\n"),
        ],
    );
    let data = api(&p.join("app"))
        .execute(SpecRequest::Trace(TraceRequest {
            selector: ContextSelector::default(),
            since: None,
        }))
        .unwrap()
        .data;
    assert_eq!(data["cited"], 1, "{data}");
}

#[test]
fn typed_validate_reads_the_claude_md_of_the_owning_folder() {
    let p = subroot(
        "subroot-validate",
        &[("CLAUDE.md", "[gone](docs/spec/gone.md)\n")],
    );
    let (_, result) = api(&p.join("app"))
        .validate(&ValidateRequest {
            selector: ContextSelector::default(),
            scope: ValidationScope::WithCode,
            strict: false,
        })
        .unwrap();
    let said: Vec<_> = result.findings.iter().map(|f| f.message.as_str()).collect();
    let said = said.join("\n");
    assert!(
        said.contains("broken link to 'docs/spec/gone.md'"),
        "{said}"
    );
}
