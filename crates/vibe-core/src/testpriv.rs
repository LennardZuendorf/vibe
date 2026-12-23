//! Test support: run a permission test where file modes bind, also as root.
//!
//! Root (`CAP_DAC_OVERRIDE`) reads a mode-000 file, so a test that denies access
//! by mode would fail, or pass without testing anything. Start such a test with:
//!
//! ```text
//! if vibe_core::testpriv::delegated() {
//!     return;
//! }
//! ```
//!
//! Where modes already bind this returns `false` and the test runs in place.
//! Otherwise it re-runs the calling test in a child without the two override
//! capabilities (`setpriv`, Linux) and returns `true`; a failure in the child
//! panics here. Where the capabilities cannot be dropped, the test is skipped
//! and the reason is printed past libtest's output capture.

use std::io::Write;

/// `true` when the calling test must return: it already ran in a child, or it was skipped.
/// Call it from the test's own thread, which libtest names after the test.
#[cfg(unix)]
pub fn delegated() -> bool {
    use std::process::Command;
    /// Set in the child, so it never spawns a child of its own.
    const CHILD: &str = "VIBE_TEST_UNPRIVILEGED";
    const DROP: [&str; 3] = [
        "--bounding-set=-dac_override,-dac_read_search",
        "--inh-caps=-dac_override,-dac_read_search",
        "--",
    ];

    if modes_bind() {
        return false;
    }
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("<unnamed>");
    if std::env::var_os(CHILD).is_some() {
        return skip(name, "mode 000 is still readable without the override");
    }
    let can_drop = Command::new("setpriv")
        .args(DROP)
        .arg("true")
        .output()
        .is_ok_and(|out| out.status.success());
    if !can_drop {
        return skip(
            name,
            "mode 000 is readable (root?) and `setpriv` cannot drop the override",
        );
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => panic!("current_exe: {err}"),
    };
    let out = match Command::new("setpriv")
        .args(DROP)
        .arg(exe)
        .args(["--exact", name, "--include-ignored", "--test-threads=1"])
        .env(CHILD, "1")
        .output()
    {
        Ok(out) => out,
        Err(err) => panic!("{name}: cannot start the unprivileged child: {err}"),
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // "1 passed" guards against a filter that matched no test and exited 0.
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{name} failed without the permission override:\n{stdout}\n{stderr}"
    );
    for line in stderr.lines().filter(|line| line.starts_with("SKIPPED")) {
        let _ = writeln!(std::io::stderr(), "{line}");
    }
    true
}

/// Non-unix hosts have no mode bits for root to bypass.
#[cfg(not(unix))]
pub fn delegated() -> bool {
    false
}

#[cfg(unix)]
fn modes_bind() -> bool {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::testscratch::scratch("vibe-testpriv", "probe");
    let file = dir.join("locked");
    let locked = std::fs::write(&file, "x")
        .and_then(|()| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)));
    assert!(locked.is_ok(), "permission probe: {locked:?}");
    std::fs::read(&file).is_err()
}

/// Writes to the real stderr: `eprintln!` would be swallowed for a passing test.
#[cfg(unix)]
fn skip(test: &str, reason: &str) -> bool {
    let _ = writeln!(std::io::stderr(), "SKIPPED {test}: {reason} (NOT a pass)");
    true
}
