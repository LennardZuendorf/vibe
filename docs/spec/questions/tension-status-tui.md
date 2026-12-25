---
type: question
updated: 2026-12-25
---

# Tension — a status screen against four recorded rules

Parent: [plan](../plan.md). Raised by the `status-tui` feature design.

The maintainer chose a full-screen, read-only status screen for all local tasks on 2026-12-25,
knowing that it reverses D29 and adds a terminal library. These rules say otherwise today:

| Rule | Says | Needed |
|---|---|---|
| D29 ([retired list](../decisions/README.md)) | A TUI is never built | Allow one read-only status screen |
| [D19](../decisions/d19-rust-static-zero-runtime-deps.md) | Dependencies are allowlisted | Allow `ratatui-core`, `ratatui-crossterm`, `crossterm` in `vibe` only, and the Zlib licence for `foldhash` only |
| [D42](../decisions/d42-global-spec-space-v0-5.md) | No second checkout registry | Allow a disposable list of recently used folders in the state dir |
| [Non-goals](../concepts/non-goals.md) | No UI beyond the CLI | Add the one screen |

Settled in the strategy step, before the feature is built. Delete this note then.
