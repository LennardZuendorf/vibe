---
type: platform
updated: 2026-12-31
---

# Layers

| Layer | Owns | Carrier |
|---|---|---|
| Memory | The spec root, feature artifacts, lessons, managed instruction blocks, project config | Repo, committed; personal tier in the user store |
| Flow | Cursor and state machine for planned work, evidence, review | The `vibe` CLI |
| Steering | Configuration projection, house rules, injected guidance | The `vibe` CLI and host files |
| Tasks | The status screen: reading Git worktrees, flow ledgers and remembered folders | The `vibe` CLI |
| Core | Root resolution, atomic writes, marker grammar, hook input parsing | Internal to the CLI |
| Contracts | Versioned formats for persisted state, payloads and the host boundary | Schemas and golden fixtures |
| Hosts | Adapters, hook shims, plugin manifests, the installer | Per-host files and the installer |

The first four rows are the concerns of [D52](../decisions/d52-one-product-four-concerns.md). Core, Contracts and Hosts serve all of them. A concern reads another through a narrow interface and never writes its files.

In an adopted repository the Memory row lives in the repository. In a guest repository it lives in the user store ([D61](../decisions/d61-a-guest-leaves-no-trace.md), planned for M2).
