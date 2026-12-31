#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `state set` as the gate (D27): the negative matrix, one case per illegal
//! `(state, target)` pair derivable from the machine, plus the gated edges, the
//! `idle` escape hatch and the ledger's append side (D28).
//!
//! The matrix is generated, not hand-picked, and its size is asserted against
//! the machine's own numbers: a check that examines nothing must fail loudly.
//!
//! The Stop gate's review branch (vibe-review/11) lives here too: each class
//! is pinned by its exact block text.

mod support;

use std::fs;
use std::path::Path;

use support::{root, run, write_cursor};
use vibe_flow::machine::{IDLE, Machine, split_target};

fn shipped_machine() -> Machine {
    Machine::load(&support::manifest().join("../../flow")).expect("load the shipped machine")
}

fn cursor_for(state: &str) -> String {
    let (flow, phase) = split_target(state);
    format!("{{\"flow\":\"{flow}\",\"phase\":\"{phase}\",\"feature\":null}}\n")
}

fn ledger(root: &Path) -> Option<String> {
    fs::read_to_string(root.join(".vibe/run/flow/ledger.jsonl")).ok()
}

/// Every `(current, target)` pair the machine does **not** allow, plus the
/// counts the assertion below pins them to.
fn illegal_pairs(machine: &Machine) -> (Vec<(String, String)>, usize, usize) {
    let states = machine.state_keys();
    let edges: usize = states.iter().map(|state| machine.next(state).len()).sum();
    let mut illegal = Vec::new();
    for current in &states {
        for target in &states {
            let legal = target == IDLE || machine.next(current).iter().any(|key| key == target);
            if !legal {
                illegal.push((current.clone(), target.clone()));
            }
        }
    }
    (illegal, edges, states.len())
}

#[test]
fn every_illegal_pair_is_refused_and_writes_nothing() {
    let machine = shipped_machine();
    let (illegal, edges, states) = illegal_pairs(&machine);

    // The two data preconditions the closed form relies on: `idle` is not in
    // its own `next`, and every other state lists it. Without them the count
    // below would be measuring a shape the machine no longer has.
    assert!(!machine.next(IDLE).iter().any(|key| key == IDLE));
    for state in machine.state_keys().iter().filter(|key| *key != IDLE) {
        assert!(
            machine.next(state).iter().any(|key| key == IDLE),
            "{state} does not list idle"
        );
    }
    // legal pairs = the machine's 30 edges + idle -> idle; the rest must all be
    // here, so a shrinking matrix cannot pass silently.
    assert_eq!(illegal.len(), states * states - edges - 1);
    assert_eq!(
        illegal.len(),
        138,
        "the shipped machine has 138 illegal pairs"
    );
    println!(
        "illegal-edge cases: {} ({} states x {} states, {} legal edges + idle->idle)",
        illegal.len(),
        states,
        states,
        edges
    );

    let root = root("gate-illegal");
    let cursor = root.join(".vibe/run/flow/state.json");
    for (current, target) in &illegal {
        write_cursor(&root, &cursor_for(current));
        let before = fs::read(&cursor).expect("cursor");
        let ledger_before = ledger(&root);
        let (code, stdout, stderr) = run(&root, &["state", "set", target]);
        assert_eq!(code, 1, "{current} -> {target} must be refused");
        assert!(stdout.is_empty(), "{current} -> {target}: {stdout}");
        assert!(
            stderr.contains(&format!("'{target}' is not in next of '{current}'.")),
            "{current} -> {target}: {stderr}"
        );
        assert_eq!(
            fs::read(&cursor).expect("cursor"),
            before,
            "{current} -> {target} rewrote the cursor"
        );
        assert_eq!(
            ledger(&root),
            ledger_before,
            "{current} -> {target} appended a ledger line"
        );
    }
}

#[test]
fn idle_is_legal_from_every_state_and_records_the_hop() {
    let machine = shipped_machine();
    let root = root("gate-idle");
    let ledger_path = root.join(".vibe/run/flow/ledger.jsonl");
    let mut lines = 0;
    for state in machine.state_keys() {
        write_cursor(&root, &cursor_for(&state));
        let (code, stdout, stderr) = run(&root, &["state", "set", IDLE]);
        assert_eq!(code, 0, "{state} -> idle: {stderr}");
        assert_eq!(
            stdout,
            "-> idle\n   next: setup.detect, strategy.brainstorm, feature.design, quick.triage\n"
        );
        lines += 1;
        let text = fs::read_to_string(&ledger_path).expect("ledger");
        assert_eq!(text.lines().count(), lines, "{state}");
        let last = text.lines().last().expect("a line");
        assert!(
            last.contains(&format!("\"from\":\"{state}\",\"to\":\"{IDLE}\"")),
            "{state}: {last}"
        );
        assert!(!last.contains("confirm"), "{state}: {last}");
    }
}

#[test]
fn every_gated_edge_needs_confirm_and_names_its_requirement() {
    let machine = shipped_machine();
    let gates = machine.gates();
    assert_eq!(
        gates.len(),
        3,
        "the shipped machine has three gates: {gates:?}"
    );

    let root = root("gate-gated");
    for key in &gates {
        let (current, target) = key.split_once('>').expect("gate key shape");
        // A gate on a non-edge would be dead teeth: pin that none is.
        assert!(
            machine.next(current).iter().any(|next| next == target),
            "{key} is not a legal edge"
        );
        let requirement = machine.gate_text(current, target).expect("gate text");

        // Shipping asks for the review receipt of a feature, with Git or without.
        let ships = current == "feature.verify";
        if ships {
            let dir = root.join(".vibe/run/flow/evidence");
            fs::create_dir_all(&dir).expect("evidence");
            fs::write(dir.join("feature-auth.md"), "ran the tests\n").expect("receipt");
        }
        let feature = if ships { "\"auth\"" } else { "null" };
        write_cursor(&root, &cursor_for(current).replace("null", feature));
        let before = fs::read(root.join(".vibe/run/flow/state.json")).expect("cursor");
        let ledger_before = ledger(&root);

        let (code, stdout, stderr) = run(&root, &["state", "set", target]);
        assert_eq!(code, 1, "{key} without --confirm");
        assert!(stdout.is_empty());
        assert!(
            stderr.starts_with(&format!(
                "vibe state: ERROR: '{current}' -> '{target}' is a human gate: {requirement}.\n"
            )),
            "{key}: {stderr}"
        );
        assert_eq!(
            fs::read(root.join(".vibe/run/flow/state.json")).expect("cursor"),
            before,
            "{key} rewrote the cursor"
        );
        assert_eq!(ledger(&root), ledger_before, "{key} appended a ledger line");

        let (code, stdout, stderr) = run(&root, &["state", "set", target, "--confirm"]);
        assert_eq!(code, 0, "{key} with --confirm: {stderr}");
        assert!(stdout.starts_with(&format!("-> {target}\n")), "{stdout}");
        let text = fs::read_to_string(root.join(".vibe/run/flow/ledger.jsonl")).expect("ledger");
        let last = text.lines().last().expect("a line");
        assert!(
            last.contains(&format!(
                "\"from\":\"{current}\",\"to\":\"{target}\",\"feature\":{feature},\"confirm\":true"
            )),
            "{key}: {last}"
        );
    }
}

#[test]
fn a_corrupt_cursor_still_degrades_to_idle_and_still_accepts_it() {
    let root = root("gate-corrupt");
    let dir = root.join(".vibe/run/flow");
    fs::create_dir_all(&dir).expect("cursor dir");
    for body in ["not json at all", "[1,2]", "{\"flow\":7}"] {
        fs::write(dir.join("state.json"), body).expect("write");
        let (code, stdout, stderr) = run(&root, &["state", "set", IDLE]);
        assert_eq!(code, 0, "{body}: {stderr}");
        assert_eq!(
            stdout,
            "-> idle\n   next: setup.detect, strategy.brainstorm, feature.design, quick.triage\n"
        );
        assert!(stderr.is_empty(), "{body}: {stderr}");
    }
    // And a cursor that names a state the machine does not know is not a
    // legal starting point for anything but the abort.
    fs::write(
        dir.join("state.json"),
        "{\"flow\":\"bogus\",\"phase\":\"state\",\"feature\":null}",
    )
    .expect("write");
    let (code, _, stderr) = run(&root, &["state", "set", "feature.design"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains("is not in next of 'bogus.state'"),
        "{stderr}"
    );
    assert!(
        stderr.contains("run `vibe flow state set idle` to recover"),
        "{stderr}"
    );
    assert_eq!(run(&root, &["state", "set", IDLE]).0, 0);
}

// ---------------------------------------------------------------------------
// vibe-review/11 — the Stop gate reads review-bound evidence. Unix only: a case
// plants a symlink.
// ---------------------------------------------------------------------------

#[cfg(unix)]
mod review_binding {
    use super::{Path, fs, split_target, support};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use support::{paths_for, scratch};
    use vibe_core::testscratch::Scratch;

    const RUN_ID: &str = "rev-0123456789ab-1";
    const ABORT: &str = "  not verifying? abort with: vibe flow state set idle\n";
    const FALLBACK: &str = "---\nverdict: passed\nindependent: false\n---\nx\n";
    const RERUN: &str = "  re-run the review with: vibe-flow review --record\n";

    fn cand(lead: char) -> String {
        format!(
            "git-object:{lead}{}",
            "0123456789abcdef0123456789abcdef0123456"
        )
    }

    fn front(verdict: &str, run: &str, candidate: &str) -> String {
        format!(
            "---\nverdict: {verdict}\nrun: {run}\ncandidate: {candidate}\n---\n\ncommands + output\n"
        )
    }

    fn record(verdict: &str, candidate: &str) -> String {
        format!("{{\"verdict\":\"{verdict}\",\"candidate\":\"{candidate}\"}}\n")
    }

    /// What sits at `reviews/<run>/verdict.json`.
    enum Store {
        None,
        File(String),
        /// A directory in place of the file: a real read error, also as root.
        Dir,
        /// `reviews/<run>` is a regular file, so the parent is not a directory.
        RunIsFile,
        Dangling,
    }

    struct Bound {
        root: Scratch,
        receipt: PathBuf,
        verdict_file: PathBuf,
    }

    /// A legacy install (cursor, machine, policy) with the receipt at the runtime path the
    /// review engine writes. No git: the receipt rule is existence-only, so the
    /// binding alone decides.
    fn bound(name: &str, state: &str, receipt_body: &str, store: Store) -> Bound {
        let root = scratch(name);
        let repo = support::manifest().join("../..");
        let vibe = root.join(".agents/skills/vibe");
        fs::create_dir_all(vibe.join("content")).expect("content");
        fs::copy(
            repo.join("flow/state-machine.json"),
            vibe.join("state-machine.json"),
        )
        .expect("machine");
        fs::copy(
            repo.join("flow/content/policy.json"),
            vibe.join("content/policy.json"),
        )
        .expect("policy");
        let (flow, phase) = split_target(state);
        let feature = if flow == "feature" {
            "\"demo\""
        } else {
            "null"
        };
        fs::write(
            vibe.join("state.json"),
            format!("{{\"flow\":\"{flow}\",\"phase\":\"{phase}\",\"feature\":{feature}}}\n"),
        )
        .expect("cursor");
        let evidence = root.join(".vibe/run/flow/evidence");
        fs::create_dir_all(&evidence).expect("evidence");
        let receipt = evidence.join(if flow == "feature" {
            "feature-demo.md"
        } else {
            "quick.md"
        });
        fs::write(&receipt, receipt_body).expect("receipt");
        let run_dir = root.join(".vibe/run/flow/reviews").join(RUN_ID);
        let verdict_file = run_dir.join("verdict.json");
        fs::create_dir_all(run_dir.parent().expect("reviews")).expect("reviews");
        match store {
            Store::None => {}
            Store::File(body) => {
                fs::create_dir_all(&run_dir).expect("run dir");
                fs::write(&verdict_file, body).expect("verdict.json");
            }
            Store::Dir => fs::create_dir_all(&verdict_file).expect("dir in place"),
            Store::RunIsFile => fs::write(&run_dir, "not a dir\n").expect("run file"),
            Store::Dangling => {
                fs::create_dir_all(&run_dir).expect("run dir");
                std::os::unix::fs::symlink(run_dir.join("nowhere"), &verdict_file)
                    .expect("symlink");
            }
        }
        Bound {
            root,
            receipt,
            verdict_file,
        }
    }

    fn relay(root: &Path) -> String {
        fs::read_to_string(root.join(".agents/skills/vibe/warnings.log")).unwrap_or_default()
    }

    fn gate(root: &Path, stdin: &str) -> (u8, String, String) {
        let _ = fs::remove_file(root.join(".agents/skills/vibe/warnings.log"));
        let out = vibe_flow::hook::stop(&paths_for(root), stdin.as_bytes());
        assert_eq!(out.stdout, "", "the Stop gate never writes stdout");
        (out.code, out.stderr, relay(root))
    }

    /// Without a `run:` key in a real frontmatter only the declared fallback passes.
    #[test]
    fn a_receipt_with_no_run_key_needs_the_fallback_declaration() {
        for (i, body) in [
            "commands + output\n".to_string(),
            "---\nverdict: gaps_found\ncandidate: x\n---\n".to_string(),
            format!("---\nrun: {RUN_ID}\n"),
            format!("---\n  run: {RUN_ID}\n---\n"),
            format!("---\r\nrun: {RUN_ID}\r\n---\r\n"),
        ]
        .iter()
        .enumerate()
        {
            let case = bound(&format!("unbound-{i}"), "feature.verify", body, Store::None);
            init(&case.root);
            let (code, err, _) = gate(&case.root, "{}");
            assert_eq!(code, 2, "{body:?}: {err}");
            assert!(err.contains("not bound to a review run"), "{body:?}: {err}");
        }
        let case = bound("fallback", "feature.verify", FALLBACK, Store::None);
        init(&case.root);
        assert_eq!(gate(&case.root, "{}"), (0, String::new(), String::new()));
    }

    #[test]
    fn a_bound_passed_with_a_matching_run_passes() {
        let c = cand('0');
        let case = bound(
            "bound-passed",
            "feature.verify",
            &front("passed", RUN_ID, &c),
            Store::File(record("passed", &c)),
        );
        assert_eq!(gate(&case.root, "{}"), (0, String::new(), String::new()));
    }

    #[test]
    fn a_bound_gaps_found_blocks_once_and_the_re_entrant_stop_passes() {
        let c = cand('0');
        let case = bound(
            "bound-gaps",
            "feature.verify",
            &front("gaps_found", RUN_ID, &c),
            Store::File(record("gaps_found", &c)),
        );
        let expected = format!(
            "vibe-gate: BLOCKED — the review verdict is gaps_found, not passed.\n  receipt: {}\n  run: {RUN_ID}\n  route the findings back with vibe flow state set feature.impl and fix them, or re-run the review with: vibe-flow review --record\n{ABORT}",
            case.receipt.display()
        );
        assert_eq!(gate(&case.root, "{}"), (2, expected, String::new()));
        assert_eq!(
            gate(&case.root, "{\"stop_hook_active\":true}"),
            (0, String::new(), String::new())
        );
    }

    #[test]
    fn a_forged_binding_naming_a_missing_run_blocks_and_names_it() {
        let case = bound(
            "forged",
            "feature.verify",
            &front("passed", RUN_ID, &cand('0')),
            Store::None,
        );
        let expected = format!(
            "vibe-gate: BLOCKED — the evidence receipt is bound to a review run that does not exist.\n  receipt: {}\n  run: {RUN_ID}\n  missing: {}\n{RERUN}{ABORT}",
            case.receipt.display(),
            case.verdict_file.display()
        );
        assert_eq!(gate(&case.root, "{}"), (2, expected, String::new()));
        // No store at all is the same answer.
        fs::remove_dir_all(case.root.join(".vibe/run/flow/reviews")).expect("drop store");
        assert_eq!(gate(&case.root, "{}").0, 2);
    }

    #[test]
    fn a_run_that_disagrees_blocks_and_names_only_the_differing_field() {
        let (c0, c1) = (cand('0'), cand('1'));
        let cases = [
            (
                front("passed", RUN_ID, &c0),
                record("passed", &c1),
                format!("  candidate: receipt '{c0}' | run '{c1}'\n"),
            ),
            (
                front("passed", RUN_ID, &c0),
                record("gaps_found", &c0),
                "  verdict: receipt 'passed' | run 'gaps_found'\n".to_string(),
            ),
            (
                front("gaps_found", RUN_ID, &c0),
                record("passed", &c1),
                format!(
                    "  verdict: receipt 'gaps_found' | run 'passed'\n  candidate: receipt '{c0}' | run '{c1}'\n"
                ),
            ),
            (
                format!("---\nverdict: passed\nrun: {RUN_ID}\n---\n"),
                record("passed", &c0),
                format!("  candidate: receipt (none) | run '{c0}'\n"),
            ),
            (
                format!("---\nverdict: pas\u{e9}\nrun: {RUN_ID}\ncandidate: {c0}\n---\n"),
                record("passed", &c0),
                "  verdict: receipt (unprintable) | run 'passed'\n".to_string(),
            ),
        ];
        for (i, (body, rec, mismatch)) in cases.into_iter().enumerate() {
            let case = bound(
                &format!("mismatch-{i}"),
                "feature.verify",
                &body,
                Store::File(rec),
            );
            let expected = format!(
                "vibe-gate: BLOCKED — the evidence receipt does not match its review run.\n  receipt: {}\n  run: {RUN_ID}\n{mismatch}{RERUN}{ABORT}",
                case.receipt.display()
            );
            assert_eq!(
                gate(&case.root, "{}"),
                (2, expected, String::new()),
                "case {i}"
            );
        }
    }

    #[test]
    fn a_verdict_json_that_is_not_the_one_line_record_blocks() {
        let c = cand('0');
        let good = record("passed", &c);
        for (i, rec) in [
            good.trim_end().to_string(),
            format!("{good}\n"),
            format!("{good}\0"),
            good.replace("\":\"", "\": \""),
            String::new(),
        ]
        .into_iter()
        .enumerate()
        {
            let case = bound(
                &format!("malformed-{i}"),
                "feature.verify",
                &front("passed", RUN_ID, &c),
                Store::File(rec),
            );
            let expected = format!(
                "vibe-gate: BLOCKED — the review run's verdict.json is not the one-line record a review writes.\n  receipt: {}\n  run: {RUN_ID}\n  verdict file: {}\n{RERUN}{ABORT}",
                case.receipt.display(),
                case.verdict_file.display()
            );
            assert_eq!(
                gate(&case.root, "{}"),
                (2, expected, String::new()),
                "case {i}"
            );
        }
    }

    #[test]
    fn an_invalid_run_id_blocks() {
        for (i, run_id) in ["rev-XYZ", "../../evidence", ""].into_iter().enumerate() {
            let case = bound(
                &format!("invalid-{i}"),
                "feature.verify",
                &front("passed", run_id, &cand('0')),
                Store::None,
            );
            let expected = format!(
                "vibe-gate: BLOCKED — the evidence receipt names an invalid review run id.\n  receipt: {}\n  run: must match rev-<12 hex>-<number>\n{RERUN}{ABORT}",
                case.receipt.display()
            );
            assert_eq!(
                gate(&case.root, "{}"),
                (2, expected, String::new()),
                "{run_id:?}"
            );
        }
    }

    /// The container runs as root, so `chmod 000` cannot make a file unreadable;
    /// these are the real OS errors it can produce.
    #[test]
    fn a_store_that_exists_but_cannot_be_read_falls_back_to_the_receipt_rule() {
        let warn = format!(
            "review run {RUN_ID}: verdict.json could not be read — applying the receipt rule only. (warn-only)"
        );
        for (i, store) in [Store::Dir, Store::RunIsFile, Store::Dangling]
            .into_iter()
            .enumerate()
        {
            let case = bound(
                &format!("unreadable-{i}"),
                "feature.verify",
                &front("passed", RUN_ID, &cand('0')),
                store,
            );
            assert_eq!(
                gate(&case.root, "{}"),
                (0, format!("vibe-gate: {warn}\n"), format!("gate: {warn}\n")),
                "case {i}"
            );
        }
    }

    #[test]
    fn the_receipt_rule_still_runs_first() {
        let c = cand('0');
        let case = bound(
            "receipt-first",
            "feature.verify",
            &front("gaps_found", RUN_ID, &c),
            Store::File(record("gaps_found", &c)),
        );
        // A real repository with one tracked file edited after the receipt: the
        // staleness block wins and the binding is never consulted.
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@t"],
            &["config", "user.name", "t"],
            &["config", "commit.gpgsign", "false"],
        ] {
            git(&case.root, args);
        }
        fs::write(case.root.join("src.txt"), "v1\n").expect("src");
        git(&case.root, &["add", "src.txt"]);
        git(&case.root, &["commit", "-qm", "init"]);
        fs::write(case.root.join("src.txt"), "v2\n").expect("edit");
        let past =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_800);
        fs::File::options()
            .write(true)
            .open(&case.receipt)
            .expect("receipt")
            .set_modified(past)
            .expect("backdate receipt");
        let expected = format!(
            "vibe-gate: BLOCKED — the evidence receipt is stale.\n  receipt: {}\n  changed after it was written: src.txt\n  re-run verification and rewrite the receipt with fresh commands + output.\n{ABORT}",
            case.receipt.display()
        );
        assert_eq!(gate(&case.root, "{}"), (2, expected, String::new()));
    }

    fn init(root: &Path) {
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@t"],
            &["config", "user.name", "t"],
            &["config", "commit.gpgsign", "false"],
        ] {
            git(root, args);
        }
    }

    /// A receipt that arrives with the change is not proof of anything here.
    #[test]
    fn review_providers_9_a_tracked_receipt_or_run_never_satisfies_the_gate() {
        let c = cand('0');
        let receipt = ".vibe/run/flow/evidence/feature-demo.md";
        let verdict = format!(".vibe/run/flow/reviews/{RUN_ID}/verdict.json");
        for (i, (add, commit)) in [
            (vec![receipt, verdict.as_str()], true),
            (vec![receipt], false),
            (vec![verdict.as_str()], true),
        ]
        .into_iter()
        .enumerate()
        {
            let case = bound(
                &format!("tracked-{i}"),
                "feature.verify",
                &front("passed", RUN_ID, &c),
                Store::File(record("passed", &c)),
            );
            init(&case.root);
            let run = case.verdict_file.parent().expect("run");
            vibe_flow::candidate::record_tree(run, &[case.root.to_path_buf()]).expect("tree");
            assert_eq!(gate(&case.root, "{}").0, 0, "case {i}: untracked passes");
            for path in &add {
                git(&case.root, &["add", "-f", path]);
            }
            if commit {
                git(&case.root, &["commit", "-qm", "ship a receipt"]);
            }
            let expected = format!(
                "vibe-gate: BLOCKED — Git tracks the engine's own state, so the receipt may come from the change.\n  receipt: {}\n  tracked: {}\n  delete it (git rm -r <path>, then commit), delete .vibe/run/flow/reviews, and re-run verification.\n{ABORT}",
                case.receipt.display(),
                add[0]
            );
            assert_eq!(
                gate(&case.root, "{}"),
                (2, expected, String::new()),
                "case {i}"
            );
            if commit {
                // Out of the index is not enough: HEAD still ships it.
                git(&case.root, &["rm", "-rq", "--cached", ".vibe"]);
                assert_eq!(gate(&case.root, "{}").0, 2, "case {i}: HEAD holds it");
                git(&case.root, &["commit", "-qm", "untrack"]);
                assert_eq!(gate(&case.root, "{}").0, 0, "case {i}: untracked again");
            }
        }
    }

    /// The old receipt location, reached through the link an install may use.
    #[test]
    fn review_providers_9_a_tracked_legacy_receipt_never_satisfies_the_gate() {
        let case = bound("legacy", "quick.verify", FALLBACK, Store::None);
        fs::remove_file(&case.receipt).expect("receipt");
        fs::rename(
            case.root.join(".agents/skills/vibe"),
            case.root.join("flow"),
        )
        .expect("move");
        std::os::unix::fs::symlink("../../flow", case.root.join(".agents/skills/vibe"))
            .expect("link");
        fs::create_dir_all(case.root.join("flow/evidence")).expect("evidence");
        fs::write(case.root.join("flow/evidence/quick.md"), FALLBACK).expect("receipt");
        init(&case.root);
        assert_eq!(gate(&case.root, "{}").0, 0);
        git(&case.root, &["add", "-f", "flow/evidence/quick.md"]);
        let (code, err, _) = gate(&case.root, "{}");
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("tracked: flow/evidence/quick.md"), "{err}");
    }

    /// A quick.verify case whose only receipt is in the old location.
    fn legacy_receipt(name: &str) -> (Bound, std::path::PathBuf) {
        let case = bound(name, "quick.verify", FALLBACK, Store::None);
        fs::remove_file(&case.receipt).expect("receipt");
        let evidence = case.root.join(".agents/skills/vibe/evidence");
        fs::create_dir_all(&evidence).expect("evidence");
        init(&case.root);
        (case, evidence.join("quick.md"))
    }

    fn commit_all(root: &Path, paths: &[&str]) {
        git(root, &[&["add", "-f"][..], paths].concat());
        git(root, &["commit", "-qm", "ship"]);
    }

    fn refused(root: &Path, what: &str) {
        let (code, err, _) = gate(root, "{}");
        assert_eq!(code, 2, "{what}: {err}");
        assert!(
            err.contains("cannot be trusted") || err.contains("tracked:"),
            "{err}"
        );
    }

    #[test]
    fn review_providers_10_a_linked_receipt_leaving_the_project_is_refused() {
        let outside = scratch("link-outside").join("receipt.md");
        fs::create_dir_all(outside.parent().expect("parent")).expect("dir");
        fs::write(&outside, "x\n").expect("outside");
        for (i, target) in [outside.as_path(), Path::new("../../../../.git/HEAD")]
            .into_iter()
            .enumerate()
        {
            let (case, receipt) = legacy_receipt(&format!("link-out-{i}"));
            std::os::unix::fs::symlink(target, &receipt).expect("link");
            refused(&case.root, "untracked link");
            commit_all(&case.root, &[".agents/skills/vibe/evidence/quick.md"]);
            refused(&case.root, "committed link");
        }
    }

    #[test]
    fn review_providers_10_a_receipt_below_a_tracked_link_is_refused() {
        let (case, receipt) = legacy_receipt("below-link");
        fs::remove_dir(receipt.parent().expect("parent")).expect("dir");
        fs::create_dir_all(case.root.join("ev")).expect("ev");
        fs::write(case.root.join("ev/quick.md"), FALLBACK).expect("receipt");
        std::os::unix::fs::symlink(
            "../../../ev",
            case.root.join(".agents/skills/vibe/evidence"),
        )
        .expect("link");
        assert_eq!(gate(&case.root, "{}").0, 0, "an untracked link passes");
        commit_all(&case.root, &[".agents/skills/vibe/evidence"]);
        refused(&case.root, "tracked link");
    }

    #[test]
    fn review_providers_10_a_receipt_in_a_submodule_is_refused() {
        let (case, receipt) = legacy_receipt("submodule");
        fs::write(&receipt, FALLBACK).expect("receipt");
        let engine = case.root.join(".agents/skills/vibe");
        init(&engine);
        commit_all(&engine, &["."]);
        commit_all(&case.root, &[".agents/skills/vibe"]);
        refused(&case.root, "gitlink");
    }

    /// Run `test` again in a child with `env`, where git answers differently.
    fn in_child(test: &str, env: &[(&str, &Path)]) -> bool {
        if std::env::var_os("VIBE_GATE_CHILD").is_some() {
            return false;
        }
        let status = Command::new(std::env::current_exe().expect("exe"))
            .args(["--exact", &format!("review_binding::{test}"), "--nocapture"])
            .env("VIBE_GATE_CHILD", "1")
            .envs(env.iter().copied())
            .status()
            .expect("child");
        assert!(status.success(), "{test} failed in the child");
        true
    }

    #[test]
    fn review_providers_10_without_a_git_binary_a_plain_project_passes() {
        let empty = scratch("no-git-path");
        if in_child(
            "review_providers_10_without_a_git_binary_a_plain_project_passes",
            &[("PATH", &empty)],
        ) {
            return;
        }
        let case = bound("no-binary", "quick.verify", FALLBACK, Store::None);
        assert_eq!(gate(&case.root, "{}"), (0, String::new(), String::new()));
    }

    #[test]
    fn review_providers_10_a_git_that_fails_blocks() {
        let case = bound("broken-repo", "quick.verify", FALLBACK, Store::None);
        fs::write(case.root.join(".git"), "gitdir: /nonexistent\n").expect("git file");
        let (code, err, _) = gate(&case.root, "{}");
        assert_eq!(code, 2, "{err}");
        // Git's own words differ between versions; the gate's do not.
        assert!(err.contains("could not be checked"), "{err}");
        assert!(err.contains("why: fatal:"), "{err}");
    }

    #[test]
    fn review_providers_10_a_repository_of_dubious_ownership_blocks() {
        if in_child(
            "review_providers_10_a_repository_of_dubious_ownership_blocks",
            &[
                ("GIT_TEST_ASSUME_DIFFERENT_OWNER", Path::new("1")),
                ("GIT_CONFIG_GLOBAL", Path::new("/dev/null")),
                ("GIT_CONFIG_NOSYSTEM", Path::new("1")),
            ],
        ) {
            return;
        }
        let case = bound("dubious", "quick.verify", FALLBACK, Store::None);
        fs::create_dir_all(case.root.join(".git/objects")).expect("objects");
        fs::create_dir_all(case.root.join(".git/refs")).expect("refs");
        fs::write(case.root.join(".git/HEAD"), "ref: refs/heads/main\n").expect("head");
        let (code, err, _) = gate(&case.root, "{}");
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("dubious ownership"), "{err}");
    }

    /// A project's fsmonitor can be a file of the change.
    #[test]
    fn review_providers_9_the_gate_runs_no_program_of_the_change() {
        let case = bound("monitor", "feature.verify", FALLBACK, Store::None);
        let marker = case.root.join("ran");
        let tool = case.root.join("monitor");
        fs::write(&tool, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).expect("tool");
        fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("mode");
        init(&case.root);
        git(&case.root, &["add", "monitor"]);
        git(&case.root, &["config", "core.fsmonitor", "./monitor"]);
        let _ = gate(&case.root, "{}");
        assert!(!marker.exists(), "the fsmonitor of the change ran");
        git(&case.root, &["status"]);
        assert!(marker.exists(), "the fixture's fsmonitor never fires");
    }

    fn git(root: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_CEILING_DIRECTORIES", root.parent().expect("parent"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .expect("git");
        assert!(status.success(), "git {args:?}");
    }
}

/// Every command a refusal prints exists, and a gated edge says who approves and how.
#[test]
fn refusals_print_the_real_command_and_how_a_human_approves() {
    let root = root("gate-commands");
    for (current, target, approval) in [
        ("strategy.brainstorm", "strategy.spec", "approve direction"),
        ("feature.plan", "feature.impl", "approve plan"),
        ("feature.verify", "feature.compound", "approve ship"),
    ] {
        write_cursor(&root, &cursor_for(current));
        let (_, _, stderr) = run(&root, &["state", "set", target]);
        assert!(stderr.contains(approval), "{target}: {stderr}");
        assert!(
            stderr.contains(&format!("vibe flow state set {target} [feature] --confirm")),
            "{target}: {stderr}"
        );
        assert!(!stderr.contains("vibe state set"), "{stderr}");
    }
    write_cursor(&root, &cursor_for("idle"));
    let (_, _, stderr) = run(&root, &["state", "set"]);
    assert!(stderr.contains("Usage: vibe flow state set"), "{stderr}");
}

/// The Stop gate over a real Git tree: what counts as evidence for the work now on disk.
mod receipt_scope {
    use super::support::git;
    use super::{Path, fs, support};
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};
    use vibe_flow::paths::FlowPaths;

    const RUN: &str = "rev-0123456789ab-1";
    const CANDIDATE: &str = "git-object:0123456789abcdef0123456789abcdef01234567";

    /// A repository in `quick.verify` with one uncommitted source file.
    fn repo(name: &str) -> (vibe_core::testscratch::Scratch, FlowPaths) {
        let root = vibe_core::testscratch::scratch("vibe-flow", name);
        let source = support::manifest().join("../..");
        fs::create_dir_all(root.join(".agents/flow/content")).expect("data");
        for (from, to) in [
            ("flow/state-machine.json", ".agents/flow/state-machine.json"),
            (
                "flow/content/policy.json",
                ".agents/flow/content/policy.json",
            ),
        ] {
            fs::copy(source.join(from), root.join(to)).expect("copy");
        }
        fs::write(root.join(".gitignore"), ".vibe/\n*.log\n").expect("ignore");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "base"]);
        fs::write(root.join("work.rs"), "fn work() {}\n").expect("work");
        fs::create_dir_all(root.join(".vibe/run/flow/evidence")).expect("evidence");
        fs::write(
            root.join(".vibe/run/flow/state.json"),
            r#"{"flow":"quick","phase":"verify","feature":null}"#,
        )
        .expect("cursor");
        let paths = support::paths_for(&root);
        (root, paths)
    }

    /// What a passed `review --record` leaves for the tree as it is now.
    fn reviewed(root: &Path) {
        let run = root.join(".vibe/run/flow/reviews").join(RUN);
        fs::create_dir_all(&run).expect("run");
        fs::write(
            run.join("verdict.json"),
            format!("{{\"verdict\":\"passed\",\"candidate\":\"{CANDIDATE}\"}}\n"),
        )
        .expect("verdict");
        vibe_flow::candidate::record_tree(&run, &[root.to_path_buf()]).expect("tree");
        receipt(
            root,
            &format!("---\nverdict: passed\nrun: {RUN}\ncandidate: {CANDIDATE}\n---\n"),
        );
    }

    fn receipt(root: &Path, body: &str) {
        fs::write(root.join(".vibe/run/flow/evidence/quick.md"), body).expect("receipt");
    }

    fn stop(paths: &FlowPaths) -> (u8, String) {
        let out = vibe_flow::hook::stop(paths, b"{}");
        (out.code, out.stderr)
    }

    fn ledger(root: &Path, from: &str, to: &str, ts: &str) {
        let line = format!(
            "{{\"ts\":\"{ts}\",\"kind\":\"transition\",\"from\":\"{from}\",\"to\":\"{to}\",\"feature\":null}}\n"
        );
        fs::write(root.join(".vibe/run/flow/ledger.jsonl"), line).expect("ledger");
    }

    fn age(path: &Path, seconds: u64) {
        let file = fs::OpenOptions::new().write(true).open(path).expect("open");
        let time = SystemTime::now() - Duration::from_secs(seconds);
        file.set_times(fs::FileTimes::new().set_modified(time))
            .expect("mtime");
    }

    #[test]
    fn a_passed_review_of_the_tree_on_disk_opens_the_gate() {
        let (root, paths) = repo("scope-live");
        ledger(&root, "idle", "quick.triage", "2000-01-01T00:00:00Z");
        reviewed(&root);
        assert_eq!(stop(&paths), (0, String::new()));
        // Committing exactly what was reviewed changes nothing.
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "work"]);
        assert_eq!(stop(&paths), (0, String::new()));
    }

    #[test]
    fn a_change_committed_after_the_review_blocks() {
        let (root, paths) = repo("scope-committed");
        reviewed(&root);
        fs::write(root.join("work.rs"), "fn other() {}\n").expect("edit");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "sneak"]);
        let (code, err) = stop(&paths);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("changed since the review"), "{err}");
    }

    #[test]
    fn a_receipt_from_an_earlier_cycle_blocks() {
        let (root, paths) = repo("scope-old");
        reviewed(&root);
        age(&root.join("work.rs"), 7200);
        age(&root.join(".vibe/run/flow/evidence/quick.md"), 3600);
        ledger(
            &root,
            "idle",
            "quick.triage",
            &vibe_flow::cursor::now_utc_seconds(),
        );
        let (code, err) = stop(&paths);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("earlier cycle"), "{err}");
    }

    /// The quick repository, moved to `feature.verify` with a receipt for `demo`.
    fn shipping(name: &str) -> (vibe_core::testscratch::Scratch, PathBuf) {
        let (root, _) = repo(name);
        fs::write(
            root.join(".vibe/run/flow/state.json"),
            r#"{"flow":"feature","phase":"verify","feature":"demo"}"#,
        )
        .expect("cursor");
        let receipt = root.join(".vibe/run/flow/evidence/feature-demo.md");
        (root, receipt)
    }

    /// A review run with `verdict` of the tree as it is now, and its receipt.
    fn verdict(root: &Path, receipt: &Path, verdict: &str) {
        let run = root.join(".vibe/run/flow/reviews").join(RUN);
        fs::create_dir_all(&run).expect("run");
        fs::write(
            run.join("verdict.json"),
            format!("{{\"verdict\":\"{verdict}\",\"candidate\":\"{CANDIDATE}\"}}\n"),
        )
        .expect("verdict");
        vibe_flow::candidate::record_tree(&run, &[root.to_path_buf()]).expect("tree");
        fs::write(
            receipt,
            format!("---\nverdict: {verdict}\nrun: {RUN}\ncandidate: {CANDIDATE}\n---\n"),
        )
        .expect("receipt");
    }

    fn ship(root: &Path) -> (u8, String) {
        let args = ["state", "set", "feature.compound", "--confirm"];
        let (code, _, err) = support::run(root, &args);
        (code, err)
    }

    #[test]
    fn shipping_needs_a_passed_review() {
        let (root, receipt) = shipping("ship-review");
        let cursor = root.join(".vibe/run/flow/state.json");
        let before = fs::read(&cursor).expect("cursor");
        let refused = |what: &str, says: &str| {
            let (code, err) = ship(&root);
            assert_eq!(code, 1, "{what}: {err}");
            assert!(err.contains(says), "{what}: {err}");
            assert_eq!(fs::read(&cursor).expect("cursor"), before, "{what}");
            assert!(
                !root.join(".vibe/run/flow/ledger.jsonl").exists() || what == "old",
                "{what}"
            );
        };
        refused("missing", "needs an evidence receipt");
        verdict(&root, &receipt, "gaps_found");
        refused(
            "gaps_found",
            "the review verdict is gaps_found, not passed.",
        );
        verdict(&root, &receipt, "passed");
        fs::write(root.join("work.rs"), "fn other() {}\n").expect("edit");
        age(&root.join("work.rs"), 60);
        refused("stale", "changed since the review");
        fs::write(&receipt, "cargo test: ok\n").expect("receipt");
        refused("unbound", "not bound to a review run");
        verdict(&root, &receipt, "passed");
        age(&root.join("work.rs"), 7200);
        age(&receipt, 3600);
        ledger(
            &root,
            "idle",
            "quick.triage",
            &vibe_flow::cursor::now_utc_seconds(),
        );
        refused("old", "earlier cycle");
        verdict(&root, &receipt, "passed");
        assert_eq!(ship(&root), (0, String::new()));
    }

    #[test]
    fn human_needed_ships_when_the_human_confirms() {
        let (root, receipt) = shipping("ship-human");
        verdict(&root, &receipt, "human_needed");
        assert_eq!(ship(&root), (0, String::new()));

        // Only the verdict is the human's to answer.
        let (root, receipt) = shipping("ship-human-stale");
        verdict(&root, &receipt, "human_needed");
        fs::write(root.join("work.rs"), "fn other() {}\n").expect("edit");
        age(&root.join("work.rs"), 60);
        let (code, err) = ship(&root);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("changed since the review"), "{err}");
    }

    #[test]
    fn a_human_needed_verdict_lets_the_turn_end_so_the_user_can_be_asked() {
        let (root, receipt) = shipping("stop-human");
        let paths = support::paths_for(&root);
        verdict(&root, &receipt, "human_needed");
        let (code, err) = stop(&paths);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            err,
            "vibe-gate: the review verdict is human_needed — ask the user; the ship gate still needs their yes. (warn-only)\n"
        );
        // Ending the turn is not shipping.
        let (code, _, err) = support::run(&root, &["state", "set", "feature.compound"]);
        assert_eq!(code, 1);
        assert!(err.contains("is a human gate"), "{err}");

        verdict(&root, &receipt, "gaps_found");
        assert_eq!(stop(&paths).0, 2);

        verdict(&root, &receipt, "human_needed");
        let edited = fs::read_to_string(&receipt)
            .expect("receipt")
            .replace("verdict: human_needed", "verdict: passed");
        fs::write(&receipt, edited).expect("receipt");
        let (code, err) = stop(&paths);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("does not match its review run"), "{err}");

        verdict(&root, &receipt, "human_needed");
        fs::write(root.join("work.rs"), "fn other() {}\n").expect("edit");
        age(&root.join("work.rs"), 60);
        let (code, err) = stop(&paths);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("changed since the review"), "{err}");
    }

    #[test]
    fn a_human_needed_quick_review_lets_the_turn_end_but_not_the_wrap_up() {
        let (root, paths) = repo("stop-human-quick");
        let receipt = root.join(".vibe/run/flow/evidence/quick.md");
        verdict(&root, &receipt, "human_needed");
        let (code, err) = stop(&paths);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            err,
            "vibe-gate: the review verdict is human_needed — ask the user; `vibe flow compound` still refuses it. (warn-only)\n"
        );
        let (code, _, err) = support::run(&root, &["compound", "--no-lesson", "none"]);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("human_needed, not passed"), "{err}");
    }

    #[test]
    fn shipping_needs_a_feature_name() {
        let (root, receipt) = shipping("ship-unnamed");
        fs::write(
            root.join(".vibe/run/flow/state.json"),
            r#"{"flow":"feature","phase":"verify","feature":null}"#,
        )
        .expect("cursor");
        assert_eq!(
            ship(&root),
            (
                1,
                "vibe state: ERROR: shipping needs a feature name, so that its review can be found. Pass it: vibe flow state set feature.compound <feature> --confirm\n"
                    .to_string()
            )
        );
        verdict(&root, &receipt, "passed");
        let args = ["state", "set", "feature.compound", "demo", "--confirm"];
        let (code, _, err) = support::run(&root, &args);
        assert_eq!(code, 0, "{err}");
    }

    #[test]
    fn the_shipped_feature_is_the_verified_one() {
        let (root, receipt) = shipping("ship-other");
        verdict(&root, &receipt, "passed");
        // Another feature's passed receipt does not help.
        fs::copy(&receipt, receipt.with_file_name("feature-other.md")).expect("copy");
        let args = ["state", "set", "feature.compound", "other", "--confirm"];
        let (code, _, err) = support::run(&root, &args);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("'demo' was verified, not 'other'"), "{err}");
        let args = ["state", "set", "feature.compound", "demo", "--confirm"];
        let (code, _, err) = support::run(&root, &args);
        assert_eq!(code, 0, "{err}");
    }

    #[test]
    fn confirm_is_asked_first() {
        let (root, _) = shipping("ship-confirm");
        let (code, _, err) = support::run(&root, &["state", "set", "feature.compound"]);
        assert_eq!(code, 1);
        assert!(err.contains("is a human gate"), "{err}");
        assert!(!err.contains("evidence receipt"), "{err}");
    }

    #[test]
    fn a_receipt_without_a_run_blocks_unless_it_declares_the_fallback() {
        let (root, paths) = repo("scope-unbound");
        for body in [
            "cargo test: ok\n",
            "---\nverdict: passed\n---\n",
            "---\nverdict: gaps_found\nindependent: false\n---\n",
        ] {
            receipt(&root, body);
            let (code, err) = stop(&paths);
            assert_eq!(code, 2, "{body:?}: {err}");
            assert!(err.contains("not bound to a review run"), "{body:?}: {err}");
        }
        receipt(
            &root,
            "---\nverdict: passed\nindependent: false\n---\ncommands + output\n",
        );
        assert_eq!(stop(&paths), (0, String::new()));
    }
}

/// Where no review can ever snapshot the tree, the gate must not ask for one.
mod unreviewable {
    use super::support::git;
    use super::{fs, support};
    use std::path::Path;

    fn project(root: &Path) {
        let source = support::manifest().join("../..");
        fs::create_dir_all(root.join(".agents/flow/content")).expect("data");
        for (from, to) in [
            ("flow/state-machine.json", ".agents/flow/state-machine.json"),
            (
                "flow/content/policy.json",
                ".agents/flow/content/policy.json",
            ),
        ] {
            fs::copy(source.join(from), root.join(to)).expect("copy");
        }
        fs::create_dir_all(root.join(".vibe/run/flow/evidence")).expect("evidence");
        fs::write(
            root.join(".vibe/run/flow/state.json"),
            r#"{"flow":"quick","phase":"verify","feature":null}"#,
        )
        .expect("cursor");
        fs::write(
            root.join(".vibe/run/flow/evidence/quick.md"),
            "cargo test: ok\n",
        )
        .expect("receipt");
    }

    fn assert_passes_with_a_warning(root: &Path) {
        let out = vibe_flow::hook::stop(&support::paths_for(root), b"{}");
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(
            out.stderr.contains("no review can run here"),
            "{}",
            out.stderr
        );
    }

    #[test]
    fn a_project_below_the_git_top_keeps_the_receipt_rules() {
        let top = vibe_core::testscratch::scratch("vibe-flow", "gate-subfolder");
        git(&top, &["init", "-q", "-b", "main"]);
        let root = top.join("service");
        project(&root);
        git(&top, &["add", "-A", "--", "service/.agents"]);
        git(&top, &["commit", "-q", "-m", "base"]);
        assert_passes_with_a_warning(&root);
    }

    #[test]
    fn a_repository_with_a_submodule_keeps_the_receipt_rules() {
        let home = vibe_core::testscratch::scratch("vibe-flow", "gate-submodule");
        let (lib, root) = (home.join("lib"), home.join("app"));
        for dir in [&lib, &root] {
            fs::create_dir_all(dir).expect("dir");
            git(dir, &["init", "-q", "-b", "main"]);
        }
        fs::write(lib.join("a"), "a\n").expect("file");
        git(&lib, &["add", "-A"]);
        git(&lib, &["commit", "-q", "-m", "lib"]);
        project(&root);
        git(
            &root,
            &["submodule", "add", "-q", lib.to_str().expect("path"), "lib"],
        );
        git(&root, &["add", "-A", "--", ".agents"]);
        git(&root, &["commit", "-q", "-m", "base"]);
        assert_passes_with_a_warning(&root);
    }
}
