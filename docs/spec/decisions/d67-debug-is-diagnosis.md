---
type: decision
updated: 2026-12-30
---

# D67 — Debug is diagnosis only

**Decision.** `quick` is the one workflow for direct changes: triage, fix, verify. `debug` is a separate skill that
only finds the cause. It reproduces the bug, adds logs or probes and proves the cause with evidence. Then the fix and
verify steps of `quick` take over. `debug` has no states of its own.

| State | Who works | Accepted when |
|---|---|---|
| `quick.triage` | the main agent sets the scope; for a defect whose cause is unknown, a `debugger` | the scope and its check are named, or the cause has evidence |
| `quick.fix` | a `builder` ([D66](d66-orchestrator-first.md)) | the tests pass and no probe is left |
| `quick.verify` | the real checks and `vibe review` | the verdict is `passed` |

- **Two ways in:** `/vibe:debug`, and triage in `quick`.
- **Each rule is written once.** `debug` holds no fix, verify or wrap-up step.
- **The debugger may ask you to reproduce** what only you can trigger or see.

**Break-off.** `quick` owns this rule.

| The work | Goes to |
|---|---|
| restores intended behaviour, any size | stays in `quick` |
| is new behaviour that needs a plan, a redesign, or three failed attempts point at the architecture | `task`, after asking the user |
| breaks a recorded decision or needs a new rule | `strategy` |

**Instead of:** debugging inside `quick`, or a `debug` skill that also fixes and so repeats `quick`.

**Amends** [D59](d59-the-request-is-the-approval.md): the two stops above. **Amends**
[D60](d60-workflows-not-tools.md): `debug` is a skill of its own.

**Status:** not built. To be built now, on top of [D65](d65-task-runs-end-to-end.md) (pull request #307, not merged).
