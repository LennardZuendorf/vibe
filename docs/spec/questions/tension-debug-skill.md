---
type: question
updated: 2026-12-28
---

# Tension — a `debug` skill and command

Parent: [plan](../plan.md). Design: [debug](../../superpowers/specs/2026-12-28-debug-design.md).

The maintainer asked for `vibe:debug`. Recorded rules pull against it. Strategy decides; the feature does not.

| Rule | Conflict | Proposed ruling |
|---|---|---|
| [D60](../decisions/d60-workflows-not-tools.md): no set of skills the agent must pick from | `debug` is a ninth skill | Allow it as the built-in fallback of the `debug` slot and as the "investigate" work order's method. Amend D60 to say so |
| [D59](../decisions/d59-the-request-is-the-approval.md): four reasons to stop | Asking the user to reproduce a bug is a stop outside the four | Name it: a missing observation that only the user can make is not an approval gate |
| [Current focus](../plan.md): M1, "measure first, then remove" | This adds surface | Do the eval cases in M1; build the command after the M1 exit criteria hold |
| [D63](../decisions/d63-behaviour-is-proven-by-evals.md): score the repository, not which skill was loaded | The ship gate also counts whether the subagent ran and the main agent stayed out | Allow it as a condition for shipping this shape. A run still passes on the repository alone |
| [D59](../decisions/d59-the-request-is-the-approval.md), status: direct work without a cursor is planned for M2 | `debug` moves through the `quick.*` states, and two of its guards sit on their edges | The debug session is the record, not the cursor. Where no cursor runs, the skill skips the state moves, and `end` and the wrap-up are the guards |

## Maintainer's response, 2026-12-28

To a summary that proposed the first three rulings, the maintainer replied: "Sounds good. Design the skills
subagent heavy as usual with the main agent taking a backseat role and a subagent debugging through the skill
instructions (or a skill bundled subagent). Get an Opus review on it."

The last two rows were added after that reply and have no answer yet. The note stays open until strategy
writes the rulings into the decisions.
