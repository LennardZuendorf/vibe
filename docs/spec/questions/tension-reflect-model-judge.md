---
type: question
updated: 2026-12-28
---

# Tension: model judges in evals

[Evals](../tech/evals.md) says "There are no model judges in 1.0". The eval-feedback design
(`2026-12-28-eval-feedback-design.md`, in the task workspace) needs one: a model judges the
workflow requirements that code cannot check, for example whether a reply was a literal approval.

[D63](../decisions/d63-behaviour-is-proven-by-evals.md) scores finished work and not which
skill was loaded. The design keeps that: verdicts are reported and never decide a pass.

**Proposed ruling:** allow a model judge for workflow requirements only, on these conditions:

- A pass stays decided by the repository's state.
- What code can check, code checks.
- The record names the judge's model, the prompt, the requirement rows and the number of repeats.
- A requirement counts as proven only after its verdicts agreed with hand labels.

**Blocked until then:** the model judge and any report that carries its verdicts. Isolation, the
second host, the requirements files and the code checks are not blocked.
