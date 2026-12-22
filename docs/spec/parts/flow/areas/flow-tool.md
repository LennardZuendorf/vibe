---
type: area
code:
  - "flow"
  - "crates/vibe-flow"
  - "flow/bin/hook.sh"
updated: 2026-12-22
---

# The Flow concern

| Owns | Does not own | Reads from | Writes for |
|---|---|---|---|
| `state-machine.json`, cursor, orders, `policy.json`, write guard, shell sniffer, Stop check, evidence, ledger, independent review | Spec content, projection into hosts | spec, through `vibe-spec … --json` (soft) | `.vibe/run/inject/flow.json`, its provider manifest, its `AGENTS.md` block |

Skill and data live in [`flow/`](../../../../../flow/README.md); the code is `crates/vibe-flow`. The guided workflow is still in this crate and leaves it in M1 ([D62](../../../decisions/d62-autopilot-on-a-leash.md)).
