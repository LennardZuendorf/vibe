---
type: hub
scope: implementation
covers: direction, decisions
children: [concepts/product-milestones.md, tech/evals.md, decisions/README.md, questions/adherence-follow-ups.md]
updated: 2027-01-02
---

# vibe — Plan

vibe stays a thin layer around the agents you already use. The host does the work; vibe adds what the host lacks.

Memory comes first. A repository keeps its durable knowledge in one place, in domain terms, and an agent finds the part that covers the code it edits. The spec holds facts and agreements; tasks and status stay outside it.

Rules reach every session. Each agent session will get root rules that fit its folder, also in a repository you may not edit ([D69](decisions/d69-instruct-injects-root-rules.md), not built).

Work runs end to end. In your session, one approval takes a feature from a brief to a pull request. Later you can brief it, leave, and come back to checked work or one clear question.

Trust comes from proof. Checks run, something that did not write the change reviews it, and evals measure whether vibe helps more than a plain agent.

**Parent specs:** [product.md](product.md), [tech.md](tech.md), [design.md](design.md).

## Decisions

- [Decisions](decisions/README.md) — one note each, and the retired ones
- [Open: adherence](questions/adherence-follow-ups.md) — what still keeps agents off vibe

## Spec ahead of the repo

Shipped skill, template and `CLAUDE.md`/`AGENTS.md` text still describe the old behaviour:
for example fixed model names. The review models in D66 are today's code.

Quick and Strategy own their per-state orders today. Under the [planned ownership transfers](decisions/d68-flow-is-infrastructure.md), Task takes `feature.*` and Config takes `setup.*`. Flow keeps each procedure until its owner takes over.

This plan holds no milestones, backlog or feature status ([D56](decisions/d56-the-spec-is-context.md)).
Issues and `vibe-spec feature status` answer those. The [product milestones](concepts/product-milestones.md)
stay until this repository's spec moves.
