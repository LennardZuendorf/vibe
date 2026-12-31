---
type: tech
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-31
---
# Folders vibe knows

`<store>` is `~/.config/vibe`, or `VIBE_STORE`; `<state>` is `~/.local/state/vibe`, or `VIBE_STATE`.

## Remembered folders

The status screen finds tasks without scanning the disk ([D64](../../decisions/d64-one-status-screen.md)): from the vibe-spec project registry (`<store>/spec/registry.json`), `<state>/seen/`, the folder it runs in, and `git worktree list` for each repository found.

`<state>/seen/<hash>.json` names one folder whose cursor moved. `<hash>` is the vibe-core FNV hash of the canonical path.

```json
{"v":1,"path":"/abs/api-login","seen":"<RFC3339 UTC>"}
```

- **Not a registry.** It is a list of hints. Deleting it loses nothing else, and a file that cannot be read is skipped. A file is a note only when its name is the hash of its `path`. A linked `seen` is not used.
- **Writer.** `vibe`, after a successful `state set` through `vibe flow` or the `vibe-flow` link. `vibe-flow` itself never writes to a per-user directory. A failed write never fails or reports on the move. No lock is taken.
- **Clean-up.** The writer drops notes older than 90 days, by their own time. It never looks at a remembered folder: a dead mount would block the move, and an unmounted drive would lose its tasks. A missing folder gives no row until it is back.
- **Uninstall.** `vibe uninstall` removes the notes with the last host's records, or when nothing is installed, under the state lock. Files that vibe did not write stay, and then the directory stays too. A failure here is reported and does not stop the uninstall.
- **Never listed:** the home directory and `/`.

## Old task folders

An older vibe made task folders and listed them in `<store>/workspaces.json` ([D65](../../decisions/d65-task-runs-end-to-end.md) removed them). For one release, only `vibe doctor` reads that file. Nothing else reads it, and vibe never writes or deletes it; `<store>/archive/` and old lock files stay too.

For each listed folder that still exists, the text report of `vibe doctor` says:

- vibe no longer manages it and deleted nothing; `vibe flow` and `vibe spec` still work in it;
- the `git worktree move` command for each repository in it, which takes the repository out with its uncommitted files;
- its design, plan and brief are in no Git repository, so copy them before you delete the folder.

A file that cannot be read gives one line that names it.
