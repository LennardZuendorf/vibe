---
type: decision
updated: 2026-12-30
---

# D59 — The request is the approval

**Decision:** a direct request is done, checked and reported, with no gate in between.

An agent stops for four reasons only:

1. Data would be lost, or the step cannot be undone.
2. The request has two readings that lead to different results.
3. The request conflicts with a recorded decision.
4. The work needs a contract change that nobody asked for.

A plan gate applies only when you ask for a plan, or when spec rules change. The cursor
serves planned features and strategy. Direct work needs no cursor.

**Why:** gates stopped small, clearly requested work: 3 of 6 trial runs of 0.9.0 ended
in a question instead of a result. The gate was never proof of approval either, because
the agent types `--confirm` itself.

**Instead of:** a human gate before implementation and another before shipping, for all
work of any size.

Replaces D17. Amends [D27](d27-the-writer-is-the-gate.md): the writer still refuses
illegal edges, and still wants `--confirm` for planned features and strategy. The
strategy gate of [D56](d56-the-spec-is-context.md) stays as it is.

**Amended 2026-12-24 (owner).** The managed `AGENTS.md` block is short and holds a short form of
this rule, so that the routing line above it is read. The full rule stays where an agent works.

**Amended by [D67](d67-debug-is-diagnosis.md):** a direct change also stops in two cases. It asks
before it becomes planned work in `task`, also when three failed attempts point at the architecture.
And a debugger may ask you to reproduce what only you can trigger or see: that is a missing
observation, not an approval gate.

**Status:** in force for direct requests. One `vibe:request` block in the `quick` skill
holds the rule, and the house rules carry its bytes. Direct work without a cursor
is planned for M2.

**Amended by [D65](d65-task-runs-end-to-end.md):** for planned work in a task, your own words given up front ("no approval needed") count as the approval.
