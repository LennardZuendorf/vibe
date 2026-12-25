---
type: decision
updated: 2026-12-25
---

# D64 — One status screen

**Decision:** bare `vibe` opens one full-screen, read-only status screen in a terminal.

- *What it shows.* Every task on this machine: its flow state, the progress of its plan and
  what waits for you. Piped output prints the same rows as text.
- *What it never does.* It moves no cursor and changes no repository. The writer stays the
  gate ([D27](d27-the-writer-is-the-gate.md)).
- *Dependencies.* `ratatui-core`, `ratatui-crossterm` and `crossterm`, in the `vibe` crate
  only. `foldhash` may use the Zlib licence; no other crate may.
- *Finding folders.* vibe keeps a list of the folders where a cursor moved, in the state
  dir. It is disposable and no second project registry. There is still no disk scan.

**Why:** you run many local sessions at once. A printed list gives no details and no live view.

**Instead of:** a printed list only, or a band and a web page beside Claude Code.

The screen is part of the CLI, so the [non-goal](../concepts/non-goals.md) "no UI beyond its
CLI" stands. Reverses D29 for the screen; recorded workflows stay unbuilt. Amends
[D19](d19-rust-static-zero-runtime-deps.md) and [D42](d42-global-spec-space-v0-5.md).
