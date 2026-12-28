---
type: question
updated: 2026-12-28
---

# Tension — injecting path-matched knowledge

The compound-knowledge design conflicts with four decisions. Strategy settles them.

| Decision | It says | The design needs |
|---|---|---|
| [D58](../decisions/d58-present-everywhere.md) | Hooks add repository facts at session start and one line while work is active. Nothing else is injected | An injection framework: rules that add lessons, note links or a repository's own text at fixed moments, within a budget. No remote source, no command |
| [D44](../decisions/d44-layered-spec-layout.md) | `lessons.md` is one file at the root | An optional `lessons/<topic>.md` folder with a limit on files |
| [D60](../decisions/d60-workflows-not-tools.md) | Loading a skill is no precondition for an edit | An edit is refused once when a `must` lesson was not shown yet. No skill load is asked for |
| [D36](../decisions/d36-spec-subagents-are-real-platform-agents.md) | vibe ships two spec agents | A third agent, `builder`, bundled with `task` |

Proposed: amend D58, D44 and D36, and note in D60 that showing a lesson is not a skill load.
