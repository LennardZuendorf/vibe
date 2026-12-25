---
type: tech
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-25
---

# Workspace registry

`<store>/workspaces.json` (`<store>` is `~/.config/vibe`, or `VIBE_STORE`) lists the task workspaces ([worktree lifecycle](cli-worktree.md), [D54](../../decisions/d54-task-workspaces-and-the-full-vibe-cli.md)). It supersedes the planned `repos.json` of C1 (D42 amended): checkouts stay in the vibe-spec project registry (`<store>/spec/registry.json`), and a workspace only references a project by id. There is one checkout registry, not two.

```json
{"v":1,"workspaces":[{"id":"login-fix","root":"/abs/vibe-tasks/login-fix",
  "branch":"task/login-fix","created":"<RFC3339 UTC>","state":"ready",
  "repos":[{"name":"api","project":"<project id>","base":"main",
    "path":"/abs/vibe-tasks/login-fix/api","spec_mode":"repo-first",
    "main_checkout":"/abs/path/to/api"}]}]}
```

- **Strict.** Unknown fields, relative or `..` paths and duplicate ids are errors. A file that fails to parse is never overwritten.
- **State.** `creating` is written before any git work; `ready` after bootstrap. `creating` is reported as `incomplete`.
- **No attach.** A linked worktree resolves to its project through the git common dir, so `start` attaches nothing and `remove` detaches nothing. Removal drops the entry.
- **Cross-repo discovery** stays registry-only: `vibe task list` never scans the disk.

## Locks

| Lock file | Held | Wait |
|---|---|---|
| `<store>/workspace-<id>.lock` | the whole `start`, `remove` or `archive` of that id | about 60 s, then refuse |
| `<store>/workspaces.lock` | one registry read or write | about 2 s, then refuse |

The registry lock is acquired before the file is read, and the write is atomic. Slow git or file work never runs under it. `find_locked` reads an entry and releases at once; `remove` and `archive` re-read under the lock before dropping the entry and stop if it differs (a hand edit). Both locks follow vibe-core: owned by token, never expired by age. A killed run leaves its file; `vibe doctor` lists both kinds (recovery: [worktree lifecycle](cli-worktree.md)).

## Remembered folders

The status screen finds tasks without scanning the disk ([D64](../../decisions/d64-one-status-screen.md)): from the two registries above, `<state>/seen/`, the folder it runs in, and `git worktree list` for each repository found.

`<state>/seen/<hash>.json` (`<state>` is `~/.local/state/vibe`, or `VIBE_STATE`) names one folder whose cursor moved. `<hash>` is the vibe-core FNV hash of the canonical path.

```json
{"v":1,"path":"/abs/api-login","seen":"<RFC3339 UTC>"}
```

- **Not a registry.** It is a list of hints. Deleting it loses nothing else, and a file that cannot be read is skipped. A file is a note only when its name is the hash of its `path`. A linked `seen` is not used.
- **Writer.** `vibe`, after a successful `state set` through `vibe flow` or the `vibe-flow` link. `vibe-flow` itself never writes to a per-user directory. A failed write never fails or reports on the move. No lock is taken.
- **Clean-up.** The writer drops notes older than 90 days, by their own time. It never looks at a remembered folder: a dead mount would block the move, and an unmounted drive would lose its tasks. A missing folder gives no row until it is back.
- **Uninstall.** `vibe uninstall` removes the notes with the last host's records, or when nothing is installed, under the state lock. Files that vibe did not write stay, and then the directory stays too. A failure here is reported and does not stop the uninstall.
- **Never listed:** the home directory, `/`, and the member worktrees of a workspace.
