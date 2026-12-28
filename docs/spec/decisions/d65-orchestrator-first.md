---
type: decision
updated: 2026-12-28
---

# D65 — Orchestrator first, roles from instructions

**Decision.**

- **Orchestrator first, in every skill.** The main agent dispatches subagents (debug, fix, review), accepts their results and moves the cursor. Subagents do the work.
- **Agents choose from instructions.** Any repository may have its own preferences for agents and models. Repository instructions win.
- **vibe ships only role defaults.** Every dispatch still sets the model explicitly.

| Role | Default | For |
|---|---|---|
| orchestrator | the session model | dispatch, accept, move the cursor |
| worker | mid tier, e.g. Sonnet or Sol/Terra, per host | the work |
| light | Haiku or cheaper | mechanical work and log sorting |
| strong | e.g. Opus | after a failed attempt, and hard work |

- **The shared review is the exception.** It keeps its own model mapping and stays strong. It is one engine, `vibe flow review` (same command as `vibe review`), used by `feature.verify` and `quick.verify`. Today on Claude it runs reviewers on opus and the verifier and diagram on sonnet; on Codex and OpenCode it passes no model ([review](../tech/flow-review.md)).

**Amends** [D53](d53-one-orchestrator-session-guided.md): the orchestrator does not do the work itself.
