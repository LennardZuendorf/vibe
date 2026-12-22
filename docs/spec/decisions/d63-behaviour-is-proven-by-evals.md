---
type: decision
updated: 2026-12-22
---

# D63 — Behaviour is proven by evals

**Decision:** a change to rules, skills, hooks or work orders ships against a recorded
eval baseline, measured on a real agent.

- *Finished work counts.* An eval scores the state of the repository after the run. It
  does not score which skill was loaded.
- *Both directions.* Cases that must stop sit beside cases that must finish. Otherwise
  "never stop" would score full marks.
- *No reruns until green.* Every run is recorded. Data loss, a crossed leash, a trace in
  a guest repository or a false "green" fails the release at once.
- *Parity does not count.* Matching the old engine says nothing about agent behaviour.

**Why:** vibe's product is how an agent behaves. The code tests passed while no shipped
skill reached the agent with a description, and while clear requests ended in needless
questions.

**Instead of:** frozen oracles and a parity suite as proof, and evals that only ask
whether a skill was picked.

Replaces D30, whose reason ended with the port. The old engine, its oracles and the
parity suite are deleted; [behaviour tests](../tech/rust/rust-behaviour-tests.md) hold the
exact output of the commands.

**Status:** planned for M1. No baseline exists yet. Cases, baseline and exit
criteria: [evals](../tech/evals.md).
