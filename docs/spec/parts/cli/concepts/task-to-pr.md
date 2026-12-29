---
type: concept
updated: 2026-12-29
---

# Autopilot

**Planned (D62, D65):** nothing of this runs today; autopilot is planned for M4. What exists is the independent review.

You type one command with a brief, leave, and come back to a checked result or one clear question. Rule: [D62](../../../decisions/d62-autopilot-on-a-leash.md). The work itself is the `task` workflow ([D65](../../../decisions/d65-task-runs-end-to-end.md)): autopilot starts the same skill in a session of its own. This file keeps its old name so links stay valid.

## A run

1. **Worktree.** The host makes one worktree on its own branch, outside the repository. vibe does not manage it.
2. **Questions first.** Real ambiguity is asked before the work starts. Smaller assumptions are written down and shown with the result.
3. **Work.** vibe launches the host with the brief and the `task` skill. Starting the run is the plan approval. The host's own loop plans, builds and fixes, and [`vibe task`](../../../tech/cli/cli-task.md) records it.
4. **Checks.** vibe runs the check command itself and records the result against the exact change.
5. **Review.** A fresh, read-only reviewer reads the change ([review](../../../tech/flow-review.md)).
6. **Fix.** Findings and failed checks go back to the worker, at most 3 times in the whole run.
7. **Result.** vibe leaves a local branch, or pushes and opens a draft pull request. The leash decides.
8. **Follow up.** On a draft pull request, vibe watches CI and the comments of AI reviewers. Real problems go back to step 6, inside the same limit. A comment is a claim to check, not an order.
9. **Park.** If a run cannot finish, it stops with one question and keeps its work. Your answer resumes it.

## What differs from a task you sit with

| | Your session | Autopilot |
|---|---|---|
| Plan approval | you, once, or waived in the brief | starting the run |
| Push and pull request | the session | vibe, because the worker holds no push credentials |
| May end at | a pull request ready to merge | what the leash allows |

## The leash

| Repository | A run may end at |
|---|---|
| Work repository, the default | a local branch |
| On your own list | a draft pull request |

Never: force-push, deploy, delete data, widen permissions. There is no auto-merge in 1.0. A draft becomes ready for review only when the repository's own rules ask for it and you have accepted the result.

A permission list is not enough: in a test, a denied `git push` still went through inside a script. Withheld credentials stop accidents, not a determined process.

## First host

Claude Code. The unattended profiles for Codex and OpenCode are not verified. Work is tracked in [#139](https://github.com/LennardZuendorf/vibe/issues/139), [#106](https://github.com/LennardZuendorf/vibe/issues/106) and [#138](https://github.com/LennardZuendorf/vibe/issues/138).
