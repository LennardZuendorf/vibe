---
type: decision
updated: 2026-12-31
---

# D65 — A task runs end to end

**Decision:** the `task` skill takes one feature from a brief to a pull request that is ready
to merge.

- *Workflow and machine.* `task` is the workflow. Flow is the machine underneath: cursor, gates,
  review and wrap-up. A workflow calls the machine, never the reverse. `task` uses the existing
  `feature.*` states and commands.
- *Who works.* The main session orchestrates. Subagents explore, review the plan, build and fix.
  Superpowers and feature-dev give the method. One builder works at a time; work that could run
  in parallel becomes separate tasks.
- *One approval.* You approve plan and shipping with one answer, or waive the question in the
  brief. That covers commits, pushing the task branch, the pull request, answering its comments
  and the wrap-up. It never covers force-push, the default branch, a wider scope or the merge.
- *Findings.* The agent may overrule a review finding with a reason. The pull request shows
  overruled findings first.
- *Ticks.* The agent that saw a step's check pass ticks it, builders included.
- *Documents.* Design and plan always live in `docs/superpowers/`, because agents do not reliably
  put Superpowers files elsewhere. A repository without vibe never gets them committed
  ([D61](d61-a-guest-leaves-no-trace.md)). It also works without a spec root.
- *One wrap-up.* It runs once, last, and saves a lesson or the reason there is none.
- *No workspaces.* The task workspaces of [D54](d54-task-workspaces-and-the-full-vibe-cli.md) are
  removed. The host or the agent makes worktrees. For one release `vibe doctor` helps with the
  folders they left ([folders vibe knows](../tech/cli/cli-registry.md#old-task-folders)).

**Why:** the task skill had shrunk to folder management, and agents already manage worktrees.

**Instead of:** `task.*` states, a set of `vibe task` record commands and a rebuilt flow engine.
They were designed and set aside on 2026-12-30 as too much before one real run. They come back
only if real runs show the need.

Supersedes [D41](d41-worktree-lifecycle-v0-5.md) and the workspace parts of
[D51](d51-the-task-is-the-work-unit.md) and [D54](d54-task-workspaces-and-the-full-vibe-cli.md).
Amends [D53](d53-one-orchestrator-session-guided.md), [D59](d59-the-request-is-the-approval.md),
[D61](d61-a-guest-leaves-no-trace.md) and [D62](d62-autopilot-on-a-leash.md).

**Status:** approved as direction on 2026-12-28, one approval and workflow over machine on
2026-12-29, cut to three pull requests on 2026-12-30. Built in three
pull requests, the first #307; the last removes the workspaces.
