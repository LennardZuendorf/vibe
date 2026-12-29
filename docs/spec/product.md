---
type: hub
scope: product
children: [concepts/story.md, concepts/how-vibe-works.md, concepts/carrier-model.md, concepts/requirements.md, concepts/product-principles.md, concepts/target-user.md, concepts/non-goals.md, parts/spec/spec.md, parts/flow/flow.md, parts/cli/cli.md, areas/contracts-schemas.md, areas/installer.md]
updated: 2026-12-29
---

# vibe — Product

You brief a colleague. It knows how you work, in any repository, with any agent
you use. It finishes the job, proves it, and picks up tomorrow where it stopped
today.

vibe is a thin layer around the agents you already use. It is built for four
wants: installed once and present everywhere, workflows instead of tools, any
repository, and autopilot. You decide on direction, on anything destructive, and
on what leaves your machine.

Most of this is planned. The [product milestones](concepts/product-milestones.md)
say what arrives when, and 1.0 is one task on autopilot.

## Concepts

- [Story](concepts/story.md) — the promise and the four wants
- [How vibe works](concepts/how-vibe-works.md) — the two layers, kinds of work, guest, adopted and autopilot, trust
- [Requirements](concepts/requirements.md) — what 1.0 must meet
- [Product Principles](concepts/product-principles.md) — how choices are made
- [Carriers and hosts](concepts/carrier-model.md) — files, verbs and hooks; supported hosts
- [Target User](concepts/target-user.md) — who it is for
- [Non-Goals](concepts/non-goals.md) — what vibe will not be

## Parts

Parts keep their folder names and map to concerns ([D52](decisions/d52-one-product-four-concerns.md)). Steering has no part folder: it is the global store and its projection.

- [spec](parts/spec/spec.md) — Memory: durable planning memory
- [flow](parts/flow/flow.md) — Flow: the state machine every workflow stands on
- [cli](parts/cli/cli.md) — the task command, shared configuration, autopilot

## Areas

- [Contracts](areas/contracts-schemas.md) — versioned schemas and golden fixtures
- [Installer](areas/installer.md) — bootstrapper and host setup

Build order lives in [plan.md](plan.md).
