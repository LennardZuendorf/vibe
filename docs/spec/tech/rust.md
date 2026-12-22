---
type: hub
applies:
  - "crates/**"
  - "oracles/**"
  - "tests/parity/**"
updated: 2026-12-22
---

# Rust Workspace — Tech

[tech.md](../tech.md)

The Rust implementation: workspace layout, the port from the Node engine and
bash scripts, the hook shim and distribution. The workspace contains `vibe`,
`vibe-core`, `vibe-spec`, `vibe-flow` and `vibe-parity`. The JS engine, shell
shims, oracles and parity suite remain until M1 deletes them
([milestones](../concepts/product-milestones.md)); their notes go with them.

## Notes

- [Workspace](rust/rust-workspace.md) — crates, MSRV, dependency allowlist, errors
- [Shim and discovery](rust/rust-shim-discovery.md) — hook shim and the five-tier binary discovery
- [Oracles and parity](rust/rust-oracles-parity.md) — frozen oracles, the differential harness, glob matching
- [Parity pins and port order](rust/rust-parity-pins.md) — pinned divergences, port order, carried rows
- [Flow runtime](rust/rust-flow-runtime.md) — surface, repo-local layout, skill contracts, pending targets
- [Machine teeth and ledger](rust/rust-flow-gates.md) — the transition check and ledger events
- [Distribution and CI matrix](rust/rust-distribution-ci.md) — cargo-dist targets, installer steps, CI jobs
- [Homebrew tap](rust/rust-homebrew-tap.md) — stable formula, renderer, shared-tap file ownership
