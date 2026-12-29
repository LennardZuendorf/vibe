---
type: flow
updated: 2026-12-29
---

# Workflow Surface

**Planned (D65, D66):** the `task.*` states, roles and drivers are not built. Today planned features run through `feature.design`, `plan`, `impl`, `verify` and `compound`, with a plan gate and a ship gate, and all orders live in the `flow` skill.

One machine holds the cursor for every workflow. States, write surfaces, gates, legal edges and roles are **data** in `flow/state-machine.json`. This table says only what a state is *for*.

| Workflow | State | What happens there |
|---|---|---|
| none | `idle` | No work in progress. Legal from every state. |
| `config` | `setup.detect`, `setup.apply` | Audit the repository, then merge the bootstrap without overwriting anything. |
| `strategy` | `strategy.brainstorm`, `strategy.spec` | Shape the direction in dialogue, then write it into the root specs. |
| `quick` | `quick.triage`, `quick.fix`, `quick.verify` | Diagnose, change it test-first, prove it. M2 makes the cursor optional here ([D59](../../../decisions/d59-the-request-is-the-approval.md)). |
| `task` | `task.planning` | Explore, design and plan. Code is closed. |
| `task` | `task.building` | Execute the plan test-first, step by step. |
| `task` | `task.reviewing` | Simplify, check, review and fix. |
| `task` | `task.pr` | Answer the pull request, then write the declared shape changes and close. |

- **Role.** Each state says what it is to the engine, for example `plan`, `build`, `verify` or `close`. Hooks and write rules ask for the role, so the engine names no workflow.
- **Driver.** A state may name the one command that moves it. For `task.*` that is `vibe task`, from [facts](../../../tech/cli/cli-task.md#facts-and-phase); `vibe flow state set task.building` refuses and names it. The other states move with `vibe flow state set`.
- **Orders.** Each state has an orders block in the skill of its workflow. `vibe flow orders` prints the block of the current state.

**Gates.** You approve two things: the plan, on both edges out of `task.planning` to building and reviewing, and the direction, on `strategy.brainstorm>strategy.spec` ([D56](../../../decisions/d56-the-spec-is-context.md)). A task has no ship approval. `task.reviewing>task.pr` needs a review that counts, and `quick.fix>quick.verify` needs a simplify pass over the current files; documents and lock files alone need none.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{translate:0 -11px}"}}%%
flowchart LR
    subgraph config
        detect("detect") --> apply("apply")
    end
    subgraph strategy
        brainstorm("brainstorm") -.->|"you approve"| spec("spec")
    end
    subgraph quick
        triage("triage") --> fix("fix") --> check("verify")
        check -->|"findings"| fix
    end
    subgraph task
        planning("planning") -.->|"you approve"| building("building") --> reviewing("reviewing") -->|"clear review"| pr("pr")
    end
    idle(("idle")):::key --> detect & brainstorm & triage & planning
    apply & spec & check & pr --> done(("idle"))
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
```

The chart leaves out the ways back: when a step is unticked or the approval is gone, the facts lead a task back to building or planning. New code in `task.pr` needs another review before `vibe task pr` lets it out.

**Closing.** Quick work ends with `vibe flow compound`: it checks everything before the first write, records the lesson or why there is none, renders the active rules and returns to `idle`. A task ends with [`vibe task finish`](../../../tech/cli/cli-task.md#finish), which records a lesson the same way and, in an adopted repository, also removes the design and the plan. Neither pushes or merges.
