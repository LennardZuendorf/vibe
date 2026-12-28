---
type: concept
updated: 2026-12-28
---

# Non-Goals

- **Not a harness.** vibe has no model loop of its own and no UI beyond its CLI. Autopilot uses the host's loop.
- **Not a replacement for host delegation.** The session uses its host's own subagents. vibe starts a process only for an independent check, or for an autopilot session you asked for.
- **Not a tracker.** A task is one feature in progress, not a backlog item. Backlogs stay in an external tracker.
- **Not a workspace manager.** vibe does not manage worktrees or folders for agents ([D65](../decisions/d65-task-runs-end-to-end.md)).
- **Not a release robot.** 1.0 does not merge, deploy or force-push.
- **Not a sandbox.** Withheld credentials stop accidents, not a determined process.
- **Not the OpenSpec layout or CLI.** vibe uses OpenSpec's requirement and scenario grammar for interchange and keeps its own root and document model.
- **Not a second context budget.** Injected text stays small, so vibe never crowds out the work it serves.
- **Not a disk scanner.** Repositories become known when you work in them, never by a sweep of the file system.
- **Not a product for others.** It is not built for teams, a marketplace or arbitrary agent tooling.
