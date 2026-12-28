---
type: decision
updated: 2026-12-28
---

- **D54 — One full `vibe` CLI (v0.5).** The `vibe` binary links every tool crate in-process. Amends D20 and D40.
  - **One full CLI.** The tools stay separate crates and the tool crates never link each other. The `vibe` binary may link `vibe-flow` and `vibe-spec` and call their buffered entry points (`vibe_flow::cli::run`, `vibe_spec::run_cli`), never `run_process`. `vibe flow ...` is a raw passthrough, as `vibe spec ...` is. The workspace graph test (`crates/vibe/tests/workspace_graph.rs`) allows exactly this edge (`EMBEDDED`).
  - **Locks.** vibe-core locks never expire by age.
  - **Workspaces.** Task workspaces were part of this decision and are removed by [D65](d65-task-runs-end-to-end.md). The code still has them until D65 is built.
