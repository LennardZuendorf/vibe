---
type: decision
updated: 2026-12-29
---

# D66 — Flow is the engine, workflows stand on it

**Decision:** vibe has two layers. A workflow takes a request to a finish. Infrastructure holds
state, answers a question or enforces a rule, whoever asks.

- *Workflows.* `task`, `quick`, `strategy` and `config`. The `vibe` skill sends a request to one
  of them, and to nothing else.
- *Infrastructure.* `spec` (documents, plans, ticks, lessons), `flow`, `review`, hooks, MCP and the
  store. A review or a question about the spec may still be asked for directly.
- *Flow.* The state machine and its CLI: cursor, transitions, write rules, orders, simplify. It
  owns no workflow and is no route. Its feature steps move to `task`, its setup steps to `config`.
  The orders of a state live in the skill of the workflow that owns it.
- *Direction.* Workflows call infrastructure. Infrastructure never names a workflow in code; the
  machine data says which role a state has and who may move it.
- *Commands.* A group is one layer or one workflow. A verb is something that happened, not a state
  to enter. One thing has one command. A refusal names the way out.

**Why:** the skills mixed both layers in one route table, and flow delivered features beside
`task`. An agent had two ways to do one thing and two places to look for its state.

**Instead of:** flow as a workflow of its own, and a state system per workflow.

Amends [D12](d12-orders-in-the-skill.md): the linked skill is the workflow's own. Amends
[D27](d27-the-writer-is-the-gate.md): a workflow's command may be the only writer of its states. Amends
[D60](d60-workflows-not-tools.md): a kind of work leads to one of the four workflows.

**Status:** approved as direction on 2026-12-29. Not built.
