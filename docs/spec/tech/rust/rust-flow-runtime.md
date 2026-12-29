---
type: tech
applies:
  - "crates/vibe-flow/**"
  - "crates/vibe-signals/**"
  - "flow/state-machine.json"
  - ".vibe/run/flow/**"
updated: 2026-12-29
---

# Flow runtime: current source and pending targets

**Planned (D61, D65, D66):** the run folder outside a guest repository, the missing-family rule, and orders in each workflow's own skill are not built.

Rust Flow implements cursor and policy operations, Guard and Stop hooks, legal
transitions with explicit confirmation, and the local ledger. F8 adds
`orders`, `doctrine`, `doctor`, `emit`, `init` and `render agents-md` for the
payload, provider manifest and managed block.
`policy check` refuses with exit 1; `decide` preserves exit 2.

## Leftovers of the v2 runtime

The guided workflow and the versioned v2 cursor are removed
([D62](../../decisions/d62-autopilot-on-a-leash.md)). A repository can still
hold their files. Records under `.vibe/run/flow/runs/` are ignored. A cursor
with a `v` field is refused by every reader with one line; Guard and Stop pass.
`state set idle` moves both to `retired-<time>/` and deletes nothing.

## Repo-local layout

`FlowPaths` owns discovery: `--root` → `CLAUDE_PROJECT_DIR` → `VIBE_ROOT`
→ nearest `.vibe/` or `.git` ancestor → cwd. Data discovery is
`--vibe-dir` → `.agents/flow` when present → `.agents/skills/vibe`.
A state family missing from the repository's machine comes whole from the binary:
states, gates, write rules and orders.
The run folder is `.vibe/run/` in an adopted repository. A repository with no vibe
block, `.vibe/spec.json`, spec root, machine or cursor of its own is a guest: there it is a
folder per checkout in vibe's state folder, and an idle cursor counts as no flow.
The [flow contract](../../parts/flow/concepts/flow-contract.md) specifies
absence-only cursor/evidence fallback, physical confinement and diagnostics.

## Current skill contracts

The flow skill has one `SKILL.md`. The orders of a state are a block in the skill that the
machine links for it: `task`, `quick`, `strategy` or `config`.
Doctrine is ≤1120 bytes; each order block is ≤400 bytes and their average
is ≤275 bytes. The style summary is ≤220 bytes and the AGENTS template
is ≤110 lines. Executable checks live in
`crates/vibe-flow/tests/state_machine.rs`.

## Pending targets

Signals, a TUI and playback were never built and are not planned. The writer-gate and
ledger target decisions remain [D27](../../decisions/d27-the-writer-is-the-gate.md) and
[D28](../../decisions/d28-ledger-advisory-signals.md).
`.planning/` is read-only context and never authoritative state.
Receipts use freshness.
A project can select a
linear machine subset through `.vibe/flow.json` `{"machine":"<path>"}`,
falling back to its own machine. That is a target, not current runtime.
