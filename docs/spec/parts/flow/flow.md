---
type: hub
updated: 2026-12-29
---

# Part: flow

**Planned (D66):** flow is still a route of its own today, with a feature and a setup arc in its skill. Direct requests without a cursor come with M2.

The state machine and its CLI: cursor, transitions, write rules, orders, simplify and independent review. Flow owns no workflow; `task`, `quick`, `strategy` and `config` stand on it ([D66](../../decisions/d66-flow-is-the-engine.md)). Back to [product](../../product.md), [tech](../../tech.md), [plan](../../plan.md).

## Areas

- [The Flow concern](areas/flow-tool.md) — what it owns and what it does not

## Flows

- [Workflow Surface](flows/workflow-surface.md) — the states of every workflow, the gates and who moves them

## Concepts

- [Vibe Flow Contract](concepts/flow-contract.md) — cursor, state machine, ledger
- [Flow payload contract](concepts/flow-payload-contract.md) — the inject payload, provider manifest, AGENTS.md block

## Tech

- [Independent review](../../tech/flow-review.md) — `vibe flow review`
- [Rust Workspace — Tech](../../tech/rust.md) — transition check, ledger, behaviour tests
