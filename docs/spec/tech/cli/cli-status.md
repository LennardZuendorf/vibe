---
type: tech
applies:
  - "crates/vibe/src/board/**"
  - "crates/vibe/src/cmd/board.rs"
updated: 2026-12-31
---

# Status rows

What a row of the [status screen](cli-binary.md#status-screen) says. The screen and `vibe status --plain` use the same rows. [Remembered folders](cli-registry.md#remembered-folders) says how folders are found.

**A row** is a checkout or worktree with an active cursor. A folder with an unreadable cursor and a folder that does not answer also get a row. Idle folders are counted, and `a` shows them. Two sessions in one folder share one cursor, so they are one row.

**The plan** is the plan of the cursor's feature, where `vibe-spec` looks for it. A task counts when all its boxes are ticked. With a design but no superpowers plan, the fallback plan counts, although `feature status` shows no rows then. Plans of a global-first project are not read: the row says `plan in store`.

The first match wins:

| Shown | When |
|---|---|
| `No answer` | the folder does not answer, whatever it said before |
| `Approve ship` | `feature.verify`, the receipt says `passed` |
| `Approve plan` | `feature.plan`, the plan has tasks, no change for 2 minutes |
| `Check plan` | the same, with the plan in the store |
| `Review needs you` | the receipt says `human_needed` |
| `Broken` | the cursor is unreadable |
| `Fix findings` | the receipt says `gaps_found` |
| `Quiet 16d` | any other active state, no change for 24 hours |
| the work, for example `Building · 2m` | any other active state |

- **Unknown is not unchanged.** If Git has not answered or more than 200 files changed, the row never says `Approve plan`, `Check plan` or `Quiet`, and shows no age.
- A receipt counts only when it is newer than the last flow move.
- A worktree that Git listed before stays in the list while Git does not answer for its repository.
- The age is the newest of: flow move, plan, design, last commit, changed files. A deleted or renamed file counts with the time of the folder it left. It does not say that an agent is running.
