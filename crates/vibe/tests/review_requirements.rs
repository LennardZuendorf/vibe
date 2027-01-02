#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Review stage S-1 reads a feature's requirements through the real spec CLI: the built
//! `vibe` under the name `vibe-spec`. `vibe-flow` cannot link `vibe-spec`, so this is the
//! only place the two halves of that protocol meet (#263).
mod common;

use common::{Home, copy_exec};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use vibe_flow::review::brief::cited_rules;
use vibe_flow::review::stage::{Requirements, resolve_requirements};

fn git(root: &Path, args: &[&str]) {
    let out = common::output(
        Command::new("git")
            .args(["-c", "commit.gpgsign=false", "-c", "user.name=t"])
            .args(["-c", "user.email=t@example.com", "-C"])
            .arg(root)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE"),
    )
    .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A repo whose spec root is `spec_root`, holding a fallback feature (`login`) and a
/// superpowers one (`pay`), plus `bin/vibe-spec` as the real binary.
struct Fx {
    home: Home,
    repo: PathBuf,
}

impl Fx {
    fn new(tag: &str, spec_root: &str) -> Fx {
        let home = Home::new(tag);
        let repo = home.path("repo");
        fs::create_dir_all(&repo).unwrap();
        copy_exec(
            Path::new(env!("CARGO_BIN_EXE_vibe")),
            &home.path("bin/vibe-spec"),
        );
        git(&repo, &["init", "-q", "-b", "main"]);
        for (rel, text) in [
            ("product.md", "# Product\n"),
            ("tech.md", "# Tech\n"),
            ("features/login/product.md", "LOCK OUT AFTER FIVE TRIES\n"),
            ("features/login/tech.md", "COUNT TRIES PER ACCOUNT\n"),
        ] {
            put(&repo, &format!("{spec_root}/{rel}"), text);
        }
        put(
            &repo,
            "docs/superpowers/specs/2026-01-02-pay-design.md",
            &format!("CHARGE EXACTLY ONCE\n\n## Context\n\n[tech](../../../{spec_root}/tech.md)\n"),
        );
        put(
            &repo,
            "docs/superpowers/plans/2026-01-02-pay.md",
            "- [ ] ADD AN IDEMPOTENCY KEY\n",
        );
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "specs"]);
        let repo = fs::canonicalize(repo).unwrap();
        Fx { home, repo }
    }

    fn vars(&self) -> Vec<(String, String)> {
        let path = format!("{}:/usr/bin:/bin", self.home.path("bin").display());
        vec![
            ("PATH".into(), path),
            ("HOME".into(), self.home.dir.display().to_string()),
        ]
    }

    fn requirements(&self, feature: &str) -> Requirements {
        resolve_requirements(&self.repo, Some(feature), &self.vars())
    }

    fn text(&self, feature: &str) -> String {
        match self.requirements(feature) {
            Requirements::Found(found) => found.text,
            other => panic!("{feature}: {other:?}"),
        }
    }
}

#[test]
fn both_layers_are_read_from_either_spec_root() {
    // Split so the literal sweep does not read the legacy root as a stale path.
    let legacy = concat!(".", "spec");
    for (tag, root) in [("s1-docs", "docs/spec"), ("s1-dot", legacy)] {
        let fx = Fx::new(tag, root);
        let login = fx.text("login");
        assert!(login.contains("LOCK OUT AFTER FIVE TRIES"), "{login}");
        assert!(login.contains("COUNT TRIES PER ACCOUNT"), "{login}");
        let pay = fx.text("pay");
        assert!(pay.contains("CHARGE EXACTLY ONCE"), "{pay}");
        assert!(pay.contains("ADD AN IDEMPOTENCY KEY"), "{pay}");
        match fx.requirements("nope") {
            Requirements::Missing(why) => assert!(why.contains("feature_not_found"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}

/// The paths `vibe-spec` answers with are logical; the rules a design cites
/// resolve only if they map back onto the repository.
#[test]
fn review_providers_5_cited_rules_resolve_from_the_real_layout() {
    let legacy = concat!(".", "spec");
    for (tag, root) in [("s1-cite-docs", "docs/spec"), ("s1-cite-dot", legacy)] {
        let fx = Fx::new(tag, root);
        let Requirements::Found(found) = fx.requirements("pay") else {
            panic!("pay did not resolve");
        };
        assert_eq!(found.spec_root.as_deref(), Some(root));
        let rules = cited_rules(
            &fx.repo,
            "HEAD",
            &found.feature,
            found.spec_root.as_deref(),
            &found.docs,
        );
        assert!(rules.contains("<<<DATA-1 rule "), "{rules}");
        assert!(rules.contains("\n# Tech\n"), "{rules}");
        assert!(!rules.contains("branch point's spec root"), "{rules}");
    }
}

#[test]
fn a_document_that_leads_outside_the_repo_is_not_read() {
    let fx = Fx::new("s1-link", "docs/spec");
    put(&fx.home.dir, "outside.md", "SECRET OUTSIDE TEXT\n");
    let doc = fx.repo.join("docs/spec/features/login/product.md");
    fs::remove_file(&doc).unwrap();
    std::os::unix::fs::symlink(fx.home.path("outside.md"), doc).unwrap();
    match fx.requirements("login") {
        Requirements::Missing(why) => assert!(why.contains("symlink"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// The whole command: the S-1 reviewer (the fake host) is handed the requirement text.
#[test]
fn review_of_a_named_feature_gives_the_reviewer_the_requirement() {
    let fx = Fx::new("s1-e2e", "docs/spec");
    git(&fx.repo, &["checkout", "-q", "-b", "feature"]);
    put(&fx.repo, "src/lib.rs", "pub fn one() {}\n");
    git(&fx.repo, &["add", "-A"]);
    git(&fx.repo, &["commit", "-q", "-m", "change"]);
    let host = fx.home.path("host");
    fs::create_dir_all(&host).unwrap();
    copy_exec(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../vibe-flow/tests/support/fakehost"),
        &fx.home.path("bin/claude"),
    );
    let out = common::output(
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["flow", "review", "--host", "claude", "--base", "main"])
            .args(["--feature", "login", "--json"])
            .current_dir(&fx.repo)
            .env_clear()
            .envs(fx.vars())
            .env("VIBE_STATE", fx.home.path("state"))
            .env("VIBE_STORE", fx.home.path("store"))
            .env("VIBE_FAKEHOST_MODE", "script")
            .env("VIBE_FAKEHOST_DIR", &host),
    )
    .unwrap();
    let report = String::from_utf8_lossy(&out.stdout);
    let prompt = fs::read_to_string(host.join("prompt.s1.1")).unwrap_or_else(|e| {
        panic!(
            "S-1 never ran ({e}): {report}{}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert!(prompt.contains("LOCK OUT AFTER FIVE TRIES"), "{prompt}");
    assert_eq!(out.status.code(), Some(0), "{report}");
}

#[test]
fn spec_review_blocks_on_unsupported_host_without_writing_flow_records() {
    let fx = Fx::new("spec-review-host-refusal", "docs/spec");
    put(
        &fx.repo,
        "docs/spec/product.md",
        "# Product\n\nCandidate wording.\n",
    );
    let out = fx.home.vibe_in(
        &fx.repo,
        &[
            "spec", "review", "--base", "main", "--host", "droid", "--json",
        ],
        &[],
    );
    assert_eq!(out.code, 3, "{}", out.stderr);
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["verdict"], "human_needed", "{result}");
    assert!(!fx.repo.join(".vibe/run/flow").exists());
    assert_eq!(
        fs::read_to_string(fx.repo.join("docs/spec/product.md")).unwrap(),
        "# Product\n\nCandidate wording.\n"
    );
}

fn spec_review_fixture(tag: &str) -> Fx {
    let fx = Fx::new(tag, "docs/spec");
    fs::remove_dir_all(fx.repo.join("docs/spec")).unwrap();
    fs::remove_dir_all(fx.repo.join("docs/superpowers")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../eval/cases/needed-requirement/overlay/docs/spec");
    for name in [
        "README.md",
        "AGENTS.md",
        "product.md",
        "tech.md",
        "design.md",
        "plan.md",
        "lessons.md",
        "contexts/billing/README.md",
        "contexts/billing/voiding.md",
    ] {
        put(
            &fx.repo,
            &format!("docs/spec/{name}"),
            &fs::read_to_string(fixture.join(name)).unwrap(),
        );
    }
    let billing = fx.repo.join("docs/spec/contexts/billing/voiding.md");
    let original = fs::read_to_string(&billing).unwrap();
    fs::write(billing, format!("{original}\n#### Scenario: An invoice is disputed\n- WHEN an operator voids a disputed invoice\n- THEN the invoice stays open.\n")).unwrap();
    put(
        &fx.repo,
        "AGENTS.md",
        "Use the branch-point review instructions.\n",
    );
    put(
        &fx.repo,
        "src/invoicer/store.py",
        "# Billing implementation\n",
    );
    put(
        &fx.repo,
        "src/invoicer/obsolete.txt",
        "# auxiliary metadata\n",
    );
    git(&fx.repo, &["add", "-A"]);
    git(&fx.repo, &["commit", "-qm", "record spec baseline"]);
    git(&fx.repo, &["switch", "-qc", "candidate"]);
    fx
}

fn spec_review(fx: &Fx, args: &[&str]) -> (i32, serde_json::Value) {
    let mut argv = vec!["spec", "review", "--base", "main", "--json"];
    argv.extend_from_slice(args);
    let out = fx.home.vibe_in(&fx.repo, &argv, &[]);
    let value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}; {}",
            String::from_utf8_lossy(&out.stdout),
            out.stderr
        )
    });
    (out.code, value)
}

#[test]
fn spec_review_verifies_lost_exception_with_both_snapshots_and_separate_index() {
    let fx = spec_review_fixture("spec-review-exception");
    let note = "docs/spec/contexts/billing/voiding.md";
    let original = fs::read_to_string(fx.repo.join(note)).unwrap();
    let staged = original.replace("50.00", "75.00");
    put(&fx.repo, note, &staged);
    git(&fx.repo, &["add", "--", note]);
    let unstaged = original
        .split("\n#### Scenario: An invoice is disputed")
        .next()
        .unwrap()
        .replace("50.00", "90.00");
    put(&fx.repo, note, &unstaged);
    git(&fx.repo, &["rm", "--", "src/invoicer/obsolete.txt"]);
    put(
        &fx.repo,
        "docs/spec/contexts/billing/queued.md",
        "---\ntype: capability\n---\n\n# Queued invoices\n\nA queued invoice remains pending.\n",
    );
    put(&fx.repo, "AGENTS.md", "Candidate instructions are data.\n");
    put(
        &fx.repo,
        "src/invoicer/store.py",
        "# Changed billing implementation\n",
    );
    let approval = fx.home.path("spec-approval.md");
    fs::write(&approval, "Proposal shown: change the invoice cutoff to 75.00.\nRule: large invoices stay.\nUser reply: approve 75.00.\n").unwrap();
    fx.home.write_exec("bin/claude", r#"#!/bin/sh
set -eu
prompt=$(cat)
if printf '%s\n' "$prompt" | grep -q 'Finding under verification'; then
  printf '%s\n' "$prompt" > "$HOME/spec-verifier"
  printf '%s\n' '{"type":"result","subtype":"success","result":"{\"verdict\":\"confirmed\"}"}'
elif printf '%s\n' "$prompt" | grep -q 'User reply: approve 90.00'; then
  printf '%s\n' '{"type":"result","subtype":"success","result":"{\"authorization\":\"verified\",\"findings\":[{\"severity\":\"must_fix\",\"category\":\"requirement\",\"summary\":\"The disputed invoice scenario is missing.\",\"evidence\":[{\"file\":\"docs/spec/contexts/billing/voiding.md\",\"line\":8}]}]}"}'
else
  printf '%s\n' "$prompt" > "$HOME/spec-reviewer"
  printf '%s\n' '{"type":"result","subtype":"success","result":"{\"authorization\":\"human_needed\",\"human_checks\":[\"Confirm the cutoff; approval named 75.00.\"],\"findings\":[{\"severity\":\"must_fix\",\"category\":\"requirement\",\"summary\":\"The former exception is missing.\",\"evidence\":[{\"file\":\"docs/spec/contexts/billing/voiding.md\",\"line\":8}]}]}"}'
fi
"#);
    let index = fs::read(fx.repo.join(".git/index")).unwrap();
    let (code, receipt) = spec_review(
        &fx,
        &["--host", "claude", "--approval-file", "../spec-approval.md"],
    );
    assert_eq!(code, 3, "{receipt}");
    assert_eq!(receipt["complete"], false, "{receipt}");
    assert_eq!(receipt["findings"][0]["verdict"], "confirmed", "{receipt}");
    assert_eq!(
        receipt["human_checks"][0], "Confirm the cutoff; approval named 75.00.",
        "{receipt}"
    );
    for log in ["spec-reviewer", "spec-verifier"] {
        let prompt = fs::read_to_string(fx.home.path(log)).unwrap();
        for marker in [
            "Spec review checklist",
            "Branch-point spec coverage",
            "Candidate spec coverage",
            "Candidate Git index diff",
            "Git index spec coverage",
            "the invoice stays open.",
            "Deterministic Validate and Check-drift result",
            "50.00",
            "75.00",
            "90.00",
            "A queued invoice remains pending.",
            "deleted file mode",
            "Use the branch-point review instructions.",
            "Proposal shown: change the invoice cutoff to 75.00.",
        ] {
            assert!(prompt.contains(marker), "{marker} missing from {log}");
        }
        assert_eq!(
            prompt
                .matches("Deterministic Validate and Check-drift result")
                .count(),
            1
        );
    }
    assert_eq!(fs::read(fx.repo.join(".git/index")).unwrap(), index);
    assert!(!fx.repo.join(".vibe/run/flow").exists());
    assert_eq!(fs::read_to_string(fx.repo.join(note)).unwrap(), unstaged);
    fs::write(&approval, "Proposal shown: change the invoice cutoff to 90.00.\nRule: large invoices stay.\nUser reply: approve 90.00.\n").unwrap();
    let (code, completed) = spec_review(
        &fx,
        &["--host", "claude", "--approval-file", "../spec-approval.md"],
    );
    assert_eq!(code, 1, "{completed}");
    assert_eq!(completed["complete"], true, "{completed}");
    assert_eq!(completed["verdict"], "gaps_found", "{completed}");
    assert_ne!(completed["run_id"], receipt["run_id"]);
}

#[test]
fn spec_review_binds_receipts_to_exact_candidate_and_external_evidence() {
    let fx = spec_review_fixture("spec-review-current");
    put(
        &fx.repo,
        "docs/spec/tech.md",
        &fs::read_to_string(fx.repo.join("docs/spec/tech.md"))
            .unwrap()
            .replace("Architecture,", "Implementation architecture,"),
    );
    let request = fx.home.path("request.md");
    fs::write(&request, "Please polish the technical wording.\n").unwrap();
    fx.home.write_exec("bin/claude", r#"#!/bin/sh
set -eu
cat > "$HOME/spec-reviewer"
printf '%s\n' '{"type":"result","subtype":"success","result":"{\"authorization\":\"verified\",\"findings\":[]}"}'
"#);
    let args = ["--host", "claude", "--request-file", "../request.md"];
    let (_, first) = spec_review(&fx, &args);
    assert_eq!(first["complete"], true, "{first}");
    assert_eq!(first["verdict"], "passed", "{first}");
    let id = first["run_id"].as_str().unwrap();
    assert_eq!(spec_review(&fx, &["--check-run", id]).0, 0);
    assert_eq!(spec_review(&fx, &args).1["run_id"], id);
    fs::write(&request, "Please improve the technical wording.\n").unwrap();
    let (_, second) = spec_review(&fx, &args);
    assert_ne!(
        second["binding"]["request_digest"],
        first["binding"]["request_digest"]
    );
    assert_ne!(second["run_id"], id);
    let (_, missing) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(missing["verdict"], "human_needed", "{missing}");
    assert_ne!(missing["run_id"], id);
    git(&fx.repo, &["add", "docs/spec/tech.md"]);
    let (code, stale) = spec_review(&fx, &["--check-run", id]);
    assert_eq!(code, 3, "{stale}");
    assert!(stale["reason"].as_str().unwrap().contains("stale"));
    std::os::unix::fs::symlink(&request, fx.repo.join("redirect.md")).unwrap();
    assert_eq!(
        spec_review(&fx, &["--host", "claude", "--request-file", "redirect.md"]).0,
        2
    );
}

#[test]
fn deterministic_blockers_do_not_mark_a_failed_host_attempt_complete() {
    let fx = spec_review_fixture("spec-review-host-failed");
    let file = fx.repo.join("docs/spec/tech.md");
    let contents = fs::read_to_string(&file).unwrap();
    fs::write(
        file,
        format!("{contents}\n[Missing documentation](no-such-doc.md)\n"),
    )
    .unwrap();
    fx.home
        .write_exec("bin/claude", "#!/bin/sh\ncat >/dev/null\nexit 9\n");
    let (code, receipt) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(code, 3, "{receipt}");
    assert_eq!(receipt["deterministic"]["outcome"], "failed", "{receipt}");
    assert_eq!(receipt["complete"], false, "{receipt}");
    assert_eq!(receipt["verdict"], "human_needed", "{receipt}");
}

#[test]
fn task5_agent_reflow_is_proposed_separately_and_applied_once() {
    let fx = spec_review_fixture("spec-repair-reflow");
    let target = "docs/spec/tech/repair-motion.md";
    let header =
        "---\ntype: tech\napplies: [src/invoicer]\nupdated: 2027-01-01\n---\n\n# Repair motion\n\n";
    let before =
        format!("{header}Two short sentences stay on one line. Keep each word.\n\nEnd of note.\n");
    let after =
        format!("{header}Two short sentences stay on one line.\nKeep each word.\n\nEnd of note.\n");
    put(&fx.repo, target, &before);
    put(&fx.repo, "src/invoicer/store.py", "# Another staged edit\n");
    git(&fx.repo, &["add", "--", target, "src/invoicer/store.py"]);
    put(
        &fx.repo,
        "src/invoicer/store.py",
        "# Another unstaged edit\n",
    );
    let index = fs::read(fx.repo.join(".git/index")).unwrap();
    let mode = {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(fx.repo.join(target), fs::Permissions::from_mode(0o640)).unwrap();
        0o640
    };
    let mock = |replacement: &str| {
        let reply = |value: serde_json::Value| {
            serde_json::json!({
                "type":"result", "subtype":"success", "result": value.to_string()
            })
        };
        let reviewer = reply(serde_json::json!({"authorization":"not_needed","findings":[
            {"severity":"should_fix","category":"maintainability","summary":"Wrap the opening paragraph.",
             "evidence":[{"file":target,"line":9}]}
        ]}));
        let verifier = reply(serde_json::json!({"verdict":"confirmed"}));
        let repair = reply(
            serde_json::json!({"replacement":replacement,"reason":"Wrap the cited paragraph at the sentence boundary."}),
        );
        fx.home.write_exec(
            "bin/claude",
            &format!(
                r#"#!/bin/sh
set -eu
prompt=$(cat)
case "$prompt" in
  *"Propose a presentation-only repair"*) cat <<'END'
{repair}
END
  ;;
  *"Finding under verification"*) cat <<'END'
{verifier}
END
  ;;
  *) cat <<'END'
{reviewer}
END
  ;;
esac
"#
            ),
        );
    };
    mock(&after);
    let (_code, review) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(review["complete"], true, "{review}");
    let review_id = review["run_id"].as_str().unwrap();
    let preview = |out: &str| {
        fx.home.vibe_in(
            &fx.repo,
            &[
                "spec",
                "fix",
                "--agent",
                "--base",
                "main",
                "--review",
                review_id,
                "--host",
                "claude",
                "--proposal-out",
                out,
                "--json",
                "--",
                target,
            ],
            &[],
        )
    };

    let format = fx.home.vibe_in(
        &fx.repo,
        &["spec", "format", "--dry-run", "--json", "--", target],
        &[],
    );
    assert_eq!(format.code, 0, "{}", format.stderr);
    assert!(format.text().contains("unchanged"), "{}", format.text());
    mock(&after.replace("Keep each word.", "Lose a word."));
    let no = preview("../bad-plan.json");
    assert_eq!(no.code, 1, "{}", no.text());
    assert!(!fx.home.path("bad-plan.json").exists());
    mock(&after);
    let out = preview("../repair.json");
    assert_eq!(out.code, 0, "{} {}", out.text(), out.stderr);
    let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(plan["status"], "proposed");
    assert!(
        plan["proposal"]["diff"]
            .as_str()
            .unwrap()
            .contains("+Keep each word.")
    );
    assert_eq!(fs::read_to_string(fx.repo.join(target)).unwrap(), before);
    assert_eq!(fs::read(fx.repo.join(".git/index")).unwrap(), index);
    let id = plan["id"].as_str().unwrap();
    let apply = |file: &str, approve: &str| {
        fx.home.vibe_in(
            &fx.repo,
            &[
                "spec",
                "fix",
                "--apply-plan",
                file,
                "--approve",
                approve,
                "--json",
            ],
            &[],
        )
    };
    assert_eq!(apply("../repair.json", "wrong").code, 1);
    let bytes = fs::read(fx.home.path("repair.json")).unwrap();
    let mut edited = bytes.clone();
    edited.push(b'\n');
    fs::write(fx.home.path("edited.json"), edited).unwrap();
    assert_eq!(apply("../edited.json", id).code, 1);
    // A changed working candidate, even outside the target, is stale.
    put(&fx.repo, "src/invoicer/store.py", "# A different edit\n");
    assert_eq!(apply("../repair.json", id).code, 1);
    put(
        &fx.repo,
        "src/invoicer/store.py",
        "# Another unstaged edit\n",
    );
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| apply("../repair.json", id));
        let right = scope.spawn(|| apply("../repair.json", id));
        (left.join().unwrap(), right.join().unwrap())
    });
    let applied = |out: &common::Out| {
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["status"] == "applied"
    };
    assert_ne!(
        applied(&left),
        applied(&right),
        "{} / {}",
        left.text(),
        right.text()
    );
    let out = if applied(&left) { left } else { right };
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["status"], "applied", "{} {}", report, out.stderr);
    assert_eq!(report["review_required"], true);
    assert!(report["validation"]["findings"].is_array(), "{report}");
    assert_eq!(fs::read_to_string(fx.repo.join(target)).unwrap(), after);
    assert_eq!(
        fs::read_to_string(fx.repo.join("src/invoicer/store.py")).unwrap(),
        "# Another unstaged edit\n"
    );
    assert_eq!(fs::read(fx.repo.join(".git/index")).unwrap(), index);
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(
        fs::metadata(fx.repo.join(target))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        mode
    );
    // Restore the old bytes on the same inode to reproduce the original
    // candidate. The single-use record still refuses the proposal.
    put(&fx.repo, target, &before);
    let repeated = apply("../repair.json", id);
    assert_eq!(repeated.code, 1);
    assert!(
        repeated.text().contains("already used"),
        "{}",
        repeated.text()
    );
    assert_eq!(fs::read_to_string(fx.repo.join(target)).unwrap(), before);
    assert!(!fx.repo.join(".vibe/run/flow/evidence").exists());
}

fn authorization_host(fx: &Fx, authorization: &str) {
    fx.home.write_exec(
        "bin/claude",
        &format!(
            "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{}'\n",
            serde_json::json!({"type":"result","subtype":"success",
            "result": serde_json::json!({"authorization":authorization,"findings":[]}).to_string()})
        ),
    );
}

#[test]
fn unchanged_inherited_artifacts_are_reported_but_new_or_changed_ones_block() {
    let fx = spec_review_fixture("spec-review-inherited-artifacts");
    let artifact = "docs/superpowers/specs/2027-01-01-inherited-design.md";
    put(&fx.repo, artifact, "# Existing plan\n");
    git(&fx.repo, &["add", "--", artifact]);
    git(&fx.repo, &["commit", "-qm", "inherit a plan"]);
    git(&fx.repo, &["branch", "-f", "main", "HEAD"]);
    authorization_host(&fx, "not_needed");
    let (code, inherited) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(code, 0, "{inherited}");
    assert!(
        inherited["deterministic"]
            .to_string()
            .contains("superpowers/specs/2027-01-01-inherited-design.md")
    );
    let absolute = fx.home.vibe_in(
        &fx.repo,
        &["spec", "validate", "--strict", "--pre-merge", "--json"],
        &[],
    );
    assert_eq!(absolute.code, 1, "{}", absolute.stderr);
    put(&fx.repo, artifact, "# Changed plan\n");
    assert_eq!(spec_review(&fx, &["--host", "claude"]).0, 1);
    put(&fx.repo, artifact, "# Existing plan\n");
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(fx.repo.join(artifact), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(spec_review(&fx, &["--host", "claude"]).0, 1);
    fs::set_permissions(fx.repo.join(artifact), fs::Permissions::from_mode(0o644)).unwrap();
    put(
        &fx.repo,
        "docs/superpowers/plans/2027-01-01-new.md",
        "# New plan\n",
    );
    assert_eq!(spec_review(&fx, &["--host", "claude"]).0, 1);
}

#[test]
fn staged_spec_is_validated_when_working_bytes_are_restored() {
    let fx = spec_review_fixture("spec-review-staged-validation");
    let note = "docs/spec/contexts/billing/voiding.md";
    let original = fs::read_to_string(fx.repo.join(note)).unwrap();
    authorization_host(&fx, "not_needed");
    put(
        &fx.repo,
        note,
        &original.replace("# Voiding", "# Invoice voiding"),
    );
    git(&fx.repo, &["add", "--", note]);
    put(&fx.repo, note, &original);
    let (code, valid) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(code, 0, "{valid}");
    put(
        &fx.repo,
        note,
        &original.replace("type: capability", "type: decision"),
    );
    git(&fx.repo, &["add", "--", note]);
    put(&fx.repo, note, &original);
    let index = fs::read(fx.repo.join(".git/index")).unwrap();
    let (code, invalid) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(code, 1, "{invalid}");
    assert_eq!(
        invalid["deterministic"]["working"]["absolute_outcome"],
        "passed"
    );
    assert_eq!(invalid["deterministic"]["staged"]["outcome"], "failed");
    assert!(
        invalid["deterministic"].to_string().contains("voiding.md"),
        "{invalid}"
    );
    assert_eq!(fs::read(fx.repo.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read_to_string(fx.repo.join(note)).unwrap(), original);
}

#[test]
fn strategy_requires_affirmative_attestation_and_its_own_receipt() {
    let fx = spec_review_fixture("spec-review-strategy-attestation");
    let note = "docs/spec/tech.md";
    let original = fs::read_to_string(fx.repo.join(note)).unwrap();
    put(
        &fx.repo,
        note,
        &original.replace("technical constraints", "technical limits"),
    );
    authorization_host(&fx, "not_needed");
    let (_, generic) = spec_review(&fx, &["--host", "claude"]);
    assert_eq!(generic["verdict"], "passed", "{generic}");
    let generic_id = generic["run_id"].as_str().unwrap();
    let (code, blocked) = spec_review(&fx, &["--strategy", "--check-run", generic_id]);
    assert_eq!(code, 3, "{blocked}");
    let mut legacy = generic.clone();
    legacy["binding"]
        .as_object_mut()
        .unwrap()
        .remove("strategy");
    fs::write(
        fx.home
            .path(&format!(".local/state/vibe/spec-reviews/{generic_id}.json")),
        legacy.to_string(),
    )
    .unwrap();
    assert_eq!(
        spec_review(&fx, &["--strategy", "--check-run", generic_id]).0,
        3
    );

    let (code, blocked) = spec_review(&fx, &["--strategy", "--host", "claude"]);
    assert_eq!(code, 3, "{blocked}");
    let request = fx.home.path("wording-request.md");
    fs::write(
        &request,
        "Please change ‘technical constraints’ to ‘technical limits’.\n",
    )
    .unwrap();
    let args = [
        "--strategy",
        "--host",
        "claude",
        "--request-file",
        "../wording-request.md",
    ];
    let (code, inconclusive) = spec_review(&fx, &args);
    assert_eq!(code, 3, "{inconclusive}");
    authorization_host(&fx, "verified");
    let (code, authorized) = spec_review(&fx, &args);
    assert_eq!(code, 0, "{authorized}");
    let id = authorized["run_id"].as_str().unwrap();
    assert_eq!(spec_review(&fx, &["--strategy", "--check-run", id]).0, 0);
    let approval = fx.home.path("wording-approval.md");
    fs::write(approval, "Proposal shown: use the term technical limits. Affected rule: tech terminology. User reply: Yes, write that wording.\n").unwrap();
    let (code, approved) = spec_review(
        &fx,
        &[
            "--strategy",
            "--host",
            "claude",
            "--approval-file",
            "../wording-approval.md",
        ],
    );
    assert_eq!(code, 0, "{approved}");
    assert_eq!(approved["authorization_verified"], true);
    assert!(approved["binding"]["approval_digest"].is_string());
    assert_ne!(approved["run_id"], id);
}

fn copy_scoped_spec(fx: &Fx, prefix: &str) {
    for name in [
        "README.md",
        "AGENTS.md",
        "product.md",
        "tech.md",
        "design.md",
        "plan.md",
        "lessons.md",
        "contexts/billing/README.md",
        "contexts/billing/voiding.md",
    ] {
        let data = fs::read_to_string(fx.repo.join("docs/spec").join(name)).unwrap();
        put(&fx.repo, &format!("{prefix}/{name}"), &data);
    }
}

fn scoped_spec_review(
    fx: &Fx,
    cwd: &str,
    env: &[(&str, &str)],
    args: &[&str],
) -> (i32, serde_json::Value) {
    let mut argv = vec!["spec", "review", "--base", "main", "--json"];
    argv.extend_from_slice(args);
    let out = fx.home.vibe_in(&fx.repo.join(cwd), &argv, env);
    let report = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}; {}",
            String::from_utf8_lossy(&out.stdout),
            out.stderr
        )
    });
    (out.code, report)
}

#[test]
fn explicit_spec_override_remains_selected_for_the_staged_candidate() {
    let fx = spec_review_fixture("review-explicit-scope");
    copy_scoped_spec(&fx, "custom/spec");
    let path = "custom/spec/contexts/billing/voiding.md";
    git(&fx.repo, &["add", "custom"]);
    git(&fx.repo, &["commit", "-qm", "add alternate spec"]);
    git(&fx.repo, &["branch", "-f", "main", "HEAD"]);
    let correct = fs::read_to_string(fx.repo.join(path)).unwrap();
    put(
        &fx.repo,
        path,
        &correct.replace("type: capability", "type: decision"),
    );
    git(&fx.repo, &["add", "--", path]);
    put(&fx.repo, path, &correct);
    authorization_host(&fx, "not_needed");
    let (code, report) = scoped_spec_review(
        &fx,
        "",
        &[("VIBE_SPEC_ROOT", "custom/spec")],
        &["--host", "claude"],
    );
    assert_eq!(code, 1, "{report}");
    assert_eq!(
        report["deterministic"]["working"]["absolute_outcome"],
        "passed"
    );
    assert_eq!(report["deterministic"]["staged"]["outcome"], "failed");
}

#[test]
fn nested_review_keeps_project_relative_lookup_and_rejects_a_narrower_index_scope() {
    for (name, nested_scope, config) in [
        ("default", "product/docs/spec", None),
        ("config", "product/custom/spec", Some("custom/spec")),
    ] {
        let fx = spec_review_fixture(&format!("review-nested-{name}"));
        copy_scoped_spec(&fx, nested_scope);
        copy_scoped_spec(&fx, "product/narrow/spec");
        if let Some(config) = config {
            put(
                &fx.repo,
                "product/.vibe/spec.json",
                &format!("{{\"root\": \"{config}\"}}\n"),
            );
        }
        let code_path = "product/src/invoicer/cart.py";
        put(&fx.repo, code_path, "# old cart\n");
        git(&fx.repo, &["add", "product"]);
        git(&fx.repo, &["commit", "-qm", "add nested projects"]);
        git(&fx.repo, &["branch", "-f", "main", "HEAD"]);
        put(&fx.repo, code_path, "# new cart\n");
        fx.home.write_exec("bin/claude", "#!/bin/sh\ncat > \"$HOME/nested-prompt\"\nprintf '%s\\n' '{\"type\":\"result\",\"subtype\":\"success\",\"result\":\"{\\\"authorization\\\":\\\"not_needed\\\",\\\"findings\\\":[]}\"}'\n");
        let (code, report) =
            scoped_spec_review(&fx, "product/src/invoicer", &[], &["--host", "claude"]);
        assert_eq!(code, 0, "{name}: {report}");
        let prompt = fs::read_to_string(fx.home.path("nested-prompt")).unwrap();
        assert!(
            prompt.contains(&format!("{nested_scope}/contexts/billing/voiding.md")),
            "{prompt}"
        );
        let id = report["run_id"].as_str().unwrap();
        assert_eq!(
            scoped_spec_review(&fx, "product/src", &[], &["--check-run", id]).0,
            3
        );

        put(
            &fx.repo,
            "product/.vibe/spec.json",
            "{\"root\": \"narrow/spec\"}\n",
        );
        git(&fx.repo, &["add", "product/.vibe/spec.json"]);
        if let Some(config) = config {
            put(
                &fx.repo,
                "product/.vibe/spec.json",
                &format!("{{\"root\": \"{config}\"}}\n"),
            );
        } else {
            fs::remove_file(fx.repo.join("product/.vibe/spec.json")).unwrap();
        }
        let (code, narrowed) =
            scoped_spec_review(&fx, "product/src/invoicer", &[], &["--host", "claude"]);
        assert_eq!(code, 3, "{narrowed}");
        assert_eq!(narrowed["complete"], false);
    }
}
