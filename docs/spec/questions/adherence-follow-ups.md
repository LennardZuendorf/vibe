---
type: question
updated: 2026-12-24
---

# Open — what still keeps agents off vibe

Parent: [plan](../plan.md). Settled: [D57](../decisions/d57-claude-code-cloud-install.md) now
has `--local` import `AGENTS.md` from `CLAUDE.md`.

## Hooks (measured 2026-12-24, not built)

| Text | Repo with a spec root | Adopted, spec-less | Guest |
|---|---|---|---|
| "Invoke `vibe`" at session start | yes | **no** | no |
| "Invoke `vibe`" per turn | no | no | no |

- At `idle` the per-turn text says to pick a flow state and warns of drift. It never names the skill.
- A hook cannot change your first message. It can only add context.
- Codex runs no hook until you trust it in `/hooks`. So the files carry the rule; hooks repeat it.

Recommended: send the `vibe:route` block at session start in every adopted repo, and replace the
idle text with one line that says to invoke `vibe`. The second changes
[D58](../decisions/d58-present-everywhere.md), which wants the prompt hook silent at `idle`.

## Other

- Release: 0.9.0 reaches Claude with no skill description and no house rules.
- One way in: M2 step 6 (`vibe go`) is the approved fix for routing.
- 100 other skills: Claude Code drops vibe's descriptions at any length we tried.
- A worktree no task owns shows its own state beside the task's. `vibe flow status` could name
  the task that holds the same feature; it needs a matching rule first.
- `vibe doctor` could flag the retired name `vibe-root` in the store's `AGENTS.md`.
- The usage cases ([evals](../tech/evals.md)) pass 9 of 9 with vibe loaded first, so they can
  no longer show an improvement. Harder ones are needed: long sessions, a large repository,
  many other skills. `eval/run` drives Claude Code only; CI and a second host come later.
- A request often gets two headless reviews where the design asks for one, and each costs money.
