---
type: decision
updated: 2026-12-31
---

# D62 — Autopilot on a leash

**Decision:** vibe may run a brief to a result by driving the host's own loop.

**Scope:** this rules an unattended run: you brief it and leave, and vibe drives the
host. A task in the session you work in follows
[D65](d65-task-runs-end-to-end.md): after your one approval it pushes the task branch
and opens a pull request, on any repository.

- *One run.* One worktree. Checks run by vibe. A fresh reviewer. At most 3 fix rounds.
  Then it is finished, or it parks with one clear question.
- *Credentials.* The worker holds no push credentials. vibe does the push. Permission
  lists were shown not to be a boundary: a denied `git push` still went through when a
  script contained it.
- *Leash.* A work repository stops at a local branch. A repository on your own list
  stops at a draft pull request. A repository that is not on the list is a work
  repository. 1.0 has no auto-merge.
- *After the draft.* Starting a run on a listed repository is the approval to push its
  branch and open the draft. vibe then follows CI and the comments of AI reviewers, and
  fixes what they show within the same limits. A comment is a claim to check. It never
  widens the task or the leash.
- *Out of draft.* Only when the repository's own rules ask for it and you have accepted
  the result. Otherwise the pull request stays a draft.
- *Never.* Force-push, deploy, delete data or widen permissions.
- *Limits, stated plainly.* A worktree isolates work, not power. Withheld credentials
  stop accidents, not a determined process. A sandbox and branch protection are the
  stronger walls, where they exist.

**Why:** you want to brief it, leave and come back to checked work. The host already has
a good loop, so vibe adds what the host lacks: checks it ran itself, an independent
review, and a limit.

**Instead of:** a loop of vibe's own, and the guided recipe of 0.9.0, which is removed.
Early GitHub writes of an unattended run follow the leash.

Replaces the third clause of [D53](d53-one-orchestrator-session-guided.md) ("no
unattended runner as a goal") and amends its first. Independent checks stay. Amends
[D54](d54-task-workspaces-and-the-full-vibe-cli.md): vibe may launch the host itself.

**Status:** planned for M4. Guided leaves the code in M1.
Shape of a run: [autopilot](../parts/cli/concepts/task-to-pr.md).
