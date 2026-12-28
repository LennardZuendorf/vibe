---
type: question
updated: 2026-12-28
---

# Tension: model judges in evals

[Evals](../tech/evals.md) says "There are no model judges in 1.0". The reflect design
(`docs/superpowers/specs/2026-12-28-reflect-design.md`) needs one: a model judges whether a
session followed each workflow's requirements.

[D63](../decisions/d63-behaviour-is-proven-by-evals.md) scores finished work and not which
skill was loaded. The design keeps that: verdicts are reported and never decide a pass.

**Proposed ruling:** allow a model judge for adherence reports only. A pass stays decided by
the repository's state.
