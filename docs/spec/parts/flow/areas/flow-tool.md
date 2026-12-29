---
type: area
code:
  - "flow"
  - "crates/vibe-flow"
updated: 2026-12-29
---

# The Flow concern

**Planned (D66):** today flow's skill still holds the feature and setup steps and the orders of every state, and its code names workflow states.

| Owns | Does not own | Reads from | Writes for |
|---|---|---|---|
| `state-machine.json`, cursor, transitions, `policy.json`, write guard, shell sniffer, Stop check, simplify, evidence, ledger, independent review; it resolves and prints orders | The workflows and the text of their orders, the facts of a task, spec content, projection into hosts | spec, through `vibe-spec … --json` (soft); orders from the skill of the state's workflow | `inject/flow.json` in the run folder, its provider manifest, its `AGENTS.md` block |

Skill and data live in [`flow/`](../../../../../flow/README.md); the code is `crates/vibe-flow`. The skill explains the cursor and how to repair it. It is no route, and `/flow` prints the status.
