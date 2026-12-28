---
type: decision
updated: 2026-12-28
---

- **D40 — The vibe CLI is the front door (v0.5).** One `vibe` binary is the entry point and owns what spans the concerns: tasks, shared configuration and installation. Supersedes D18's "no umbrella" clause; [D52](d52-one-product-four-concerns.md) later made it one product. Live contract: [the vibe binary](../tech/cli/cli-binary.md).

- **Amended 2026-11-29 (D54).** `vibe` now also links `vibe-flow` and `vibe-spec` in-process and adds `vibe flow ...` beside `vibe spec ...`; the task capability ships as `vibe task start|list|status|remove|archive`. `vibe-spec` and `vibe-flow` stay as links to `vibe`. See [D54](d54-task-workspaces-and-the-full-vibe-cli.md).

- **Amended by [D65](d65-task-runs-end-to-end.md):** the workspace verbs of `vibe task` are removed. `vibe task` records the state of a task instead.
