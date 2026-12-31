# Spec Engine Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The spec tool accepts bounded contexts, tells an agent which notes cover a path, and reports what is stale.

**Architecture:** One ranked path matcher in `vibe-core`; `vibe-spec` uses it for lookup (CLI and MCP through `SpecApi`), drift and tidy. The layered checker gains the `contexts/` kind. The write rule is data in `flow/content/policy.json`.

**Tech Stack:** Rust workspace (`vibe-core`, `vibe-spec`, `vibe-flow`, `vibe`), JSON Schema contracts.

**Spec:** `docs/superpowers/specs/2026-12-31-spec-engine-design.md`

**Approved:** 2026-12-31 "Approve. Without the eval spend" (plan and ship, asked for all three features; no paid evals)

It builds on `docs/superpowers/specs/2026-12-31-spec-model-design.md` (§ Lookup and "Scope added"). Read both.

## Global Constraints

- No new dependencies.
- Old folders (`areas/`, `flows/`, `parts/`, `platform/`) stay valid. Nothing is moved or deleted by a command.
- Limits: hubs 150 lines, notes 200.
- JSON answers carry `"v": 1`; contracts change additively.
- Write each test first and see it fail for its own reason.
- Add a `CHANGELOG.md` entry under `## [Unreleased]` in the task that changes the behaviour. Set `updated:` on every spec note you change.
- Skills, guides and `AGENTS.md` prose belong to other features; change them only where a task names the file.
- Tasks run in order.

## Precondition

The design assumes the S0 rule text is in the decisions on this branch. Run this before Task 1:

```bash
cd docs/spec/decisions &&
grep -q 'contexts/' d44-layered-spec-layout.md && grep -q '≤200' d44-layered-spec-layout.md &&
grep -q 'spec_for' d55-two-spec-tools-with-ops.md &&
tr '\n' ' ' < d56-the-spec-is-context.md | tr -s ' ' | grep -q 'A direct request that states the new behaviour may update that requirement' &&
echo S0-present
```

Expected: `S0-present`. Otherwise stop the build, change nothing and report that S0 is not on the branch.

## Review Focus

- A path argument with `./`, a trailing `/`, backslashes or `..`: normalised, or a clear error; never a silent "no context" (Task 2).
- A `code:` value with spaces and a trailing comma, `code: a/, b,`: two entries, no empty one that matches everything (Task 1).
- `src/bill` must not match `src/billing/x.rs`: folder prefixes end at `/` (Task 2).
- A non-Git tree with `code:` entries: one "skipped" diagnostic, not every entry dead (Task 3).
- A hostile glob such as `**/**/**/**/x` in frontmatter: lookup stays fast, using `glob_match`'s memo (Task 2).

---

### Task 1: Validator accepts contexts

**Notes:** `docs/spec/decisions/d44-layered-spec-layout.md`, `docs/spec/tech/spec/spec-adherence.md`

**Files:**
- Modify: `crates/vibe-spec/src/layered.rs` (`KINDS`, `place`, `budget`, `names`, `typed`, module comment), `crates/vibe-spec/src/adherence.rs` (`LAYERED_TYPES`), `crates/vibe-spec/src/frontmatter.rs`, `crates/vibe-spec/src/promote.rs` (`checklist` near line 306 and the hard-coded `spec/areas/` near line 885), `crates/vibe-spec/src/templates/init/{product,tech,plan,design,AGENTS}.md`
- Modify: `docs/spec/tech/spec/spec-adherence.md`; the line limits in `spec/SKILL.md` and `spec/reference/layered.md` (numbers only)
- Test: `crates/vibe-spec/tests/{layered,strictness,init,promote}.rs`, `crates/vibe-spec/tests/common/mod.rs`

**Interfaces:**
- Produces: `Frontmatter::paths(&self, key: &str) -> Vec<String>` (list items; a scalar split on `,`, trimmed, empties dropped). `Place::Note("context")` for a context README, `Place::Note("capability")` for its siblings.

- [x] **Step 1: Write the failing tests**
  - `a_context_fixture_passes_strict`: add `contexts/billing/README.md` (`type: context`, `code: src/billing, src/invoice`) and `contexts/billing/refunds.md` (`type: capability`, one requirement with a scenario), linked from `product.md`; `validate --strict` exits 0 and reports no finding for them.
  - `contexts_layout_findings`: `contexts/loose.md` → SF30; `contexts/a/b/c.md` → SF30; context without `code:` → SF33; capability with `code:` → SF33 `a capability inherits 'code:'`; capability without a sibling README → SF33; two contexts each with a README → no SF32.
  - Budgets: hub of 151 lines and note of 201 lines → SF31 with `150-line hub budget` / `200-line note budget`; 150 and 200 pass; a context README of 200 passes.
  - `an_area_with_unbuilt_code_passes_strict`: `code: src/not-yet` gives no SF33; `code: ../x` still does.
  - `paths_splits_a_comma_scalar`: `a/, b,` → `["a/", "b"]`.
  - `shape_changes_go_to_contexts`: in a layered tree with `contexts/`, or with neither folder, the promote checklist names `<root>/contexts/`, also when `areas/` exists beside `contexts/`; with `areas/` only it still names `<root>/areas/`; a flat root still names `tech.md`. Assert it for the CLI text and for the typed answer of a feature without `tech.md`.
  - `init_seeds_headings`: the four hubs contain the design's `## ` headings, and `validate --strict` passes on the fresh root.
- [x] **Step 2: Run them and see them fail**

  Run: `cargo test -p vibe-spec --test layered --test init --test promote`
  Expected: the new tests fail (SF30 for `contexts/`, old limits).
- [x] **Step 3: Implement.** Add `("contexts", "context")` to `KINDS`, with `place` handling `contexts/` before the generic kind arms and excluded under `parts/`. `names` must not record `README` as a note stem. Replace `fm.list("code"|"applies")` with `fm.paths` and drop the `exists()` half of the area check. Both promote sites use one rule: `areas/` only when the tree has `areas/` and no `contexts/`.
- [x] **Step 4: Move the old expectations** (the 80/60 budget cases in `layered.rs` and `strictness.rs`, the SF33 missing-path cases) to the new numbers and behaviour, and update the two docs and the limits.

  Run: `cargo test -p vibe-spec --no-fail-fast`
  Expected: PASS
- [x] **Step 5: Commit** `feat(spec): accept bounded contexts`

---

### Task 2: Lookup, CLI and MCP

**Notes:** `docs/spec/decisions/d55-two-spec-tools-with-ops.md`, `docs/spec/tech/spec/spec-feature-tools.md`, `docs/spec/tech/contracts/contracts-spec-json.md`

**Files:**
- Create: `crates/vibe-core/src/scope.rs`, `crates/vibe-spec/src/lookup.rs`, `crates/vibe-spec/tests/lookup.rs`, `docs/spec/tech/spec/spec-lookup.md`, `contracts/fixtures/spec-json/for/{valid,invalid}/*.json`
- Modify: `crates/vibe-core/src/lib.rs`; `crates/vibe-spec/src/{lib,api,cli,mcp}.rs`, `mcp/{schema,about}.rs`; `crates/vibe-spec/README.md`; `contracts/spec-json.schema.json`; `crates/vibe/tests/{contracts,spec_mcp}.rs`; `crates/vibe-spec/tests/mcp.rs`; `eval/probe`; `docs/cli.md`, `docs/spec-storage.md`, `eval/README.md`, `docs/spec/tech/spec.md`, `spec-feature-tools.md`, `spec-projects-mcp.md`, `areas/installer-mcp.md`, `tech/contracts/contracts-spec-json.md`

**Interfaces:**
- Consumes: `Frontmatter::paths`, the context places from Task 1.
- Produces:
  - `vibe_core::scope::Rank { pub any_depth: bool, pub prefix: bool, pub depth: std::cmp::Reverse<usize> }` deriving `Ord` (smaller sorts first).
  - `vibe_core::scope::covers(entry: &str, path: &str) -> Option<Rank>`
  - `SpecRequest::For(ForRequest { selector: ContextSelector, paths: Vec<String> })`
  - CLI `vibe spec for <path>... [--json]`; MCP `spec_for {paths, checkout?, project?, branch?}`; `AGENT = ["spec_plan", "spec_for", "spec_tick"]`.
  - JSON: `{"v":1,"paths":[..],"notes":[{"path","title","matched":[..]}],"unowned":[..]}`, all four required, and `path`, `title`, `matched` per note.

- [x] **Step 1: Write the matcher tests** in `scope.rs`:
  - `covers("src/billing", "src/billing/a/b.rs")` is `Some` with `prefix`; `covers("src/bill", "src/billing/x.rs")` is `None`; `covers("src/a.rs", "src/a.rs")` has `prefix == false`.
  - `covers("src/*.rs", "src/a/b.rs")` is `None`; `covers("**/*.rs", "src/a/b.rs")` has `any_depth`.
  - Rank order: exact file < `src/billing` < `src` < `**/*.rs`.
  - Leading `./` or `/` and trailing `/` on either side change nothing; an empty entry is `None`.
- [x] **Step 2: Run** `cargo test -p vibe-core scope` — FAIL: module missing. Implement it on `glob::glob_match` (entries without `*` or `?` are compared by segment). Rerun — PASS.
- [x] **Step 3: Write the lookup tests** in `tests/lookup.rs`:
  - `order_is_context_capabilities_then_specificity`: exact note paths and order for a fixture with one context, one capability, an exact-file area, a folder area and a `**` tech note, ending with `product.md`, `tech.md`, then linked decision and concept.
  - `a_shared_file_lists_both_contexts`.
  - `an_unmatched_path_says_so`: output holds `no context owns this path: src/other.rs`, exit 0, also when a `**` note matches.
  - `a_path_that_does_not_exist_is_looked_up`; `./src/x` and an absolute path inside the project answer as `src/x`; a path outside the project exits 2.
  - `json_answer_has_the_contract_keys`.
  - A text line is `<project-relative note path> — <title> (<matched>)`; the title is the first `# ` heading, else the folder name for a README, else the file stem.
- [x] **Step 4: Run** `cargo test -p vibe-spec --test lookup` — FAIL: unknown subcommand `for`.
- [x] **Step 5: Implement** `lookup.rs` and route CLI and MCP through `SpecApi` (the shape of the `Lessons` request), so stored spec roots work and paths resolve against the code checkout.
- [x] **Step 6: Add the MCP and contract tests.** `tools/list` with `--tools agent` returns exactly the three names in `AGENT` order; the full set has 31 tools; `spec_for` is read-only and idempotent and each parameter has a description; its real reply validates against the output schema. Add `for` to `REQUIRED` in `crates/vibe/tests/contracts.rs` with a valid and an invalid fixture. Add `spec_for` to the server instructions in `mcp.rs`: "Call spec_for with the files you are about to change."
- [x] **Step 7: Write the docs** listed above. In `eval/probe` (lines 28-31) expect `["spec_for", "spec_plan", "spec_tick"]` and name all three in its message. In `docs/spec-storage.md` (about lines 185-200) the full set has 31 tools and `--tools agent` serves three; add `spec_for` to the list and update "Neither tool". `spec-lookup.md` needs `type: tech`, `applies:` and a link from `tech/spec.md`.

  Run: `cargo test -p vibe-core -p vibe-spec -p vibe --no-fail-fast && cargo run -q -p vibe-spec -- validate --strict`
  Expected: PASS, 0 errors
- [x] **Step 8: Commit** `feat(spec): add spec for and spec_for`

---

### Task 3: Drift and tidy

**Notes:** `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/tech/spec/spec-openspec-safety.md`, `docs/spec/tech/spec/spec-lookup.md`

**Files:**
- Create: `crates/vibe-spec/src/tidy.rs`, `crates/vibe-spec/tests/tidy.rs`, `contracts/fixtures/spec-json/tidy/{valid,invalid}/*.json`
- Modify: `crates/vibe-spec/src/{drift,adherence,check,content,api,cli,lib}.rs`; `contracts/spec-json.schema.json`; `crates/vibe/tests/contracts.rs`; `crates/vibe-spec/tests/{drift,adherence,strictness,layered,feature_tools}.rs`; `tests/behaviour/spec.txt`; the Feature Sequence sentence in `spec/feature.md` line 29; `docs/cli.md`, `docs/spec/tech/spec/{spec-openspec-safety,spec-adherence,spec-lookup}.md`, `tech/contracts/contracts-spec-json.md`

**Interfaces:**
- Consumes: `vibe_core::scope::covers`, `Frontmatter::paths`.
- Produces: `SpecRequest::Tidy(ContextSelector)`; CLI `vibe spec tidy [--json]`, no MCP tool. JSON: `{"v":1,"root","folders":[{"folder","files"}],"tiny":[..],"duplicates":[{"what","files":[..]}],"superseded":[..],"dead":[{"note","key","entry"}]}`, all required. One function that lists dead entries, used by both drift and tidy.

- [x] **Step 1: Write the failing drift tests**
  - A layered root with `features/demo/` and no plan row: `check-drift` exits 0 and prints no row message; `validate --strict` has no SF28; JSON `features` is `[]`.
  - A root that still sets `"SF28":"error"` in `.vibe/spec.json` loads without error.
  - `dead_entries_warn_and_never_fail`: `code: src/gone` → warning naming the note and entry, exit 0, also with `--pre-merge`; an entry matching one tracked file, and a `**` glob that matches, are silent; an untracked file does not count.
  - `without_git_the_check_says_skipped`: a tree with a `code:` entry gives no dead warnings and one diagnostic; a tree with no `code:` or `applies:` entry gives no diagnostic (the `tests/behaviour` transcripts run without Git and must not gain a line).
  - In `tests/feature_tools.rs` (lines 1542-1571) rewrite `check_reports_drift_for_a_feature_missing_from_the_sequence`: with no plan row, `drift.errors` is 0 and `drift.features` is `[]`.
- [x] **Step 2: Run** `cargo test -p vibe-spec --test drift` — FAIL.
- [x] **Step 3: Implement.** Delete rules (a) and (d), `row_status` and SF28's `feature_rows`; keep the `SF28` id registered. In `content.rs` (about line 395) the I1 cross-feature warning ends `use a whole-feature gate, not a unit edge`, with no root plan or Feature Sequence. Read tracked files with `git ls-files -z` from the project root.
- [x] **Step 4: Update the old tests and transcripts.** In `tests/behaviour/spec.txt` change only the plan-row lines and the 8 I1 lines with that warning (801-804, 1031-1032, 3983-3984); list each changed case in the commit message. Diff the remaining failures against the branch base.

  Run: `cargo test -p vibe-spec --no-fail-fast` — PASS
- [x] **Step 5: Write the tidy tests**: a fixture with a 2-line note, two notes holding `### Requirement: Refunds`, a decision titled `superseded by D9` and a dead entry gives each in its own list and exactly the folder counts; a clean tree gives empty lists; the tree's bytes are unchanged after the run; exit 0 in every case.
- [x] **Step 6: Run** `cargo test -p vibe-spec --test tidy` — FAIL: unknown subcommand. Implement `tidy.rs` with the thresholds in the design § Dead entries and tidy. Rerun — PASS.
- [x] **Step 7: Add the contract** (`tidy` def, `REQUIRED` entry, fixtures) and the docs.

  Run: `cargo test -p vibe-spec -p vibe --no-fail-fast && cargo run -q -p vibe-spec -- validate --strict`
  Expected: PASS
- [x] **Step 8: Commit** `feat(spec)!: report dead paths, drop plan rows`

---

### Task 4: Plan notes in spec_plan

**Notes:** `docs/spec/tech/spec/spec-feature-tools.md`

**Files:**
- Modify: `crates/vibe-spec/src/tasks.rs`, `crates/vibe-spec/src/feature_ops.rs` (`task_value`, table rows), `crates/vibe-spec/src/mcp/{schema,about}.rs`, `docs/spec/tech/spec/spec-feature-tools.md`
- Test: `crates/vibe-spec/tests/feature_tools.rs`, `crates/vibe-spec/tests/mcp.rs`

**Interfaces:**
- Produces: `TaskInfo.notes: Option<String>`; each `spec_plan` task has `"notes": string | null`, required in the output schema.

- [x] **Step 1: Write the failing test** `plan_shows_each_tasks_notes`: task 1 with `**Notes:** a.md, b.md` → `"a.md, b.md"`; task 2 with `Notes: c.md` → `"c.md"`; task 3 whose only `Notes:` is inside a code fence → `null`; a table plan → `null`. The reply validates against the schema.
- [x] **Step 2: Run** `cargo test -p vibe-spec --test feature_tools plan_shows` — FAIL: no `notes` key.
- [x] **Step 3: Implement** in `sections`, using the existing fence tracking; first line wins, empty is `None`. Mention `notes` in the `spec_plan` description.
- [x] **Step 4: Run** `cargo test -p vibe-spec --no-fail-fast` — PASS. Ticking a step in the Notes fixture changes one byte only.
- [x] **Step 5: Commit** `feat(spec): show plan notes in spec_plan`

---

### Task 5: Write rule for requirements

**Notes:** `docs/spec/decisions/d56-the-spec-is-context.md`

**Files:**
- Modify: `flow/content/policy.json`; `crates/vibe-flow/src/policy.rs`, `crates/vibe-flow/src/cmd/policy.rs`, `crates/vibe-flow/tests/{policy,cli}.rs`; `AGENTS.md` and `flow/reference/templates/AGENTS.md` (the rendered invariants list only); any payload copy or golden the tests name

**Interfaces:**
- Produces: rules `spec-product` (match `.spec/product.md`, `docs/spec/product.md`) and `spec-contexts` (match `.spec/contexts/*`, `docs/spec/contexts/*`). 14 rules.

- [x] **Step 1: Write the failing decisions test** `a_direct_request_may_update_a_requirement`, asserting verdict and `rule_id`:
  - `docs/spec/product.md`: `quick.fix` warn; `idle`, `quick.triage`, `quick.verify`, `feature.impl` block; `feature.compound` warn; `strategy.spec`, `setup.apply` allow.
  - `docs/spec/contexts/billing/refunds.md`: warn in `idle`, `quick.fix`, `feature.impl`, `feature.compound`; allow in `strategy.spec`, `setup.apply`.
  - `docs/spec/tech.md` in `quick.fix` still blocks.
- [x] **Step 2: Run** `cargo test -p vibe-flow policy` — FAIL: `product.md` blocks in `quick.fix`.
- [x] **Step 3: Edit the data.** Remove both `product.md` spellings from the two root-spec rules and add the two rules. Warn reasons carry this sentence verbatim: "A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy." The `product.md` block reason also says, for such a request, to run `vibe flow state set quick.triage` (from `idle`) and then `vibe flow state set quick.fix`. Update the `$comment` and the pinned counts (12 → 14).
- [x] **Step 4: Render and test**

  Run: `cargo run -q -p vibe -- flow render agents-md --write && cargo test -p vibe-flow -p vibe --no-fail-fast`
  Expected: PASS; `git diff AGENTS.md` changes only the invariants list.

  `--write` updates only the root `AGENTS.md`. Copy the changed `## Write invariants` list into `flow/reference/templates/AGENTS.md` by hand, then rerun the tests. `diff <(sed -n '/^## Write invariants/,/^Check a path/p' AGENTS.md) <(sed -n '/^## Write invariants/,/^Check a path/p' flow/reference/templates/AGENTS.md)` prints nothing.
- [x] **Step 5: Whole-feature check**

  Run: `bash scripts/check.sh check`
  Expected: PASS. `shellcheck` may not be on `PATH` and the lint step needs it: install it (`apt-get install -y shellcheck`). If that fails, run the other checks and report the shell lint as not run, never as passed.
- [x] **Step 6: Commit** `feat(flow): let a direct request edit requirements`
