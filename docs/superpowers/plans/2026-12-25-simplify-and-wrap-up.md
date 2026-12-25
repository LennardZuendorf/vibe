# Simplify step and one-command wrap-up — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Code changes get a simplify pass before review, and after ship approval one command does the wrap-up.

**Architecture:** The state machine data names what an edge requires. `vibe flow state set` checks it with the receipts that already exist, plus one new simplify receipt. `vibe flow compound` checks everything first, then writes the lesson, cleans up and returns to `idle`. It asks `vibe-spec` as a separate process, as the review does.

**Tech Stack:** Rust 1.88, no new dependency, Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-25-skills-and-mcp-design.md` (part 3)

## Global Constraints

- `idle` stays reachable from every state, always.
- The three human gates stay as they are. No command here approves anything.
- An older or vendored machine file without `requires` behaves as today.
- Without Git, or where the tree cannot be read, a requirement warns and lets the move pass, as the Stop gate does.
- `vibe-flow` does not link `vibe-spec`; it starts it, as `review/stage.rs` does.
- Nothing here pushes, merges, commits or opens a pull request.
- Budgets: orders at most 400 bytes each and 275 on average. Doctrine at most 1,120 bytes.
- Do not edit `crates/vibe/src/hookengine/` or `crates/vibe/src/workspace/`.

## Review Focus

1. The agent edits code after the simplify pass, then moves on. The move is refused. (Task 1)
2. The agent commits after the pass and changes nothing else. The receipt still counts. (Task 1)
3. Wrap-up stops halfway (a killed process, a failing validation). A second run finishes and adds no second lesson. (Task 3)
4. A feature with nothing to promote can finish without a fake edit in the spec. (Task 2)
5. The review ended in `human_needed` and the maintainer approved shipping. That still works. (Task 1)

---

### Task 1: Edges can require a receipt

**Files:**
- Create: `crates/vibe-flow/src/simplify.rs`, `crates/vibe-flow/src/requires.rs`, `crates/vibe-flow/src/cmd/simplify.rs`
- Modify: `flow/state-machine.json`, `crates/vibe-flow/src/machine.rs`, `crates/vibe-flow/src/cmd/state.rs`, `crates/vibe-flow/src/cli.rs`, `crates/vibe-flow/src/candidate.rs`, `crates/vibe-flow/src/hook.rs` (visibility only), `crates/vibe-flow/src/paths.rs`
- Test: `crates/vibe-flow/tests/simplify.rs`, `crates/vibe-flow/tests/gate.rs`

Machine data, beside `gates`:

```json
"requires": {
  "feature.impl>feature.verify": "simplify",
  "quick.fix>quick.verify": "simplify",
  "feature.verify>feature.compound": "review"
}
```

**Interfaces — produces:**

```rust
// machine.rs
pub enum Requirement { Simplify, Review }
/// `None` for an edge without one. An unknown word is an error that names it.
pub fn requirement(&self, from: &str, to: &str) -> Result<Option<Requirement>, String>;
// simplify.rs
pub struct Changed { pub path: String, pub code: bool }
/// Files changed since the branch point, committed or not, plus untracked ones.
pub fn changed(root: &Path, base: Option<&str>) -> Result<Vec<Changed>, String>;
pub fn record(paths: &FlowPaths, roots: &[PathBuf], check: &str) -> Result<(), String>;
// requires.rs
/// `Err` holds the refusal text. `Ok` may hold a warning.
pub fn check(paths: &FlowPaths, need: Requirement, state: &str, feature: Option<&str>) -> Result<Option<String>, String>;
```

Commands:

- `vibe flow simplify [--base <ref>] [--worktree <path>]...` changes nothing. It prints the changed files (after an earlier pass: only those that changed since), then the checklist.
- `vibe flow simplify done --check "<command>" [--base <ref>] [--worktree <path>]...` runs the command with `sh -c` in the project root, passes its output through, and writes `.vibe/run/flow/simplify.json` only when it exits 0. Otherwise it exits 1 and writes nothing. The command must not change the tree: if the tree differs afterwards, the receipt is not written and the message says so.

Receipt: `{"v":1,"feature":…,"roots":[…],"tree":…,"check":…,"files":{path: digest},"at":…}`. `tree` is the identity that `candidate::tree_of` gives, so a commit does not change it. A receipt counts when the tree is current and it is not older than the start of the current cycle (`cycle_start` in `hook.rs`).

Exempt, so that no receipt is needed: no changed file, or only documents (`*.md`, `*.txt`, `*.rst`, files under `docs/`) and lock files (`Cargo.lock`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `poetry.lock`, `uv.lock`, `go.sum`, `Gemfile.lock`, `composer.lock`). A `SKILL.md` counts as code: agents run it.

Checklist, word for word:

```text
Simplify pass. Read the whole change once more and make it smaller, without changing behaviour:
- Reuse: is there already a function, type or test helper for this?
- Delete: dead code, unused options, comments that repeat the code.
- Flatten: needless layers, one-use abstractions, cases that cannot happen.
- Tests: two tests for one behaviour become one.
Use your host's simplify skill when it has one (`simplify` in Claude Code). Run the tests again, then:
  vibe flow simplify done --check "<the test command>"
```

Refusal for `simplify`:

```text
vibe state: ERROR: 'feature.impl' -> 'feature.verify' needs a simplify pass over the current files.
  start with: vibe flow simplify
```

When a receipt exists but the tree changed, the first line ends in `… over the current files; N changed since the last one.`

For `review`, reuse `evidence_receipt_check` of the Stop gate with state `feature.verify`. One difference: a receipt whose only problem is the verdict `human_needed` passes here, because `--confirm` on this edge is the human's answer. `gaps_found`, a missing, old, unbound or stale receipt is refused. `--confirm` is checked first.

- [ ] **Step 1: Write failing tests** in `tests/simplify.rs`: `code_cannot_go_to_verify_without_a_pass` (both edges); `a_pass_opens_the_edge`; `an_edit_after_the_pass_closes_it`; `a_commit_after_the_pass_does_not`; `a_failing_check_writes_no_receipt`; `a_check_that_edits_files_writes_no_receipt`; `docs_and_lock_files_need_no_pass`; `a_skill_file_needs_one`; `a_receipt_from_earlier_work_does_not_count`; `the_second_pass_lists_only_new_changes`; `idle_is_always_open`; `a_machine_without_requires_asks_nothing`; `without_git_it_warns_and_passes`; `a_file_name_with_spaces_and_quotes_is_listed`.
- [ ] **Step 2: Write failing tests** in `tests/gate.rs`: `shipping_needs_a_passed_review` (missing, old and `gaps_found` are refused with `--confirm`); `human_needed_ships_when_the_human_confirms`; `confirm_is_asked_first`.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-flow --test simplify --test gate`. Expected: compile errors, then failures.
- [ ] **Step 4: Implement.** Check the requirement in `run_set` after `check_transition` and before anything is written. Existing tests that walk the machine get a receipt through one shared test helper, or a machine without `requires`; do not weaken an assertion.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-flow` and `cargo test --locked -p vibe`. Expected: pass.
- [ ] **Step 6: Commit** `feat(flow): require a simplify pass and a review`

### Task 2: A feature can finish honestly

**Files:**
- Modify: `crates/vibe-spec/src/promote.rs`, `spec/reference/setup.md` if it lists the flags, `docs/spec-storage.md`
- Test: `crates/vibe-spec/tests/promote.rs`

**Interfaces — produces:** `vibe-spec promote <feature> --done [--no-facts "<reason>"]`

- `--no-facts` allows `--done` when the spec root did not change. The reason must not be empty. It is printed as `NO FACTS <reason>` and is `no_facts` in `--json`. Without `--done` it is a usage error.
- A change that only adds or removes blank lines or spaces does not count as a promotion. The refusal is `<root>/ has only blank changes since <base>; promote the durable facts, or pass --no-facts "<reason>"`.
- The refusal for an unchanged root names `--no-facts` too.
- The rule that uncommitted documents are never deleted stays.

- [ ] **Step 1: Write failing tests:** `a_blank_line_is_no_promotion`; `no_facts_needs_a_reason`; `no_facts_closes_a_feature_without_spec_changes`; `no_facts_still_refuses_uncommitted_documents`; the same for a managed (global-first) project where that path shares the check.
- [ ] **Step 2: Run** `cargo test --locked -p vibe-spec --test promote`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --locked -p vibe-spec`. Expected: pass.
- [ ] **Step 5: Commit** `feat(spec): close a feature without facts honestly`

### Task 3: `vibe flow compound`

**Files:**
- Create: `crates/vibe-flow/src/cmd/compound.rs`
- Modify: `crates/vibe-flow/src/cli.rs`, `crates/vibe-flow/src/cmd/mod.rs`, `crates/vibe-flow/src/ledger.rs`, `crates/vibe-flow/src/status.rs`, `crates/vibe-flow/src/review/stage.rs` (share the `vibe-spec` call)
- Test: `crates/vibe-flow/tests/compound.rs`

**Interfaces — consumes:** `requires::check` (Task 1), `promote --done --no-facts` (Task 2).

Command: `vibe flow compound (--lesson <file> | --no-lesson "<reason>") [--no-facts "<reason>"] [--open-steps "<reason>"] [--base <ref>] [--dry-run]`. `--lesson -` reads stdin. A reason must not be empty.

It runs in `feature.compound` and in `quick.verify`. Elsewhere it exits 1 and names the state.

**In `feature.compound`, all checks come first; a refusal changes nothing:**

1. The lesson, when given: it starts with `### `, and has `**Rule:**` and `**Tags:**` lines.
2. Plan steps: `vibe-spec feature status <feature> --json`. Open steps are refused with their count, unless `--open-steps` gives a reason. A plan without checkboxes passes.
3. Shape changes: the design's `## Shape changes` section holds `none`, or a list whose items start with a path in backticks, relative to the spec root. Each named file must differ from the branch base, committed or not. A missing section warns. A path outside the spec root is refused.
4. Open `questions/tension-*.md` notes are refused, with their names.

**Then, in this order:** add the lesson at the end of `<root>/lessons.md`, unless a lesson with the same heading is there; render the active rules (the function behind `render active-rules --write`); run `vibe-spec validate --strict` and stop if it fails; run `vibe-spec promote <feature> --done`, unless no document of the feature is left; move to `idle`.

**In `quick.verify`:** check the review receipt as the Stop gate does, add the lesson, render the rules, move to `idle`. Without a spec root a lesson goes to the end of the receipt.

The last line of the output is `next: commit the wrap-up. Push, merge or open a pull request only when asked.`

The ledger's last event gets `"compound": {"lesson": <heading or null>, "no_lesson": <reason or null>, "no_facts": …, "open_steps": …}`. When the last event leaves `feature.compound` for `idle` without that field, `vibe flow status` prints one more line: `unfinished: the wrap-up of <feature> was skipped`. It disappears with the next flow move.

- [ ] **Step 1: Write failing tests** in `tests/compound.rs`, with a real `vibe-spec` where the suite already finds one, else a stub on `PATH` as `review_command.rs` does: `it_finishes_a_feature_in_one_run`; `open_steps_stop_it_and_nothing_changes`; `a_reason_lets_open_steps_pass`; `a_declared_shape_change_must_exist`; `shape_changes_none_is_enough`; `a_missing_section_warns`; `a_shape_path_cannot_leave_the_spec_root`; `a_lesson_needs_a_rule_and_tags`; `an_open_tension_note_stops_it`; `a_second_run_after_a_failure_adds_no_second_lesson`; `a_failing_validation_deletes_nothing`; `dry_run_changes_nothing`; `quick_work_finishes_too`; `quick_work_without_a_spec_root_keeps_its_lesson`; `a_skipped_wrap_up_is_visible_in_status`; `it_refuses_in_other_states`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe-flow --test compound`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --locked -p vibe-flow -p vibe`. Expected: pass.
- [ ] **Step 5: Commit** `feat(flow): wrap up with one command`

### Task 4: The skills and orders use both

**Files:**
- Modify: `flow/SKILL.md`, `quick/SKILL.md`, `spec/SKILL.md`, `vibe/reference/tools.md`, `flow/state-machine.json` (`exit` texts), `docs/flow.md`, `docs/cli.md`
- Test: `crates/vibe-flow/tests/state_machine.rs`, goldens in `crates/vibe-flow/tests/fixtures/conductor/`

Texts:

- `feature.impl` order: before `done →` add `simplify: vibe flow simplify ·`. `quick.fix` order: the same.
- `feature.compound` order: `skill=vibe · write declared shape changes only · tensions resolved or carried to PR · vibe flow compound --lesson <file> | --no-lesson <why> (rules, cleanup, → idle) · then finishing-a-development-branch (opus) · accept: cursor idle`
- `quick.verify` order: `lesson? append tagged lessons.md if root, else in receipt · passed → vibe flow state set idle` becomes `passed → vibe flow compound --lesson <file> | --no-lesson <why>`.
- `flow`, new step after the tests in `## feature`, and `quick` between fix and verify: `Simplify: run \`vibe flow simplify\`, follow its list, run the tests again and record it with \`vibe flow simplify done --check "<test command>"\`. The move to verify needs it for every code change.`
- `flow`, a table `## Other skills that help`, linked from `quick`:

| When | Skill of your host | Without it |
|---|---|---|
| Before every review | `simplify` | the list that `vibe flow simplify` prints |
| The change has a surface a person sees or runs | `run` | start it by hand and look |
| It touches sign-in, secrets, permissions or untrusted input | `security-review` | the severity rules in `review` |

  Below it: `Do not add a second code review: \`vibe flow review\` is the independent one.`
- `flow`, `## compound`: one paragraph: `After ship approval, write only the shape changes that the design declared, then run \`vibe flow compound\`. It checks the plan steps, the shape changes and open tension notes, adds the lesson, refreshes the active rules, removes the design and plan, and returns to \`idle\`. The approval covers all of that. Anything the design did not declare still needs a yes.`
- `spec`, `## Wrap-up`: steps 1 to 5 become: write the declared shape changes (no second approval), settle the tension notes, run `vibe flow compound`. The fallback layer keeps its steps.
- `flow`, `## feature`, design step: `The design has a \`## Shape changes\` section: the spec files that the wrap-up will change, or \`none\`.`
- `tools.md`: two rows for `vibe flow simplify` and `vibe flow compound`; the `promote --done` row becomes fallback only.

- [ ] **Step 1: Write the failing test** `the_orders_name_simplify_and_compound` in `state_machine.rs`.
- [ ] **Step 2: Change the texts and the goldens.** Shorten other orders if a budget fails, and say which.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-flow -p vibe`. Expected: pass.
- [ ] **Step 4: Commit** `docs(skills): simplify first and wrap up in one step`

### Task 5: Decisions, old documents and the changelog

**Files:**
- Modify: `docs/spec/decisions/d46-promote-then-delete.md`, `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/parts/flow/flows/workflow-surface.md`, `docs/spec/tech/flow-review.md`, `CHANGELOG.md`
- Delete: the design and plan of `tooling-skill-reliability` and `unified-homebrew-publishing`

- [ ] **Step 1: Amend D46 and D56:** wrap-up is one command; ship approval covers the declared shape changes; `--no-facts` with a reason replaces fake edits. Update the two notes: which edges need a receipt, and what the simplify receipt proves (a declared pass and passing checks on those files) and does not prove (that the agent looked hard).
- [ ] **Step 2: Clean up the four finished documents.** For each, list its durable facts and find each one in `docs/spec/`. A missing fact goes into the note that owns the topic. Then run `vibe-spec promote <feature> --done`. Keep `do-it-anywhere`; it is open.
- [ ] **Step 3: Changelog** under `[Unreleased]`: Added (`simplify`, `compound`, `--no-facts`), Changed (which moves need a receipt).
- [ ] **Step 4: Run** `vibe spec validate --strict` and `cargo test --locked -p vibe --test docs_truth`. Expected: 0 errors, 0 warnings, pass.
- [ ] **Step 5: Commit** `docs(spec): record the simplify step and wrap-up`
