---
type: concept
updated: 2026-12-29
---

# How vibe works

**Planned (D65, D66):** this is the target model; each part names its milestone where it has one. Today `flow` is a route of its own, `task` manages workspaces, and [tech](../tech.md) describes what runs.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{transform-box:fill-box;translate:calc(50% + 8px) 0}"}}%%
flowchart TB
    you("Your request, in any agent host") --> vibe("vibe skill:<br/>picks one workflow"):::key
    vibe --> task & quick & strategy & config
    subgraph workflows["Workflows: from a request to a finish"]
        task("task:<br/>brief to mergeable PR")
        quick("quick:<br/>a change asked for")
        strategy("strategy:<br/>rules and decisions")
        config("config:<br/>install, sync, setup")
    end
    subgraph plugins["Plugins give the method; each has a fallback"]
        superpowers("Superpowers:<br/>design, plan, test,<br/>debug, take review")
        featuredev("feature-dev:<br/>explore, architect")
    end
    superpowers -.-> task & quick & strategy
    featuredev -.-> task
    workflows -->|"call"| infra
    subgraph infra["Infrastructure: state, answers, rules"]
        direction TB
        spec("spec:<br/>rules, plans, lessons")
        flow("flow:<br/>state machine and CLI")
        review("review:<br/>independent verdict")
        carriers("hooks, MCP<br/>and store")
    end
    you -.->|"ask for a review<br/>or a spec answer"| infra
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
```

## Kinds of work (M2)

| Kind | You say | Goes to | Asks for |
|---|---|---|---|
| Fix, build | "this is wrong", "add this" | `quick` | the change, its tests and docs, the check |
| Deliver | "plan and build this" | `task` | one plan approval, then a pull request ready to merge |
| Investigate, review | "why does this happen", "check my change" | a direct answer | evidence or a fresh reviewer's findings, no change |
| Continue | "pick up where we were" | the workflow of the active state | its state and the next step |

Your request is the approval. The agent stops only for the four reasons in [D59](../decisions/d59-the-request-is-the-approval.md). Two things need a yes of their own: the plan of a task, and a change of spec rules.

## Three ways to be present

- **Guest (M2).** The default in any repository. vibe reads its rules, writes nothing of its own, and keeps notes and run files on your machine. Only the design and plan of a task lie in the folder, as local files that are never committed ([D61](../decisions/d61-a-guest-leaves-no-trace.md)).
- **Adopted (today).** The repository holds a spec root. It owns the durable facts, and vibe reads and checks them.
- **Autopilot (M4).** You brief a task and leave. vibe starts the `task` skill in a session of its own until the work is checked, or parks it with one question ([autopilot](../parts/cli/concepts/task-to-pr.md)).

## How trust works

An agent's report is a claim; checks that vibe runs are evidence, and any edit makes them stale. A reviewer did not write what it reviews. In a task the agent may overrule a finding with a reason, which you see first. Merging stays with you. [Layers](../platform/layers.md) says who owns what.
