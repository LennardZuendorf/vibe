---
type: tech
applies:
  - "spec/agents/**"
  - "tasks/agents/**"
  - ".claude/agents/**"
  - ".opencode/agents/**"
updated: 2026-12-29
---

# Subagents

**Planned (D65):** the four task agents are not built. Only `spec-promoter` and `spec-health` exist, and `vibe flow dispatch` prints the prompt for other workers.

vibe ships six subagents. The session orchestrates and calls them; none of them starts another.

| Agent | Model | May | May not |
|---|---|---|---|
| `spec-promoter` | sonnet | write under `vibe-spec root`; preview with `promote --dry-run`, apply only after an explicit yes | write anywhere else |
| `spec-health` | haiku | read, run validation and drift | write |
| `task-explorer` | haiku | read and search code and spec | write |
| `task-planner` | opus | write the design and the plan | write code, ask you, approve |
| `plan-reviewer` | opus | read the plan with fresh eyes | write |
| `task-builder` | sonnet | write code and tests, commit, tick a step whose check passed | record approval, change the spec, push, open a pull request |

Builders work one at a time. A hook refuses a push, `gh pr`, `vibe task approve` and spec edits from a builder. It stops accidents, not a determined script.

## Delivery

- Sources are `spec/agents/` and `tasks/agents/`. This repository links them as `.claude/agents/<name>.md`.
- `vibe install` delivers native agent files to Claude Code only. On other hosts that get the skills, the session gives the same text to a normal subagent, or does the step itself.
- `vibe spec setup --opencode` writes the two spec agents for OpenCode on request.

Each agent file has the frontmatter `name`, `description`, `tools` and `model`. The spec agents stay within 40 lines, stop with "vibe-spec binary missing" when it is, and the promoter carries the line ``Write only under the directory printed by `vibe-spec root`.``
Feature interviews and plans run through superpowers, or the `task` skill's fallback ([D36](../../decisions/d36-spec-subagents-are-real-platform-agents.md)).
