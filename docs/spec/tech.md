---
type: hub
scope: technical
children: [tech/ci.md, concepts/architecture-overview.md, concepts/cross-tool-contracts.md, concepts/engine-module-boundaries.md, concepts/risks-and-mitigations.md, platform/layers.md, platform/file-layout.md, platform/adapter-contract.md, tech/contracts.md, tech/rust.md, tech/spec.md, tech/cli.md, tech/evals.md, tech/flow-review.md, tech/flow-review-summary.md, tech/milestone-spec-feature-contract.md]
updated: 2026-12-29
---

# vibe — Technical Architecture

**Planned (D65, D66):** the two layers and the task facts are not built yet; today the Tasks concern manages worktrees and flow also delivers features.

Vibe is one product with four concerns, kept apart by narrow interfaces
([D52](decisions/d52-one-product-four-concerns.md)); part and tech notes say
"tool" for "concern". Memory (spec) owns documents, feature artifact backends and
validation. Flow owns the state machine, its cursor, evidence and review. Steering
owns the house rules and their projection into every host. Tasks (cli) owns the
facts of a task. Host adapters carry all four.

On top of them stand four workflows: `task`, `quick`, `strategy` and `config`. They
call the infrastructure, never the other way round
([D66](decisions/d66-flow-is-the-engine.md), [layers](platform/layers.md)).

The session you work in does the work
([D53](decisions/d53-one-orchestrator-session-guided.md)). vibe starts a process
itself for an independent check and, from M4, for an autopilot worker
([D62](decisions/d62-autopilot-on-a-leash.md)). When an agent stops is fixed by
[D59](decisions/d59-the-request-is-the-approval.md).

The product ships as one `vibe` binary on one release train, installed by the
POSIX `install.sh` bootstrapper and wired into each agent by `vibe install`, with
one embedded plugin payload per agent family
([D52](decisions/d52-one-product-four-concerns.md), [installer](areas/installer.md)).
The `vibe` crate is the only crate that embeds `vibe-spec` and `vibe-flow`; core
depends on neither. Shell and JS fallbacks remain until their replacements are proven. Build
order lives in the [product milestones](concepts/product-milestones.md).

## Concepts

- [Architecture Overview](concepts/architecture-overview.md) — the component graph
- [Contracts](concepts/cross-tool-contracts.md) — four versioned contracts
- [Engine Module Boundaries](concepts/engine-module-boundaries.md) — the core crate and its limits
- [Risks & Mitigations](concepts/risks-and-mitigations.md) — risk table

## Platform

- [Layers](platform/layers.md) — workflows, infrastructure and what each part owns
- [File Layout](platform/file-layout.md) — repo tree and what a target repo receives
- [Adapter Contract](platform/adapter-contract.md) — hooks per platform and shim discovery

## Contracts per part

- [Spec Framework Contract](parts/spec/concepts/spec-framework-contract.md)
- [Vibe Flow Contract](parts/flow/concepts/flow-contract.md)
- [Spec feature backend contract](tech/milestone-spec-feature-contract.md)

## Branch Documents

| Document | Covers |
|---|---|
| [tech-contracts.md](tech/contracts.md) | Payload, marker grammar, provider manifest, spec JSON — schemas, examples, exit codes, versioning. |
| [tech-rust.md](tech/rust.md) | Workspace, crates, behaviour tests, distribution. |
| [tech-spec.md](tech/spec.md) | Root discovery, migration, OpenSpec interchange, strictness, subagents, hooks. |
| [tech-cli.md](tech/cli.md) | The `vibe` binary, the task command, the global store and the status screen. |
| [ci.md](tech/ci.md) | CI jobs, the change rules and where tests go. |
| [evals.md](tech/evals.md) | How agent behaviour is measured: tiers, cases, baseline, exit criteria. |
| [flow-review.md](tech/flow-review.md) | Independent review. |
| [flow-review-summary.md](tech/flow-review-summary.md) | What a review says and draws about a change. |
