---
type: tech
applies:
  - "crates/vibe/**"
updated: 2026-12-29
---

# Remembered folders

**Planned (D65):** `vibe task` does not move a cursor yet, so only `vibe flow` writes these notes. The screen still reads the workspace registry `<store>/workspaces.json` as well.

The status screen finds tasks without scanning the disk ([D64](../../decisions/d64-one-status-screen.md)): from the spec project registry (`<store>/spec/registry.json`), `<state>/seen/`, the folder it runs in, and `git worktree list` for each repository found. vibe has no registry of its own for tasks.

`<state>/seen/<hash>.json` (`<state>` is `~/.local/state/vibe`, or `VIBE_STATE`) names one folder whose cursor moved. `<hash>` is the vibe-core FNV hash of the canonical path.

```json
{"v":1,"path":"/abs/api-login","seen":"<RFC3339 UTC>"}
```

- **Not a registry.** It is a list of hints. Deleting it loses nothing else, and a file that cannot be read is skipped. A file is a note only when its name is the hash of its `path`. A linked `seen` is not used.
- **Writer.** `vibe`, after a cursor moved through `vibe task`, `vibe flow` or the `vibe-flow` link. The `vibe-flow` crate itself never writes these notes. A failed write never fails or reports on the move. No lock is taken.
- **Clean-up.** The writer drops notes older than 90 days, by their own time. It never looks at a remembered folder: a dead mount would block the move, and an unmounted drive would lose its tasks. A missing folder gives no row until it is back.
- **Uninstall.** `vibe uninstall` removes the notes with the last host's records, or when nothing is installed, under the state lock. Files that vibe did not write stay, and then the directory stays too. A failure here is reported and does not stop the uninstall.
- **Never listed:** the home directory and `/`.
