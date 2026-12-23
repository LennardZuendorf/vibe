---
type: concept
updated: 2026-12-23
---

# Autopilot

You type one command with a task, leave, and come back to a checked result or one clear question. Rule: [D62](../../../decisions/d62-autopilot-on-a-leash.md). **Status:** planned for M4. This file keeps its old name so links stay valid.

## A run

1. **Workspace.** One worktree on its own branch, outside the repository. For a multi-repository task, `vibe task start` already makes one worktree per repository ([task workspaces](../../../tech/cli/cli-worktree.md)).
2. **Questions first.** Real ambiguity is asked before the work starts. Smaller assumptions are written down and shown with the result.
3. **Work.** vibe launches the host with the work order. The host's own loop does the work.
4. **Checks.** vibe runs the check command itself and records the result against the exact change.
5. **Review.** A fresh, read-only reviewer reads the change ([review](../../../tech/flow-review.md)).
6. **Fix.** Findings and failed checks go back to the worker, at most 3 times.
7. **Result.** vibe leaves a local branch, or pushes and opens a draft pull request. The leash decides.
8. **Follow up.** On a draft pull request, vibe watches CI and the comments of AI reviewers. Real problems go back to step 6, inside the same limit. A comment is a claim to check, not an order.
9. **Park.** If a run cannot finish, it stops with one question and keeps its work. Your answer resumes it.

## The leash

| Repository | A run may end at |
|---|---|
| Work repository, the default | a local branch |
| On your own list | a draft pull request |

Never: force-push, deploy, delete data, widen permissions. There is no auto-merge in 1.0. A draft becomes ready for review only when the repository's own rules ask for it and you have accepted the result.

The worker holds no push credentials, so vibe is the one that pushes. A permission list is not enough: in a test, a denied `git push` still went through inside a script. Withheld credentials stop accidents, not a determined process.

## What exists today

- `vibe task start|list|status|remove|archive` ([D54](../../../decisions/d54-task-workspaces-and-the-full-vibe-cli.md)). `start` prints the next step and does not launch the host.
- Independent review.

## First host

Claude Code. The unattended profiles for Codex and OpenCode are not verified. Work is tracked in [#139](https://github.com/LennardZuendorf/vibe/issues/139), [#106](https://github.com/LennardZuendorf/vibe/issues/106) and [#138](https://github.com/LennardZuendorf/vibe/issues/138).
