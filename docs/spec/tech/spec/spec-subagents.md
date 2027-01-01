---
type: tech
applies:
  - "spec/agents/**"
  - "tasks/agents/**"
  - ".claude/agents/**"
  - ".opencode/agents/**"
updated: 2027-01-01
---

# Subagents

Real platform agents. The spec agents run on Claude Code and OpenCode; their
sources live in `spec/agents/`. `build-plugin.sh` maintains the symlink `plugin/agents ->
../spec/agents`. This repo registers them as `.claude/agents/<name>.md`
symlinks into `spec/agents/`. OpenCode files come from `vibe-spec setup
--opencode`.

| Agent | Model | Tools | Writes |
|---|---|---|---|
| spec-promoter | sonnet | Read, Write, Edit, Bash | only under `vibe-spec root`; runs `vibe-spec promote <feature> --dry-run`, then the real `promote` only after an explicit yes; never `--done` |
| spec-scout | haiku | Read, Grep, Glob, Bash | nothing: runs `vibe spec for`, reads the notes, reports what applies |
| spec-validator | sonnet | Read, Grep, Glob, Bash | nothing: `validate --strict`, `check-drift` and the review checklist on a spec change |
| spec-consolidator | sonnet | Read, Write, Edit, Grep, Glob, Bash | only under `vibe spec root`: proposes from `vibe spec tidy`, applies only the approved proposals quoted to it (in `strategy.spec`), leaves what Git cannot restore, never drops a requirement or a decision |

The `task` agents ship from `tasks/agents/` into the Claude plugin and beside the
`task` skill (Claude, Codex, Droid, OMP); a host without named agents gives the
text to a general subagent. Neither starts agents or reaches the user.

| Agent | Model | Tools | Limits |
|---|---|---|---|
| task-builder | sonnet | Read, Write, Edit, Bash, Glob, Grep, Skill | builds one plan task, ticks and commits it (guest path: code only, no ticks); never moves the cursor, pushes, touches a pull request or edits design or spec |
| plan-reviewer | opus | Read, Glob, Grep, Bash | writes nothing; Bash only to read; no commits, ticks or flow commands |

`spec-interviewer` and `spec-tracer` are retired (D36): feature
interviews and plans run through `superpowers:brainstorming` and
`superpowers:writing-plans`.

Each agent file is at most 40 lines. A spec agent has frontmatter `name/description/tools/model`,
a fallback rule (`vibe-spec` missing: reply "vibe-spec binary missing" and
stop), and each writing agent names the spec root as its only write path. None
is a flow delegate.
