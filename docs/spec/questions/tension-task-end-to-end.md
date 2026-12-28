---
type: question
updated: 2026-12-28
---

# Tension — `task` end to end against D62, D27, D59, D46 and D56

Parent: [plan](../plan.md). Raised by the design `task-end-to-end` on 2026-12-28. Owner: the maintainer, in strategy.

- [D62](../decisions/d62-autopilot-on-a-leash.md) removed "the guided task-to-PR workflow" and lets only
  autopilot push and open a draft. The request brings an end-to-end `task` back, run by the open session.
  **Proposed:** the ban covers a runtime of vibe's own. A session you work in may push its task branch and
  open a draft pull request when your plan approval names it.
- [D27](../decisions/d27-the-writer-is-the-gate.md) and [D59](../decisions/d59-the-request-is-the-approval.md)
  expect an approval at the gate. The request allows "no approval needed" up front.
  **Proposed:** such words count. The agent passes them with `--confirm --words`, and the ledger keeps them.
- [D46](../decisions/d46-promote-then-delete.md) and [D56](../decisions/d56-the-spec-is-context.md) put the
  wrap-up directly after ship approval. The review of a pull request fix needs the design that the wrap-up
  deletes. **Proposed:** `feature.pr` sits between ship approval and wrap-up.
