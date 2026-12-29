---
type: decision
updated: 2026-12-29
---

# D65 — A task runs end to end

**Decision:** `task` drives one feature from a brief to a pull request that is ready to
merge. It is a skill, reference files, subagents and a small `vibe task` CLI.

- *What a task is.* One feature in progress in one checkout. Not a folder, not a backlog
  item. A plan row stays a *unit* in the runtime schema.
- *Who works.* The main session orchestrates. Subagents explore, plan, review the plan,
  build and fix. vibe has no loop of its own ([D53](d53-one-orchestrator-session-guided.md)).
  Superpowers gives the method where it is installed. Every step has a fallback
  ([D60](d60-workflows-not-tools.md)).
- *One state machine.* `task` is a workflow on flow's machine, like `quick` and `strategy`
  ([D66](d66-flow-is-the-engine.md)). It has four phases: planning, building, reviewing and in
  pull request. vibe reads the phase from facts: the approval, the plan's ticks, the review and
  the pull request. Nobody sets it by hand.
- *Records what happened.* `vibe task` keeps goal, approval, notes and overruled findings. Each
  command is one event. The record is local and no proof. A task ends with a lesson, or the reason there is none.
- *Works in every Git repository.* Design and plan always live in
  `docs/superpowers/` of the checkout, because agents do not reliably put Superpowers
  files elsewhere. An adopted repository commits them on the task branch, and the last commit
  removes them. In any other one they are never committed ([D61](d61-a-guest-leaves-no-trace.md)).
- *Size.* One builder works at a time. Work that could run in parallel becomes separate tasks.
- *One approval.* You approve the plan once, or waive it in the brief. That covers commits,
  pushing the task branch, a pull request, answering its comments and the wrap-up. The task
  stops only for something that cannot be undone, a change of scope, three fix rounds
  without success, or a review without a clear pass. Merging stays with you.
- *Findings.* The agent may overrule a review finding, a blocking one too. It gives the reason,
  and the pull request and the final report show it first.
- *Never.* Force-push, push to the default branch, deploy, delete data.
- *Ticks.* The agent that saw a step's check pass ticks it, builders included. The session
  checks again and unticks if needed.
- *No workspaces.* vibe creates no worktrees and no task folders. The host or the agent
  does that. A task that spans several repositories is not supported.
- *Pull request.* Its text gives the goal, what was built, how it was checked and the
  decisions, with a chart when there is a flow to show. It starts as a draft and is marked
  ready when it can be merged.

**Why:** the task skill had shrunk to folder management, and agents already manage
worktrees. The guided workflow of 0.9.0 never ran, because it was a runtime with gates that
always refused.

**Instead of:** task workspaces, a second state system beside flow, steps that an agent sets
by hand, and a `vibe` command that drives the agents.

Replaces D41 and D51 and the workspace part of
[D54](d54-task-workspaces-and-the-full-vibe-cli.md). Amends
[D27](d27-the-writer-is-the-gate.md),
[D36](d36-spec-subagents-are-real-platform-agents.md), [D40](d40-the-vibe-cli-is-the-front.md),
[D42](d42-global-spec-space-v0-5.md), [D46](d46-promote-then-delete.md),
[D53](d53-one-orchestrator-session-guided.md), [D56](d56-the-spec-is-context.md),
[D59](d59-the-request-is-the-approval.md),
[D61](d61-a-guest-leaves-no-trace.md) and [D62](d62-autopilot-on-a-leash.md).

**Status:** approved as direction on 2026-12-28. Not built. Until then the shipped
`vibe task` still manages workspaces.
