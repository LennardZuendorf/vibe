---
type: tech
applies:
  - "crates/**"
  - "Cargo.toml"
  - "rust-toolchain.toml"
  - "deny.toml"
updated: 2026-12-25
---

# Workspace

```text
crates/
├── vibe            # bin: vibe (C0 store/projection and embedded spec entry)
├── vibe-core       # lib, publish = false — internal only
├── vibe-spec       # shared spec lib + compatibility bin: vibe-spec
└── vibe-flow       # shared flow lib + compatibility bin: vibe-flow
```

Tools use `vibe-core` primitives. The sole approved tool-crate edge is central
`vibe -> vibe-spec`; spec vocabulary stays out of core. The workspace graph test
enforces that exception and confines the reviewed rmcp/Tokio dependency closure
to the spec MCP adapter and its central embedding path. It grants no network
transport or async dependency permission to other tools/core.
The status screen ([D64](../../decisions/d64-one-status-screen.md)) adds
`ratatui-core`, `ratatui-crossterm` and `crossterm` 0.29. The same test allows
them for `vibe` alone, with exactly the reviewed features. Those are exact for
the direct declaration; the pinned graph in
`contracts/spec-mcp-dependencies.json` stops silent growth of the rest.
`deny.toml` permits the Zlib licence for `foldhash` and for no other crate.
MSRV remains 1.88, pinned in `rust-toolchain.toml` and `rust-version`, bumped only
at a tagged release and built in CI. `cargo-deny` checks the reviewed dependency
and license graph. No toml, regex or tempfile is admitted. JSON remains
the config format; core holds the shared glob and atomic-write primitives.

Errors: core returns `Result<T, vibe_core::Error>`; no panics on input
(clippy `-D unwrap_used`). Bins map errors to the exit codes in
[tech-contracts.md](../contracts.md).
