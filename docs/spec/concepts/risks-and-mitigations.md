---
type: concept
updated: 2026-12-29
---

# Risks & Mitigations

| Risk | Mitigation |
|---|---|
| An agent ignores the house rules | Free probe shows whether they arrive; tier 1 [evals](../tech/evals.md) show whether they are followed. |
| vibe adds cost and no result | Trials show it can match the plain agent, not beat it. `cont-cold` and `recall` compare both arms. If memory does not win, it is simplified. |
| A guest repository is polluted | The footprint check is zero-tolerance: one vibe path, ignored or not, fails the release. Only the design and plan of a task may lie there, excluded in the clone and never committed. |
| Private notes leak into a pull request | Guest state never enters the repository. `adopt` moves it only when you ask. |
| Private memory is lost in a throwaway cloud session | Open. Needs a home outside the machine, decided with the store work in M3. |
| Autopilot does more than it should | No push credentials for the worker, the leash, at most 3 fix rounds. Sandbox and branch protection where they exist. |
| A run reports success it did not achieve | vibe runs the checks on the exact change, and a fresh reviewer reads it. |
| Evals are flaky or drift with the model | Run 3, extend to 10. Records name the model and host; a changed model means a new baseline first. |
