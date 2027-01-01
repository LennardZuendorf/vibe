#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Embedded spec dispatch (spec-projects-mcp/1).
mod common;
use common::Home;

#[cfg(unix)]
#[test]
fn spec_projects_mcp_1_embedded_without_peer() {
    let home = Home::new("spec-embedded");
    let fake = home.write_exec(
        "fake-spec",
        "#!/bin/sh\nprintf called > \"$HOME/peer-called\"\nexit 7\n",
    );
    let out = home.vibe(
        &["spec", "--help"],
        &[("VIBE_SPEC_BIN", fake.to_str().unwrap())],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().contains("Usage: vibe-spec"), "{}", out.text());
    assert!(
        out.stderr.contains("VIBE_SPEC_BIN is deprecated"),
        "{}",
        out.stderr
    );
    assert!(!home.dir.join("peer-called").exists());
}

#[test]
fn spec_embedded_ignores_path_peer() {
    let home = Home::new("spec-no-peer");
    #[cfg(unix)]
    home.write_exec(
        "bin/vibe-spec",
        "#!/bin/sh\nprintf called > \"$HOME/peer-called\"\nexit 7\n",
    );
    let out = home.vibe(&["spec", "root"], &[]);
    assert_eq!(out.code, 3, "{}", out.stderr);
    assert!(out.stderr.contains("no spec root"), "{}", out.stderr);
    assert!(!home.path("peer-called").exists());
}

#[test]
fn embedded_spec_retains_the_raw_double_dash_tail() {
    // spec-projects-mcp/1: outer clap must not consume legacy spec arguments.
    let home = Home::new("spec-raw-tail");
    home.write("docs/spec/lessons.md", "# Lessons\n");
    let out = home.vibe(&["spec", "lessons-for", "--"], &[]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stderr, "Unknown option: --\n");
}

#[test]
fn spec_quality_task_1_legacy_commands_match_the_multicall_alias() {
    let home = Home::new("spec-quality-alias");
    let alias = home.path(&format!("vibe-spec{}", std::env::consts::EXE_SUFFIX));
    common::copy_exec(std::path::Path::new(env!("CARGO_BIN_EXE_vibe")), &alias);
    home.write("chosen spec/product.md", "# Product\n");
    home.write("chosen spec/lessons.md", "# Lessons\n");
    let selected = ["--root", "chosen spec"];
    let path = home.path("bin");
    let store = home.path("store");
    let env = [
        ("VIBE_SPEC_ROOT", "missing root"),
        ("VIBE_STORE", store.to_str().unwrap()),
        ("PATH", path.to_str().unwrap()),
    ];

    for (tail, code) in [
        (&["validate", "--help"][..], 0),
        (&["validate", "--format", "hook", "--json"][..], 1),
        (&["validate", "--changed", "--file", "product.md"][..], 2),
        (&["check-drift"][..], 0),
        (&["check-drift", "--pre-merge", "--json"][..], 0),
        (&["tidy", "--json"][..], 0),
        (&["lessons-for", "--"][..], 2),
        (&["--checkout", ".", "hook", "validate"][..], 1),
    ] {
        let args: Vec<_> = selected.into_iter().chain(tail.iter().copied()).collect();
        let mut command = std::process::Command::new(&alias);
        command
            .args(&args)
            .current_dir(&home.dir)
            .env_clear()
            .env("HOME", &home.dir)
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .envs(env);
        let want = common::output(&mut command).unwrap();
        let unified: Vec<_> = std::iter::once("spec").chain(args).collect();
        let got = home.vibe(&unified, &env);
        assert_eq!(got.code, code, "{tail:?}: {}", got.stderr);
        assert_eq!(want.status.code(), Some(code), "{tail:?}");
        assert_eq!(got.stdout, want.stdout, "{tail:?}");
        assert_eq!(got.stderr.as_bytes(), want.stderr, "{tail:?}");
        if tail.contains(&"--json") {
            let json: serde_json::Value = serde_json::from_slice(&got.stdout).unwrap();
            assert_eq!(json["v"], 1, "{tail:?}");
        }
    }
}
