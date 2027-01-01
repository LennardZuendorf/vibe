---
type: decision
updated: 2027-01-01
---

# D68 — Flow is infrastructure, workflows are the skills

**Decision:** flow is the machine, written in Rust. The skills you work with are the workflow skills.

- *Loading a workflow is enough.* A workflow skill holds its procedure, its orders and every cursor move it
  needs. Loading `quick`, `debug`, `task` or `strategy` needs no second skill to know how to go on.
- *The machine stays.* Cursor, states, gates, review and wrap-up stay one machine, reached through `vibe flow`.
  A workflow calls the machine, never the reverse ([D65](d65-task-runs-end-to-end.md)).
- *Orders move to their workflow.* A state's orders are authored once, in the workflow skill that owns the
  state. The Rust code reads them there.
- *The `flow` skill shrinks.* It keeps only what no workflow owns, and matters less over time.

**Why:** the maintainer expects that loading `quick` or `debug` also tells the agent how to move the cursor.
The orders sit in `flow`, so a workflow skill alone can miss a move; `quick` did not name `quick.verify`.

**Instead of:** `flow` as the skill that holds every state's orders, with each workflow pointing at it.

**Open, for the design:**

- `task` and the plan-first feature flow share the `feature.*` states. One of them must own those orders.
- What stays in `flow`: `/flow`, setup and repair, and the plan-first flow are candidates.

**Amends** [D12](d12-orders-in-the-skill.md): the linked skill is the state's workflow, not one router skill.

**Status:** approved as direction on 2026-12-31. Built for `quick` and `strategy`. The `feature.*` and
`setup.*` orders still sit in `flow`.
