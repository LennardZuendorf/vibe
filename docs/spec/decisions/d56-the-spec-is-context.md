---
type: decision
updated: 2026-12-29
---

# D56 — The spec is context; features conform to it

**Decision:** the spec root is the context an agent needs to change the code in line
with the project's goals: architecture shape, requirements, concepts and principles,
and long-horizon lifecycle milestones. Vibe practises context-driven engineering. The
feature flow delivers plan-driven work checked against that context. A feature reads
the spec; it never changes it.

Seven clauses.

- *Rules vs description.* Rules are principles, requirements, decisions and
  milestones. Only `strategy.spec` and `setup.apply` write them. The description of
  the code is architecture, contracts and components. `strategy.spec` writes it, and
  `feature.compound` may write only the shape changes the approved design declared.
- *Conformance.* `feature.design` reads the spec when a root exists and records a
  Context section (`Serves:` and `Constrained-by:`, or `none`). Verify review checks
  the change against the cited rules. Missing context is a suggestion, never a block.
- *Spec tension.* A feature that conflicts with a rule conforms, or raises the
  conflict as `questions/tension-<slug>.md`. A feature never resolves it. The note is
  branch-local: strategy resolves it, or its text moves to the PR body or an issue,
  and the note is deleted. `check-drift --pre-merge` fails while one remains.
- *Direction gate.* `strategy.brainstorm>strategy.spec` is a human gate: the human
  approves the direction before rules change.
- *No spec root.* A repo without a spec root is spec-less mode, not an error: setup
  and quick run, quick lessons stay in the receipt, and strategy and feature need
  `vibe spec init`. **Amended by [D61](d61-a-guest-leaves-no-trace.md):** a repo that has
  not adopted vibe is a guest repo, and its decisions and lessons live in your store.
  With a root, a design whose change no rule constrains records `Context: none`.
- *Not a backlog.* The root plan holds milestones and current focus. Feature status
  comes from the feature layer (`vibe-spec feature status`), not from root rows.
- *Carried.* The `check-drift` plan-row rule (every live fallback feature folder
  named in the root plan) contradicts the backlog clause. It retires in a follow-up; until then fallback features keep their row.
  Policy guards the hubs and `decisions/`; rule notes under `concepts/` rely on
  the orders and review until a follow-up guards them.

**Amended 2026-12-25 (wrap-up).** The ship approval also covers the shape changes the approved design declared in its `## Shape changes` section; anything else still needs a yes. After it, wrap-up is one command, `vibe flow compound`, which refuses while a declared file is unchanged since the branch base or a tension note is open. A feature without durable facts closes with `--no-facts "<reason>"` instead of a made-up edit. Why: a wrap-up of separate manual steps was skipped, and the demand for a spec change invited fake ones.

**Why:** a spec that features rewrite drifts towards whatever was built last and
stops constraining the next change. Keeping rules strategy-owned keeps them a
reference point for review.

**Instead of:** promoting feature decisions into the root at every compound, and
`feature → strategy` back-edges inside one flow.

Narrows the compound clause of [D46](d46-promote-then-delete.md): promotion still
runs, limited to declared shape changes and lessons.

**Amended by [D65](d65-task-runs-end-to-end.md):** for a task, the plan approval takes the place of the ship approval, and covers the declared shape changes. What this note says of `feature.design` and `feature.compound` holds for `task.planning` and `task.pr` ([D66](d66-flow-is-the-engine.md)), and a task needs no spec root.
