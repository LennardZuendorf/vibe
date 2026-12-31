---
type: tech
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-31
---
# Degrade rules and testing

These rules govern the global store and the folders vibe knows.
Current configuration and embedded spec behavior is in [the binary contract](cli-binary.md).

- A host lacks a carrier (hooks, MCP) → the adapter degrades to files and
  `vibe doctor` names the missing capability; no command fails.
- A registered or remembered folder that is gone gives no status row; the entry
  is kept, and repair is never a destructive guess.
- An old `workspaces.json` that cannot be read → one line in `vibe doctor`, no
  failure ([old task folders](cli-registry.md#old-task-folders)).

## Testing posture

The house rules apply: every check asserts its own population; refusal paths get
discriminating tests; per-user commands are asserted from a main checkout and two
linked worktrees (#105). Lock-hold and kill-recovery behaviour is proven
in-process and with a real killed process ([lessons](../../lessons.md)).
