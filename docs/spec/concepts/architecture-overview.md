---
type: concept
updated: 2026-12-22
---

# Architecture Overview

```mermaid
flowchart TD
  HOST["Agent hosts: Claude Code, OpenCode, Codex; frozen: Droid, Hermes, OMP"] -->|files, verbs, hooks| AD["Host adapters"]
  AD --> CLI["vibe CLI"]
  CLI --> MEM["Memory"]
  CLI --> FLOW["Flow"]
  CLI --> STEER["Steering"]
  CLI --> TASK["Tasks"]
  CORE["Neutral core"] --- MEM
  CORE --- FLOW
  CORE --- STEER
  CORE --- TASK
  FLOW -->|spawns only independent checks| CHK["Verification and review processes"]
  MEM --> SPEC["Spec root, feature artifacts, lessons"]
  STEER --> OUT["Projected configuration and instructions"]
  TASK --> WT["One worktree per repo"]
  FLOW --> RUN["Runtime state: local, disposable"]
  STEER -.reads.-> SPEC
  STEER -.reads.-> RUN
```

The host's session is the orchestrator and sits outside this graph. Autopilot (planned for M4) will add one more spawned process, a worker session of the host ([D62](../decisions/d62-autopilot-on-a-leash.md)). In a normal session the host calls the CLI and reads what the CLI projects. Flow is the only concern that writes workflow state. Steering reads Memory and Flow state and writes only projected files.
