#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(unix)]
//! The README "Claude Code on the web" recipe and the Install wording
//! (cloud-install/12, cloud-install/16).
//!
//! The recipe is deliberately three commands: fetch `install.sh`, run it, then
//! `vibe install --claude-cloud`. It pins no version — a container start gets the
//! current release — so nothing here may assume `VIBE_VERSION` exists. What the
//! tests below do hold is the promise that matters in a container: every failure
//! path exits 0 and says why, because a setup script that fails takes the
//! session with it.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

// The README is main's product-page layout, which headings its sections at h3.
const HEADING: &str = "### Claude Code on the web";

fn readme() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../README.md");
    fs::read_to_string(p).expect("README.md readable")
}

// The two scripts of that section, each under its own label.
const RELEASE: &str = "**Latest release only.**";
const MAIN: &str = "**Suggested: built from `main`, release as fallback.**";

/// The script under `label` in the cloud section.
fn script(label: &str) -> String {
    let text = readme();
    let at = text
        .find(HEADING)
        .unwrap_or_else(|| panic!("README has no `{HEADING}` heading"));
    let rest = &text[at..];
    let rest = &rest[rest
        .find(label)
        .unwrap_or_else(|| panic!("README cloud section has no {label:?}"))..];
    let start = rest
        .find("```bash\n")
        .expect("recipe fence under the label")
        + "```bash\n".len();
    let body = &rest[start..];
    let end = body.find("\n```").expect("recipe fence closes");
    format!("{}\n", &body[..end])
}

fn recipe() -> String {
    script(RELEASE)
}

/// Runs the `main` script with a fake `cargo` and a fake `curl`. The script's `PATH` line
/// also searches `$HOME/.local/bin` and `$HOME/.cargo/bin`, both empty here. Returns the
/// exit code, the calls vibe logged and what the script told Claude.
fn run_main(name: &str, cargo_body: &str, curl_body: &str) -> (i32, String, String) {
    let dir = scratch(name);
    let (bin, home) = (dir.join("bin"), dir.join("home"));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&home).unwrap();
    for t in ["rm", "sh", "grep", "chmod", "mkdir", "cat", "mktemp"] {
        std::os::unix::fs::symlink(tool(t), bin.join(t)).unwrap();
    }
    for (name, body) in [("cargo", cargo_body), ("curl", curl_body)] {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let file = dir.join("setup.sh");
    fs::write(&file, script(MAIN)).unwrap();
    let out = Command::new(tool("bash"))
        .arg(&file)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &bin)
        .output()
        .unwrap();
    let calls = fs::read_to_string(home.join("calls")).unwrap_or_default();
    let told = fs::read_to_string(home.join(".claude/CLAUDE.md")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    (out.status.code().unwrap_or(-1), calls, told)
}

/// A fake `cargo install` that leaves a `vibe` logging `from` where `--root` points.
fn builds(from: &str) -> String {
    format!(
        "mkdir -p \"$HOME/.local/bin\"\n\
printf '#!/bin/sh\\necho \"{from} $*\" >> \"$HOME/calls\"\\n' > \"$HOME/.local/bin/vibe\"\n\
chmod +x \"$HOME/.local/bin/vibe\""
    )
}

#[test]
fn main_script_installs_what_it_builds() {
    let (code, calls, told) = run_main("main-ok", &builds("main"), "exit 6");
    assert_eq!((code, told.as_str()), (0, ""), "{calls}");
    assert!(calls.contains("main install --claude-cloud"), "{calls}");
}

#[test]
fn main_script_falls_back_to_the_release() {
    let release = fake_installer(true, "exit 0");
    let (code, calls, told) = run_main("main-fallback", "exit 101", &release);
    assert_eq!((code, told.as_str()), (0, ""), "{calls}");
    assert!(calls.contains("install --claude-cloud"), "{calls}");
}

#[test]
fn main_script_tells_claude_when_nothing_installs() {
    let (code, calls, told) = run_main("main-none", "exit 101", "exit 6");
    assert_eq!(code, 0);
    assert!(calls.is_empty(), "{calls}");
    assert!(told.contains("vibe failed to install"), "{told}");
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

/// A fake `install.sh`: whatever the test wants the installer to do, plus the
/// `$HOME/.local/bin/vibe` the recipe then calls, which logs its argv to
/// `$HOME/calls`.
fn fake_installer(has_cloud: bool, vibe_body: &str) -> String {
    let help = if has_cloud {
        "usage: vibe install [--claude] [--claude-cloud]"
    } else {
        "usage: vibe install [--claude] [--local]"
    };
    format!(
        "cat > \"$4\" <<'INSTALLER'\n\
mkdir -p \"$HOME/.local/bin\"\n\
cat > \"$HOME/.local/bin/vibe\" <<'VIBE'\n\
#!/bin/sh\n\
echo \"$*\" >> \"$HOME/calls\"\n\
if [ \"$*\" = \"install --help\" ]; then echo '{help}'; exit 0; fi\n\
{vibe_body}\n\
VIBE\n\
chmod +x \"$HOME/.local/bin/vibe\"\n\
INSTALLER\n"
    )
}

/// Run the recipe with a clean env: PATH holds a few coreutils and a fake `curl`
/// whose behaviour is `curl_body`. Returns exit code, stderr, the `vibe` calls
/// the fake binary logged, and the recipe text that ran.
fn run_recipe(name: &str, curl_body: &str) -> (i32, String, String, String) {
    let dir = scratch(name);
    let bin = dir.join("bin");
    let home = dir.join("home");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&home).unwrap();
    for t in ["rm", "sh", "grep", "chmod", "mkdir", "cat", "mktemp"] {
        std::os::unix::fs::symlink(tool(t), bin.join(t)).unwrap();
    }
    let curl = bin.join("curl");
    fs::write(&curl, format!("#!/bin/sh\n{curl_body}\n")).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let script = dir.join("recipe.sh");
    let text = recipe();
    fs::write(&script, &text).unwrap();
    let out = Command::new(tool("bash"))
        .arg(&script)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &bin)
        .output()
        .unwrap();
    let calls = fs::read_to_string(home.join("calls")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        calls,
        text,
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
fn recipe_pins_no_version() {
    let (_, _, _, text) = run_recipe("nopin", "exit 0");
    assert!(
        !text.contains("VIBE_VERSION"),
        "the recipe must not pin a version — a container start tracks the current release:\n{text}"
    );
    assert!(text.contains("install.sh"), "{text}");
    assert!(
        text.contains("install --claude-cloud"),
        "the recipe must register the cloud plugin:\n{text}"
    );
    assert!(
        text.trim_end().ends_with("exit 0"),
        "a setup script must end with exit 0:\n{text}"
    );
}

#[test]
fn recipe_exits_zero_when_the_download_fails() {
    // The unreachable host: curl fails, nothing is installed.
    let (code, err, calls, _) = run_recipe("nonet", "exit 6");
    assert_eq!(
        code, 0,
        "a failed download must not fail the session: {err}"
    );
    assert!(err.contains("vibe: install failed"), "{err}");
    assert!(calls.is_empty(), "{calls}");
}

#[test]
fn recipe_exits_zero_when_the_installer_fails() {
    // Download works, the installer exits non-zero.
    let (code, err, calls, _) = run_recipe("badinstall", "echo 'exit 1' > \"$4\"");
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("vibe: install failed"), "{err}");
    assert!(calls.is_empty(), "{calls}");
}

#[test]
fn recipe_runs_the_cloud_install() {
    let (code, err, calls, _) = run_recipe("ok", &fake_installer(true, "exit 0"));
    assert_eq!(code, 0, "{err}");
    assert!(
        calls.contains("install --claude-cloud"),
        "the plugin step must run: {calls:?} / {err}"
    );
    assert!(!err.contains("install failed"), "{err}");
}

#[test]
fn recipe_skips_a_version_that_predates_cloud() {
    // The capability check, not a version compare: an older release answers
    // `install --help` without the flag, and the session must still start.
    let (code, err, calls, _) = run_recipe("predates", &fake_installer(false, "exit 0"));
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("predates --claude-cloud; plugin skipped"),
        "{err}"
    );
    assert!(!calls.contains("install --claude-cloud"), "{calls:?}");
}

#[test]
fn recipe_exits_zero_when_the_plugin_step_fails() {
    let (code, err, calls, _) = run_recipe("pluginfail", &fake_installer(true, "exit 1"));
    assert_eq!(code, 0, "{err}");
    assert!(calls.contains("install --claude-cloud"), "{calls:?}");
    assert!(err.contains("vibe: plugin step failed"), "{err}");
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
    let install = &text[text.find("## Install").expect("Install section")..];
    let curl = install.find("curl -fsSL").expect("two-line install");
    let src = install.find("--from-source").expect("from-source fallback");
    assert!(
        curl < src,
        "two-line install must come before --from-source"
    );
}

#[test]
fn readme_lists_the_github_hosts() {
    let text = readme();
    let section = &text[text.find(HEADING).expect("recipe heading")..];
    let section = &section[..section
        .find("\n**Hosts and scope.**")
        .unwrap_or(section.len())];
    for h in [
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
        "raw.githubusercontent.com",
    ] {
        assert!(section.contains(h), "recipe section lacks {h:?}");
    }
}

// tooling-skill-reliability/4: custom target directories are builds; copied binaries are installs.
#[test]
fn build_detection_uses_actual_profile_location() {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_vibe"));
    assert!(vibe::cmd::common::in_build_dir(exe), "{}", exe.display());
    assert!(vibe::cmd::common::in_build_dir(
        &exe.canonicalize().unwrap()
    ));
    assert!(!vibe::cmd::common::in_build_dir(std::path::Path::new(
        "/tmp/target/installed/vibe"
    )));
}

// tooling-skill-reliability/4: the extended version identifies a source build.
#[test]
fn long_version_reports_revision_when_available() {
    let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("revision"), "{text}");
}

// The README installs the **newest** release on purpose: a pinned tag goes stale the moment a
// version is cut, and the old three-copy pin (tag, `--version`, prose) only ever kept a stale pin
// internally consistent. What must hold now is the opposite — the primary command carries no pin,
// and no release tag is hardcoded in the README, so it cannot describe a release that is not current.
#[test]
fn release_recipe_installs_the_newest_release_without_a_pin() {
    let text = readme();
    let command = text
        .lines()
        .find(|line| line.contains("install.sh | sh"))
        .unwrap_or_else(|| panic!("README has no install command"));

    assert!(
        !command.contains("--version"),
        "the primary install command must not pin a version — it installs the newest release:\n{command}"
    );
    assert!(
        !text.contains("releases/download/v"),
        "README must not hardcode a release tag; it installs the newest release"
    );

    // The escape hatch may be documented, but only as a placeholder: a literal tag is the
    // stale-pin defect this test replaced.
    for line in text.lines().filter(|l| l.contains("--version ")) {
        assert!(
            !line.contains("--version v") && !line.contains("--version 0."),
            "README documents a literal `--version` pin; use X.Y.Z as the placeholder:\n{line}"
        );
    }
}

#[path = "../build_path.rs"]
mod build_path;

// tooling-skill-reliability/4: both Cargo layouts and split roots map to artifacts.
#[test]
fn cargo_build_layout_maps_to_artifact_profile() {
    use std::path::Path;
    assert_eq!(
        build_path::profile_dir(Path::new("/cargo/target/debug/build/vibe-hash/out")).as_deref(),
        Some(Path::new("/cargo/target/debug"))
    );
    assert_eq!(
        build_path::profile_dir(Path::new("/cargo/intermediates/debug/build/vibe/hash/out"))
            .as_deref(),
        Some(Path::new("/cargo/intermediates/debug"))
    );
    assert_eq!(
        build_path::profile_dir(Path::new(
            "/cargo/intermediates/aarch64-linux/release/build/vibe/hash/out"
        ))
        .as_deref(),
        Some(Path::new("/cargo/intermediates/aarch64-linux/release"))
    );
    assert!(build_path::profile_dir(Path::new("/wrong/out")).is_none());
}

// tooling-skill-reliability/4: only Cargo's profile marker, not a directory name, proves a split build.
#[test]
fn cargo_artifact_marker_is_scoped_to_its_profile() {
    let root = scratch("artifact-profile");
    let target = root.join("target");
    let profile = target.join("debug");
    let deps = profile.join("deps");
    let relocated = root.join("installed");
    fs::create_dir_all(&deps).unwrap();
    fs::create_dir_all(&relocated).unwrap();
    assert!(!vibe::cmd::common::in_build_dir(&target.join("vibe")));
    assert!(!vibe::cmd::common::in_build_dir(&relocated.join("vibe")));
    fs::write(profile.join(".cargo-artifact-lock"), "").unwrap();
    assert!(vibe::cmd::common::in_build_dir(&profile.join("vibe")));
    assert!(vibe::cmd::common::in_build_dir(&deps.join("vibe")));
    assert!(!vibe::cmd::common::in_build_dir(&target.join("vibe")));
    assert!(!vibe::cmd::common::in_build_dir(&relocated.join("vibe")));
}
