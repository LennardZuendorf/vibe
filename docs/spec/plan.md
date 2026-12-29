---
type: hub
scope: implementation
covers: milestones, current focus, decisions
children: [concepts/product-milestones.md, tech/evals.md, decisions/README.md, questions/adherence-follow-ups.md]
updated: 2026-12-29
---

# vibe — Implementation Plan

Five milestones lead to several tasks at once; 1.0 is the fourth. The
[product milestones](concepts/product-milestones.md) state each one and its proof.

**Parent specs:** [product.md](product.md), [tech.md](tech.md), [design.md](design.md).

## Current focus

**M1 Honest and light (0.9.x).** Measure first, then remove.

1. The eval set and a recorded baseline ([evals](tech/evals.md)).
2. The known bugs: skill metadata that does not parse, feature review against the real binary, one meaning of "small".
3. Flow as the engine only ([D66](decisions/d66-flow-is-the-engine.md)), then `task` end to end on it ([D65](decisions/d65-task-runs-end-to-end.md)).

M2 starts when the M1 exit criteria hold.

## Decisions

- [Decisions](decisions/README.md) — one note each, and the retired ones
- [Open: adherence](questions/adherence-follow-ups.md) — what still keeps agents off vibe

This plan holds no backlog and no feature status ([D56](decisions/d56-the-spec-is-context.md)).
Issues and `vibe-spec feature status` answer those.
