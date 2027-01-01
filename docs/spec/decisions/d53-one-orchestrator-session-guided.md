---
type: decision
updated: 2026-12-30
---

- **D53 — One orchestrator session, guided not replaced.** The session the developer works in is the orchestrator. It plans, delegates to its host's own subagents and talks to the human. Vibe guides it with orders, state, boundaries and gates through the Flow writer, and never runs the work loop itself. **Amended by [D62](d62-autopilot-on-a-leash.md):** this describes a session you work in. When you start autopilot, vibe drives the host's loop. It still has no loop of its own. **Amended by [D66](d66-orchestrator-first.md):** in every skill it dispatches, accepts results and moves the cursor; subagents do the work.
  - **Independent checks are the exception.** Vibe starts a process of its own only for verification and review, because a check is independent only if its author did not run it ([D51](d51-the-task-is-the-work-unit.md), [headless review](../tech/flow-headless-review.md)).
  - **No unattended runner as a goal.** Replaced by [D62](d62-autopilot-on-a-leash.md): one task on autopilot is the goal of 1.0.
  - **Flow records, the session delegates.** Flow records the unit results the session reports as claims, bounds retries, reconciles an interrupted session on resume, and holds the two human gates. **Amended by [D59](d59-the-request-is-the-approval.md):** this applies to planned features only.
  - **Consequence.** The runner milestone becomes guided orchestration: orders, a record of attempts, recovery and gates. Host-confinement proof is needed for independent checks, not for the whole work loop.

- **Amended by [D65](d65-task-runs-end-to-end.md):** a session you work in may push its task branch and open a pull request under the task's one approval.
