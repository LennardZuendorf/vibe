# Tasks

**One task, one folder, however many repositories it touches.**

`vibe task` creates a Git worktree for each repository, puts them all on one branch and gives the
folder its own brief, spec and flow state. Your main checkouts stay as they are, and an
interrupted task resumes where it stopped.

Part of [Vibe Kit](https://github.com/LennardZuendorf/vibe/blob/main/README.md). Agents read [SKILL.md](SKILL.md).

## Quickstart

Register each repository once, from its checkout:

```bash
vibe spec project init --mode repo-first
```

Then start a task from anywhere:

```bash
vibe task start login-fix --repo api --repo web --brief "Fix the login redirect"
cd ~/vibe-tasks/login-fix && claude
```

## Commands

| Command | What it does |
|---|---|
| `vibe task start <id>` | Creates the workspace. Run it again to resume a start or add a `--repo` |
| `vibe status` | Shows the tasks vibe knows on this machine, also outside workspaces |
| `vibe task list` | Shows every workspace with its state, feature and uncommitted files |
| `vibe task status <id>` | Shows one workspace in detail; `stale` means the flow has not moved for 14 days |
| `vibe task archive <id>` | Saves uncommitted spec files to `~/.config/vibe/archive/<id>/`, then removes the workspace |
| `vibe task remove <id>` | Removes the workspace and keeps the branch |

The branch is `task/<id>` unless you pass `--branch`. `--from` picks the base and `--brief-file`
reads the brief from a file. `list` and `status` take `--json`.

**Before you remove one:** `remove` and `archive` refuse a task that is mid-flow, and a task with a
brief starts in `feature.design`. Run `vibe flow state set idle` in the workspace first.

`remove` then lists uncommitted files, ignored files and the files in `docs/` and `spec/`, and **deletes them
without asking**. Use `archive` to keep designs, plans and specs. Commit any code you want to keep.

## What is in the folder

```text
~/vibe-tasks/login-fix/     # VIBE_WORKSPACES changes the parent
├── AGENTS.md               # generated instructions; CLAUDE.md links to it
├── brief.md                # your brief, when you gave one
├── docs/superpowers/       # the task's designs and plans; in spec/ with a repository named docs
├── spec/                   # other spec files of the task
├── .vibe/                  # the one flow state for the task
├── api/                    # worktree on task/login-fix
└── web/                    # worktree on task/login-fix
```

If a command was killed, its lock stays behind and the next run says so. `vibe doctor` lists such
locks. Check that the process is gone, then delete the lock file.

Design: [task workspaces](https://github.com/LennardZuendorf/vibe/blob/main/docs/spec/tech/cli/cli-worktree.md).
