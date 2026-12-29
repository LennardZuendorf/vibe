---
type: concept
updated: 2026-12-29
---

# Vibe Flow Contract

**Planned (D65, D66):** today `feature` stands in place of `task`, with its own phases and a ship gate, and the cursor is in the repository everywhere.

The cursor is `flow/state.json` in the run folder: `.vibe/run/` of an adopted repository, else
a folder per checkout in vibe's state folder ([flow runtime](../../../tech/rust/rust-flow-runtime.md)):

```json
{
  "flow": "idle | setup | strategy | task | quick",
  "phase": "idle | detect | apply | brainstorm | spec | planning | building | reviewing | pr | triage | fix | verify",
  "feature": null,
  "updated": "2026-06-02T00:00:00Z"
}
```

For a task, `feature` holds its slug. `state-machine.json` defines each `<flow>.<phase>` state's
skill, role, driver, delegates, write surface, exit predicate and legal `next`; edge-keyed `gates`
name the two human approvals: a task's plan and the strategy direction.

**Source behavior:** the writer validates the target state name and saves
atomically. Rust writes the new cursor; active JS and shell readers/writers
prefer it once present, with the legacy cursor retained as a read fallback.
An invalid new cursor or ancestor never selects legacy state. Commands report
malformed/degraded state. Fallback requires established absence below valid,
searchable ancestors; directory listing permission is unnecessary.
Stop scans scoped NUL-delimited Git paths and escapes control bytes in diagnostics.
Cursor writes refuse pre-existing links that resolve outside the physical
project root. Stop prefers receipts in `.vibe/run/flow/evidence/`; it uses a
legacy receipt only when the corresponding new receipt is absent. A stale or
invalid new receipt or ancestor cannot fall back to an older location. Only
established absence below valid searchable ancestors selects legacy evidence.
Receipts need regular-file metadata, not read permission or parsed contents.
The receipt is `quick.md`; a task has none and no Stop check. Stop also blocks when Git
tracks anything under `.vibe/run/flow`, or the receipt itself. A receipt with a
`run:` key must match that review run and be `passed`; without one, only the
freshness rule applies ([review](../../../tech/flow-review.md)).

`vibe-flow state set` enforces legal `next` edges, requires `--confirm` at the strategy
gate and refuses a state with a driver. `vibe task` passes the same check with its recorded
approval. The ledger records every move ([transition check](../../../tech/rust/rust-flow-gates.md)).

CLI usage errors exit 1, not hook block status 2. Spawned policy verdicts
remove trailing newlines only; leading whitespace never becomes a verdict.
Persisted numbers and true still name evidence receipts; containers use compact
JSON. Null, false and an empty string are unnamed. Numeric zero names a receipt.
The cursor writer still accepts only strings or null.
