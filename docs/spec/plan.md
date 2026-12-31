---
type: hub
scope: implementation
covers: direction, decisions
children: [concepts/product-milestones.md, tech/evals.md, decisions/README.md, questions/adherence-follow-ups.md]
updated: 2026-12-31
---

# vibe — Plan

vibe stays a thin layer around the agents you already use. The host does the work; vibe adds what the host lacks.

Memory comes first. A repository keeps its durable knowledge in one place, in domain terms, and an agent finds the part that covers the code it edits. The spec holds facts and agreements; tasks and status stay outside it.

Work runs end to end. In your session, one approval takes a feature from a brief to a pull request. Later you can brief it, leave, and come back to checked work or one clear question.

Trust comes from proof. Checks run, something that did not write the change reviews it, and evals measure whether vibe helps more than a plain agent.

**Parent specs:** [product.md](product.md), [tech.md](tech.md), [design.md](design.md).

## Decisions

- [Decisions](decisions/README.md) — one note each, and the retired ones
- [Open: adherence](questions/adherence-follow-ups.md) — what still keeps agents off vibe

## Spec ahead of the repo

Shipped skill, template and `CLAUDE.md`/`AGENTS.md` text still describe the old behaviour until
[D66](decisions/d66-orchestrator-first.md) and [D67](decisions/d67-debug-is-diagnosis.md) are built:
for example the main agent doing a quick fix itself, fixed model names, and no `debug` skill.
The review models in D66 are today's code.

The per-state orders still sit in the `flow` skill. [D68](decisions/d68-flow-is-infrastructure.md) moves them into
the workflow skills, as its own change after D67.

This plan holds no milestones, backlog or feature status ([D56](decisions/d56-the-spec-is-context.md)).
Issues and `vibe-spec feature status` answer those. The [product milestones](concepts/product-milestones.md)
stay until this repository's spec moves.
