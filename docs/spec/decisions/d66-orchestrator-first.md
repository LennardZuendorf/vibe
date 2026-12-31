---
type: decision
updated: 2026-12-30
---

# D66 — Orchestrator first, roles from instructions

**Decision.**

- **Orchestrator first, in every skill.** The main agent dispatches subagents, accepts their results and moves the cursor. Subagents do the work.
- **One exception.** In `quick` the main agent edits a docs-only change or one obvious line itself.
- **One builder.** `task` and `quick` share one `builder` agent. A fix that follows a diagnosis uses it too.
- **Agents and models come from the repository's instructions.** They win. No skill, order or work agent pins a model.
- **vibe ships only role defaults,** in one place. Every dispatch still sets the model explicitly.

| Role | Default | For |
|---|---|---|
| orchestrator | the session model | dispatch, accept, move the cursor |
| worker | mid tier, e.g. Sonnet or Sol/Terra, per host | the work |
| light | Haiku or cheaper | mechanical work and log sorting |
| strong | e.g. Opus | after a failed attempt, and hard work |

- **The shared review keeps its own model mapping** and stays strong. It is one engine, `vibe review` (same command as `vibe flow review`), used by `feature.verify` and `quick.verify`. Today on Claude it runs reviewers on opus and the verifier and diagram on sonnet; on Codex and OpenCode it passes no model ([review](../tech/flow-review.md)).

**Amends** [D53](d53-one-orchestrator-session-guided.md): the orchestrator does not do the work itself.

**Status:** not built. [D65](d65-task-runs-end-to-end.md) ships a `task-builder` and a `plan-reviewer` with fixed
models. The debug build generalises the first. The second, and the model names in the `strategy.*` and `feature.*`
orders, still have to follow.
