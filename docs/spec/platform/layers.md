---
type: platform
updated: 2026-12-29
---

# Layers

**Planned (D65, D66):** today the `vibe` skill routes to both layers alike, flow still delivers features and setup, and `vibe task` manages worktrees.

vibe has two layers ([D66](../decisions/d66-flow-is-the-engine.md)). A workflow takes a request to a finish. Infrastructure holds state, answers a question or enforces a rule, whoever asks.

| Workflow | For | Closes with |
|---|---|---|
| `task` | A planned feature, from brief to mergeable pull request | `vibe task finish` |
| `quick` | A change you asked for outright | `vibe flow compound` |
| `strategy` | Rules, decisions, milestones | `idle`, after strict validation |
| `config` | Install, sync, repository setup | `idle`, or the command's own result |

| Infrastructure | Owns |
|---|---|
| `spec` | The spec root, designs, plans, ticks, lessons |
| `flow` | Cursor, transitions, write rules, orders, simplify |
| `review` | An independent verdict on a change |
| Hooks and MCP | The way into each host: guards, reminders, plan tools |
| Store and run files | Shared instructions and private notes; the local state of one checkout |

- The `vibe` skill routes to workflows only. A review or a question about the spec may be asked for directly.
- Workflows call infrastructure. Infrastructure never names a workflow in code: the machine data gives each state its role and its driver.

## Concerns in the code

The concerns of [D52](../decisions/d52-one-product-four-concerns.md) say who owns which code and files; the layers say who calls whom.

| Concern | Owns | Carrier |
|---|---|---|
| Memory | The spec root, feature artifacts, lessons, managed instruction blocks, project config | Repo, committed; your store otherwise |
| Flow | State machine, cursor, evidence, review | `vibe-flow` |
| Steering | Configuration projection, house rules, injected guidance | The `vibe` CLI and host files |
| Tasks | The facts and phase of a task, the status screen | The `vibe` CLI |

Core, Contracts and Hosts serve all four: root resolution, atomic writes and marker grammar; versioned formats; adapters, plugin manifests and the installer. A concern reads another through a narrow interface and never writes its files.

In an adopted repository the Memory row lives in the repository. In a guest repository it lives in the user store ([D61](../decisions/d61-a-guest-leaves-no-trace.md), planned for M2), except the design and plan of a task, which are local, uncommitted files in the checkout.
