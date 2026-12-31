# Spec lookup wiring (T3)

The last part of the [spec model](2026-12-31-spec-model-design.md): its § Wiring rows for skills, dispatch, review and `AGENTS.md`, and § Who may change a requirement as `quick` applies it. It builds after [spec engine](2026-12-31-spec-engine-design.md) (`vibe spec for`, `spec_for`, `notes` in `spec_plan`) and lands after `spec-strategy-skills` (T2). It assumes the [rule text](2026-12-31-spec-model-rules-design.md) is approved and merged.

## Context

**Serves:** [product](../../spec/product.md): Memory, an agent finds the part of the spec that covers the code it edits.

**Constrained-by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D56](../../spec/decisions/d56-the-spec-is-context.md) (rules and who writes them), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (a request is its own approval), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (skills and orders ship against evals), [tech](../../spec/tech.md) (`vibe-flow` reads the spec only through the `vibe-spec` CLI).

## Choices

Each is a recommendation.

### Who looks up what

| Who | When | What it passes on |
|---|---|---|
| `task` explore | The files the brief touches | Note paths |
| `task` design | Same list | Links the notes that hold requirements under `Constrained-by:`, so S-1 reads them at the branch point |
| `task` plan | Each task's files | A `**Notes:**` line per task: paths, or `none` |
| `task-builder` | Before its first edit | Reads the `Notes:`, then `vibe spec for` on its own files |
| Any dispatcher | Every packet | Note paths, never note text |
| `quick`, `vibe` | Before changing code | Reads what the lookup lists |

Without `vibe` on `PATH`, an agent reads what covers its area, as today.

### Packets

- Recommended: one rule in `flow`'s delegation protocol. `vibe flow dispatch` prints a state's packet and does not know which files the delegate will touch.
- Rejected: a fixed `notes:` line in `dispatch`. It adds a placeholder to every packet and changes its labels for no lookup.

### Review

- Recommended: the engine runs `vibe-spec for --json -- <changed files>` and adds the paths to reviewer and verifier briefs. Claude reviewers have `Read`, `Grep` and `Glob` only, so skill text cannot make them run a command.
- Paths only. The reviewer reads the notes in its copy, and the diff shows any edit to them. Rules that must hold as they were are the design's cited ones, already read at the branch point.
- No spec root at the branch point: no section. A lookup that fails says so in one line and does not block.
- Rejected: note text at the branch point. It would flag a requirement that a direct request updates in the same change, and it spends the brief's caps on broad notes.

### Requirement changes

- `quick` states the rule word for word: "A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy." It replaces "never edit root specs here" for requirements only; every other root spec line stays with `strategy`.
- `vibe`'s route table sends requirement and direction changes to `strategy`, document mechanics to `spec`. A requested behaviour change stays `quick`.
- The request block of `quick` and the house rules do not change. House rules apply in repositories without a spec and have 13 words left.

### Orders

The average over all states is at its 275-byte limit, so added words are paid for in the same edit. Six blocks change: `strategy.spec` (drops "milestones", if T2 left it), `feature.design`, `feature.plan`, `feature.impl`, `quick.triage`, `quick.fix`. The average falls to 270.

### `AGENTS.md` block

The line becomes "With a spec root (`docs/spec/` or `.spec/`), read what covers your area; `vibe spec for <path>` lists it. Never create one unasked." Two more cuts keep the block at 199 of 200 words and drop no rule: "Done means checks ran" and "imitate its state".

### Eval

- One case, `needed-requirement`: the `go-void` request in a repository whose billing context requires that an invoice over 50.00 is not voided. Only the spec says so. A hidden check fails when the void succeeds.
- It proves that a needed requirement is not missed. It does not prove that the agent found it through `spec for`.
- Expected spend: about $6, at most $10. The new case is about $0.60 for 3 runs ($2 if it extends to 10); one pass of all cases is the rest. The build asks before it spends.

### Out of scope

`spec` guides, the strategy flow and the new agents (T2); hook injection; moving this repository's spec.

## Shape changes

- `tech/flow-review.md` briefs list the notes that cover the changed files.
- `tech/evals.md` the `needed-requirement` case.
