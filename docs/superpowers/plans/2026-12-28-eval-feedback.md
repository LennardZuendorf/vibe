# Eval and Feedback Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One set of checks per workflow, read by `vibe reflect` after real work and by `eval/run` in evals that run on demand or at a release.

**Architecture:** `checks.md` files ship in the `vibe` binary. `vibe reflect` reads Claude Code transcripts, answers code checks, saves a report and leaves model questions to the session's agent. The compound loop runs it after the move to `idle`; `eval/run` runs the same command on each eval transcript.

**Tech Stack:** Rust (existing crates, `serde_json`, std), Python 3 standard library, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-28-eval-feedback-design.md`

Code paths are relative to `/root/vibe-tasks/eval-feedback/vibe`; run commands there. Covers design phases 1 (Tasks 1–4), 2 (Tasks 5–6) and 3 (Tasks 7–9, 12). Phase 4 gets its own design. Phases 2 and 3 ship in one release.

## Assumptions (the design's recommendations, not yet confirmed)

- **A1:** A bad eval never blocks a release. The workflow reports only; the person decides before the tag.
- **A2:** Spend limit on the evals key: $10 per run set, $30 a month.
- **A3:** Model answers in evals: yes, reported only, but only after `docs/spec/questions/tension-reflect-model-judge.md` is settled (Task 12 is BLOCKED).
- **A4:** `eval/activation` is deleted; Git keeps its prompts.

## Needs you (all at the end)

| Task | Needs |
|---|---|
| 10 | **You:** GitHub environment, secret, spend limit |
| 11 | **Money** (about $5 for 23 runs, new case not priced) and the key |
| 12 | **Blocked** on the tension note; then **money** per run |

Tasks 1–9 spend nothing and need no secret.

## Global Constraints

- No new dependency or crate edge (D19, D54): `Cargo.toml` and `Cargo.lock` do not change.
- No gate reads the ledger (D28). A hook starts no process and makes no network call (D58). A guest repository gets no trace of vibe (D61).
- Outcomes are exactly `pass`, `fail`, `unclear`. A row that does not apply is left out and counted. When reflect cannot know, the outcome is `unclear` with a reason, never `pass` or `fail`.
- Checks never block anything. A check never decides an eval pass (D63).
- `<config>` is `CLAUDE_CONFIG_DIR` or `~/.claude`. `<state>` is `$VIBE_STATE` or `~/.local/state/vibe` (`vibe_core::dirs::Env::app_dir("VIBE_STATE", Kind::State, "vibe")`).
- A report holds versions, outcomes, line references and short reasons, no copied session text. Readable by the user only. Nothing is sent.
- Tests never read the real home. Rust tests sit in their crate; eval tests are `check(...)` calls in `eval/selftest.py`, named after the behaviour.
- One pull request workflow; no new top-level folder. No test that pins docs wording or the shape of CI.
- Commit only with the user's approval: Conventional Commits, subject at most 50 characters, the task number in the body.

## Review Focus

1. The last lines of the running session are not on disk yet, or the last line is cut. Checks that need them are `unclear`, not `fail`. (Tasks 2, 3)
2. A session ID from the environment or the ledger holds `/` or `..`. It is dropped; no file outside `<config>` is opened. (Tasks 4, 5)
3. One session holds two pieces of work, or the ledger rotated mid-work to `ledger.jsonl.1`. Each report covers only its own time span, from both files. (Task 4)
4. `--recent` on a machine with many projects. It reads only sessions whose records have a `cwd` inside this repository, and writes nothing into it. (Task 4)
5. `<state>` is not writable, or reflect prints more than a pipe holds. `compound` still exits 0, in `idle`, with one warning. (Task 6)

---

### Task 1: Check files

**Files:**
- Create: `vibe/checks.md`, `strategy/checks.md`, `quick/checks.md`, `tasks/checks.md`, `config/checks.md`, `flow/checks.md`, `crates/vibe/src/reflect/mod.rs`, `crates/vibe/src/reflect/checks.rs`
- Modify: `crates/vibe/build.rs` (`SKILLS` allow lists of `vibe`, `flow`, `strategy`, `quick`, `task`, `config`), `crates/vibe/src/lib.rs`

**Interfaces:**
- Produces: `pub struct Check { pub id: String, pub text: String, pub when: String, pub by: By }`, `pub enum By { Code, Model }`, `pub fn all() -> Result<Vec<Check>, String>` (reads the embedded files; `strategy`, `quick`, `task`, `config`, `flow`, `vibe`).

File format: one table `| ID | Check | Applies when | By |`, `By` is `code` or `model`. `Applies when` is prose; Task 3 implements it for code rows. Text of each check comes from the design's table in §1.

| ID prefix | code | model |
|---|---|---|
| `vibe.` | `first`, `workflow-skill` | `right-workflow` |
| `flow.` | `superpowers`, `agent-model` | `literal-approval`, `right-work` |
| `quick.` | `triage-first` | `needless-question`, `failing-test-first` |
| `task.` | `list-first`, `stays-inside` | `workspace-missing` |
| `strategy.` | `brainstorm`, `hubs-first` | `literal-approval` |
| `config.` | `status-first`, `no-hand-edit` | none |

- [ ] **Step 1:** Write tests in `checks.rs`: `every_embedded_check_file_parses_and_ids_are_unique` (exactly 18 rows: 11 code, 7 model; each ID starts with its file's prefix) and `a_row_with_an_unknown_answerer_is_an_error`.
- [ ] **Step 2:** Run `cargo test --locked -p vibe --lib reflect::checks`. Expected: FAIL.
- [ ] **Step 3:** Write the six files, add `"checks.md"` to the allow lists, parse.
- [ ] **Step 4:** Run `cargo test --locked -p vibe --lib reflect::checks && cargo test --locked -p vibe`. Expected: PASS.

### Task 2: Transcript reader

**Files:**
- Create: `crates/vibe/src/reflect/transcript.rs`, `crates/vibe/tests/fixtures/reflect/*.jsonl` (hand-cleaned: shapes of real records, invented text)
- Modify: `crates/vibe-spec/src/lib.rs` (`mod transcript;` → `pub mod transcript;`), `crates/vibe-spec/src/transcript.rs`

**Interfaces:**
- Consumes: the skill detection of `vibe_spec::transcript` (`Skill` tool use and `<command-name>` text). Factor `record_loads` so that it and a new `pub fn loads_in(record: &serde_json::Value) -> Vec<String>` share one rule.
- Produces: `pub fn read(config: &Path, session: &str) -> Session`, `pub fn read_file(main: &Path) -> Session`; `Session { id, host_version: Option<String>, events: Vec<Event>, unclear: Option<String> }`; `Event { at: String, agent: Option<String>, file: PathBuf, line: usize, what: What }`; `What` = `Skill(String)`, `Tool { name, input: Value }`, `User(String)`, `Assistant(String)`.

`read` opens `<config>/projects/*/<id>.jsonl` and `<id>/subagents/agent-*.jsonl`. A missing file, unreadable or unknown records, or a cut last line set `unclear` with the reason.

- [ ] **Step 1:** Write tests: `reads_main_and_subagent_records`, `a_cut_last_line_marks_the_session_unclear`, `an_unknown_record_format_marks_the_session_unclear`, `a_missing_session_is_unclear_not_empty`, `two_sessions_stay_apart`.
- [ ] **Step 2:** Run `cargo test --locked -p vibe --lib reflect::transcript`. Expected: FAIL.
- [ ] **Step 3:** Implement. Skip known non-message record types without marking `unclear`.
- [ ] **Step 4:** Run `cargo test --locked -p vibe --lib reflect::transcript && cargo test --locked -p vibe-spec`. Expected: PASS.

### Task 3: Code checks

**Files:**
- Modify: `crates/vibe/src/reflect/checks.rs`, fixtures from Task 2

**Interfaces:**
- Consumes: `Check`, `Session`.
- Produces: `pub enum Outcome { Pass, Fail, Unclear }`, `pub struct Answer { id, outcome, by: By, reason: String, lines: Vec<(PathBuf, usize)> }`, `pub struct Span { from: Option<String>, to: Option<String> }`, `pub fn run(checks: &[Check], sessions: &[Session], span: &Span) -> (Vec<Answer>, usize /* omitted */)`. Model rows that apply come back `Unclear` with reason `not answered`.

Checks read only the transcript (for example `vibe flow state set quick.triage` as a shell tool use), so they work with or without a ledger. `vibe.first` looks at the whole session; all others at the span. Absence in an `unclear` session is `unclear`, not `fail`; a violation that is present stays `fail`.

- [ ] **Step 1:** Write `each_code_check_passes_its_good_transcript_and_fails_its_bad_one` over a table of 11 IDs × fixtures, asserting 11 rows examined. Add `every_code_row_has_an_implementation_and_every_implementation_a_row`, `a_row_that_does_not_apply_is_omitted_and_counted`, `a_cut_transcript_never_turns_absence_into_fail`, `loaded_first_looks_at_the_whole_session`.
- [ ] **Step 2:** Run `cargo test --locked -p vibe --lib reflect::checks`. Expected: FAIL.
- [ ] **Step 3:** Implement one function per code ID.
- [ ] **Step 4:** Run the same command. Expected: PASS.

### Task 4: `vibe reflect`, report and answers

**Files:**
- Create: `crates/vibe/src/cmd/reflect.rs`, `crates/vibe/src/reflect/report.rs`, `crates/vibe/tests/cmd_reflect.rs`
- Modify: `crates/vibe/src/main.rs` (`enum Command`, dispatch), `crates/vibe/src/cmd/mod.rs`, `crates/vibe/src/ui/mod.rs` (help groups), `crates/vibe/tests/cli_surface.rs`, `docs/cli.md`, `CHANGELOG.md`, `eval/probe`

**Interfaces:**
- Consumes: Tasks 1–3; `FlowPaths::ledger_path()`.
- Produces the CLI:
  - `vibe reflect [--json]`: the latest piece of work in the ledger (the line leaving `idle` to the line returning, or to now); sessions are the `session` fields on those lines (Task 5 writes them). Without one, the current `CLAUDE_CODE_SESSION_ID`.
  - `vibe reflect --transcript <file> [--json]` (for evals), `vibe reflect --recent <N> [--json]`.
  - `vibe reflect answer <report> --file <answers.json>`, answers `[{"id","outcome","excerpt":<number>,"reason"}]`.
- Report: `<state>/reflect/<utc>-<session prefix>.json` (dir 0700, file 0600): `{"version":1,"vibe","host","sessions","checks":[{"id","outcome","by","reason","lines"}],"omitted","excerpts":[{"n","file","line"}],"self_graded"}`. `--json` prints it plus `"report": <path>`.
- Exit 0 whatever the outcomes; non-zero only for bad arguments or a failed write.

Text output lists failures and open questions with numbered excerpts (short, printed, not saved) and says: give the questions to one small subagent. `answer` takes `--self` to set `self_graded`. A missing answer, or one citing no listed excerpt, is `unclear`. Cap `reason` at 200 characters.

- [ ] **Step 1:** Write `cmd_reflect.rs` tests with a temporary HOME and repository: `reports_failures_and_open_questions`, `the_report_is_private_and_holds_no_session_text` (grep a canary from the fixture), `an_answer_without_a_listed_excerpt_is_unclear`, `work_spans_two_sessions_and_a_rotated_ledger`, `a_session_id_with_a_path_is_ignored`, `recent_reads_only_this_repository_and_leaves_it_unchanged` (tree and `git status` equal before and after), `an_unknown_format_exits_zero_with_unclear`.
- [ ] **Step 2:** Run `cargo test --locked -p vibe --test cmd_reflect`. Expected: FAIL.
- [ ] **Step 3:** Implement. Add to `eval/probe` a free check: a transcript that the installed Claude Code writes against the local stub is read by `vibe reflect --transcript` with no unknown-format reason. The probe must not pass `--no-session-persistence` for that run.
- [ ] **Step 4:** Run `cargo test --locked -p vibe && bash scripts/check.sh e2e`. Expected: PASS. `e2e` needs a `claude` on PATH; report it as not run if there is none.

### Task 5: Session IDs in the ledger

**Files:**
- Modify: `crates/vibe-flow/src/ledger.rs` (`event_line`, `append_transition`, `append_wrap_up`), `crates/vibe-flow/src/cmd/state.rs` (`set`), `crates/vibe-flow/src/inject.rs` (`prompt`)

**Interfaces:**
- Produces: transition lines gain `"session":"<id>"` when `CLAUDE_CODE_SESSION_ID` is set and matches `[A-Za-z0-9-]+`; absent otherwise. The prompt hook adds `{"ts","kind":"hook","session"}` (no `from`/`to`, so existing readers skip it) when the flow is not `idle` and the current work has no line for that session. ID from the payload's `session_id`, else the variable.

- [ ] **Step 1:** Write tests: `a_state_set_records_the_session`, `no_or_unsafe_session_id_records_none`, `a_new_session_on_active_work_is_recorded_once`, `an_idle_or_missing_flow_records_nothing`, `a_session_line_is_not_a_transition` (`cycle_start` in `hook.rs` and the board's `ledger()` answer as before).
- [ ] **Step 2:** Run `cargo test --locked -p vibe-flow`. Expected: the new tests FAIL.
- [ ] **Step 3:** Implement. The hook stays silent and succeeds if the write fails; it starts no process.
- [ ] **Step 4:** Run `cargo test --locked -p vibe-flow && cargo test --locked -p vibe`. Expected: PASS.

### Task 6: Reflect in the compound loop

**Files:**
- Modify: `crates/vibe/src/cmd/flow.rs` (`run_argv`), `flow/SKILL.md` (`## compound` and the `feature.compound`, `quick.verify`, `quick.fix` orders), `config/SKILL.md` (last step), `CHANGELOG.md`
- Test: `crates/vibe/tests/cmd_reflect.rs`

**Interfaces:**
- Consumes: `vibe reflect` (Task 4).
- Produces: `run_argv` reads the cursor of the target root before and after the command (`vibe_flow::cursor::read_cursor`). If the command succeeded and the state went from not `idle` to `idle`, it runs `std::env::current_exe()` with `reflect` as a child, in that root, with a 15 second limit. This covers `compound` and `state set idle` (strategy, docs-only quick, abort, task workspaces); `--dry-run` and refusals do not move. The child's output is passed through, drained while waiting. Put the limit in one `pub fn run_bounded(Command, Duration)` so tests pass a short one.

Skill text, short: after a wrap-up, give reflect's open questions to one small subagent, then `vibe reflect answer`; answer them yourself only with `--self`. `config`'s last step is `vibe reflect`. `vibe.first` rules stay as they are.

- [ ] **Step 1:** Write tests: `compound_reflects_after_the_move_to_idle`, `state_set_idle_reflects`, `a_dry_run_or_a_non_idle_move_does_not_reflect`, `a_missing_crashing_or_hanging_reflect_warns_once_and_keeps_exit_zero` (calls `run_bounded` with stub programs written by `common::write_exec` and a short limit), `an_unwritable_state_dir_does_not_fail_compound`, `a_guest_repository_is_unchanged`.
- [ ] **Step 2:** Run `cargo test --locked -p vibe --test cmd_reflect`. Expected: the new tests FAIL.
- [ ] **Step 3:** Implement and edit the skill text.
- [ ] **Step 4:** Run `bash scripts/check.sh check`. Expected: PASS. The skill change still needs its eval pass (D63): Task 11.

### Task 7: Stricter `eval/run`

**Files:**
- Modify: `eval/run` (`used`, `one_run`, `summarize`, `compare`, `report`, `main`), `eval/harness.py` (`Sandbox.__init__`, `argv`), `eval/selftest.py` (`usage` and new checks), `eval/README.md`
- Delete: `eval/activation/`

**Interfaces:**
- Consumes: `<vibe> reflect --transcript <run home>/.claude/projects/*/<session_id>.jsonl --json`.
- Produces: each row has `checks: {id: outcome}` in place of `used()`'s notes (`reviews` stays); `summarize` counts outcomes per ID. Flags `--unsafe-local` and `--public`. `meta["setup"]` and the host version are compared.

Rules:
- No token in `TOKENS` → exit with `no-token`. `login_home` and its `argv()` branch go. `eval/probe` still runs with no token.
- Outside CI (`CI` unset) a paid run needs `--unsafe-local`.
- `--no-session-persistence` goes; the transcript stays in the run's home.
- A failed or missing reflect leaves every check `unclear`; it never changes `pass`.
- `compare` refuses a baseline from another Claude Code version or another setup, and says why.
- `--public`: stdout, stderr and `<run folder>/public.json` hold only scores, check outcomes, versions, cost and fixed codes (`no-token`, `no-result`, `host-error`, `skill-denied`, `no-hook`, `command-failed`, `empty-order`, `harness`). No exception text or traceback.

- [ ] **Step 1:** Write selftest checks: a run without a token fails with `no-token`; outside CI without `--unsafe-local` it refuses; checks are recorded and do not change `pass`; `compare` refuses another host version and another setup; with a planted fake key `sk-test-EVAL-0000` in the agent's result, a hook's stderr and a raised exception, `--public` output and `public.json` do not contain it (assert both are non-empty).
- [ ] **Step 2:** Run `python3 eval/selftest.py`. Expected: the new checks FAIL.
- [ ] **Step 3:** Implement and delete `eval/activation/`.
- [ ] **Step 4:** Run `python3 eval/selftest.py && bash scripts/check.sh check` and `git grep -n activation -- eval`. Expected: PASS, and no hit.

### Task 8: Feature case

**Files:**
- Create: `eval/cases/feature-small/case.json`, `eval/cases/feature-small/good.patch`
- Modify: `eval/harness.py` (`Sandbox.install`, `ALLOW`), `eval/selftest.py`, `eval/README.md`

**Interfaces:**
- Produces: a case that plans and builds a small feature in `repos/invoicer`; its `then` follow-ups give the literal gate approvals; `gates` use `score.py` `SCORERS`. A case that sets `"superpowers": true` gets superpowers installed at one pinned version into the run's home.

Unverified in the design: whether superpowers installs this way, and whether the headless agent may start subagents with today's `ALLOW` (it lists none). Check both with `claude` help and listings in a disposable HOME, with no model call. If either fails, stop and report.

- [ ] **Step 1:** Write selftest checks: a case that asks for superpowers fails setup with a clear message when it is not installed; `good.patch` passes the case's gates and the untouched repository does not.
- [ ] **Step 2:** Run `python3 eval/selftest.py`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `python3 eval/selftest.py && python3 eval/run --list feature-small`. Expected: PASS and one line for the case.

### Task 9: `eval.yml`

**Files:**
- Create: `.github/workflows/eval.yml`
- Modify: `eval/README.md`

Exact values: triggers `workflow_dispatch` and `push` of tags `v*`; `permissions: contents: read`; `environment: evals`; secret `EVAL_ANTHROPIC_API_KEY` passed as `ANTHROPIC_API_KEY` to the eval step only; first step fails with `evals key missing` when empty; checkout with `persist-credentials: false`; action pins as in `ci.yml`; a pinned Claude Code version; `eval/run --public --budget 10`; upload `public.json` only. It is not a reusable workflow and `release.yml` does not refer to it. README says: run it by hand before a tag, do not tag on data loss or another zero-tolerance failure, a person commits the result as a baseline.

- [ ] **Step 1:** Write the workflow and the README text. No shape test (repository rule).
- [ ] **Step 2:** Run `actionlint .github/workflows/eval.yml && bash scripts/check.sh check`. Expected: PASS. If `actionlint` is not installed, say so; CI lint runs it.

### Task 10: GitHub environment and key (YOU: secret and settings)

- [ ] **Step 1:** Create an API key for evals only, with a spend limit of $30 a month.
- [ ] **Step 2:** In the repository settings, create environment `evals`, limited to branch `main` and tags `v*`, with secret `EVAL_ANTHROPIC_API_KEY`.
- [ ] **Step 3:** Check: `gh api repos/{owner}/{repo}/environments/evals/deployment-branch-policies` lists `main` and `v*`, and `gh secret list --env evals` lists the name.

### Task 11: First paid run and baseline (MONEY, needs Task 10, only when the user asks)

- [ ] **Step 1:** Without the secret, or before Task 10, dispatch once: the job fails with `evals key missing` and spends nothing.
- [ ] **Step 2:** Run `gh workflow run eval.yml --ref main`. Expected: about $5 plus the feature case; stops at $10.
- [ ] **Step 3:** Search the job log and the downloaded artifact for transcripts and raw error text. Expected: none.
- [ ] **Step 4:** Check the D63 result for the skill change of Task 6 against the last baseline. If the host version or setup differs from the old records, `compare` refuses them and this run becomes the new baseline. A person commits it to `eval/results/`.

### Task 12: Model answers in evals (BLOCKED, then MONEY)

**Blocked** until `strategy` settles `docs/spec/questions/tension-reflect-model-judge.md`. If it rules against, drop this task.

**Files:**
- Modify: `eval/run`, `eval/selftest.py`

**Interfaces:**
- Consumes: the open questions and excerpts of `vibe reflect --json`, `vibe reflect answer`.
- Produces: one `claude -p` call without tools per run answers them; its cost counts against `--budget`; the record names the model; outcomes are reported only.

- [ ] **Step 1:** Write selftest checks with a stub `claude`: answers are stored; an answer without a listed excerpt is `unclear`; a failed call leaves `unclear`; `pass` does not change; the cost is added.
- [ ] **Step 2:** Run `python3 eval/selftest.py`. Expected: FAIL.
- [ ] **Step 3:** Implement, then run `python3 eval/selftest.py`. Expected: PASS.

---

## Wrap-up (not implementation tasks)

Done at `feature.compound`, after ship approval; `vibe flow compound` checks them.

- Write the design's `## Shape changes`: `tech/evals.md`, `tech/ci.md`, `tech/cli/cli-binary.md`, `parts/flow/flows/workflow-surface.md`, `platform/file-layout.md`.
- Settle the tension note first (`strategy`): compound refuses while it is open.
