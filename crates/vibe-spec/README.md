# vibe-spec

The spec tool: root discovery, the layered validator, managed documents, feature and strategy operations, and a local MCP server.

## Develop

```bash
cargo test -p vibe-spec   # this crate's tests
task check   # from the repository root, what a pull request runs
```

## Layout

- Spec root discovery and the spec-less mode marker (`root.rs`, `layered.rs`).
- `validate`: frontmatter, links, required sections, strictness and reachability (`validate.rs`, `check.rs`, `layered.rs`).
- Managed Markdown documents, revisions and transactions (`documents.rs`, `transaction.rs`).
- Feature and strategy operations, promotion, drift and merge scanning (`feature_ops.rs`, `promote.rs`, `drift.rs`, `scan_merges.rs`).
- Lessons, plan queries and trace output (`lessons.rs`, `query.rs`, `trace.rs`).
- The lookup of the notes that cover a path (`lookup.rs`).
- The MCP stdio server, project registry and stored contexts (`mcp/`, `mcp.rs`, `registry.rs`, `context.rs`); `--tools agent` serves only `spec_plan`, `spec_for`, `spec_tick`, `memory_for` and `memory_learn`.
- Migration, reconciliation and OpenSpec import/export (`migrate.rs`, `reconcile.rs`, `openspec.rs`).

## Notes

It depends on `vibe-core` only. `vibe` embeds it behind `vibe spec`; the `vibe-spec` binary is a thin argv/stdio adapter over the same library.

Part of [Vibe Kit](../../README.md); architecture is in the [tech spec](../../docs/spec/tech.md).
