---
type: hub
scope: implementation
covers: milestones, current focus, decisions
children: [concepts/product-milestones.md, tech/evals.md, decisions/README.md]
updated: 2026-12-22
---

# vibe — Implementation Plan

Five milestones lead to several tasks at once; 1.0 is the fourth. The
[product milestones](concepts/product-milestones.md) state each one and its proof.

**Parent specs:** [product.md](product.md), [tech.md](tech.md), [design.md](design.md).

## Current focus

**M1 Honest and light (0.9.x).** Measure first, then remove.

1. The eval set and a recorded baseline ([evals](tech/evals.md)).
2. The known bugs: skill metadata that does not parse, feature review against the real binary, one meaning of "small".
3. Delete guided, the JS engine, the oracles and the parity suite. Their notes go in the same change.

M2 starts when the M1 exit criteria hold.

## Decisions

- [Decisions](decisions/README.md) — one note each, and the retired ones

This plan holds no backlog and no feature status ([D56](decisions/d56-the-spec-is-context.md)).
Issues and `vibe-spec feature status` answer those.

## Retired by this strategy

Deleted in the next commit.

| Feature | Status |
|---|---|
| skill-revision | IN PROGRESS |
| tooling-manifest | IN PROGRESS |

- [delivered-features](concepts/delivered-features.md)
- [design-philosophy](concepts/design-philosophy.md)
- [feature-boundaries](concepts/feature-boundaries.md)
- [information-hierarchy](concepts/information-hierarchy.md)
- [interaction-conventions](concepts/interaction-conventions.md)
- [issue-catalog](concepts/issue-catalog.md)
- [milestone-cli-installation](concepts/milestone-cli-installation.md)
- [milestone-rust-instruct](concepts/milestone-rust-instruct.md)
- [shared-feature-sequence](concepts/shared-feature-sequence.md)
- [spec-vs-implementation](concepts/spec-vs-implementation.md)
- [cli-feature-sequence](parts/cli/concepts/cli-feature-sequence.md)
- [front-door](parts/cli/concepts/front-door.md)
- [vibe-cli-scope](parts/cli/concepts/vibe-cli-scope.md)
- [style-note](parts/flow/concepts/style-note.md)
- [tui-conventions](parts/flow/concepts/tui-conventions.md)
- [phase-map](parts/flow/flows/phase-map.md)
- [instruct-tool](parts/instruct/areas/instruct-tool.md)
- [instruct-contract](parts/instruct/concepts/instruct-contract.md)
- [instruct-feature-sequence](parts/instruct/concepts/instruct-feature-sequence.md)
- [instruct](parts/instruct/instruct.md)
- [resolved-open-items](questions/resolved-open-items.md)
- [resolved-questions](questions/resolved-questions.md)
- [cli-space](tech/cli/cli-space.md)
- [milestone-install-contract](tech/milestone-install-contract.md)
- [milestone-instruct-provider-contract](tech/milestone-instruct-provider-contract.md)
- [spec-openspec-durable-fit](tech/spec/spec-openspec-durable-fit.md)
- [spec-shipped](tech/spec/spec-shipped.md)
