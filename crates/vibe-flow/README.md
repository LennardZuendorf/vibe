# vibe-flow

The flow half's core library and the `vibe-flow` compatibility binary: the cursor, the write policy and the 13-state machine.

## Develop

```bash
cargo test -p vibe-flow   # this crate's tests
task check   # from the repository root, what a pull request runs
```

## Layout

- The cursor and the `.vibe/run/flow/` layout (`cursor.rs`, `runtime.rs`, `paths.rs`).
- The state machine (`machine.rs`) and the per-turn orders resolved from the skill each state names (`quick`, `strategy`, else `flow`; `orders.rs`).
- Write policy (`policy.rs`) and the hook gates for prompt inject, file guard, and stop with its evidence receipts (`hook.rs`, `inject.rs`).
- The simplify pass, the receipts a move can ask for and the one-step wrap-up (`simplify.rs`, `requires.rs`, `cmd/compound.rs`).
- The transition ledger (`ledger.rs`) and the conductor surface (`status.rs`, `dispatch.rs`).
- Headless review with gate-bound evidence: `vibe-flow review` (`review/`, `cmd/review.rs`).
- Rendered flow content: the managed `AGENTS.md` block, doctrine and payload (`agents_md.rs`, `blocks.rs`, `doctrine.rs`).

## Notes

It depends on `vibe-core` only. `vibe` embeds it behind `vibe flow`; the standalone `vibe-flow` binary is the same library behind an argv adapter.

Part of [Vibe Kit](../../README.md); architecture is in the [tech spec](../../docs/spec/tech.md).
