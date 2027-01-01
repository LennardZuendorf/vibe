---
type: decision
updated: 2026-12-31
---

- **D36 — Spec subagents are real platform agents.** Four spec agents (`spec-promoter`, `spec-validator`, `spec-scout`, `spec-consolidator`) with explicit frontmatter and write paths, registered on both Claude Code and OpenCode; `spec-scout` finds the notes that apply and `spec-validator` checks the tree and a spec change; neither writes. `spec-consolidator` proposes merges and applies only what you approved, keeping every requirement and decision. `spec-health` becomes part of `spec-validator`. `spec-interviewer` and `spec-tracer` retire in favour of superpowers brainstorming and writing-plans.
