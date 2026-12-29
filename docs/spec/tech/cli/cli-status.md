---
type: tech
applies:
  - "crates/vibe/src/board/**"
  - "crates/vibe/src/cmd/board.rs"
updated: 2026-12-29
---

# Status rows

**Planned (D65, D66):** the `task.*` phases and task reviews are not shown yet. Today the screen reads `feature.*` states, says `Approve ship` and `Check plan`, does not read plans of a global-first project, and shows task workspaces.

What a row of the [status screen](cli-binary.md#status-screen) says. The screen and `vibe status --plain` use the same rows. [Remembered folders](cli-remembered-folders.md) says how folders are found.

**A row** is a checkout or worktree with an active cursor. A folder with an unreadable cursor and a folder that does not answer also get a row. Idle folders are counted, and `a` shows them. Two sessions in one folder share one cursor, so they are one row.

**The phase** of a task is computed from its facts ([the task command](cli-task.md#facts-and-phase)). The screen never writes it back.

**The plan** is the task's plan in the checkout; for a project registered in your private store, the store counts only when the checkout has none. A plan task counts when all its boxes are ticked. With a design but no superpowers plan, the fallback plan counts, although `feature status` shows no rows then.

The first match wins:

| Shown | When |
|---|---|
| `No answer` | the folder does not answer, whatever it said before |
| `Approve plan` | `task.planning`, the plan has tasks and no approval, no change for 2 minutes |
| `Review needs you` | the review says `human_needed`, or three fix rounds are used up |
| `Broken` | the cursor or the facts of the task are unreadable |
| `Fix findings` | the review says `gaps_found` |
| `Quiet 16d` | any other active state, no change for 24 hours |
| the work, for example `Building · 2m` | any other active state |

- **Unknown is not unchanged.** If Git has not answered or more than 200 files changed, the row never says `Approve plan` or `Quiet`, and shows no age.
- For quick work, the review is its receipt, which counts only when it is newer than the last flow move. For a task it is the latest review, which counts only while it fits the code.
- A worktree that Git listed before stays in the list while Git does not answer for its repository.
- The age is the newest of: flow move, plan, design, last commit, changed files. A deleted or renamed file counts with the time of the folder it left. It does not say that an agent is running.
