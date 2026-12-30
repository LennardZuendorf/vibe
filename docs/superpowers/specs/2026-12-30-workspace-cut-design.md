# Cut the workspaces: design

**Goal:** `vibe task start|list|status|archive|remove` and all code behind them go. Folders that people already have keep working and lose nothing.

## Context

- Serves: D65 ("No workspaces": the host or the agent makes worktrees). Constrained by: D42 (never scan the disk), D56 (the spec is context), D59 (a stop only when data would be lost).
- Supersedes D41 and the workspace parts of D51 and D54. Last of three pull requests, after `task-flow` and `task-hold`.

## Approach
- **Delete, do not replace.** `crates/vibe/src/workspace/` is 6,097 lines, its own test files 5,281. No new worktree command.
- **Kept, because others use it:** reading worktrees through Git and reading the flow ledger (status screen, doctor). The status screen keeps its other sources: the project registry, `<state>/seen`, the current folder and `git worktree list`.
- **Rejected:** keep `archive` for one more release (it is most of the code, and it deletes code, see below); a `vibe` command that moves old folders (new code for a one-time job that one Git command does).

## Upgrade path

"Run `vibe task archive` first" is wrong. In 0.10.0 it refuses mid-flow. Set to `idle` it runs, saves only spec files, and deletes uncommitted code, ignored files and `brief.md`.

- **Before the upgrade: nothing to do,** idle or mid-flow. The upgrade touches no folder.
- **Go on in place.** `vibe flow`, `vibe spec` and `vibe status` never needed the five verbs. A mid-flow folder can be finished where it is; `vibe flow compound` refuses there, as before, and prints the steps by hand.
- **Or take a repository out** with `git worktree move`. It keeps staged, uncommitted, untracked and ignored files, mid-flow too. `git worktree remove` is only for finished work: it refuses changed and untracked files but silently deletes ignored ones. If Git refuses the move (submodules, another disk), nothing changed: go on in place.
- **`vibe doctor` prints these commands** for each old folder that still exists, for one release.
- **`<store>/workspaces.json`:** only `vibe doctor` reads it, for that release. Nothing else reads it; vibe never writes or deletes it. `<store>/archive/` and old lock files stay too.

## Shape changes
- `decisions/README.md` — titles of D41, D51 and D54
- `decisions/d40-the-vibe-cli-is-the-front.md` — the task verbs are gone
- `decisions/d41-worktree-lifecycle-v0-5.md` — superseded by D65
- `decisions/d42-global-spec-space-v0-5.md` — `workspaces.json` is no registry any more; nothing merges the global lessons
- `decisions/d51-the-task-is-the-work-unit.md` — keeps the words task and unit, and the review rule
- `decisions/d54-task-workspaces-and-the-full-vibe-cli.md` — keeps "One full CLI"
- `decisions/d65-task-runs-end-to-end.md` — the workspaces are removed
- `concepts/architecture-overview.md` — what Tasks own
- `concepts/how-vibe-works.md` — what Tasks are
- `parts/cli/cli.md` — no task worktrees
- `parts/cli/concepts/task-to-pr.md` — autopilot makes its own worktree
- `platform/layers.md` — the Tasks row
- `tech.md` — what Tasks own; the CLI row
- `tech/cli.md` — note list
- `tech/cli/cli-binary.md` — the section Task workspaces goes
- `tech/cli/cli-degrade-testing.md` — the workspace rules go
- `tech/cli/cli-registry.md` — only the remembered folders, and the old store file
- `tech/cli/cli-status.md` — no workspace rows
- `tech/cli/cli-worktree.md` — deleted
- `tech/flow-headless-review.md` — no `vibe task review`
