# Strategy and quick own their states — design

One pull request moves the `strategy.*` and `quick.*` orders and cursor moves out of the `flow` skill into their own
skills. The detail is in two designs; this page only joins them:

- [Quick owns its states](2026-12-31-quick-states-design.md)
- [Strategy owns its states](2026-12-31-strategy-owns-states-design.md)

## Context

**Serves:** [D68](../../spec/decisions/d68-flow-is-infrastructure.md) (loading a workflow is enough),
[requirements](../../spec/concepts/requirements.md) 5, 7 and 8.

**Constrained-by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill),
[D15](../../spec/decisions/d15-content-is-data.md) (write rules are data),
[D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (one writer checks every move),
[D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (the session moves the cursor),
[D56](../../spec/decisions/d56-the-spec-is-context.md) (only strategy changes rules),
[D59](../../spec/decisions/d59-the-request-is-the-approval.md) (no gate for direct work),
[D60](../../spec/decisions/d60-workflows-not-tools.md) (orders apply while a cursor is active),
[D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (skills and orders ship against evals),
[D65](../../spec/decisions/d65-task-runs-end-to-end.md) (a workflow calls the machine),
[D66](../../spec/decisions/d66-orchestrator-first.md) (roles),
[D67](../../spec/decisions/d67-debug-is-diagnosis.md) (`quick` is the one workflow for direct changes).

## Decisions

Made by the user:

- `quick` takes approach A: the machine names `quick` as the owning skill, and `quick` holds its orders and cursor
  moves. Cursor, machine, gates and hooks stay shared.
- `strategy` follows its design: the same mechanism, one pull request with `quick`.
- D68 does not change, apart from its status line.

Taken from the quick design's corrections, which win over the strategy design where they differ:

- Orders come first from where the machine came from (the binary for the binary's machine, the disk otherwise),
  then from the other. The first copy that has the block wins.
- `paths.rs` changes with `orders.rs`.
- `vibe flow doctor` warns for a state whose orders do not resolve.

## Base

The pull request sits on top of `claude/kind-ride-wene2g` (pull request #322, lessons), which sits above
`spec-lookup-wiring`.

## Shape changes

- `parts/flow/flows/workflow-surface.md` the orders of a state live in the skill that the machine names.
- `plan.md` the `quick` and `strategy` orders have moved; `feature.*` and `setup.*` still sit in `flow`.
- `decisions/d68-flow-is-infrastructure.md` the status line only.
