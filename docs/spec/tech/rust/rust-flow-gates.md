---
type: tech
applies:
  - "crates/vibe-flow/**"
  - "flow/state-machine.json"
  - ".vibe/run/flow/**"
updated: 2026-12-29
---

# Machine teeth: the transition check and the ledger

**Planned (D66):** drivers are not built, and `/flow` still wraps `vibe flow state set`.

F7 adds legal-`next` enforcement and `--confirm` on gated edges, the shared
transition checker and the ledger append. Both halves are in: `state set`
asks the one transition check (`Machine::check_transition`) before it writes —
the target must name a state, must be in the current state's `next`, and a
`gates` edge needs `--confirm`; a state with a driver moves only through that
command, which asks the same check; `idle` is legal from every state, a corrupt
cursor degrades to `idle`, and a refusal writes nothing. Every accepted write
appends one `transition` event to `.vibe/run/flow/ledger.jsonl`. The callers do
not re-implement the check; `/flow` only prints the status. When the live ledger reaches 5 MB it is rotated to
`ledger.jsonl.1` — one generation kept, any older one replaced — and a fresh
file starts. Rotation runs before the cursor is written, so an append that
cannot be recorded, rotated or not, leaves the cursor where it was.

The ledger also names the Claude Code sessions of a piece of work, for
`vibe reflect`. A `transition` line carries `session` when
`CLAUDE_CODE_SESSION_ID` holds only letters, digits and `-`. The prompt hook
takes the payload's `session_id`, else the variable. While the flow is not
`idle`, it adds one `{ts, kind: "hook", session}` line for a session that no
line since the last move out of `idle` names. That line has no `from` or `to`,
the hook never rotates the ledger, and a failed write is silent.

## Pending F7 remainder

Still pending in F7: executable GSD aliases. The alias table is data, not
executable command support. Its feature aliases point at `vibe task`.

## Ledger contract

`.vibe/run/flow/ledger.jsonl`, `O_APPEND`, rotates to `ledger.jsonl.1` at 5 MB
retaining one generation; kinds `transition | hook | signal` (`transition`
and `hook` are emitted today).

## Pending signals

Pending `Signal`: `{ts, source, kind: progress|blocked|done|drift,
confidence, evidence, state}`; no verdict. `SignalProvider::observe(&Observation)
-> Vec<Signal>`; `RulesProvider` reads Stop/SubagentStop transcript tails.
`ModelProvider` is later opt-in behind feature `model`; core never depends on
signals.
