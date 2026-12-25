---
type: hub
applies:
  - "crates/**"
  - "tests/behaviour/**"
updated: 2026-12-24
---

# Rust Workspace — Tech

[tech.md](../tech.md)

The Rust implementation: workspace layout, behaviour tests and distribution. The
workspace contains `vibe`, `vibe-core`, `vibe-spec` and `vibe-flow`. Nothing in the
build or at run time needs Node.

## Notes

- [Workspace](rust/rust-workspace.md) — crates, MSRV, dependency allowlist, errors
- [Behaviour tests](rust/rust-behaviour-tests.md) — literal transcripts, schema checks, what still needs Node
- [Flow runtime](rust/rust-flow-runtime.md) — surface, repo-local layout, skill contracts, pending targets
- [Machine teeth and ledger](rust/rust-flow-gates.md) — the transition check and ledger events
- [Distribution](rust/rust-distribution-ci.md) — release targets, asset contract, installer steps
- [Homebrew tap](rust/rust-homebrew-tap.md) — stable formula, renderer, shared-tap file ownership
