---
type: concept
updated: 2026-12-31
---

# Architecture Overview

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{transform-box:fill-box;translate:calc(50% + 8px) 0}"}}%%
flowchart TB
    host("Agent hosts: Claude Code, Codex,<br/>OpenCode, Droid, Hermes, OMP") -->|"files, verbs, hooks"| adapters("Host adapters")
    adapters --> cli("vibe CLI")
    subgraph core["Neutral core"]
        memory("Memory")
        flow("Flow")
        steering("Steering")
        tasks("Tasks")
    end
    cli --> memory
    cli --> flow
    cli --> steering
    cli --> tasks
    memory --> spec("Spec root, feature<br/>artifacts, lessons")
    flow -->|"spawns only<br/>independent checks"| checks("Verification and<br/>review processes")
    flow --> runtime("Runtime state:<br/>local, disposable")
    steering --> output("Projected configuration<br/>and instructions")
    steering -.->|"reads"| spec
    steering -.->|"reads"| runtime
    tasks -.->|"reads"| worktrees("Git worktrees, made by<br/>the host or the agent")
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
    class cli key
```

The host's session is the orchestrator and sits outside this graph. Autopilot (planned for M4) will add one more spawned process, a worker session of the host ([D62](../decisions/d62-autopilot-on-a-leash.md)). In a normal session the host calls the CLI and reads what the CLI projects. Tasks show every task on the machine on one status screen ([D64](../decisions/d64-one-status-screen.md)). Flow is the only concern that writes workflow state. Steering reads Memory and Flow state and writes only projected files.
