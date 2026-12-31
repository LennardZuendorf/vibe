---
type: decision
updated: 2026-12-31
---

- **D8 — Lessons split.** Lesson format lives in the spec skill bundle; read-on-entry and tag-scan live in flow.
  - **Amended 2026-12-31.** The lesson format moves from the spec skill to the `memory` skill, which also owns lesson lookup, capture and cleanup ([design](../../superpowers/specs/2026-12-28-compound-knowledge-design.md)).
  - **Cleanup writes.** `vibe memory move|merge|retire` may change lessons outside a flow, only after the user approves the list. Direct edits stay under the write policy. `policy.json` judges a path and a flow state and cannot express this, so it is unchanged.
  - **Status:** not built.
