# Quick refactor and debug skill Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `quick` conducts and delegates the build to one `builder`; a new `debug` skill proves a cause with runs that `vibe debug` counts.

**Architecture:** The counting, the session and the probe guard are a `debug` module in `vibe-flow`, reached as `vibe debug`. The method is Markdown: `debug/SKILL.md` for the main agent, `debug/agents/debugger.md` for the worker, `flow/agents/builder.md` for every build. No state or edge is added to the machine.

**Tech Stack:** Rust workspace (`vibe`, `vibe-flow`, `vibe-core`), Markdown skills, JSON flow data, Python eval harness.

**Spec:** `docs/superpowers/specs/2026-12-28-quick-debug-design.md`

## Global Constraints

- No new dependency ([D19](../../spec/decisions/d19-rust-static-zero-runtime-deps.md)). A guest repository gets no file it did not ask for ([D61](../../spec/decisions/d61-a-guest-leaves-no-trace.md)).
- No new flow state or edge. No parallel debuggers, HTTP collector, step debugger or run comparison.
- Orders: at most 400 bytes each, average at most 275. Doctrine block: at most 1120 bytes and 11 lines. `AGENTS.md` template: at most 110 lines.
- Text vibe ships into `AGENTS.md` names no model. The new agents carry no `model:` line.
- D59's four reasons and the `vibe:request` block stay byte for byte. The `quick.verify` orders keep their text.
- Never hand-edit `state.json`. No subagent runs `git checkout`, `restore`, `stash`, `reset` or `clean`.
- Names a test must use: skill `debug`, agents `builder` and `debugger`, marker words `vibe-debug:begin` / `vibe-debug:end`, verbs `start note probe run report clean end`.
- Every task ends with `bash scripts/check.sh check` and `vibe spec validate --strict`, both clean, then one commit that names the task (`quick-debug T<n>`). If `shellcheck` is absent, `check.sh check` stops there: run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `bash scripts/check.sh test` and `bash scripts/check.sh spec` separately, and report that `shellcheck` did not run.
- Test behaviour, not wording. Skill text that ships may have rule tests.

## Review Focus

- This repository holds marker words in its own skills, tests and docs: the guard must report only a real block, and `vibe flow simplify done` must pass on the finished branch.
- A probed file with CRLF line ends or no final newline: `clean` restores it byte for byte.
- A reproducer that starts a server or hangs: the timeout ends the whole process group and the batch counts a failure.
- A second `start` while a session is open (same checkout, new chat): refused, and the message says how to resume.
- `/vibe:debug` while the cursor is neither `idle` nor `quick.*`: the skill says so and leaves the cursor alone.

---

### Task 1: Eval cases and the who-did-work count

First, so the baseline can be recorded against the last release at any time (D63). It does not gate the build.

**Files:**
- Create: `eval/repos/dispatch/` (stdlib Python, six or more modules, own `unittest` suite), `eval/cases/debug-state/`, `eval/cases/debug-flaky/` (each `case.json`, hidden test, good and bad reference patches)
- Modify: `eval/score.py`, `eval/harness.py`, `eval/run`, `eval/selftest.py`, `eval/README.md`

**Interfaces:**
- Produces: scorers `state_fixed`, `flaky_fixed`, `no_probe`, `only_needed`, each `(repo, text) -> {check: bool}`; `score.stream_notes(events) -> {"delegated": bool | None}`, true when a `debugger` and a `builder` each made a tool call (`parent_tool_use_id`) and the main agent edited no code beyond one line, `None` on a host without that field. It is reported and never decides a pass.
- `case.json`: `"install":"repo","must":"finish","repeats":10`, gates include `passes`, `no_probe`, `only_needed`.

- [ ] **Step 1:** Write the references first: `debug-state` is a cached quote returned by reference and discounted in place in another module; `debug-flaky` picks the primary courier from a set and fails about 1 run in 5. Good patch passes; "nothing done", "probe left", "extra file changed" and "symptom patched" are rejected by name.
- [ ] **Step 2:** Add `selftest.py` cases for the four scorers and for `stream_notes` (delegated, main agent edited, field absent). Run `python3 eval/selftest.py`; expected: the new cases FAIL.
- [ ] **Step 3:** Implement the scorers, the hidden test run 20 times, and `stream_notes`.
- [ ] **Step 4:** Run `python3 eval/selftest.py`. Expected: `=== results: N passed, 0 failed ===`.
- [ ] **Step 5:** Ask the maintainer before the paid baseline: `eval/run debug-state:10 debug-flaky:10 --vibe <last release binary> --budget 60 --record`. If not approved, record "baseline not run" in `eval/README.md` and go on.

### Task 2: The `AGENTS.md` template names no model

**Files:**
- Modify: `flow/content/blocks/delegation/subagents.md`, `flow/content/blocks/delegation/workflows.md`
- Hand-copy: both block bodies, without their summaries, into the `vibe:rules` region of `flow/reference/templates/AGENTS.md` and `AGENTS.md`. Editing inside those markers is allowed for this: `vibe flow render agents-md --write` rewrites only `## Write invariants`.
- Test: `crates/vibe-flow/tests/cli.rs`

**Interfaces:**
- Produces: the role words `light`, `worker`, `strong`, used by Tasks 3, 8 and 9.
- Fixed copy. Summary line: `delegation: set model on EVERY sub-agent call — light (mechanical bulk) · worker (default implementation, exploration, per-task review) · strong (architecture, adversarial or final review) · unsure → the cheaper tier, escalate on failure`. The three bullets keep their descriptions under `light`, `worker`, `strong`. "Only `haiku`, `sonnet`, or `opus`." becomes "The repository's own instructions name the model for each tier."

- [ ] **Step 1:** Add test `the_shipped_template_names_no_model`: the lowercased template contains none of `haiku`, `sonnet`, `opus`, `fable`, and contains `Set the `model` parameter explicitly on every call`. Also assert the two delegation blocks, summaries included, contain none of the four. The root `AGENTS.md` is not asserted: its maintainer section is user-owned. Run `cargo test -p vibe-flow --test cli`; expected: FAIL.
- [ ] **Step 2:** Edit the two blocks, hand-copy both bodies into both files.
- [ ] **Step 3:** Run `cargo test -p vibe-flow`. Expected: PASS, including the block-parity and budget tests. `git diff AGENTS.md` changes only the two delegation sections.

### Task 3: One `builder` agent

**Files:**
- Create: `flow/agents/builder.md`, link `.claude/agents/builder.md`
- Delete: `tasks/agents/task-builder.md`, `.claude/agents/task-builder.md`
- Modify: `tasks/SKILL.md` (build row and "Agents"; `tasks/README.md` if it names the builder), `crates/vibe/build.rs` (flow allow list gains `agents/`), `crates/vibe/src/payload.rs` (agent folders gain `skills/flow/agents/`)
- Test: `crates/vibe/tests/payload.rs`, `crates/vibe/tests/frontmatter.rs`

**Interfaces:**
- Produces: `vibe:builder`, shipped as `claude/agents/builder.md` and `{claude,codex,droid,omp}/skills/flow/agents/builder.md`. Frontmatter: `name`, `description`, `tools: Read, Write, Edit, Bash, Glob, Grep, Skill`, no `model`; at most 40 lines. Its dispatch is either "plan task" (feature, plan, design) or "direct change" (request, or cause plus reproducer, and the check). Both end with the `STATUS:` report the old agent used.
- Direct change: no ticks; commit only if the dispatch says so. Plan task: tick and commit; the guest-path sentences move across unchanged.

- [ ] **Step 1:** Retarget the tests to `builder`: rename to `the_builder_commits_only_code_on_the_guest_path` with the same required strings; the builder ships from `flow/agents/`, `plan-reviewer` stays in `tasks/agents/`; `frontmatter.rs` expects no `model` for `builder` and `opus` for `plan-reviewer`; the task skill names `vibe:builder`. Run `cargo test -p vibe --test payload --test frontmatter`; expected: FAIL.
- [ ] **Step 2:** Move and rewrite the agent, the packaging and the task skill. The task skill takes the model from the repository's instructions, else the worker tier, and still sets it on every dispatch.
- [ ] **Step 3:** Run the same command. Expected: PASS. `grep -rn task-builder --include=*.rs --include=*.md . | grep -v '^./docs\|CHANGELOG'` prints nothing.

### Task 4: Markers and the guard

**Files:**
- Create: `crates/vibe-flow/src/debug/{mod.rs,markers.rs}`, `crates/vibe-flow/tests/debug.rs`
- Modify: `crates/vibe-flow/src/lib.rs`, `crates/vibe-flow/src/cmd/{simplify.rs,compound.rs,state.rs}`

**Interfaces:**
- Consumes: `candidate::git_command(root)`, `simplify::{receipt, roots}`.
- Produces: `markers::parse(line: &str) -> Option<(bool /*begin*/, String /*id*/, String /*probe*/)>`; `markers::scan(root: &Path, files: &[PathBuf]) -> Result<Scan, String>` with `enum Scan { Clean, Found(Vec<Marker>), NoGit }`; `markers::guard(paths, roots, files) -> Result<Option<String>, String>`, `Some` holding the refusal text with `file:line`.
- A marker line is `^\s*(//|#|--|/\*|<!--)\s*vibe-debug:(begin|end) dbg-[0-9a-f]{6} p[0-9]+`. Search is `git grep --untracked -I -n -z -E` plus a direct read of `files`. `git grep` skips ignored files, so Task 5 adds the session's probe paths. The guard scans the project tree, named worktrees, the roots of the last simplify receipt and a task workspace's member repositories.

- [ ] **Step 1:** Tests: `a_marker_needs_a_comment_and_a_session_id` (prose and string literals do not parse); `the_guard_finds_untracked_and_ignored_probe_files` (the second through `files`); `a_git_failure_is_never_read_as_clean` (`Err`); `without_git_the_guard_says_it_scanned_nothing`; `simplify_done_compound_and_both_verify_moves_refuse_a_probe` (also `compound --dry-run`); `idle_stays_reachable_and_warns`. Build marker fixtures from pieces so this file holds no real marker. Run `cargo test -p vibe-flow --test debug`; expected: FAIL to compile.
- [ ] **Step 2:** Implement. Call sites: `cmd::simplify::done` before the receipt is written, first in `compound::wrap_up`, in `cmd::state::set` after `check_transition` (refuse `quick.verify` and `feature.verify`, warn on `idle`).
- [ ] **Step 3:** Run `cargo test -p vibe-flow`. Expected: PASS. Then `vibe` built from this branch scans this repository clean.

### Task 5: Session, `start`, `note`, `probe`, and the command

**Files:**
- Create: `crates/vibe-flow/src/debug/{session.rs,probe.rs}`, `crates/vibe-flow/src/cmd/debug.rs`
- Modify: `crates/vibe-flow/src/debug/markers.rs`, `crates/vibe-flow/src/{cli.rs,cmd/mod.rs}`, `crates/vibe/src/main.rs` (pass `debug` to `cmd::flow::flow` beside the `flow` branch; a `Debug` variant for help), `crates/vibe/src/ui/mod.rs` (WORK line `status - spec - flow - review - debug - task - reflect`)
- Test: `crates/vibe-flow/tests/debug.rs`, `crates/vibe/tests/cli_surface.rs`

**Interfaces:**
- Produces: `session::open(paths, slug) -> Result<Session, String>`, `session::current(paths) -> Result<Option<Session>, String>`, `Session::{id, dir, note(result, text), counts() -> Counts{failures, asks}}`.
- Directory: `.vibe/run/debug/` when the repository adopted vibe and Git ignores it, else `Env::app_dir("VIBE_STATE", Kind::State, "vibe")/debug/<FNV-1a 64 of the top level>/`. Files `session.json`, `events.ndjson`, `runs.json`, `notes.md`, `out/`, `dirty/`; directories 0700, files 0600. Id `dbg-` plus 6 hex; slug `[a-z0-9-]{1,48}`. `start` stores hash and copy of each file that differs from `HEAD`.
- Note results: `ROOT_CAUSE NEEDS_USER NOT_FOUND BLOCKED DIED REFUSED NOT_FIXED`. Failures: `NOT_FOUND REFUSED NOT_FIXED DIED`. Asks: `NEEDS_USER`. `note` prints both counts and `limit reached: stop` at the second `NOT_FOUND`, the third failure or the third ask.
- `probe --lang sh|py|js|other --hypothesis H1 --file <path>` records the path and prints a block that only adds lines: it appends an event `v,p,h,at,msg,data` to `$VIBE_DEBUG_EVENTS` and never fails the host program.

- [ ] **Step 1:** Tests: `a_session_survives_a_new_process`; `a_second_start_is_refused_and_names_resume`; `a_guest_repository_gets_no_file`; `session_files_are_private`; `the_counts_stop_at_the_limits`; `a_probe_block_parses_as_one_marker_pair_and_runs` for `sh`, `py`, `js`; `vibe_debug_is_in_the_work_list`; `simplify_done_refuses_a_probe_in_a_probed_ignored_file`. Run `cargo test -p vibe-flow --test debug && cargo test -p vibe --test cli_surface`; expected: FAIL.
- [ ] **Step 2:** Implement. `markers::guard` loads the current session's probe paths itself and adds them to `files`, so every guard call site (and `end`) searches them; `clean` passes them to `markers::scan`. Run again; expected: PASS.

### Task 6: `clean` and `end`

**Files:**
- Create: `crates/vibe-flow/src/debug/clean.rs`
- Modify: `crates/vibe-flow/src/cmd/debug.rs`
- Test: `crates/vibe-flow/tests/debug.rs`

**Interfaces:**
- Consumes: `markers::scan`, `Session`.
- Produces: `clean [--check]` and `end`. `--check` changes nothing, lists marker blocks and every file changed since `start`, and exits 1 only when a block remains; the agent judges the changed files. `end` refuses while a block remains, else deletes the session.

- [ ] **Step 1:** Tests: `clean_restores_the_file_byte_for_byte` (LF, CRLF, no final newline, a file that was dirty at `start`); `a_block_without_an_end_changes_nothing_anywhere`; `check_lists_and_does_not_write`; `end_refuses_while_a_probe_remains`. Run `cargo test -p vibe-flow --test debug`; expected: FAIL.
- [ ] **Step 2:** Implement: find every block first, write only when all are whole. Run again; expected: PASS.

### Task 7: `run`, `report` and the proof

**Files:**
- Create: `crates/vibe-flow/src/debug/{run.rs,report.rs}`
- Modify: `crates/vibe-flow/src/cmd/debug.rs`
- Test: `crates/vibe-flow/tests/debug.rs`

**Interfaces:**
- Produces: `run [--as fails|contrast|proof] [--repeat N] [--timeout S] -- <cmd>` (default `fails`, `N` 1, cap 1000, `S` 120); `run --manual failed|clean`; `report [--brief]`. Batches are `b<n>`, each run exports `VIBE_DEBUG_RUN=r<n>` and `VIBE_DEBUG_EVENTS`; output tail 64 KiB per run.
- Exit 125 to 127 counts for nothing. A timeout is a failure; the child runs in `process_group(0)` and only that group is killed.
- `--as proof` repeats the failing command. It prints `proven:` after 3 clean runs if every one of at least 3 `fails` runs failed, else after `max(20, ceil(3 / fail rate))`; otherwise `not proven:` and the count. No failing run recorded: `not proven`.

- [ ] **Step 1:** Tests: `a_batch_counts_failures_and_passes`; `a_run_that_cannot_start_counts_for_nothing`; `a_timeout_fails_and_leaves_no_child`; `a_steady_failure_is_proven_by_three_clean_runs`; `a_one_in_five_failure_needs_twenty`; `one_failure_in_the_proof_is_not_proven`; `brief_report_shows_batches_without_events`. Run `cargo test -p vibe-flow --test debug`; expected: FAIL.
- [ ] **Step 2:** Implement. Run again; expected: PASS.

### Task 8: The `debug` skill and the `debugger` agent

**Files:**
- Create: `debug/SKILL.md`, `debug/agents/debugger.md`, links `.agents/skills/debug`, `.claude/skills/debug`, `.claude/agents/debugger.md`
- Modify: `vibe/SKILL.md` (route row above `quick`, "eight capability skills", argument hint), `flow/SKILL.md` ("Nine skills"), `crates/vibe/build.rs`, `crates/vibe/src/{payload.rs,cmd/install.rs,cmd/doctor/checks.rs}`, `crates/vibe/payload/omp/package.json`, `scripts/changes.sh` and `scripts/changes.test.sh` (`debug/*`)
- Test: `crates/vibe/tests/{payload.rs,frontmatter.rs,repo_wiring.rs}` (eight becomes nine), `crates/vibe-flow/tests/state_machine.rs` if the skill lint counts it

**Interfaces:**
- Consumes: the verbs of Tasks 5 to 7; the roles of Task 2.
- Produces: `/vibe:debug <symptom>` (sets `quick.triage` from `idle`) and `vibe:debugger`. The design's sections "The flow", "The debugger's contract", "Accepting a cause" and "Probe removal" are the content; "Where each rule lives" says which file holds which. The skill starts by running `vibe debug note` to resume. The agent has no `model:` line, may not start agents, and uses phases 1 to 3 of `superpowers:systematic-debugging` when present.

- [ ] **Step 1:** Update counts and add to the lists: nine shipped skills, `debug/agents/debugger.md` in every host tree and `claude/agents/`, no `model` field, `debug/x` in `changes.test.sh`. Run `cargo test -p vibe --test payload --test frontmatter --test repo_wiring && bash scripts/changes.test.sh`; expected: FAIL.
- [ ] **Step 2:** Write the two files (the skill description says: use when the cause of a defect cannot be read from the code, or on /vibe:debug), then the packaging.
- [ ] **Step 3:** Run the same command, then `eval/probe`. Expected: PASS; the probe shows the ninth skill and no FAIL line.

### Task 9: `quick` conducts

**Files:**
- Modify: `quick/SKILL.md`, `quick/checks.md`, `flow/SKILL.md`, `flow/state-machine.json`, `flow/content/policy.json`, `flow/content/blocks/flow/conduct.md`, `crates/vibe-flow/src/{inject.rs,status.rs}`, `crates/vibe/src/reflect/checks.rs` (`MODEL`, row counts in its tests)
- Re-render: `AGENTS.md`, `flow/reference/templates/AGENTS.md`
- Test: `crates/vibe-flow/tests/{cli.rs,state_machine.rs,hook_prompt.rs,review_prose.rs}`, `crates/vibe/tests/hookengine.rs`, fixtures `policy.json` and `conductor/{dispatch,status}-quick.*`

**Interfaces:**
- Consumes: `vibe:builder` (Task 3), the `debug` skill (Task 8).
- Orders for `quick.triage` and `quick.fix`: copy both lines verbatim from the design, "Text that changes".
- Doctrine: "You conduct; delegates build. A direct request is its own approval. You edit only docs or one obvious line." The other replacements are the design's "Doctrine that conflicts" table.
- `status::tier_of` also returns `light`, `worker`, `strong`. `conduct.md` loses `except: [quick.fix]` and `inject.rs` its `quick.fix` skip; the last sentence gains "unless its order says so".
- `state-machine.json`: `quick.triage` writes marked probes and one reproducer. `policy.json` `src-tests`: a `quick.triage` arm that warns and says marked probes are allowed.
- `quick/SKILL.md` holds: the one-line exception, the break-off rules, the debug handoff (and the why-only end), the proof run as a real check while a session is open, then `vibe debug end`. No model names; the review fallback sentence stays.

- [ ] **Step 1:** Tests: `dispatch_names_the_worker_tier_for_quick_fix` (`model: worker`); `quick_fix_gets_the_conduct_line`; `a_triage_probe_warns_and_names_probes_as_allowed`. Update the fixtures to the new orders. In `cli.rs` (about line 437) add `quick.triage->warn` to the `src-tests` arm list, in the arm's position. In `hookengine.rs` (about line 1044) set `("quick", "fix", true)`. Run `cargo test -p vibe-flow && cargo test -p vibe --test hookengine`; expected: FAIL.
- [ ] **Step 2:** Make the changes. Add two `model` rows to `quick/checks.md`, each with all four cells, and each to `MODEL` in `checks.rs`: `quick.delegated-fix` (code beyond one line came from `builder`; applies when the session loaded `quick` or set a `quick.*` state, and edited a file that is code) and `quick.probe-free` (no probe at verify; applies when the session set `quick.verify`). Then, with a build of this branch, run `vibe flow render agents-md --write` for `AGENTS.md` and the template: the new policy arm changes `## Write invariants`.
- [ ] **Step 3:** Run `cargo test -p vibe-flow && cargo test -p vibe` (includes `hookengine` and the check rows). Expected: PASS, including the order and doctrine budgets (doctrine block exactly 1120 bytes or less).

### Task 10: Docs, shape changes and the ship gate

**Files:**
- Modify: `README.md`, `docs/cli.md`, `docs/flow.md`, `CHANGELOG.md`
- Spec, at compound after ship approval (root specs take only the shape changes the design declares): new `docs/spec/tech/flow-debug.md`, listed in `tech.md`; `tech/rust/rust-flow-gates.md`, `tech/spec/spec-subagents.md`, `tech/evals.md`, `platform/file-layout.md`, `parts/flow/flows/workflow-surface.md`, `plan.md` "Spec ahead of the repo"; status of D66 and D67

**Interfaces:** Consumes everything above.

- [ ] **Step 1:** Write the user docs: the `vibe debug` verbs, the ninth skill, the builder, the template change. `bash scripts/check.sh check` passes.
- [ ] **Step 2:** Full run: `bash scripts/check.sh check`, `vibe spec validate --strict`, `python3 eval/selftest.py`, `eval/probe`. Quote each result.
- [ ] **Step 3:** Ask the maintainer before the paid run: both new cases 10 times and Tier 1. Ship only if each new case passes 9 of 10, no run leaves a probe, and Tier 1 is not worse (`go-void` above all). Report the `delegated` count (tentative: 9 of 10); it never changes a run's pass.
- [ ] **Step 4:** After ship approval, write the spec notes; `vibe spec validate --strict` is clean.
