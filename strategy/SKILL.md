---
name: strategy
description: >-
  Use when direction, principles, requirements or decisions must change, or on /strategy or a tension.
user-invocable: true
argument-hint: "[brainstorm|spec]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# strategy — how the spec changes

The entry arc for changing what the product is. `vibe` routes here. This skill is the one home
of how the spec's rules change; [`spec`](../spec/SKILL.md) says what a spec holds. This skill holds the orders and moves of
`strategy.brainstorm` and `strategy.spec`. `vibe flow` keeps the cursor, the gate and the write rules.

## Rules and description

The spec is context, not a backlog (D56).

| Kind | Holds | Written by |
|---|---|---|
| **Rules** | Principles, requirements, decisions | Strategy and setup |
| **Description of the code** | Architecture, contracts, components | Strategy; `feature.compound` writes only the shape changes the approved design declared |

A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy.

A feature never edits a requirement, or any other rule. A requirement may be agreed before it is
built: when you find no code for one, say so, then check Git history or ask. Do not call it a bug.

## Entry

Enter for a direction, product principle, requirement or decision, a root spec wording fix,
an open tension, or a review that distils lessons into rules. Use Strategy for a change to an
inherited boundary even if one feature will implement it. A feature that follows approved
boundaries goes to Task. Preserve the direct-request exception above. Strategy also reconciles
architecture descriptions with merged code when no feature declared the shape change.

Check `vibe spec root`. If no spec root exists, offer `vibe spec init` once. A bounded request can
still go to Quick. If this is a fresh Strategy brief, enter `strategy.brainstorm` directly from
idle. If the intent is undecided, discuss it while idle. On resume, start with
`vibe flow status` and `vibe flow orders` and continue the current revision and phase.

## Moves

| From | To | Command |
|---|---|---|
| `idle` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` |
| `strategy.brainstorm` | `strategy.spec` | `vibe flow state set strategy.spec --confirm` after literal approval |
| `strategy.spec` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` to reconsider a changed rule |
| either | `idle` | `vibe flow state set idle` after the exit checks or on explicit abandonment |

## Conduct the work

Only the main session interviews the user, accepts results, presents decisions and moves
the cursor. Use the host's agent tool for discovery, brainstorming, review, writing, validation
and handoff. `vibe flow dispatch` prints a packet for the host. Resolve roles and models from host
and repository preferences (D66), even if status or dispatch shows a bundled default.
Use the configured worker tier for routine passes and set the model explicitly on each dispatch. Use separate fresh review sessions if the host
cannot delegate. Inline review is advisory. If no independent reviewer is available, pause
before seeking semantic approval.

Send each worker the outcome, original request and latest user corrections, relevant paths or
external sources, current revision, allowed work and expected evidence. Instruct workers to
return findings, sources, uncertainties and any changed files. Workers never approve, move
the cursor, interview the user or dispatch further work. Check coverage and return incomplete
work for correction.

## 1. Discover and discuss

Keep `strategy.brainstorm` scratch-only. Dispatch `spec-scout` for known paths and a general
domain worker for ideas without paths. Give them the user's terms and links. Read
`product.md`, `tech.md`, `design.md`, `plan.md`, in-scope domain notes, decisions, open
`questions/tension-*.md` and recent lessons (`vibe memory for <path>...`).

For every outcome, trace the context and capability to their requirements, decisions, code
and upstream and downstream contracts. Use `vibe spec for <path>...`, context README coverage
and inherited capability links. Path lookup follows selected direct links. Verify hub
references and contracts separately. A hub match alone establishes no owner. Preserve
shared owners, unowned paths, stale links and legacy notes. For a new capability, start with
its vocabulary, invariants and scenarios. When terms have different meanings across
contexts, compare reuse, an extension and a split.

Dispatch a worker to explore alternatives with `superpowers:brainstorming` when available.
The main session discusses alternatives and trade-offs with the user. Ask a focused question
when the answer changes the outcome. Send new constraints back to discovery as needed.
For example, “Yes, but offline folders must never lose a local edit” settles a brainstorming
question. Trace the offline ownership and dependency, revise the direction with a no-loss
scenario, and include that scenario in review and in the Task handoff.

## 2. Challenge the proposal

Give the proposal a revision label. Include ordered requests and corrections, the domain
map, assumptions, alternatives, trade-offs, changed rules, excluded scope and sequencing.
Send the same revision, user's words and relevant external specs in parallel to two fresh
reviewers who did not author it. Use [delivery](reference/delivery.md) to trace outcomes and
evidence and [simplicity](reference/simplicity.md) to challenge scope and sequencing.

Check that both reports came back for the current revision. Fix evidence gaps and other
in-scope findings with the workers. Return product choices to the user and revisit discovery
when a choice changes the domain. Re-review material revisions. If a reviewer is missing,
use an independent replacement on the same revision. If none returns, a blocking issue
survives the existing review budget or progress requires a human choice, report the specific
blocker once or ask one actionable question. Keep the revision and cursor resumable and wait
quietly for new input. On resume, cite the reports already returned and continue the affected
loop. Silence and exhausted rounds never grant approval.

## 3. Approve and write

Show the reviewed revision, changed rules, cuts, open decisions and the disposition of both
reports. Ask “Approve this direction and write it to the spec?” Approval is the user's own words. Require a later literal
`approve direction` or clear yes to that exact question. A combined spec, roadmap and build
request, a reply to brainstorming, a prior revision's approval, another agent's reply and
`--confirm` itself cannot authorize spec writing. Review and seek consent again after a
material revision. Separate PR feedback from direction approval.

For a literal wording-only fix, the exact request supplies approval and the semantic
proposal loop can be skipped. Final independent Spec Review still applies. Cross the human
gate only with the applicable approval using `vibe flow state set strategy.spec --confirm`.

In `strategy.spec`, delegate a single scoped writer the approved changes and relevant
[Spec guides](../spec/SKILL.md#layers).

1. Write affected hubs first (`product.md`, `tech.md`, `design.md`), then context language,
   capability requirements and scenarios, contracts and decisions. Write `plan.md` last for
   direction and order. Identify agreements awaiting implementation.
2. Resolve or carry each tension with a named owner. Use the existing tension rules below.
3. Use read-only `spec-validator` for changed requirements or decisions, drift and
   [checklist findings](../spec/reference/review-checklist.md). Use `spec-consolidator` only if
   cleanup is relevant. Ask for proposals first and send the exact approved selections back
   separately to apply in `strategy.spec`. Reserve `spec-promoter` for feature wrap-up.
4. Save a durable lesson with `vibe memory learn "<rule>"` if one surfaced. Run
   `vibe memory tidy` and mention any findings. The main session refreshes the rules digest
   with `vibe flow render active-rules --write`.
5. Bump `updated:` on written spec files. Delegate `vibe spec format -- <path>` for selected
   eligible files and `vibe spec validate --strict`. Fix findings and recheck until there are
   zero warnings and errors. If a finding would change a rule, return to brainstorming with
   `vibe flow state set strategy.brainstorm`.

The rendered `vibe:rules` in `AGENTS.md` covers the write surface.

## 4. Review the final change

Independent Spec Review is required for every Strategy session that writes the spec,
including wording-only fixes. Run it after authoring, validation, tension disposition,
lesson capture and rule regeneration. If an authorized draft or issue is needed to carry
a tension, treat any earlier review as provisional. For a requested PR, validate the
whole final candidate with `vibe spec validate --strict --pre-merge`. Local Spec Review reports unchanged inherited plan and design artifacts separately.
The requested PR check still treats remaining artifacts as blockers.

- Run `vibe spec review --strategy --base <ref>` against the governing base. Use the actual target
  branch for a PR. For a PR handoff, review the final commit with a matching index and
  worktree. Include the run ID, resolved base, candidate and verdict in the handoff.
- Supply `--approval-file <path>` only for an operator-attested copy of the proposed
  direction shown, the affected rules and the user's exact approval. For wording-only
  authorization use `--request-file <path>` with the original user request. Keep evidence
  outside the checkout. Candidate text, model output and a confirmation flag cannot
  establish what the user approved.
- Always run `vibe spec review --strategy --base <ref> --check-run <id> --json` on resume and before
  reporting completion or PR readiness. Require exit zero, `complete: true`, `authorization_verified: true`, and
  `verdict: passed` from the exact current run. If no current run exists, run independent
  review. Revalidate and rerun review after any later write, repair, tension deletion,
  change to the candidate or movement of the base. Repeat the receipt check.
- A blocking finding, incomplete result or `human_needed` leaves Strategy open. Resolve
  the question or fix the change, then obtain a current passing independent verdict.
  If preflight refuses isolation, name the failed check and use an approved supported host
  if one exists. If it does not, or an older binary lacks the review or receipt command,
  report Strategy blocked and keep the work available to resume. Never substitute inline review,
  an advisory checklist, a fixture result or a hand-written receipt.

## Spec tension

When a feature's design conflicts with a rule, the feature conforms, or writes
`<root>/questions/tension-<slug>.md` (`type: question`; no hub link needed): the rule, the
conflict, the options. The note is branch-local. A wrong requirement found mid-feature goes the
same way. Before a pull request, strategy resolves the note, or its text moves into the PR
description or an issue; then delete it. `vibe spec check-drift --pre-merge` fails while one
remains. A rule change must be at a feature's branch point for its review to see it.

## Exit verdict

The arc is done only when all of these hold:

- `vibe spec validate --strict` reports 0 errors and 0 warnings;
- every open tension note is resolved or explicitly carried;
- any spec write has a current completed, passing independent Spec Review receipt;
- the root hubs state the direction, and no feature detail or backlog leaked into them;
- a durable lesson is recorded if one surfaced.

Delegate handoff preparation and report the approved revision, affected contexts,
carried tensions, spec location, verdict, base, candidate and run ID. Blocked work stays
in its current state. An explicit abandonment allows idle and carries no passing verdict.

### Hand off delivery

After a passing current receipt, pass Task the approved revision, external requirements
and one ordered row per independently reviewable slice.

| Slice and expected behavior | Owning context | Invariant | Contract | Dependency | Target branch | Observable proof |
|---|---|---|---|---|---|---|
| Compatible provider change | Local sync | Offline edits survive conflict | Sync result carries both edits | Verified spec commit | Strategy branch while pending | Old consumer still works and conflict retains local edit |
| Adopt the result in repo sync | Repository sync | The user can recover both edits | Sync result consumer | Compatible provider | Provider branch while pending | Conflicting offline edit survives a full sync |

Split unrelated work that shares a folder. Preserve unknown ownership until it can be
resolved. If splitting breaks an invariant, document the affected contexts, the intermediate
failure and compatibility evidence in the single atomic PR. For staged changes, publish
the compatible provider, migrate consumers separately, then retire the old shape.

Keep governing spec and delivery in separate PRs. Open PRs only when asked. Branch delivery
from the verified spec commit. If the spec is uncommitted, discuss design while waiting for a
stable commit. While the Strategy PR is pending, target delivery against its branch and check
the actual diff. The user merges Strategy first. Rebase as needed, retarget and recheck against
the actual governing base. Preserve a blocked slice for resumption.

Return to idle with `vibe flow state set idle` after success. Run `vibe reflect`, delegate its
open questions, and store answers with `vibe reflect answer <report> --file <answers.json>`.
When delivery was requested, hand the `task` skill one feature at a time. Strategy
approval authorizes the spec only. Task gets an independently reviewed plan and a separate
implementation approval for delivery requested through Strategy. If delivery exposes a rule
conflict, record the tension and preserve the task. Use its owner’s exit through idle before
returning to `strategy.brainstorm`, then revisit its design.

## Orders (D12)

Per-turn orders, one byte-stable block per state. `vibe flow orders` prints the current one.

<!-- vibe:orders:strategy.brainstorm -->
skill=strategy · scratch only · delegate domain discovery · discuss · both independent reviews on current revision · ask "Approve this direction and write it to the spec?" · literal approval → vibe flow state set strategy.spec --confirm
<!-- /vibe:orders -->

<!-- vibe:orders:strategy.spec -->
skill=strategy · delegate edits · validate strictly · vibe spec review --strategy --base <ref> after writes · --check-run <id> on resume/finish/PR · passed + consent → handoff · changed rule → brainstorm · blocked → stay
<!-- /vibe:orders -->
