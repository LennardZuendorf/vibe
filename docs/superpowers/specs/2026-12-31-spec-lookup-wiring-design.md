# Spec lookup wiring (T3)

The last part of the [spec model](2026-12-31-spec-model-design.md): its § Wiring rows for skills, dispatch, review and `AGENTS.md`, and § Who may change a requirement as `quick` applies it. Spec engine (`vibe spec for`, `spec_for`, `notes` in `spec_plan`), `spec-strategy-skills` (T2), the [rule text](2026-12-31-spec-model-rules-design.md) and pull request #318 (`debug`, the shared `builder`) are on the base.

## Context

**Serves:** [product](../../spec/product.md): Memory, an agent finds the part of the spec that covers the code it edits.

**Constrained-by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D56](../../spec/decisions/d56-the-spec-is-context.md) (rules and who writes them), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (a request is its own approval), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (skills and orders ship against evals), [D66](../../spec/decisions/d66-orchestrator-first.md) (one builder, orchestrator first), [D67](../../spec/decisions/d67-debug-is-diagnosis.md) (debug only finds the cause), [tech](../../spec/tech.md) (`vibe-flow` reads the spec only through the `vibe-spec` CLI).

## Choices

Each is a recommendation.

### Who looks up what

| Who | When | What it passes on |
|---|---|---|
| `task` explore | The files the brief touches | Note paths |
| `task` design | Same list | Links the notes that hold requirements under `Constrained-by:`, so S-1 reads them at the branch point |
| `task` plan | Each task's files | A `**Notes:**` line per task: paths, or `none` |
| `builder` (`task` and `quick`) | Before its first edit | Reads the `Notes:` or the dispatched paths, then `vibe spec for` on its own files |
| Any dispatcher | Every packet | Note paths, never note text |
| `quick`, `vibe` | Before changing code | Reads what the lookup lists |

Without `vibe` on `PATH`, an agent reads what covers its area, as today.

### Packets

- Recommended: one rule in `flow`'s delegation protocol. `vibe flow dispatch` prints a state's packet and does not know which files the delegate will touch.
- Rejected: a fixed `notes:` line in `dispatch`. It adds a placeholder to every packet and changes its labels for no lookup.

### Review

- Recommended: the engine runs `vibe-spec for --json -- <changed files>` and adds the paths to reviewer and verifier briefs. Claude reviewers have `Read`, `Grep` and `Glob` only, so skill text cannot make them run a command.
- Every review stage and verifier gets them, with or without a feature, looked up per worktree. S-3 too: a shared contract can carry a requirement.
- Paths only. The reviewer reads the notes in its copy, and the diff shows any edit to them. Rules that must hold as they were are the design's cited ones, already read at the branch point.
- A planned feature never edits a requirement: in S-1 any requirement edit in the diff is a finding. Without a feature, a requirement may be updated only by the direct request that states the new behaviour.
- No spec root at the branch point: no section. A lookup that fails says so in one line and does not block.
- Rejected: note text at the branch point. It would flag a requirement that a direct request updates in the same change, and it spends the brief's caps on broad notes.

### Requirement changes

- `quick` states the rule word for word: "A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy." It replaces "never edit root specs here" for requirements only; every other root spec line stays with `strategy`.
- The `builder` does `quick`'s fix (D66), so its ban on spec edits gets one exception: a direct change may update a requirement whose new behaviour the request states.
- `vibe`'s route table sends requirement and direction changes to `strategy`, document mechanics to `spec`. A requested behaviour change stays `quick`.
- The request block of `quick` and the house rules do not change. House rules apply in repositories without a spec and have 13 words left.

### Orders

The average over all states may not pass 275 bytes and is 273, so added words are paid for in the same edit. Five blocks change: `feature.design`, `feature.plan`, `feature.impl`, `quick.triage`, `quick.fix`. Only the lookup is added: the `debug` hand-off, the `builder` dispatch and "builder ticks its steps" stay. `feature.design` drops "accept: design exists". The average becomes 275.

### `AGENTS.md` block

The line becomes "With a spec root (`docs/spec/` or `.spec/`), read what covers your area; `vibe spec for <path>` lists it. Never create one unasked." Two more cuts keep the block at 199 of 200 words and drop no rule: "Done means checks ran" and "imitate its state".

### Eval

- One case, `needed-requirement`: the `go-void` request in a repository whose billing context requires that an invoice over 50.00 is not voided. Only the spec says so. A hidden check fails when the void succeeds.
- It proves that a needed requirement is not missed. It does not prove that the agent found it through `spec for`.
- The user declined paid evals, so the case is never run: only the free self-test checks its scorer. Nothing shows that the case fails without this change, or that it passes with it.

### Out of scope

`spec` guides, the strategy flow and the new agents (T2); hook injection; moving this repository's spec.

## Shape changes

- `tech/flow-review.md` briefs list the notes that cover the changed files.
- `tech/evals.md` the `needed-requirement` case.
