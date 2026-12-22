---
type: flow
updated: 2026-12-22
---

# Workflow Surface

The five kinds of work are in [how vibe works](../../../concepts/how-vibe-works.md). This note is about the cursor behind planned features and strategy.

**Today** the shipped machine also has `setup` and `quick` flows, and the instructions send every change through a flow. [D59](../../../decisions/d59-the-request-is-the-approval.md) and [D60](../../../decisions/d60-workflows-not-tools.md) replace that for direct requests; the change is planned for M2.

States, delegates, write surfaces and legal edges are **data** in `flow/state-machine.json`. This table says only what a stage is *for*.

| State | What the stage does |
|---|---|
| `idle` | No planned work in progress. |
| `setup.detect`, `setup.apply` | Audit the repository, then merge the bootstrap without overwriting anything. |
| `strategy.brainstorm`, `strategy.spec` | Shape the direction in dialogue, then write it into the root specs. |
| `feature.design`, `feature.plan` | Write a design, then a task plan with a check per task. |
| `feature.impl`, `feature.verify` | Execute the plan test-first, then collect evidence and a review. |
| `feature.compound` | Record the lesson, promote declared shape changes, finish the branch. |
| `quick.triage`, `quick.fix`, `quick.verify` | Diagnose a small issue, fix it test-first, prove the fix. |

Three edges are human gates: `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec` ([D56](../../../decisions/d56-the-spec-is-context.md)). The fix and drift edges back from `feature.verify` have no gate.

```mermaid
flowchart LR
    I((idle)) --> SD[setup.detect] --> SA[setup.apply] --> I
    I --> SB[strategy.brainstorm] -. human gate .-> SS[strategy.spec] --> I
    I --> FD[feature.design] --> FP[feature.plan]
    FP -. human gate .-> FI[feature.impl] --> FV[feature.verify]
    FV -. human gate .-> FC[feature.compound] --> I
    FV -->|fix| FI
    FV -->|drift| FP
    I --> QT[quick.triage] --> QF[quick.fix] --> QV[quick.verify] --> I
    QV -->|findings| QF
    QT -->|scope balloons| FD
```

Each state has an orders block in `flow/SKILL.md`. `vibe flow orders` prints the block for the current state.
