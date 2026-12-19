---
name: quick
description: >-
  Use this ALWAYS for a quick fix: a small change, a typo, a one-line repair, or a bounded fix without a spec root. Also for /quick, a defect to triage, or work expected to stay inside three files with no unknowns. Load it to enter the quick arc and run triage, fix and verify; flow owns the cursor, states and orders.
user-invocable: true
argument-hint: "[triage|fix|verify]"
allowed-tools: Read, Edit, Write, Bash
compatibility: Required: vibe. Optional: bash, jq.
metadata:
  author: lennarddib
  version: "3.0"
---

# quick — the bounded-change track

The entry arc for a small, known change that must not pay for a spec. `vibe` routes here.
This skill owns the quick track: three states, a three-file bound, no spec root required.
`flow` owns the cursor, the state machine, the gates and the per-turn orders.

## Entry

Enter when the request is small and its shape is already known:

- a defect with a reproducible symptom, a typo, a rename, a small change or a quick fix;
- work expected to touch no more than three files with no unknowns;
- a repo with or without a spec root. When a spec root exists, read `lessons.md` first;
  without one, the work stays repo-local and nothing under `docs/spec/` is created.

Not for a new requirement, a new interface, or a change that needs a design: those belong
to `flow`'s feature arc. Not for anything spanning repositories: that is `task`.

## The order

1. Triage. Run `vibe flow state set quick.triage`. Read `lessons.md` when a spec root
   exists, then classify the request. A defect goes to `superpowers:systematic-debugging`
   (opus): diagnose the root cause before any fix, and do not patch the symptom. Any other
   request is scoped by hand: name the change and the check that proves it.
2. Hold the bound. Three files, no unknowns. If either bound breaks, stop and announce it,
   then confirm escalation to `feature.design` — that needs a spec root; without one, offer
   `vibe spec init` and keep the work in `quick` only if the human declines and the change
   still fits the bound.
3. Fix. Run `vibe flow state set quick.fix`, then delegate
   `superpowers:test-driven-development` (sonnet). A bug-shaped change gets one reproducing
   test first. Write `src/**` and `tests/**`; with a spec root, the note goes to
   `docs/spec/quick/<slug>.md`. Write no root spec without a root. On review re-entry, use
   `superpowers:receiving-code-review`.
4. Verify. Run the real checks, then `vibe flow review --record`; when no host can run
   headless, fall back to `superpowers:requesting-code-review` with `code-reviewer` (opus)
   and record the verdict yourself. The receipt is `.vibe/run/flow/evidence/quick.md`.
5. Record the lesson. A tagged durable lesson goes to `lessons.md` when a spec root exists;
   without one it goes in the receipt, so evidence and lessons stay repo-local.

## Exit verdict

The arc is done only when all of these hold:

- the fix has a passing test that failed before it, or the change's named check passes;
- the review verdict is recorded in `.vibe/run/flow/evidence/quick.md` as `passed`,
  `gaps_found` or `human_needed`;
- the change stayed inside three files, or the escalation was approved and recorded;
- a durable lesson is recorded if one surfaced.

Report the verdict, then `vibe flow state set idle`. `gaps_found` or `human_needed` routes
back to `quick.fix` with the finding named; never leave the cursor in `quick.verify`
without a verdict.

## Hand back to the machine

For the cursor, the legal transitions and the per-turn orders, read `flow`.
`vibe flow status` prints where the work is and `vibe flow orders` prints what the current
state asks for. Never hand-edit `.vibe/run/flow/state.json`.
