---
type: decision
updated: 2027-01-02
---

# D66 — Orchestrator first, roles from instructions

**Decision.**

- **Orchestrator first, in every skill.** The main agent dispatches subagents, accepts their results and moves the cursor. Subagents do the work.
- **One exception.** In `quick` the main agent edits a docs-only change or one obvious line itself.
- **One builder.** `task` and `quick` share one `builder` agent. A fix that follows a diagnosis uses it too.
- **Agent and model selection follows explicit user choices for the work, then the repository's instructions, then the defaults below.** Every dispatch sets the resolved model explicitly. Keep each shipped role default in one place. Skills, orders and work agents must not pin a model.

| Role | Default | For |
|---|---|---|
| orchestrator | the session model | dispatch, accept, move the cursor |
| worker | mid tier per host, e.g. Sonnet or Sol/Terra. Prefer Sol for most Strategy worker passes where configured | the work |
| light | Haiku or cheaper | mechanical work and log sorting |
| strong | e.g. Opus | after a failed attempt, and hard work |
| product and user reviewer | Astra 6.3 on Codex, Opus 5.6 on Claude Code, and the highest-performance available model on other hosts | independent product and user review of a plan |

If the selected model for product and user review is unavailable, use the highest-performance model available for that review and disclose the substitution when reporting the review.

- **The shared review keeps its own model mapping** and stays strong. It is one engine, `vibe review` (same command as `vibe flow review`), used by `feature.verify` and `quick.verify`. Today on Claude it runs reviewers on opus and the verifier and diagram on sonnet; on Codex and OpenCode it passes no model ([review](../tech/flow-review.md)).

**Amends** [D53](d53-one-orchestrator-session-guided.md): the orchestrator does not do the work itself.

**Status:** not built. [D65](d65-task-runs-end-to-end.md) ships a `task-builder` and a `plan-reviewer` with fixed
models. The debug build generalises the first. The second, and the model names in the `strategy.*` and `feature.*`
orders, still have to follow.
