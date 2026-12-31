---
type: question
updated: 2026-12-30
---

# Tension — a `debug` skill and command

Parent: [plan](../plan.md). Design: [debug](../../superpowers/specs/2026-12-28-quick-debug-design.md).

The maintainer asked for `vibe:debug`. Recorded rules pulled against it. The maintainer has answered each point;
strategy still has to write the last three into the rules. Then this note goes.

| Rule | Conflict | Answer | Written down |
|---|---|---|---|
| [D60](../decisions/d60-workflows-not-tools.md): slots, not skills to pick from | A ninth skill | `debug` is a skill of its own, for diagnosis only | [D67](../decisions/d67-debug-is-diagnosis.md) |
| [D59](../decisions/d59-the-request-is-the-approval.md): four reasons to stop | Asking the user to reproduce a bug is a fifth | Allowed: a missing observation is not an approval gate | D59, D67 |
| D59, status: direct work without a cursor is planned for M2 | `debug` moves through the `quick.*` states | It uses the `quick.*` states now. M2 must then say how `debug` runs without a cursor | D67; the M2 part is open |
| [Current focus](../plan.md): M1, "measure first, then remove" | This adds surface | Build it now, on top of pull request #307 | Open: the plan does not name the exception |
| [D63](../decisions/d63-behaviour-is-proven-by-evals.md): score the repository, not which skill was loaded | The ship condition also counts who did the work | **Tentative** ("i guess"): a condition for shipping this shape, never for a run's pass | Open: confirm, then amend D63 |
