---
type: decision
updated: 2026-12-29
---

- **D27 — The writer is the gate.** `vibe-flow state set` enforces `next` and `--confirm`; `/flow` calls the same check, and the status screen only reads ([D64](d64-one-status-screen.md)). No `--force`. **Amended by [D59](d59-the-request-is-the-approval.md):** this covers planned features and strategy. Direct requests have no gate and no cursor.

- **Amended by [D65](d65-task-runs-end-to-end.md) and [D66](d66-flow-is-the-engine.md):** a task stands on the same machine, but only `vibe task` moves its phases, from facts. It records the approval in your words.
