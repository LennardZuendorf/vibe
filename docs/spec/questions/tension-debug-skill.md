---
type: question
updated: 2026-12-28
---

# Tension — a `debug` skill and command

Parent: [plan](../plan.md). Design: [debug](../../superpowers/specs/2026-12-28-debug-design.md).

The maintainer asked for `vibe:debug`. Three recorded rules pull against it. Strategy decides; the feature does not.

| Rule | Conflict | Proposed ruling |
|---|---|---|
| [D60](../decisions/d60-workflows-not-tools.md): no set of skills the agent must pick from | `debug` is a ninth skill | Allow it as the built-in fallback of the `debug` slot and as the "investigate" work order's method. Amend D60 to say so |
| [D59](../decisions/d59-the-request-is-the-approval.md): four reasons to stop | Asking the user to reproduce a bug is a stop outside the four | Name it: a missing observation that only the user can make is not an approval gate |
| [Current focus](../plan.md): M1, "measure first, then remove" | This adds surface | Do the eval cases in M1; build the command after the M1 exit criteria hold |
