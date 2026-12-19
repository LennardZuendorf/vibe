---
name: strategy
description: >-
  Use this ALWAYS for strategy: principles, requirements, decisions, milestones or the rules a spec root records. Also for /strategy, a direction to shape, a tension note to resolve, a milestone review, or a spec that needs new rules. Load it to enter the strategy arc and run the rules track; flow owns the cursor, states and orders. Needs a spec root.
user-invocable: true
argument-hint: "[brainstorm|spec]"
allowed-tools: Read, Edit, Write, Bash
compatibility: Required: vibe. Optional: bash, jq.
metadata:
  author: lennarddib
  version: "3.0"
---

# strategy — the rules track

The entry arc for changing what the product is. `vibe` routes here. This skill owns the
strategy track: the spec's rules — principles, requirements, decisions and milestones
(D56). `flow` owns the cursor, the state machine, the gates and the per-turn orders; this
skill owns what the two strategy states write.

## Entry

Enter when the work starts from nothing and changes the rules, not the code:

- a new direction, product principle, requirement, decision or milestone;
- a `questions/tension-<slug>.md` note that waits for a ruling;
- a milestone that closed, or a periodic review distilling lessons into rules;
- a spec root that exists but no longer states the direction.

Not for one feature, however large: that is `flow`'s feature arc, and its design conforms
to these rules. Not for a bounded repair: that is `quick`.

This track needs a spec root. `vibe-spec root` prints it. A spec-less repo has no strategy
track: offer `vibe spec init` once, never create a root unasked, and route a bounded
change to `quick`. If the direction narrows to one feature, hand it to `flow`.

## The order

1. Read the four hubs (`product.md`, `tech.md`, `design.md`, `plan.md`), the decisions
   index, every open `questions/tension-*.md`, and the lessons added since the last
   strategy session.
2. Run `vibe flow state set strategy.brainstorm`, then delegate
   `superpowers:brainstorming` (sonnet) with the hubs and the tension notes as input.
   This state writes nothing: scratch only.
3. The `strategy.brainstorm>strategy.spec` gate is human. State the direction in one
   paragraph and wait for explicit approval; cross the gate only with `--confirm`.
4. Run `vibe flow state set strategy.spec --confirm`, then delegate `spec` (sonnet).
   Write in this order: root entrypoints first (`product.md`, `tech.md`, `design.md`),
   then a topic doc (`product-<topic>.md`, `tech-<topic>.md`) only for a real
   cross-cutting concern, then `plan.md` with milestones, completion evidence and the
   current focus. Root docs stay high-level; detail belongs in typed notes.
5. Settle each tension note: resolve it, or carry it with a named owner. Delete a note
   once it is resolved. A feature never edits a rule, so an unsettled conflict stays a
   note for the next session.
6. Run `vibe-spec validate --strict`, bump `updated:` on every file written, and append
   a tagged lesson to `lessons.md` when a durable one surfaced.

## Exit verdict

The arc is done only when all of these hold:

- `vibe-spec validate --strict` reports 0 errors and 0 warnings;
- every open tension note is resolved or explicitly carried;
- the root hubs state the direction, and no feature detail or backlog leaked into them;
- a durable lesson is recorded if one surfaced.

Report the verdict, then `vibe flow state set idle`. If the direction needs another pass,
go back to `strategy.brainstorm`; do not leave the cursor in `strategy.spec` without a
verdict.

## Hand back to the machine

For the cursor, the legal transitions, the gates and the per-turn orders, read `flow`.
`vibe flow status` prints where the work is and `vibe flow orders` prints what the current
state asks for. Never hand-edit `.vibe/run/flow/state.json`.
