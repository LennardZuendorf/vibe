---
type: hub
scope: technical
children: [tech/ci.md, concepts/architecture-overview.md, concepts/cross-tool-contracts.md, concepts/engine-module-boundaries.md, concepts/risks-and-mitigations.md, platform/layers.md, platform/file-layout.md, platform/adapter-contract.md, tech/contracts.md, tech/rust.md, tech/spec.md, tech/cli.md, tech/evals.md, tech/flow-review.md, tech/flow-review-summary.md, tech/milestone-spec-feature-contract.md]
updated: 2026-12-31
---

# vibe — Technical Architecture

Vibe is one product with four concerns, kept apart by narrow interfaces
([D52](decisions/d52-one-product-four-concerns.md)); part and tech notes say
"tool" for "concern". Memory (spec) owns documents, feature artifact backends and
validation. Flow owns the cursor for planned work, evidence and review. Steering
owns the house rules and their projection into every host. Tasks (cli) own the
view of every task on the machine; the host or the agent makes the worktrees. Host adapters carry all four.

The session you work in dispatches subagents, which do the work
([D53](decisions/d53-one-orchestrator-session-guided.md),
[D66](decisions/d66-orchestrator-first.md)). vibe starts a process
itself for an independent check and, from M4, for an autopilot worker
([D62](decisions/d62-autopilot-on-a-leash.md)). When an agent stops is fixed by
[D59](decisions/d59-the-request-is-the-approval.md).

Flow is infrastructure. The skills you work with are workflows: each carries its own
orders and cursor moves ([D68](decisions/d68-flow-is-infrastructure.md)).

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

- [Layers](platform/layers.md) — what each layer owns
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
| [tech-cli.md](tech/cli.md) | The `vibe` binary, the global store and the status screen. |
| [ci.md](tech/ci.md) | CI jobs, the change rules and where tests go. |
| [evals.md](tech/evals.md) | How agent behaviour is measured: tiers, cases, baseline, exit criteria. |
| [flow-review.md](tech/flow-review.md) | Independent review. |
| [flow-review-summary.md](tech/flow-review-summary.md) | What a review says and draws about a change. |
