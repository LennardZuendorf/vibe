---
type: hub
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-29
---

# vibe CLI — Tech

**Planned (D65, D66):** the task command described here is not built. Today `vibe task` manages workspaces.

[tech.md](../tech.md)

The `vibe` binary: shared configuration, installation, the status screen and the task command.
Autopilot and the private store per repository are planned too
([milestones](../concepts/product-milestones.md)).

## Notes

- [The vibe binary](cli/cli-binary.md) — subcommands, dispatch, installer target
- [The task command](cli/cli-task.md) — facts, phases, commands and what blocks (D65)
- [Global store and projection](cli/cli-store.md) — store layout, per-harness projection, state, markers (D48)
- [Status rows](cli/cli-status.md) — what the status screen says, and when (D64)
- [Remembered folders](cli/cli-remembered-folders.md) — how the status screen finds tasks (D64)
- [Degrade rules, contracts, testing](cli/cli-degrade-testing.md) — degrade rules, contracts touched, testing posture
