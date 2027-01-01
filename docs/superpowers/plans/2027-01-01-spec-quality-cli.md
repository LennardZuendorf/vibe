# Spec quality CLI and Strategy review implementation plan

**Spec:** `docs/superpowers/specs/2027-01-01-spec-quality-cli-design.md`

**Status:** Owner authorized End2End Task implementation and two separate PRs. Independent Task plan review approved.

**Approved:** 2027-01-01 “Yes, spec review MUST be a part of the strategy workflow. Install latest vibe from main and then use vibe task to execute changes End2End. Changing the code and skills for vibe doec first, getting a review on it and then in a follow up PR doing the actual refactoring of our spec inside this repo.”

**Base:** main `9a5c6a6` at planning. Install the latest binary from main, record its actual pinned revision and use it to start or resume Vibe Task. Work from a task branch. Keep the approved plan, task ticks and review results in Task's normal workflow. Use this plan with its matching design.

### Task 1: Capture baseline behavior and wire the quality surface

**Notes:** `docs/spec/tech/spec/spec-adherence.md`, `docs/spec/tech/spec/spec-strictness.md`, `docs/spec/tech/spec/spec-root-discovery.md`, `docs/spec/decisions/d55-two-spec-tools-with-ops.md`.

**Files:** `crates/vibe-spec/src/{cli,api,context,check,report,validate,drift}.rs`, `crates/vibe/src/{main,cmd/spec}.rs`, `contracts/spec-json.schema.json`, `tests/behaviour/spec.txt`, `crates/vibe-spec/tests/{cli,validate,validate_hooks,strictness,drift,project_e2e}.rs`, `crates/vibe/tests/cmd_spec.rs`.

- [x] Pin Validate and Check-drift text, stderr, JSON, hook events, exit codes, strict no-input refusal, option precedence, registered selectors, absent Git evidence, and MCP/Spec tidy parity. Keep existing SF/I IDs, severity overrides, reserved SF28 and configurable SF29. Record external-linter behavior.
- [x] Establish the unified/multicall adapter, owner responsibilities and test seams. The standalone binary retains existing capabilities and offers new deterministic previews and validation. Unsupported new writes or agent actions name the unified command. Test argument tails, help and selector conflicts. No new Flow/Spec cross-crate dependency.
- [x] Run affected Spec and unified CLI parity tests. Leave old invocations, including standalone binary and installed multicall aliases, compatible.

### Task 2: Add deterministic Validate pre-merge

**Notes:** `docs/spec/tech/spec/spec-openspec-safety.md`, `docs/spec/tech/spec/spec-adherence.md`, `docs/spec/decisions/d56-the-spec-is-context.md`.

**Files:** `crates/vibe-spec/src/{cli,api,validate,drift,transaction}.rs`, new `contracts/spec-validate-pre-merge.schema.json` and fixtures, `crates/vibe/tests/contracts.rs`, `crates/vibe-spec/tests/{drift,validate,transactions,project_e2e}.rs`.

- [x] Add `validate --pre-merge [--strict] [--json | --format text|json]` for a whole selected spec plus matching checkout. Reject `--spec-only`, `--file`, `--changed`, hook output and hook events in this mode. Keep existing modes and `check-drift` unchanged. The new profile does not invoke an external linter, formatter or model.
- [x] Emit separate Validate and drift sections and a versioned profile envelope with `passed|failed|incomplete`. Preserve drift severity, escalate tensions and artifact leftovers as existing pre-merge does, and do not strict-promote drift warnings. Add stable source IDs for unstarted units, counts, dead paths, tensions, artifacts and unreadable inputs. Missing required Git/branch evidence is incomplete and nonzero. Exit 0 passed, 1 failed/incomplete, 2 invalid options. Test exact JSON/text outcomes.
- [x] Use a consistent side-effect-free snapshot through existing preview transaction helpers where appropriate. Tests prove no refresh/recovery/store write in pending-journal, mismatched and global-first fixtures, and preserve legacy text/JSON/hook parity. CI adopts the new mode after compatible rollout; its release profile runs at the appropriate pre-merge phase after tension/artifact disposition.

### Task 3: Add Format and mechanical Fix

**Notes:** `docs/spec/tech/spec/spec-adherence.md`, `docs/spec/decisions/d44-layered-spec-layout.md`, `docs/spec/decisions/d56-the-spec-is-context.md`.

**Files:** `crates/vibe/src/cmd/spec.rs`, `crates/vibe-flow/src/{policy,cmd/policy}.rs`, new `crates/vibe-spec/src/{format,repair}.rs`, existing `crates/vibe-spec/src/{cli,api,frontmatter,documents,transaction}.rs`, new `crates/vibe-spec/tests/{format,repair}.rs`, `crates/vibe/tests/cmd_spec.rs`.

- [x] Implement `format [--dry-run] [--json] -- <path>...` and `fix [--dry-run] [--json] -- <path>`. Require explicit existing supported authored Markdown. Reject out-of-root/symlink/unsupported inputs. Honor actual per-path Flow policy without assuming an agent hop. Global-first preview reads by a no-refresh path. Report changed, unchanged, skipped or refused paths. Exit 0 on success/clean preview, 1 on skip/refusal/incomplete, 2 on invalid options.
- [x] Implement strict byte-span detection for one blank line between closed valid frontmatter and a plain top-level heading, and one native final newline where safe. Test idempotence, path handling, modes, LF/CRLF, comments, unknown fields, fences, hard breaks, list indentation, tables, BOM/mixed EOL, literal/generated content and line budgets. Preserve all unaffected bytes.
- [x] Keep review and validation read-only. Recheck exact bytes, file identity, mode and policy at write. Use existing serialized conditional transactions or equivalent atomic per-file replacement. For multi-file Format precheck selection, stop and enumerate earlier writes if a later write fails. Test concurrent input change, second-file failure, unrelated dirty bytes and partial staging.
- [x] Implement a one-file pilot for broken local links proven by a unique Git rename, identical destination content and unchanged anchor. Preserve label, fragment and surrounding bytes. Ambiguity, a changed target, stale context, or protected document changes yield a proposal/manual result with no write and no model. Revalidate after applying an eligible repair.

### Task 4: Add independent Spec Review and candidate evidence

**Notes:** `docs/spec/tech/flow-review.md`, `docs/spec/tech/flow-headless-review.md`, `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/decisions/d63-behaviour-is-proven-by-evals.md`.

**Files:** `crates/vibe/src/cmd/{spec,review}.rs`, `crates/vibe-flow/src/cmd/review.rs`, `crates/vibe-flow/src/review/{brief,run,scratch,settings,stage,store,verify}.rs`, `spec/reference/review-checklist.md`, `crates/vibe/tests/{cmd_review,review_requirements}.rs`.

- [x] Add blocking `spec review --base <ref> [--host <id>] [--request-file <path>] [--approval-file <path>] [--json]` for Git-backed repo-first. Reuse independent host isolation, scratch and verifier. Scope and cache key include the review profile/version, checklist digest, base, candidate, scope, host and authorization identity. Keep ordinary Flow Review behavior and receipts unchanged. Exit 0 clean, 1 blockers, 2 usage, 3 incomplete or human decision needed.
- [x] Main lacks the later request-evidence and expanded coverage work. Implement only the needed Spec profile inputs on this base. Resolve baseline and candidate spec coverage independently, bound and fence untrusted text, keep instructions at the branch point, and verify exact support for staged additions/deletions, unstaged bytes and non-ignored untracked notes. Feed deterministic findings once. Missing isolation or incomplete scope reports blocked/incomplete.
- [x] Implement bounded external UTF-8 evidence paths for the original request and the Strategy approval. The latter is operator-attested evidence containing the proposal actually shown, the affected rules and the user's exact reply. Bind the exact supplied bytes to the run and its verifier. Report a human decision for missing, conflicting or inconclusive evidence. Require later dispositions to come through the same attested channel and start a fresh review. Reject candidate-supplied evidence and state that the CLI cannot authenticate authorship. Record/read a private Spec run receipt with run ID, verdict, exact snapshot, resolved base and scope. Provide `spec review --base <ref> --check-run <id> [--json]` for Strategy resume. No Task `--record`, publishing, or reviewer writes to the candidate.
- [x] Use mocked hosts to test a lost semantic exception, checklist and deterministic evidence, independent verification, authorization, candidate changes, cache separation, blocked preflight, and state/storage preservation. Mock tests do not establish live model efficacy.

### Task 5: Add approved agent repair

**Notes:** `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/tech/flow-review.md`.

**Files:** `crates/vibe/src/cmd/spec.rs`, `crates/vibe-flow/src/review/{host,spawn,scratch}.rs`, `crates/vibe-spec/src/{repair,transaction}.rs`, new proposal contract fixtures under `contracts/`, `crates/vibe/tests/cmd_spec.rs`, `crates/vibe-spec/tests/repair.rs`.

- [x] Implement explicit proposal mode `spec fix --agent --base <ref> --review <run-id> [--host <id>] --proposal-out <new-file> [--json] -- <path>` and separate `spec fix --apply-plan <file> --approve <id> [--json]`. This is a one-file proposal based on an exact same-candidate run. The resolved current result must have completed evidence; human decisions must already be cleared. Place its private proposal outside the reviewed checkouts. Show exact diff/why, trusted candidate identity and proposal ID. Models operate only in scratch.
- [x] Keep proposal identity and consumption in trusted private run storage. Bind approval to that record, the exact patch, store, path, candidate/base and original bytes. Recompute the immutable fields and check them against the trusted record inside the apply path. Refuse stale/altered/second-use proposals, missing approval, rule/requirement changes, deletion/creation or renames, and policy or identity failures. Preserve unrelated work and index. No automatic application of model output.
- [x] Test safe application and residual finding reports. Revalidation follows all writes. A later exact-candidate Strategy review is required. Keep existing consolidator and semantic approval workflows.

### Task 6: Make Spec Review mandatory in Strategy and deliver

**Notes:** `docs/spec/product.md`, `docs/spec/tech.md`, `docs/spec/decisions/d12-orders-in-the-skill.md`, `docs/spec/decisions/d27-the-writer-is-the-gate.md`, `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/decisions/d63-behaviour-is-proven-by-evals.md`, `docs/spec/decisions/d65-task-runs-end-to-end.md`.

**Files:** `strategy/{SKILL,checks}.md`, `spec/{README,SKILL}.md`, `spec/agents/spec-validator.md`, `README.md`, `docs/{cli,strategy,task,quick-debug,flow}.md`, `scripts/check.sh`, `.github/workflows/ci.yml`, `CHANGELOG.md`, `crates/vibe/tests/{docs_truth,frontmatter}.rs`. Update sourced Strategy order tests/goldens only where necessary.

- [x] Make independent Spec Review part of Strategy completion for all spec writes, including wording-only fixes and resumed runs. Preserve approval before authoring, and keep the mandatory step after every later write, carry/delete, repair or base move. Make the current exact receipt required for reporting success or PR readiness, preserve the ability to abandon, and keep the existing cursor contract. Document carrying into a requested draft as provisional.
- [x] Add checks for missing reviewer, host preflight refusal, human_needed, stale receipt after mutation, resumed Strategy and current independent pass. A missing command on an older binary leaves Strategy review blocked. Legacy commands may still validate. Do not fall back silently to an inline review or a hand-written receipt.
- [x] Update user docs and CLI help. Keep tidy, legacy commands, and ordinary CI unchanged. Report the new pre-merge profile during rollout, with no model calls in CI. Main already contains 19 temporary plan/design artifacts, so enabling full pre-merge enforcement requires an explicit baseline disposition and is outside this PR. Test order size and installation compatibility. Run affected Rust tests, `cargo fmt --all --check`, `bash scripts/check.sh docs`, `vibe spec validate --strict` and report candidate pre-merge findings without removing inherited artifacts. Use mocked host fixtures for integration. Obtain separate authorization for paid live evidence or record an owner release disposition under D63.

- [x] Present Strategy, Task, and Quick / Debug as the three core workflows under README Features with a deep dive for each. Include sections for Infrastructure and Supplementary tooling. Explain the Spec’s opinionated DDD model, bounded contexts and capability requirements. Treat the layout in local docs commit `599f6fc` as a reference. Bring forward only the relevant README and guide material and adapt it to current main, especially Quick/Debug storage and proof. Cover mandatory exact-candidate review in the Strategy guide and say one builder at a time in the Task guide. Verify relative links and anchors as well as the docs tests.

## Task handoff after implementation

Tick and commit proven implementation steps, complete Task simplify and its receipt, then run native `vibe flow review --record` on the exact candidate. If the native boundary is unavailable, state the blocker and use an approved supported host when available. Resolve findings and re-review after changes. Follow authorized Task draft PR, CI and wrap-up. Wait for final candidate CI and report run IDs and outcomes. Only the maintainer merges. Start S4 after the CLI-and-skills change is merged. S4 uses the new Strategy workflow and has its own approval, pre-merge validation, and exact independent Spec Review.

## Compatibility and handoff decisions

Keep the four quality command names, standalone capability split, single-file Fix, explicit agent opt-in, read-only Review and combined Validate profile. Build those contracts without changing tidy, memory, Task gate receipts, or native host isolation. No generated authoring schema, auto-removal of documents, managed writes or migration in this PR. The owner has settled the mandatory Strategy review gate. Report any remaining required owner decisions, including unsupported Strategy targets, proof on real hosts and release evidence, before claiming the workflow complete.
