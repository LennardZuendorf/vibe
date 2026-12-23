#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::{fs, process::Command};
fn root() -> vibe_core::testscratch::Scratch {
    let p = vibe_core::testscratch::scratch("vibe-flow", "candidate");
    fs::create_dir_all(&p).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .arg(&*p)
            .status()
            .unwrap()
            .success()
    );
    p
}
#[test] // Task 6: full candidate includes untracked, mode, deletions and prepared docs.
fn candidate_changes_for_untracked_bytes_but_ignores_declared_runtime() {
    let p = root();
    fs::write(p.join("tracked"), "before").unwrap();
    assert!(
        Command::new("git")
            .current_dir(&p)
            .args(["add", "tracked"])
            .status()
            .unwrap()
            .success()
    );
    let a = vibe_flow::candidate::snapshot(&p).unwrap();
    fs::write(p.join("new-file"), "new").unwrap();
    let b = vibe_flow::candidate::snapshot(&p).unwrap();
    assert_ne!(a, b);
    fs::create_dir_all(p.join(".vibe/run/flow")).unwrap();
    fs::write(p.join(".vibe/run/flow/receipt"), "claim").unwrap();
    assert_eq!(b, vibe_flow::candidate::snapshot(&p).unwrap());
    fs::write(p.join("new-file"), "changed").unwrap();
    assert_ne!(b, vibe_flow::candidate::snapshot(&p).unwrap());
    fs::remove_file(p.join("tracked")).unwrap();
    assert_ne!(b, vibe_flow::candidate::snapshot(&p).unwrap());
}
#[test] // Task 6: ignored product bytes are candidate bytes, not declared outputs.
fn candidate_includes_ignored_product_files() {
    let p = root();
    fs::write(p.join(".gitignore"), "ignored-product\n").unwrap();
    let before = vibe_flow::candidate::snapshot(&p).unwrap();
    fs::write(p.join("ignored-product"), "product").unwrap();
    assert_ne!(before, vibe_flow::candidate::snapshot(&p).unwrap());
}
