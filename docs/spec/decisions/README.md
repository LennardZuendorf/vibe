---
type: hub
updated: 2027-01-02
---

# Decisions

Index of the live decisions; each is its own note in this folder. A replaced decision is deleted and listed under [Retired](#retired).

- [D8 — Lessons split](d8-lessons-split.md)
- [D12 — Orders in the skill](d12-orders-in-the-skill.md)
- [D15 — Content is data](d15-content-is-data.md)
- [D16 — Injection is trigger-classed](d16-injection-is-trigger-classed.md)
- [D19 — Rust, static, zero runtime deps](d19-rust-static-zero-runtime-deps.md)
- [D20 — Contracts are the only coupling](d20-contracts-are-the-only-coupling.md)
- [D21 — `.vibe/` is the per-repo directory](d21-vibe-is-the-per-repo-directory.md)
- [D22 — Provider payload contract](d22-provider-payload-contract.md)
- [D24 — Managed-block grammar v1, per owner](d24-managed-block-grammar-v1-per-owner.md)
- [D26 — Hook shim and discovery](d26-hook-shim-and-discovery.md)
- [D27 — The writer is the gate](d27-the-writer-is-the-gate.md)
- [D28 — Ledger + advisory signals](d28-ledger-advisory-signals.md)
- [D33 — Spec root and discovery](d33-spec-root-and-discovery.md)
- [D34 — Document model](d34-document-model.md)
- [D35 — Strictness ratchet](d35-strictness-ratchet.md)
- [D36 — Spec subagents are real platform agents](d36-spec-subagents-are-real-platform-agents.md)
- [D39 — Doctrine stays](d39-doctrine-stays.md)
- [D40 — The vibe CLI is the front door (v0.5)](d40-the-vibe-cli-is-the-front.md)
- [D41 — Worktree lifecycle (v0.5), superseded by D65](d41-worktree-lifecycle-v0-5.md)
- [D42 — Global spec space (v0.5)](d42-global-spec-space-v0-5.md)
- [D44 — Layered spec layout](d44-layered-spec-layout.md)
- [D45 — Superpowers-first feature layer](d45-superpowers-first-feature-layer.md)
- [D46 — Promote, then delete](d46-promote-then-delete.md)
- [D47 — Router + tooth](d47-router-tooth.md)
- [D48 — Global store and harness projection (v0.5)](d48-global-store-and-projection.md)
- [D49 — The spec root stays the durable owner](d49-the-spec-root-stays-the-durable-owner.md)
- [D50 — Unit-row forms are artifact-scoped, and no rows is an answer](d50-unit-row-forms-are-artifact-scoped.md)
- [D51 — The words task and unit, and independent review (v0.5)](d51-the-task-is-the-work-unit.md)
- [D52 — One product, four concerns](d52-one-product-four-concerns.md)
- [D53 — One orchestrator session, guided not replaced](d53-one-orchestrator-session-guided.md)
- [D54 — One full `vibe` CLI (v0.5)](d54-task-workspaces-and-the-full-vibe-cli.md)
- [D55 — Two spec tools with an `op` discriminator, closed by `close`](d55-two-spec-tools-with-ops.md)
- [D56 — The spec is context; features conform to it](d56-the-spec-is-context.md)
- [D57 — Claude Code on the web installs through `--claude-cloud`](d57-claude-code-cloud-install.md)
- [D58 — Installed once, present everywhere](d58-present-everywhere.md)
- [D59 — The request is the approval](d59-the-request-is-the-approval.md)
- [D60 — Workflows, not tools](d60-workflows-not-tools.md)
- [D61 — A guest leaves no trace](d61-a-guest-leaves-no-trace.md)
- [D62 — Autopilot on a leash](d62-autopilot-on-a-leash.md)
- [D63 — Behaviour is proven by evals](d63-behaviour-is-proven-by-evals.md)
- [D64 — One status screen](d64-one-status-screen.md)
- [D65 — A task runs end to end](d65-task-runs-end-to-end.md)
- [D66 — Orchestrator first, roles from instructions](d66-orchestrator-first.md)
- [D67 — Debug is diagnosis only](d67-debug-is-diagnosis.md)
- [D68 — Flow is infrastructure, workflows are the skills](d68-flow-is-infrastructure.md)
- [D69 — instruct injects root rules](d69-instruct-injects-root-rules.md)

## Retired

Git keeps the text of each. D1 to D7 and D9 to D11 were removed earlier.

| No | Title | Replaced by |
|---|---|---|
| D13 | Carrier split | D18, then [D52](d52-one-product-four-concerns.md) |
| D14 | One JS engine | [D19](d19-rust-static-zero-runtime-deps.md) |
| D17 | The gate lives in the writer | [D27](d27-the-writer-is-the-gate.md) and [D59](d59-the-request-is-the-approval.md) |
| D18 | Three tools, no umbrella | [D40](d40-the-vibe-cli-is-the-front.md) and [D52](d52-one-product-four-concerns.md) |
| D23 | Budgets keep today's numbers | [D58](d58-present-everywhere.md) |
| D25 | Hook ownership | [D48](d48-global-store-and-projection.md) and [D58](d58-present-everywhere.md) |
| D29 | TUI and recorded workflows | [D64](d64-one-status-screen.md) for the screen. Recorded workflows were never built |
| D30 | Port with frozen oracles, hard units first | [D63](d63-behaviour-is-proven-by-evals.md) |
| D31 | Instruct tiers | Never built. [D58](d58-present-everywhere.md) |
| D32 | Sources and sync | Never built. [D58](d58-present-everywhere.md) |
| D37 | Packaging: the tool directory is the plugin | [D48](d48-global-store-and-projection.md) |
| D38 | One installer, three release trains | [D52](d52-one-product-four-concerns.md) |
| D43 | Instructions sharing via the global tier | [D58](d58-present-everywhere.md) |
