---
type: decision
updated: 2026-12-29
---

- **D36 — Spec subagents are real platform agents.** Two spec agents (`spec-promoter`, `spec-health`) with explicit frontmatter and write paths, registered on both Claude Code and OpenCode; `spec-interviewer` and `spec-tracer` retire in favour of superpowers brainstorming and writing-plans. **Amended by [D65](d65-task-runs-end-to-end.md):** four task agents join them, and an install delivers native agent files to Claude Code only; elsewhere the session hands their text to a normal subagent ([subagents](../tech/spec/spec-subagents.md)).
