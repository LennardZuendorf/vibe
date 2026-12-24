---
type: question
updated: 2026-12-24
---

# Tension — Claude Code does not see vibe in a repo with its own CLAUDE.md

Parent: [plan](../plan.md).

**Measured** (Claude Code 2.1.358, stub host, 2026-12-24): in an adopted repo with a plain
`CLAUDE.md`, the `vibe:` block in `AGENTS.md` never reaches Claude. Codex 0.180.0 reads
`AGENTS.md` natively and gets it. The `instructionFiles` option loads it from the user's
settings only; `vibe install --local` writes it into the project's, where it does nothing.
An `@AGENTS.md` line in `CLAUDE.md` works.

**Conflict:** [D57](../decisions/d57-claude-code-cloud-install.md) says vibe does not write an
`@AGENTS.md` block into the user's `CLAUDE.md`, and relies on the option instead.

| Option | Effect | Cost |
|---|---|---|
| A. `--local` adds a marked `@AGENTS.md` region to an existing `CLAUDE.md`, and drops the dead project key | Delivered; visible in the diff; uninstall removes it | Amends D57 |
| B. `--local` sets the option at user scope | Delivered | Changes every repository on the machine |
| C. Keep today's note and `vibe doctor` warning | Nothing written | You add the line in each repo |

**Recommendation: A.** `--local` is already the request to write into the repository.

## Related, not built

- Release: 0.9.0 reaches Claude with no skill description and no house rules, and the cloud
  setup installs it. It also shows `idle` in a task's member checkout, which `main` fixes.
  Recommended: release after this branch merges.
- One way in: M2 step 6 (`vibe go`) is the approved fix for routing. Recommended: build it next.
- 100 other skills: Claude Code drops vibe's descriptions at any length we tried; only the
  house rules and `AGENTS.md` route there.
- No eval case shows that an agent used vibe. A case "adopted repo with its own `CLAUDE.md`"
  would; [D63](../decisions/d63-behaviour-is-proven-by-evals.md) scores finished work, so it
  would be a note on a run, not a gate.

## From a Codex audit of 0.9.0 (2026-12-24)

- A worktree no task owns shows its own state beside the task's. Recommended: `vibe flow
  status` names a task that holds the same feature. It needs a matching rule first.
- A setting for "single-repo features start in a task". Recommended: no; measure the skill
  rule first.
- `vibe doctor` flags the retired name `vibe-root` in the store's `AGENTS.md`. Recommended: yes.
- Task, root and phase at session start: planned as M3 (#274).
- Fresh-session checks on Codex: `eval/run` drives Claude Code only. It needs a Codex arm.
