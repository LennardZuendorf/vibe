---
type: decision
updated: 2026-12-31
---
- **D51 — The words task and unit, and independent review (v0.5).**
  - **Vocabulary.** A *task* is one unit of work, a feature or a quick fix. A *unit* is a plan row (`<feature>/n`) the runner dispatches; superpowers plans call the same row a "task". The runtime schema keeps `task_id`, `task_state` and `task-result` until its next version; prose says "unit (schema: `task_id`)".
  - **Review.** Independent review is headless: the Flow writer spawns a fresh read-only reviewer as a check and mints the receipt itself. See [headless review](../tech/flow-headless-review.md).

- **Amended by [D65](d65-task-runs-end-to-end.md).** The `vibe task` verbs and the worktrees, cursors and feature context a task owned are gone.
