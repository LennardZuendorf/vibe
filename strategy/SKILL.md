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

Enter when the work starts from nothing and changes the rules, not the code:

- a new direction, product principle, requirement or decision;
- a wording fix in a root spec document (a hub or a decision);
- a `questions/tension-<slug>.md` note that waits for a ruling;
- a periodic review that distils lessons into rules;
- a spec root that exists but no longer states the direction.

Change the description of the code here when merged code changed the shape and no feature
declared it, or when `vibe spec check-drift` reports drift.

Not for one feature, however large: planning or delivering it is `task`, and its design conforms
to these rules. Not for a bounded repair outside the root spec documents: that is `quick`.

This track needs a spec root. `vibe spec root` prints it. A spec-less repo has no strategy
track: offer `vibe spec init` once, never create a root unasked, and route a bounded
change to `quick`. If the direction narrows to one feature, hand it to `task`.

## Moves

| From | To | Command |
|---|---|---|
| `idle` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` |
| `strategy.brainstorm` | `strategy.spec` | `vibe flow state set strategy.spec --confirm`, after approval |
| `strategy.spec` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` |
| either | `idle` | `vibe flow state set idle`: finish after the exit checks, or explicitly abandon |

To resume, `vibe flow status` prints where the work is and `vibe flow orders` prints what the current state asks
for. Never hand-edit `.vibe/run/flow/state.json`.

If an authoring or alignment delegate is unavailable, say so and do that step inline, once. Doing it yourself by choice needs the
user's explicit word. Set the model on every dispatch; the repository's instructions name it.

## 1. Align

Run `vibe flow state set strategy.brainstorm`, then delegate
`superpowers:brainstorming` (sonnet). This state writes nothing: scratch only.

- Read the hubs (`product.md`, `tech.md`, `design.md`, `plan.md`), the contexts in scope, the
  decisions, every open `questions/tension-*.md`, and the lessons added since the last strategy
  session. `vibe memory for <path>...` prints the lessons for some paths.
- Settle the domain first: terms, contexts and their boundaries. Then the requirements and the
  direction.
- For a large spec, `spec-scout` finds what applies.

A wording fix changes no meaning and skips this step's dialogue.

## 2. Approve

State the direction in one paragraph, then ask: "Approve this direction and write it to the spec?"
Name each requirement or decision that changes or goes.

A wording fix needs no second question: the request is the approval.

Approval is the user's own words: a literal reply naming the gate (`approve direction`) or a clear yes to the
question above. Silence, another gate, another agent, a standing instruction not to ask, or your own judgement
is not approval.

The `strategy.brainstorm>strategy.spec` gate is human. Cross it only after that approval, with
`vibe flow state set strategy.spec --confirm`.

## 3. Write

In `strategy.spec`, delegate `spec` (sonnet).

1. Follow the guide of each home ([`spec` § Layers](../spec/SKILL.md#layers)). Write the hubs
   first (`product.md`, `tech.md`, `design.md`), because they constrain the rest; then the typed
   notes, only for a real concern, never an expected one; then `plan.md`.
2. Settle each tension note: resolve it, or carry it with a named owner. Delete a resolved note.
3. Bump `updated:` on every file written. Run `vibe spec format -- <path>` on explicitly
   selected eligible local files, then run `vibe spec validate --strict`. Examine any skips
   and validation findings before review.
4. Name what is agreed but not built.
5. Save a lesson with `vibe memory learn "<rule>"` when a durable one surfaced. Then run
   `vibe memory tidy`; when it has findings, say so in one line. Refresh the rules digest with
   `vibe flow render active-rules --write`.

Which state may write which file is in the rendered `vibe:rules` block of `AGENTS.md`.

Only when they help:

- two fresh reviewers, for a new or split context or a direction across features: one checks
  against the user's words, one asks what can go or come later;
- `spec-validator` with the [checklist](../spec/reference/review-checklist.md), when
  requirements or decisions changed;
- a pull request or issues, when the user asks.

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

Report the verdict and any review receipt, then `vibe flow state set idle`. Then run `vibe reflect`, give its open questions to one
small subagent, and store its answers with `vibe reflect answer <report> --file <answers.json>`. If the direction needs another pass,
go back to `strategy.brainstorm`. Blocked or unresolved reviews stay in `strategy.spec` for
resumption. Moving to idle by explicit abandonment does not complete Strategy.

## Orders (D12)

Per-turn orders, one byte-stable block per state. `vibe flow orders` prints the current one.

<!-- vibe:orders:strategy.brainstorm -->
skill=strategy · align, write nothing · delegate superpowers:brainstorming (sonnet) · read hubs, decisions, tensions, lessons · ask "Approve this direction and write it to the spec?" · yes → vibe flow state set strategy.spec --confirm
<!-- /vibe:orders -->

<!-- vibe:orders:strategy.spec -->
skill=strategy · delegate spec (sonnet) · validate · vibe spec review --strategy --base <ref> after writes · repeat with --check-run <id> on resume/finish/PR · authorized + passed → idle · else blocked · idle to abandon
<!-- /vibe:orders -->
