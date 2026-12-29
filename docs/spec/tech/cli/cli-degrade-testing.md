---
type: tech
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-29
---

# Degrade rules, contracts, testing

**Planned (D65):** the rules for `vibe task` and its free walk are not built. Today `vibe task` manages workspaces, with their own refusals and tests.

These rules govern `vibe task` and the global store. Configuration and embedded spec behavior
is in [the binary contract](cli-binary.md); tasks are in [the task command](cli-task.md).

- A host lacks a carrier (hooks, MCP) → the adapter degrades to files and
  `vibe doctor` names the missing capability; no command fails.
- No Git repository, or no branch → `vibe task start` exits 1 with one line that names the fix.
- No superpowers, feature-dev or native subagents → the `task` skill uses its own fallback.
- No GitHub → the task ends with a reviewed branch, and the report says so.
- Global library absent → merged answers equal repo-only answers; absence is
  a clean state, not a warning.
- A registered project points at a moved or deleted path → one warning line, entry
  kept; repair is never a destructive guess.

## Contracts touched

- **Spec JSON v1** gains an additive `global: true` flag on `lessons-for`
  (additive-only within major, per [tech-contracts.md](../contracts.md)).
- **Payload v1, marker grammar v1, provider manifest v1** — unchanged;
  `task` injects through existing channels only.

## Testing posture

The house rules apply: every check asserts its own population, and each refusal gets a
discriminating test that also runs the way out it names. One free test walks a task from `start`
to the second `finish` with public commands only, against a local remote and a scripted
reviewer ([evals](../evals.md)). Every entry point that reads the cursor is tested with a
deliberately stale one. Per-user commands are asserted from a main checkout and two linked
worktrees (#105). Lock-hold and kill-recovery behaviour is proven in-process and with a real
killed process ([lessons](../../lessons.md)).
