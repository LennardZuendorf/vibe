---
type: question
updated: 2026-12-28
---

# Tension — a task end to end in your session

The [task end-to-end design](../../superpowers/specs/2026-12-28-task-end-to-end-design.md) runs one brief to a reviewed branch in the open session. Native subagents build it. This conflicts with one decision and with the order of the milestones. Strategy settles it. Nothing is approved.

| Rule | It says | The design needs |
|---|---|---|
| [D62](../decisions/d62-autopilot-on-a-leash.md) | It chose autopilot instead of "the guided task-to-PR workflow". "Guided is removed" | A task-to-PR flow in the session, without the 0.9.0 code |
| [D62](../decisions/d62-autopilot-on-a-leash.md) | Early GitHub writes follow the leash: a repository not on your list stops at a local branch | A draft pull request after your yes for that task. No list exists yet |
| [Milestones](../concepts/product-milestones.md) | A brief becomes a checked result only in M4, unattended | The session-run part in M3. Autopilot stays in M4 |
| [Plan](../plan.md) | The focus is M1, then M2 | This part may be built before both close |
| [Evals](../tech/evals.md) | No case takes a brief through plan, build, review and approval | One free and one paid case in the exit criteria of M3 |

Checked, no conflict:

- [D53](../decisions/d53-one-orchestrator-session-guided.md): the session already plans and delegates to native subagents.
- [D36](../decisions/d36-spec-subagents-are-real-platform-agents.md): it fixes the spec agents only, so a builder agent may exist.
- [D54](../decisions/d54-task-workspaces-and-the-full-vibe-cli.md): `task start` still only prints the next step.
- [D55](../decisions/d55-two-spec-tools-with-ops.md): it does not say who ticks a step.
- [D59](../decisions/d59-the-request-is-the-approval.md): planned features keep the plan gate and the ship gate.

Proposed: amend D62, and add the session-run task to M3 with its evals. No new decision. The exact text is in the [strategy draft](../../superpowers/specs/2026-12-28-task-end-to-end-strategy-design.md).
