---
type: concept
updated: 2026-12-29
---

# Architecture Overview

**Planned (D65, D66):** the task facts and the split into two layers are not built. Today the Tasks concern makes one worktree per repository, and flow also delivers features.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{transform-box:fill-box;translate:calc(50% + 8px) 0}"}}%%
flowchart TB
    host("Agent hosts: Claude Code, Codex,<br/>OpenCode, Droid, Hermes, OMP") -->|"files, verbs, hooks"| adapters("Host adapters")
    host -->|"loads"| skills("Workflow skills:<br/>task, quick, strategy, config")
    skills --> cli("vibe CLI")
    adapters --> cli
    subgraph core["Neutral core"]
        tasks("Tasks")
        memory("Memory")
        flow("Flow")
        steering("Steering")
    end
    cli --> tasks
    cli --> memory
    cli --> flow
    cli --> steering
    tasks -->|"reads plan,<br/>closes it"| memory
    tasks -->|"drives task states"| flow
    tasks --> facts("Task facts:<br/>local, no proof")
    memory --> spec("Spec root, designs,<br/>plans, lessons")
    flow -->|"spawns only<br/>independent checks"| checks("Review processes")
    flow --> runtime("Runtime state:<br/>local, disposable")
    steering --> output("Projected configuration<br/>and instructions")
    steering -.->|"reads"| spec
    steering -.->|"reads"| runtime
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
    class cli key
```

The host's session is the orchestrator and sits outside this graph. It delegates to the host's own subagents. Autopilot (planned for M4) will add one more spawned process, a worker session of the host that loads the `task` skill ([D62](../decisions/d62-autopilot-on-a-leash.md)). In a normal session the host calls the CLI and reads what the CLI projects.

Only flow writes the cursor. Tasks tells it which phase the facts give, and flow checks the move. Flow and Memory never call Tasks. Steering reads Memory and Flow state and writes only projected files. [Layers](../platform/layers.md) says what each part owns.
