---
type: concept
updated: 2026-12-22
---

# Product milestones

Back to [the plan](../plan.md). Approved by the owner on 2026-12-22. Issues hold the implementation detail.

| | Version | Done when |
|---|---|---|
| **M1 Honest and light** | 0.9.x | Evals and a baseline exist. Known bugs are fixed. Guided, the JS engine, oracles and parity are gone. |
| **M2 Just do it, anywhere** | 0.10 | House rules and `vibe go` work in any repository, with zero footprint. |
| **M3 Picks up where it left off** | 0.11 | A fresh session continues the work and recalls decisions. Bare `vibe` shows what needs you. |
| **M4 One task on autopilot** | **1.0** | You leave, and return to a checked result or one clear question. Two weeks of real use hold up. |
| **M5 Several at once** | 1.1 | Three tasks in parallel. |

The eval that ends each milestone is in [exit criteria](../tech/evals.md#exit-criteria-per-milestone).

## The tested assumption

On 2026-12-22 a 60-word house rule plus a prototype `vibe go` ran in a repository without vibe: Sonnet, 28 valid runs, $2.20.

| Task | vibe 0.9.0, metadata fixed | Prototype | Plain agent |
|---|---|---|---|
| void feature | 2/4 finished | **10/10**, $0.067 | 3/3 (earlier batch 4/4), $0.086 |
| README updated | 0/2 of finished | **10/10** | 3/3 |
| json feature | 3/3 (prompt said "no questions") | 3/3 | 3/3 |
| repository with its own rules | not run | 3/3, zero footprint | 3/3 |

**What it shows:** the new approach removes the harm and the extra cost.

**What it does not show:** that vibe beats the plain agent. The plain agent passes these tasks too. That proof must come from M3 and M4.

**Limits:** one model, one small repository, and the rule passed through the system prompt, not through a real global file. The "ambiguous request" case had its answer in the repository and must be rewritten. A first batch of 19 runs was invalid, because the prototype script had a quoting bug.
