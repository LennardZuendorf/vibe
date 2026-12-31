---
type: hub
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-31
---

# vibe CLI — Tech

[tech.md](../tech.md)

The `vibe` binary: shared configuration, installation and the status screen, all
implemented. Autopilot and the private store per repository are planned
([milestones](../concepts/product-milestones.md)).

## Notes

- [The vibe binary](cli/cli-binary.md) — subcommands, dispatch, installer target
- [Global store and projection](cli/cli-store.md) — store layout, per-harness projection, state, markers (D48)
- [Status rows](cli/cli-status.md) — what the status screen says, and when (D64)
- [Folders vibe knows](cli/cli-registry.md) — remembered folders, old task folders
- [Degrade rules and testing](cli/cli-degrade-testing.md) — degrade rules, testing posture
