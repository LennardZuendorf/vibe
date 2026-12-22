---
type: area
code:
  - "spec"
  - "crates/vibe-spec"
updated: 2026-12-22
---

# The Memory concern (spec)

Back to [spec](../spec.md).

## Current product

| Piece | What It Owns | Lives In |
|---|---|---|
| `spec` | The spec tree (`docs/spec/`; deprecated `.spec/` still resolves), templates, validators, OpenSpec interchange, two subagents | `spec/`, `crates/vibe-spec/` | <!-- literal -->

Central `vibe spec`, compatibility `vibe-spec` and local stdio MCP share one
Rust application layer.

## Storage and access

- Project registration selects repo-first or global-first storage.
- Repo-first reads/writes follow selected or matching ambient checkout files.
  Otherwise project-only access uses the main checkout's actual branch.
- Global-first keeps complete durable and feature specs outside code repositories.
  The same project/branch shares specs across clones/worktrees; branches stay separate.
- Delayed reconciliation merges proven clean snapshot-bound changes automatically;
  uncertain histories need explicit reconciliation. Conflicts have a CLI/MCP
  resolution lifecycle and never block a code merge.
- Central `vibe spec` and Rust MCP expose equivalent operations through one API.

## Feature boundaries

| Concern | Owns | Does not own | Reads from | Writes for |
|---|---|---|---|---|
| spec | Spec tree, templates, validate/drift/promote/scan/trace, OpenSpec interchange, 2 agents, its own hooks | Cursor, injection, block composition | Nothing | `--json` answers (`root`, `lessons-for`, `plan`, `feature`); its AGENTS.md block |

The spec root owns durable facts in adopted repositories only
([D61](../../../decisions/d61-a-guest-leaves-no-trace.md)).
See [contract](../concepts/spec-framework-contract.md) and
[technology](../../../tech/spec/spec-projects-mcp.md).
