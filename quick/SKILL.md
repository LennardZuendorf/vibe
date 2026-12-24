---
name: quick
description: >-
  Use this ALWAYS for a direct request to change something: a fix, a typo, a rename, a new flag or command, with or without a spec root. Also for /quick or a defect to triage. Load it to enter the quick arc and run triage, fix and verify; flow owns the cursor, states and orders.
user-invocable: true
argument-hint: "[triage|fix|verify]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# quick — the direct-request track

The arc for a change the user asked for: a fix, a typo, a rename, a new flag or command.
`vibe` routes here. This skill owns the three `quick.*` states and the request rule; `flow`
owns the cursor, the gates and the per-turn orders. It works with or without a spec root.

## The request rule

<!-- vibe:request -->
A direct request is its own approval: finish it with its tests, docs, help text, callers and requested interface changes, however many files that takes.
Stop only when data would be lost or a step cannot be undone, even on request; two readings lead to different results and the repo does not settle which; a recorded decision conflicts; or it needs a contract change nobody asked for. Change nothing and ask one question naming the options.
<!-- /vibe:request -->

A planned feature, or work the user wants planned, belongs to `flow`'s feature arc, spec rules to `strategy`, work across
repositories to `task`.

## The order

1. Triage. Run `vibe flow state set quick.triage`. With a spec root, run
   `vibe-spec lessons-for <area>`; no tag lists the tags.
   Diagnose a defect with `superpowers:systematic-debugging` (opus): find the root cause, not
   the symptom. For anything else, name the change and the check that proves it.
2. Fix. Run `vibe flow state set quick.fix`, then use `superpowers:test-driven-development`
   (sonnet). A bug gets one reproducing test first. Then update everything the change makes
   untrue or incomplete. With a spec root, a note may go to `docs/spec/quick/<slug>.md`; never
   edit root specs here. On review re-entry, use `superpowers:receiving-code-review`.
3. Verify. A docs-only change needs no review: check it, then go to `idle`. Otherwise run the
   real checks, then `vibe flow review --record`; if it asks for `--host`, pass it. A request for `--host` alone is not "no host is named": pass the host you run on. That case means you cannot name one of the listed hosts.
   The receipt is `.vibe/run/flow/evidence/quick.md`.

Fallback only when vibe review says the host cannot enforce a capability, or no host is named: review with code-reviewer (opus), write the receipt without run:, and state independent: false at the gate. Any other failure is not a verdict.
(in quick there is no gate: state it in the reported verdict)

4. Record a durable lesson, if one surfaced: tagged in `lessons.md` with a spec root, in the
   receipt without one.

## Exit verdict

Done means the new test failed before the change and passes now, or the named check passes;
nothing the change touched is left untrue; and the receipt records `passed`, from the review or
from the fallback above (docs-only: no receipt).

Report the verdict. When done, run `vibe flow state set idle`. `gaps_found` routes back to
`quick.fix` with the finding named, and so does `human_needed` unless the fallback applies; never
leave the cursor in `quick.verify` without a verdict.

`vibe flow status` prints where the work is and `vibe flow orders` prints what the current
state asks for. Never hand-edit `.vibe/run/flow/state.json`.
