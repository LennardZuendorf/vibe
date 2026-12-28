---
type: hub
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-28
---

# vibe CLI — Tech

[tech.md](../tech.md)

The `vibe` binary: shared configuration, installation and task workspaces, all
implemented. Autopilot and the private store per repository are planned
([milestones](../concepts/product-milestones.md)).

## Notes

- [The vibe binary](cli/cli-binary.md) — subcommands, dispatch, installer target
- [Global store and projection](cli/cli-store.md) — store layout, per-harness projection, state, markers (D48)
- [Status rows](cli/cli-status.md) — what the status screen says, and when (D64)
- [Workspace registry](cli/cli-registry.md) — `workspaces.json`, lock order
- [Task workspaces](cli/cli-worktree.md) — `vibe task` start, list, status, remove, archive (D54, removed by [D65](../decisions/d65-task-runs-end-to-end.md))
- [Degrade rules, contracts, testing](cli/cli-degrade-testing.md) — degrade rules, contracts touched, testing posture
