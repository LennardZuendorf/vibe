---
type: hub
applies:
  - "crates/vibe-spec/**"
  - "spec/**"
  - ".vibe/spec.json"
  - "docs/spec/**"
updated: 2027-01-01
---

# Spec Framework — Tech

[tech.md](../tech.md)

Branch doc for spec discovery, storage, lifecycle, validation and adapters.
The shared Rust library serves central `vibe spec`, compatibility `vibe-spec`
and local stdio MCP. Bundled bash scripts remain legacy flat-root fallbacks.

## Notes

- [Root and discovery](spec/spec-root-discovery.md) — discovery order and superpowers artifact root
- [Migrate](spec/spec-migrate.md) — migrate to docs/spec, population assertion, layered layout
- [OpenSpec interchange](spec/spec-openspec.md) — grammar, mapping table, export and import, lossy list
- [Safety of promote, export, import, check-drift](spec/spec-openspec-safety.md) — fail-closed rules and root discovery
- [Strictness](spec/spec-strictness.md) — levels, registry, allow markers
- [Adherence checks](spec/spec-adherence.md) — layout, budgets, links, names, typed notes, trace
- [Subagents](spec/spec-subagents.md) — promoter, scout, validator and consolidator
- [Hooks](spec/spec-hooks.md) — shim, wiring, validate hooks, router, tooth
- [Setup and commands](spec/spec-setup-commands.md) — setup flags, git hook, OpenCode files, command list
- [Strategy and feature tools](spec/spec-feature-tools.md) — `spec_strategy` and `spec_feature` ops, store resolution, revisions, close and change events
- [Lookup](spec/spec-lookup.md) — `spec for` and `spec_for`: matching, order and answer
- [Projects and MCP](spec/spec-projects-mcp.md) — context, repo-first/global-first storage, reconciliation and local stdio
