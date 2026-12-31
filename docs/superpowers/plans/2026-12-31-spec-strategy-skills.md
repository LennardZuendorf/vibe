# Spec and Strategy Skills Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The `spec` skill says what a spec holds, the `strategy` skill says how it changes, and four spec agents find, check and consolidate it.

**Architecture:** Markdown skills and agents embedded by `crates/vibe/build.rs`; agent registration in `vibe-spec setup`; two orders in `flow/SKILL.md`. No new command or state.

**Tech Stack:** Markdown, Rust workspace (`vibe`, `vibe-spec`, `vibe-flow`).

**Spec:** `docs/superpowers/specs/2026-12-31-spec-strategy-skills-design.md`

It builds on `docs/superpowers/specs/2026-12-31-spec-model-design.md` ("Scope added" wins). Read both.

## Global Constraints

- Needs `spec-engine` merged: `vibe spec for`, `vibe spec tidy`, `contexts/`, the 150/200 limits. Rebuild `vibe` from the tree before using them.
- The requirement rule, word for word: "A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy."
- The approval question, word for word: "Approve this direction and write it to the spec?"
- Agents use `haiku` or `sonnet` only.
- No new dependencies. Do not add tests that pin wording.
- Skill prose: a rule lives in one file; a description says when to use it.
- Add a `CHANGELOG.md` entry under `## [Unreleased]` in each task. Set `updated:` on every spec note you change.
- Do not run paid evals.
- Tasks run in order.

## Review Focus

- A link that resolves in the repository but not in the installed payload (`skills/strategy` to `skills/spec`) (Task 2).
- A guide template that fails `validate --strict` once filled (Task 1).
- The change flow or the requirement rule restated in a second place (Task 2).
- A consolidator order that lets it delete uncommitted or unapproved content (Task 3).
- A `spec-health` caller left behind (Task 3).

---

### Task 1: Guides, templates, example, checklist

**Notes:** `docs/spec/decisions/d44-layered-spec-layout.md`, `docs/spec/tech/spec/spec-adherence.md`

**Files:**
- Rewrite: `spec/reference/{product,tech,design,plan}.md`, `spec/reference/layered.md`
- Create: `spec/reference/{contexts,decisions,lessons,feature-docs,review-checklist}.md`
- Create: `spec/reference/example/{product,tech,plan,lessons}.md`, `example/contexts/billing/{README,refunds}.md`, `example/decisions/use-sqlite.md`, plus whatever else strict validation asks for
- Delete: `spec/reference/templates/{product,tech,design,plan,product-topic,tech-topic,plan-topic}.md`
- Modify: `spec/reference/setup.md` (§ Flat layout, § Templates), `spec/SKILL.md` (§ Layers: homes, words, guide links, `vibe spec for`), `spec/feature.md` (links to `feature-docs.md`; drop the Feature Sequence steps T1 left), `crates/vibe-spec/src/query.rs` (the path in its comment)
- Test: `crates/vibe-spec/tests/shipped_docs.rs`

**Interfaces:**
- Produces: guide headings `## Template`, `## Good`, `## Bad`, each followed by one ```` ```markdown ```` block (four backticks where the block holds a fence). `reference/review-checklist.md`, which Tasks 2 and 3 link.

- [ ] **Step 1: Write the failing tests** in `shipped_docs.rs`:
  - `the_example_tree_validates_strictly`: copy `spec/reference/example/` to a scratch project's `docs/spec/` (no `init`); `validate --strict --json` exits 0 with `"findings":[]`.
  - `each_guide_template_validates_when_filled`: after `init`, take each guide's `## Template` block, fill the `{…}` and date placeholders, write it to its home (hub, context, capability, decision), link the notes, and expect the same clean result.
  - Point the lesson test at `spec/reference/lessons.md`, the plan example at `reference/feature-docs.md`, and the token example at the new `design.md` (keep its "Example — token" line).
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test shipped_docs` — FAIL: missing files.
- [ ] **Step 3: Move the feature material** unchanged into `feature-docs.md`: the "Feature" sections of the product and tech guides and the unit format and example of the plan guide. Move the lesson format from `spec/strategy.md` § Lessons into `reference/lessons.md`.
- [ ] **Step 4: Write the guides.** Each: what the home holds and what stays out (design § Homes and § Words of the model design), Template, Good, Bad with one line on why it is bad. A requirement is `### Requirement: <title>`, a SHALL sentence and a scenario; no IDs, checkboxes, status, phases, feature lists or milestones.
- [ ] **Step 5: Write the example tree** and the checklist. The checklist is yes/no lines: right home; would an agent act differently without the line; not readable from the code; no history, status or backlog; every requirement has SHALL and a scenario; a term with two meanings says what it is not; a changed or removed requirement or decision is named and approved; links and `code:` set; `vibe spec validate --strict` clean.
- [ ] **Step 6: Delete the flat templates** and fix `setup.md`, `spec/SKILL.md` and `feature.md`.
- [ ] **Step 7: Check**

  Run: `cargo test -p vibe-spec --test shipped_docs && cargo test -p vibe --test frontmatter --test docs_truth --test payload`
  Expected: PASS
  Run: `grep -rnE "Implementation Phases|## Features|milestone" spec/reference spec/SKILL.md`
  Expected: no hit outside `feature-docs.md`, `templates/feature-*` and `## Bad` blocks
- [ ] **Step 8: Commit** `feat(spec): guide each spec home by example`

---

### Task 2: One change flow, no spec/strategy.md

**Notes:** `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/decisions/d12-orders-in-the-skill.md`

**Files:**
- Rewrite: `strategy/SKILL.md`; adjust `strategy/checks.md` only if a row no longer matches
- Delete: `spec/strategy.md`
- Modify: `spec/SKILL.md` (routing row, lessons link), `spec/feature.md` (the two links), `spec/AGENTS.md`, `spec/README.md`, `crates/vibe/build.rs` (allowlist), `vibe/SKILL.md` (the `spec` and `strategy` rows, ~lines 46, 60, 61), `flow/SKILL.md` (the two `strategy.*` orders), `flow/state-machine.json` (strategy `reads`, `writes`, `exit`), `flow/README.md` (strategy row)
- Test: `crates/vibe-flow/tests/fixtures/conductor/{dispatch,status}-strategy.*.txt`, `status-idle.txt`, as the tests name them

**Interfaces:**
- Consumes: the guides and `review-checklist.md` from Task 1.
- Produces: `strategy` skill sections `## 1. Align`, `## 2. Approve`, `## 3. Write`.

- [ ] **Step 1: Write `strategy/SKILL.md`.** Keep Entry (without milestones), Exit verdict and Hand back. Replace "The order":
  - Align (`strategy.brainstorm`): read hubs, the contexts in scope, decisions, tensions, lessons; domain first, then requirements and direction; write nothing.
  - Approve: the question above; a wording fix needs no second question, the request is the approval. Cross with `--confirm`.
  - Write (`strategy.spec`): follow the `spec` guides; settle tensions; `vibe spec validate --strict`; name what is agreed but not built; append a lesson when one surfaced.
  - The requirement rule; "a feature never edits a requirement"; code and requirement disagree → report, edit neither; no code for a requirement → say so, check Git or ask.
  - Only when they help: `spec-scout` for a large spec; two fresh reviewers (one against the user's words, one asking what can go or come later) for a new or split context or a direction across features; `spec-validator` when requirements or decisions changed; a pull request or issues when asked.
  - Take from `spec/strategy.md`: rules vs description, when to edit, spec tension, no spec root, writing order.
  - Description: `Use when direction, principles, requirements or decisions must change, or on /strategy or a tension.`
- [ ] **Step 2: Delete `spec/strategy.md`** and repoint each link: format to a guide, flow to `strategy`. Wrap-up text that waits for a Feature Sequence row goes.
- [ ] **Step 3: Update the orders** to name the step and load `strategy`; `rules: hubs, contexts, decisions`; the brainstorm order quotes the approval question. Add `docs/spec/contexts/**`, `docs/spec/decisions/*` and `docs/spec/tech/**` to the `strategy.spec` writes.
- [ ] **Step 4: Run** `cargo test -p vibe-flow -p vibe --no-fail-fast` — FAIL only on goldens that quote the orders or write surface. Update those lines, rerun — PASS.
- [ ] **Step 5: Check**

  Run: `cargo test -p vibe-spec -p vibe-flow -p vibe --no-fail-fast && vibe spec validate --strict`
  Expected: PASS
  Run: `grep -rn "strategy\.md" spec strategy vibe flow crates --include=*.md --include=*.rs --include=*.json`
  Expected: no output
  Run: `grep -rnF "A direct request that states the new behaviour" spec strategy`
  Expected: one hit, in `strategy/SKILL.md`
- [ ] **Step 6: Commit** `refactor(strategy): own the spec change flow`

---

### Task 3: Scout, validator, consolidator

**Notes:** `docs/spec/decisions/d36-spec-subagents-are-real-platform-agents.md`, `docs/spec/tech/spec/spec-subagents.md`, `docs/spec/tech/spec/spec-setup-commands.md`

**Files:**
- Create: `spec/agents/{spec-scout,spec-validator,spec-consolidator}.md`; links `.claude/agents/{spec-scout,spec-validator,spec-consolidator}.md` → `../../spec/agents/…`
- Delete: `spec/agents/spec-health.md`, `.claude/agents/spec-health.md`
- Modify: `crates/vibe-spec/src/setup.rs` (the two constants and the OpenCode list), `spec/SKILL.md` (`health`, § Roles and dispatch), `spec/README.md`, `spec/AGENTS.md`, `tests/hooks/capture-agent.sh`, `contracts/fixtures/spec-json/setup/valid/mixed.json`, the three spec notes above and `docs/spec/tech/spec.md`
- Rename: `crates/vibe-spec/tests/fixtures/hooks/agent-spec-health.json` → `agent-subagent.json`, content unchanged (`hook_payload.rs` follows)
- Create: `spec/tests/evals/planted/` (a copy of the example with planted errors, their list, `run.sh`)
- Test: `crates/vibe-spec/tests/{setup,hook_payload}.rs`, `crates/vibe/tests/{frontmatter,payload,hookengine}.rs`

**Interfaces:**
- Consumes: `vibe spec for`, `vibe spec tidy --json`, `review-checklist.md`.
- Produces: agents `spec-scout` (haiku), `spec-validator` (sonnet), `spec-consolidator` (sonnet); tools as in the design table.

- [ ] **Step 1: Change the tests first.** `frontmatter.rs`: the spec agent list is the four names, with model in `haiku|sonnet`; the materialised agent count goes from 4 to 6. `setup.rs`: the OpenCode list has the four agent files and the plugin; scout and validator have `write: false` and `edit: false`, consolidator `write: true`; fix the index-based uses. `payload.rs`: ship `spec-validator.md` in place of `spec-health.md`. `hookengine.rs`: `vibe:spec-validator` is not a delegate.
- [ ] **Step 2: Run** `cargo test -p vibe -p vibe-spec --no-fail-fast` — FAIL: agent files missing.
- [ ] **Step 3: Write the three agents**, each at most 40 lines, in the shape of `spec-promoter` (missing binary, `STATUS:` first line, no subagents, no waiting):
  - scout: `vibe spec for <paths>`, read the listed notes, report each applying requirement and decision with its path, and "no context owns this path" as printed.
  - validator: `vibe spec validate --strict --json`, `vibe spec check-drift --json`, then the checklist on the named change; last line `health: <n> error, <n> warning`. Never writes.
  - consolidator: without "apply:" it runs `vibe spec tidy --json`, reads the named notes and returns numbered proposals. With "apply: <numbers>" it does only those, keeps every requirement and decision (titles listed before and after), repoints links, refuses a file with uncommitted or untracked content, reports a blocked write, and runs `validate --strict`.
- [ ] **Step 4: Register and remove.** Links, `setup.rs`, the skill's roles section (when to dispatch each; consolidator: show proposals, get a yes, dispatch with the numbers), README, AGENTS, capture script, fixtures and spec notes. The changelog says to delete an old `.opencode/agents/spec-health.md`.
- [ ] **Step 5: Add the planted fixture**: a requirement without a scenario, a removed decision, a status line, a term defined twice, a dead `code:` entry. `run.sh` uses `set -euo pipefail`, takes no default action without `--yes-spend`, and says about $0.20 per run. Do not run it.
- [ ] **Step 6: Check**

  Run: `cargo test -p vibe -p vibe-spec -p vibe-flow --no-fail-fast && vibe spec validate --strict && task check`
  Expected: PASS
  Run: `grep -rn "spec-health" --exclude-dir=target --exclude-dir=.git --exclude-dir=superpowers --exclude=CHANGELOG.md .`
  Expected: hits only in `docs/spec/decisions/d36-*` (S0 owns it) and inside the renamed capture
- [ ] **Step 7: Commit** `feat(spec)!: add scout, validator, consolidator`
