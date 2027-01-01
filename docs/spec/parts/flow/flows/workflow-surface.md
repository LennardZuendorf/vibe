---
type: flow
updated: 2027-01-01
---

# Workflow Surface

The five kinds of work are in [how vibe works](../../../concepts/how-vibe-works.md). This note is about the cursor behind planned features and strategy.

**Today** the shipped machine also has `setup` and `quick` flows, and the instructions send every change through a flow. [D59](../../../decisions/d59-the-request-is-the-approval.md) and [D60](../../../decisions/d60-workflows-not-tools.md) replace that for direct requests; the change is planned for M2. Until then `quick` is the one workflow for direct changes. [D67](../../../decisions/d67-debug-is-diagnosis.md) adds a `debug` skill that finds a cause in `quick.triage`; it is not built and adds no state.

States, delegates, write surfaces and legal edges are **data** in `flow/state-machine.json`. This table says only what a stage is *for*.

| State | What the stage does |
|---|---|
| `idle` | No planned work in progress. |
| `setup.detect`, `setup.apply` | Audit the repository, then merge the bootstrap without overwriting anything. |
| `strategy.brainstorm`, `strategy.spec` | Shape the direction in dialogue, then write it into the root specs. |
| `feature.design`, `feature.plan` | Write a design, then a task plan with a check per task. |
| `feature.impl`, `feature.verify` | Execute the plan test-first, then collect evidence and a review. |
| `feature.compound` | Write the declared shape changes, then `vibe flow compound` records the lesson, removes the design and plan and returns to `idle`. |
| `quick.triage`, `quick.fix`, `quick.verify` | A direct change: name the scope or find the cause, make the change test-first, prove it. |

Three edges are human gates: `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec` ([D56](../../../decisions/d56-the-spec-is-context.md)). The fix and drift edges back from `feature.verify` have no gate. One question may cover both feature gates; shipping on that earlier yes needs the verdict `passed`. In a `task` flow the pull request opens in `feature.verify`, before the wrap-up.

Three edges also need a receipt (`requires` in the machine); `idle` needs none and stays reachable from every state.

| Edge | Receipt |
|---|---|
| `feature.impl>feature.verify`, `quick.fix>quick.verify` | a simplify pass over the current files (`vibe flow simplify done --check "<command>"`); documents and lock files alone need none. A `.md` file that an agent runs or reads is no document here: `SKILL.md`, and any other but `README.md` in a folder named `agents` or `commands` (not under `docs/`) or in or below a folder that holds a `SKILL.md` (a root `SKILL.md` covers neither the root's own files nor `docs/`) |
| `feature.verify>feature.compound` | a current review receipt for the named feature, beside the human gate |

Order: tests pass, simplify, tests again, review. **Wrap-up** (`vibe flow compound`, in `feature.compound` or `quick.verify`) checks everything it can before the first write, so a refusal changes nothing: open plan steps, the declared shape changes, tension notes, the `promote --done` preview and strict validation. With a global spec store, or without Git where a design or plan would be removed, it refuses and lists the steps to wrap up by hand. Then it adds the lesson, renders the active rules, validates, runs `promote --done` and moves to `idle`. It writes no spec facts: that is the work before it, and `promote --done` only checks that the spec changed and deletes the documents. Run again after a stop, a feature wrap-up finishes the work. Leaving `feature.compound` for `idle` another way shows as `unfinished` in `vibe flow status`; after a wrap-up by hand nothing is open. It never pushes, merges or opens a pull request.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{translate:0 -11px}"}}%%
flowchart LR
    subgraph setup
        detect("detect") --> apply("apply")
    end
    subgraph strategy
        brainstorm("brainstorm") -.->|"human gate"| spec("spec")
    end
    subgraph quick
        triage("triage") --> fix("fix") --> check("verify")
        check -->|"findings"| fix
    end
    subgraph feature
        design("design") --> plan("plan") -.->|"human gate"| impl("impl") --> verify("verify")
        verify -.->|"human gate"| compound("compound")
        verify -->|"fix"| impl
        verify -->|"drift"| plan
    end
    idle(("idle")):::key --> detect & brainstorm & triage & design
    triage -->|"needs a plan: task"| design
    apply & spec & check & compound --> done(("idle"))
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
```

Each state's orders block lives in the skill that the machine names for it: `quick`, `strategy`, or `flow` for `setup.*` and `feature.*`. `vibe flow orders` prints the block for the current state.
