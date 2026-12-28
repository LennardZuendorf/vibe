---
type: question
updated: 2026-12-28
---

# Tension: model judges in evals

[Evals](../tech/evals.md) says "There are no model judges in 1.0". The eval-feedback design
(`2026-12-28-eval-feedback-design.md`, in the task workspace) wants evals and real sessions to use
the same workflow checks. Code answers most of them. A few need a model, for example whether a
reply was a literal approval.

[D63](../decisions/d63-behaviour-is-proven-by-evals.md) scores finished work and not which
skill was loaded. The design keeps that: check outcomes are reported and never decide a pass.

**Proposed ruling:** a model may answer workflow checks in evals, on these conditions:

- A pass stays decided by the repository's state.
- What code can check, code checks.
- The answer is reported only. It fails no run, gate or release.
- The record names the model. An answer without a cited line counts as `unclear`.

**Blocked until then:** model answers inside evals; those checks stay `unclear`. The check files,
the transcript reader, the code checks, the eval workflow and the local reflect at wrap-up are not
blocked: the local reflect is not an eval.
