# Strategy owns its states

Status: nothing built. On 2026-12-31 the user chose approach A of the quick states design for both workflows, one pull request for `strategy` and `quick`, and said to go ahead with it. The repository spec move comes later, outside this stack. It amends the [spec model design](2026-12-31-spec-model-design.md), which said "same two states and gate, no new commands". Both of those still hold.

## Context

**Serves:** the maintainer's request, relayed by the coordinating session: strategy and quick "own their states and flows instead of relying on vibe flow infra".

**Constrained by:** D68 (approved as direction on 2026-12-31, in PR #318, not merged): workflow skills hold their procedure, orders and cursor moves; "the machine stays". Also D12, D27, D56, D65.

## What "own" means

The `strategy` skill is complete by itself for the agent that loads it. The cursor, the two states, the human gate, the write rules and the writer stay one machine (D68). The conduct rubric and doctrine stay machine text that hooks deliver.

## Change

One mechanism, shared with `quick`: the machine names the owning skill, and `orders.rs` reads the orders block from that skill.

| Where | Change |
|---|---|
| `flow/state-machine.json` | `skill` of both `strategy.*` states becomes `strategy` |
| `strategy/SKILL.md` | Gains both `vibe:orders:strategy.*` blocks (with `skill=strategy`), all cursor moves (enter, cross the gate with `--confirm`, go back, finish, abort), what counts as approval, and what to do without a delegate. "Hand back to the machine" goes |
| `flow/SKILL.md` | Loses the two order blocks and the strategy procedure. Keeps the state table, the `## strategy` heading with one pointer, and the gate list |
| `vibe/SKILL.md` | The `flow` row and "`flow` takes over once the cursor moves" no longer cover strategy |
| `crates/vibe-flow/src/orders.rs`, `paths.rs` | For a skill other than `vibe`: orders come first from where the machine came from (the binary for the binary's machine, the disk otherwise), then from the other. The first copy with the block wins. `embedded_skill` must answer for a repository's own machine too |

The resolver fix matters: a repository with its own flow data but no `.agents/skills/strategy` would otherwise lose the strategy orders and still exit 0.

**Tests that change:** `state_machine.rs` reads orders from the skill each state names, in the presence and size tests; the average is one byte under its limit, so measure again with the longer `skill=` line. Add: a repository with `.agents/flow` and no `strategy` skill; `strategy/SKILL.md` carries the approval rule and every cursor move; the strategy goldens seed the new skill file.

Unchanged: states, edges, gate, `policy.json`, ledger, status screen, `vibe reflect`.

## Shape changes

- `docs/spec/parts/flow/flows/workflow-surface.md` — where a state's orders live.
- `docs/spec/plan.md` — D68's sentence that orders still sit in `flow`, for strategy.

## Order

One pull request moves `strategy` and `quick` together, because they share the resolver fix and the test helper. It sits on top of the stack:

`main` ← #318 (`debug`, `quick`) ← #317 ← #319 ← `spec-engine` ← `spec-strategy-skills` ← `spec-lookup-wiring` ← this.

For `quick` it moves the three `quick.*` order blocks to `quick/SKILL.md` the same way, starting from the text on #318.

## Proof

- With only `strategy` loaded, `vibe flow orders` in each strategy state prints the block from `strategy/SKILL.md`, in the repository layouts above.
- A transcript test walks idle, brainstorm, gate, spec, idle.
- D63: an eval, or a statement that none ran.

## Approvals

The user chose one pull request for both, stacked on #318, with the three spec pull requests kept apart. Plan and ship are still asked by `task` once the plan exists.

No rule change: D68 already settles it.
