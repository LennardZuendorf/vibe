---
name: strategy
description: >-
  Use when direction, principles, requirements, decisions or milestones must change, or on /strategy or a tension.
user-invocable: true
argument-hint: "[brainstorm|spec]"
compatibility: "Required: vibe. Optional: bash, jq."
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
- a wording fix in a root spec document (a hub or a decision);
- a `questions/tension-<slug>.md` note that waits for a ruling;
- a milestone that closed, or a periodic review distilling lessons into rules;
- a spec root that exists but no longer states the direction.

Not for one feature, however large: planning or delivering it is `task`, and its design conforms
to these rules. Not for a bounded repair outside the root spec documents: that is `quick`.

This track needs a spec root. `vibe spec root` prints it. A spec-less repo has no strategy
track: offer `vibe spec init` once, never create a root unasked, and route a bounded
change to `quick`. If the direction narrows to one feature, hand it to `task`.

## The order

1. Read the four hubs (`product.md`, `tech.md`, `design.md`, `plan.md`), the decisions
   index, every open `questions/tension-*.md`, and the lessons added since the last
   strategy session. `vibe memory for <path>...` prints the lessons for some paths.
2. Run `vibe flow state set strategy.brainstorm`, then delegate
   `superpowers:brainstorming` (sonnet) with the hubs and the tension notes as input.
   This state writes nothing: scratch only.
3. The `strategy.brainstorm>strategy.spec` gate is human. State the direction in one
   paragraph and wait for explicit approval; cross the gate only with `--confirm`.
4. Run `vibe flow state set strategy.spec --confirm`, then delegate `spec` (sonnet).
   Write in this order: root entrypoints first (`product.md`, `tech.md`, `design.md`),
   then a topic note in the layout that `spec` § Layers describes, only for a real
   cross-cutting concern, then `plan.md` with milestones, completion evidence and the
   current focus. Root docs stay high-level; detail belongs in typed notes.
5. Settle each tension note: resolve it, or carry it with a named owner. Delete a note
   once it is resolved. A feature never edits a rule, so an unsettled conflict stays a
   note for the next session.
6. Run `vibe spec validate --strict`, bump `updated:` on every file written, and save a
   lesson with `vibe memory learn "<rule>"` when a durable one surfaced. Then run
   `vibe memory tidy`; when it has findings, say so in one line.

## Exit verdict

The arc is done only when all of these hold:

- `vibe spec validate --strict` reports 0 errors and 0 warnings;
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
