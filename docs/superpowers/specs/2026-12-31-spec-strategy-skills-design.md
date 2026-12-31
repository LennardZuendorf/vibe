# Spec and strategy skills (T2)

The skill half of the [spec model](2026-12-31-spec-model-design.md): its § The skills, plus the subagent and reference rows of "Scope added on 2026-12-31", which wins. This file records only what that design leaves open. It starts only when D36 and D56 carry the new rule text. It assumes [spec engine](2026-12-31-spec-engine-design.md) (`spec for`, `spec tidy`, `contexts/`, `spec_for`) and the [rule text](2026-12-31-spec-model-rules-design.md), which is not applied yet.

## Context

**Serves:** [product](../../spec/product.md): Memory, durable knowledge an agent can find and keep true.

**Constrained-by:** [D36](../../spec/decisions/d36-spec-subagents-are-real-platform-agents.md) (spec agents, as S0 changes it to four), [D44](../../spec/decisions/d44-layered-spec-layout.md) (layout and budgets), [D56](../../spec/decisions/d56-the-spec-is-context.md) (who changes a rule), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (evals).

## Split between the two skills

`spec` owns what a spec holds: homes, words, guides, lookup, validation. `strategy` owns how it changes and is the only home of that flow: **align** (nothing written), **approve** ("Approve this direction and write it to the spec?"; for a wording fix the request is the approval), **write**. It states the rule word for word:

> A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy.

Same two states and gate. No new command, no state change. Align still delegates `superpowers:brainstorming`. The `flow` contract, the `spec` routing row and the `strategy.literal-approval` check say the wording-fix exception too. Known limit: the code-graded `strategy.brainstorm` check still fails a wording fix, as it does today.

"Code is truth" covers descriptions only; a requirement that disagrees with the code is reported and neither is edited.

## Choices

Each is a recommendation where the model design did not choose.

### Guides

- One guide per home in `spec/reference/`: `product.md`, `contexts.md`, `tech.md`, `decisions.md`, `plan.md`, `design.md`, and `lessons.md` for the lesson format. Each has what belongs, `## Template`, `## Good`, `## Bad`. Concepts sit in `tech.md`.
- Templates are fenced blocks inside the guide, so a rule and its template cannot drift apart. Hub templates use the headings `spec init` seeds. The flat root templates (`templates/{product,tech,design,plan}.md`, `*-topic.md`) are deleted: they ask for feature lists and phases. Flat roots still validate.
- The fallback feature layer keeps its templates and its requirement and unit IDs, because SF11 reads them. Its guidance moves, unchanged, to `reference/feature-docs.md`.
- One example spec root in `spec/reference/example/`: one context, one capability, one decision. A test copies it to a scratch project and runs `validate --strict`.
- One checklist, `spec/reference/review-checklist.md`, used by `spec-validator` and by strategy step 3.

### Agents

No Opus (your constraint). "Read-only" is an order in the prompt, as for `plan-reviewer`: Bash can still write, and the policy hooks guard the spec paths.

| Agent | Model | Tools | Does |
|---|---|---|---|
| `spec-scout` | haiku | Read, Grep, Glob, Bash | Runs `vibe spec for`, reads the notes, answers what applies. Read-only |
| `spec-validator` | sonnet | Read, Grep, Glob, Bash | `validate --strict`, `check-drift`, and the checklist on a spec change. Takes over `spec-health`. Read-only |
| `spec-consolidator` | sonnet | Read, Write, Edit, Grep, Glob, Bash | Runs `vibe spec tidy`, proposes numbered merges, applies only the numbers approved |
| `spec-promoter` | sonnet | unchanged | unchanged |

- Recommended: the validator is Sonnet, although `spec-health` was Haiku, because judging a requirement change is not mechanical. `/spec health` costs more.
- The consolidator works in two dispatches, like the promoter. It never drops a requirement or a decision: it lists their titles before and after and reports a difference as `BLOCKED`. It will not remove a file with uncommitted or untracked content. Rule files are edited inside `strategy.spec`; a blocked write is reported, not worked around.
- None of the four is a flow delegate: the delegate gate stays as it is.
- Claude Code gets the agents from the plugin and `.claude/agents` links; OpenCode from `vibe spec setup --opencode`. Codex and OMP get the files beside the skill, as today.

### Removal

- `spec/strategy.md` goes: format guidance to the guides, flow to `strategy`.
- `spec-health` goes, with no alias. Recommended: setup does not delete a `.opencode/agents/spec-health.md` it wrote earlier; the changelog says to delete it.
- The captured hook payload from `spec-health` is evidence of a real call. It is renamed, not edited.

### Overlap with T3

T3 owns the `vibe`, `quick` and `task` skills and the orders. T2 changes only what would otherwise be wrong: the two `strategy.*` orders, and in `vibe/SKILL.md` the rows that name `strategy.md` or milestones.

### Evals

Paid, so not part of any check. The umbrella check "the reviewer finds planted errors" ships as a source-only fixture and runner under `spec/tests/evals/`. A second optional case checks by code that the consolidator kept every requirement and decision. Each case is about $0.20 per run; both once about $0.40, three times about $1.20. Run only with your yes. A free test holds the consolidator's "never drop" line.

## Shape changes

- `tech/spec/spec-subagents.md` four agents, their tools, models and write paths.
- `tech/spec.md` the subagent link text.
- `tech/spec/spec-setup-commands.md` the OpenCode agent files.
