#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! The README "Claude Code on the web" recipe and the Install wording
//! (cloud-install/12, cloud-install/16).
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

const HEADING: &str = "#### Claude Code on the web";

fn readme() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../README.md");
    fs::read_to_string(p).expect("README.md readable")
}

fn recipe() -> String {
    let text = readme();
    let at = text
        .find(HEADING)
        .unwrap_or_else(|| panic!("README has no `{HEADING}` heading"));
    let rest = &text[at..];
    let start = rest
        .find("```bash\n")
        .expect("recipe fence under the heading")
        + "```bash\n".len();
    let body = &rest[start..];
    let end = body.find("\n```").expect("recipe fence closes");
    format!("{}\n", &body[..end])
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vibe-recipe-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn tool(name: &str) -> PathBuf {
    for dir in ["/usr/bin", "/bin", "/usr/local/bin"] {
        let p = Path::new(dir).join(name);
        if p.exists() {
            return p;
        }
    }
    panic!("{name} not found");
}

/// Run the recipe with a clean env: PATH holds only mktemp, rm and a fake curl.
fn run_recipe(name: &str, curl_body: &str) -> (i32, String) {
    let dir = scratch(name);
    let bin = dir.join("bin");
    let home = dir.join("home");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&home).unwrap();
    for t in ["mktemp", "rm", "sh"] {
        symlink(tool(t), bin.join(t)).unwrap();
    }
    let curl = bin.join("curl");
    fs::write(&curl, format!("#!/bin/sh\n{curl_body}\n")).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let script = dir.join("recipe.sh");
    fs::write(&script, recipe()).unwrap();
    let out = Command::new(tool("bash"))
        .arg(&script)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &bin)
        .env("VIBE_RELEASE_BASE", "http://127.0.0.1:9/unreachable")
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn recipe_is_shellcheck_clean() {
    let Ok(sc) = Command::new("shellcheck").arg("--version").output() else {
        eprintln!("SKIPPED recipe_is_shellcheck_clean: shellcheck is not installed (NOT a pass)");
        return;
    };
    assert!(sc.status.success());
    let dir = scratch("lint");
    let script = dir.join("recipe.sh");
    fs::write(&script, recipe()).unwrap();
    let out = Command::new("shellcheck").arg(&script).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "shellcheck:\n{text}");
}

#[test]
fn recipe_exits_zero_without_claude_and_without_network() {
    // Download fails: the unreachable host.
    let (code, err) = run_recipe("nonet", "exit 6");
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("vibe: download failed"), "{err}");

    // Download works but the installer fails.
    let (code, err) = run_recipe("badinstall", "echo 'exit 1' > \"$4\"");
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("vibe: download failed"), "{err}");

    // Installer works, no `claude` on PATH: plugin step is skipped.
    let (code, err) = run_recipe("noclaude", "echo 'exit 0' > \"$4\"");
    assert_eq!(code, 0, "{err}");
    let opt_claude = fs::read_dir("/opt")
        .map(|d| d.flatten().any(|e| e.path().join("bin/claude").exists()))
        .unwrap_or(false);
    if opt_claude {
        // The recipe's own /opt/*/bin lookup finds this host's claude; vibe is absent.
        assert!(err.contains("vibe:"), "{err}");
    } else {
        assert!(err.contains("vibe: claude CLI not on PATH"), "{err}");
    }
}

#[test]
fn recipe_pins_the_workspace_version() {
    let r = recipe();
    let want = format!("VIBE_VERSION={}\n", env!("CARGO_PKG_VERSION"));
    assert!(r.contains(&want), "recipe must pin {want:?}:\n{r}");
    assert!(r.contains("vibe install --cloud"), "{r}");
    assert!(!r.contains("--global"), "{r}");
    assert!(r.trim_end().ends_with("exit 0"), "{r}");
}

#[test]
fn readme_does_not_claim_no_release() {
    let text = readme();
    for s in [
        "No release has been published",
        "returns 404",
        "has nothing to download",
        "starts working the day",
    ] {
        assert!(!text.contains(s), "README still says {s:?}");
    }
    let install = &text[text.find("### Install").expect("Install section")..];
    let curl = install.find("curl -fsSL").expect("two-line install");
    let src = install.find("--from-source").expect("from-source fallback");
    assert!(
        curl < src,
        "two-line install must come before --from-source"
    );
}
