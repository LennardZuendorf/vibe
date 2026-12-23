---
type: hub
updated: 2026-12-22
---

# Spec

Start with [product.md](product.md): what the product is for and who uses it. Then read [tech.md](tech.md) for architecture and constraints, [design.md](design.md) for design principles, and [plan.md](plan.md) for current direction and delivery.

## What each folder holds

| Folder | Holds |
|---|---|
| `decisions/` | One note per architecture decision, indexed with the retired ones by [decisions/README.md](decisions/README.md). |
| `concepts/` | Current concepts: story, principles, requirements, milestones, architecture and hosts. |
| `tech/` | Technical contracts and implementation notes, grouped as `cli/`, `spec/`, `rust/` and `contracts/`, and the [evals](tech/evals.md). |
| `features/` | In-flight fallback features only. Absent when there are none. |
| `parts/` | Per-part hubs for `spec/`, `flow/` and `cli/`. |
| `areas/` | Cross-cutting areas: the installer, its lifecycle, and contracts and schemas. |
| `platform/` | Host surface rules: adapter contract, file layout and layers. |
| `questions/` | Open tensions between a feature and a rule. Absent when there are none. |

## No history here

The spec says what is true now and what is planned. A finished feature leaves its durable facts in these notes, and its own documents are deleted ([D46](decisions/d46-promote-then-delete.md)). Git and the [changelog](../../CHANGELOG.md) keep the history.
