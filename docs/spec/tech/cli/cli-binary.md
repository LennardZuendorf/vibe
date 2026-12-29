---
type: tech
applies:
  - "crates/vibe/**"
  - "vibe/**"
updated: 2026-12-29
---

# The vibe binary

**Planned (D65):** `vibe task` as described here is not built; today it manages task workspaces. `vibe review` still stands in the help.

`crates/vibe`, bin `vibe`, embeds the shared `vibe-spec` and `vibe-flow` libraries.
These are the only tool-crate edges, enforced by the workspace graph test (`check_graph` allows exactly them; [D54](../../decisions/d54-task-workspaces-and-the-full-vibe-cli.md)), and
concern vocabulary stays out of `vibe-core`. This is the direction of
[D52](../../decisions/d52-one-product-four-concerns.md).

## Implemented source surface

`vibe config` exposes four store operations: `init`, `import-mcp`, `status`, `sync`;
see [Global store and projection](cli-store.md). Top-level commands are `config`,
`install`, `uninstall`, `doctor`, `hook`, `status`, `spec`, `flow`, `task`, `review` and
generated `help`; `config store` and `config hook` do not exist. The installer release
keeps `install`, `uninstall` and `doctor` at the top level (D48 amended); `config
install|uninstall|doctor`, `store` and bare `sync` do not exist and exit 2 before effects.
Bare `vibe config` shows usage and exits 2 without effects.

`vibe review <args>` is a hidden alias of `vibe flow review`. It forwards the whole tail (help and `--` included) to `vibe-flow review`, preferring the sibling binary and relaying its exit code; with neither on `PATH` it exits 1.
Review adds no crate edge: `vibe` already links `vibe-spec` and `vibe-flow`.

Embedded `vibe spec`
needs no peer or Node; `VIBE_SPEC_BIN` is deprecated and ignored. Raw spec arguments preserve OS strings and `--`. Compatibility
`vibe-spec` remains available for installed skills/hooks. Central source delivery
does not change release/installer distribution.

`vibe install` wires six hosts (claude, codex, droid, opencode, hermes, omp) at global
or local scope, and the hooks run through `vibe hook <event> --host <id>`
([installer](../../areas/installer.md), D48 amended). One plugin carries all
hooks ([adapter contract](../../platform/adapter-contract.md)).

## Status screen

`vibe status` and bare `vibe` show every task on this machine, read-only ([D64](../../decisions/d64-one-status-screen.md)). The screen needs stdin and stdout terminals and `TERM` not `dumb`; `--plain` and pipes get a table. With no known folder, bare `vibe` prints the help and exits 2.
Files are read every 2 s and Git every 10 s, off the key loop. Keys come from stdin, not `crossterm::event`, which loops for ever on a closed terminal. The terminal is given back on return, error and panic; `kill` leaves it as it is (`reset` restores it). If you quit while Git hangs, that Git process stays. A folder that does not answer within 2 s is named and keeps its last facts.

## Known guard gaps

`vibe doctor` names these; none is faked away.

- Shell writes are warn-only; the guard blocks edit tools.
- Codex and Droid patch-tool coverage rests on an unverified payload field and fails open.
- Codex hooks need one-time trust in `/hooks`.
- OpenCode has no Stop that can force a continue.
- Hermes Stop (`pre_verify`) fires only after edits, and the hook cwd may differ.
- Hermes and OpenCode show guard warnings only through the relay.

## Task and flow

`vibe task` records one feature and settles its phase ([the task command](cli-task.md)); its code lives in this crate. `vibe flow ...` is a raw passthrough to `vibe_flow::cli::run`, as `vibe spec ...` is ([Projects and MCP](../spec/spec-projects-mcp.md)).
