---
type: hub
updated: 2026-12-22
---

# Part: flow

An optional cursor for planned features and strategy, with write guards, evidence and independent review. Direct requests do not need it ([D59](../../decisions/d59-the-request-is-the-approval.md)); until M2 changes the shipped text, the cursor still leads all work. Back to [product](../../product.md), [tech](../../tech.md), [plan](../../plan.md).

## Areas

- [The Flow concern](areas/flow-tool.md) — what it owns and what it does not

## Flows

- [Workflow Surface](flows/workflow-surface.md) — the states, the gates and what each stage is for

## Concepts

- [Vibe Flow Contract](concepts/flow-contract.md) — cursor, state machine, ledger
- [Flow payload contract](concepts/flow-payload-contract.md) — the inject payload, provider manifest, AGENTS.md block

## Tech

- [Independent review](../../tech/flow-review.md) — `vibe review`
- [Rust Workspace — Tech](../../tech/rust.md) — transition check, ledger, behaviour tests
