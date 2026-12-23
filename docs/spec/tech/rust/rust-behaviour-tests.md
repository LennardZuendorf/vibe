---
type: tech
applies:
  - "tests/behaviour/**"
  - "contracts/**"
  - "crates/vibe-core/**"
  - "crates/vibe-spec/tests/**"
  - "crates/vibe-flow/tests/**"
updated: 2026-12-22
---

# Behaviour tests

A test states the expected value. It never computes it from a second implementation.

`tests/behaviour/{spec,flow}.txt` hold literal transcripts of `vibe-spec` and
`vibe-flow`: the files of a small project, the arguments and stdin of a run, and then
its exact exit code, stdout, stderr and written files. `tests/behaviour/mod.rs` runs them
and documents the format; `cargo test -p vibe-spec --test behaviour` is one half. A line
the transcript does not state fails it. Edit the expected lines by hand when a change is
wanted. Each half also asserts a minimum number of runs, so a parser fault cannot pass.

`crates/vibe/tests/contracts.rs` checks the schemas, fixtures and exit codes in
`contracts/` with the subset validator in `contracts/schema.rs`, and plants defects to
prove that the checks see them.

`crates/vibe/tests/repo_wiring.rs` proves that this repository's own `.claude/` wires the
events the plugin wires, and stays silent without a usable `vibe`.

Two things need Node, because they test what is not Rust: `crates/vibe/tests/shim.test.mjs`
runs the TypeScript shims of OpenCode and OMP, and `tests/openspec/` runs the OpenSpec CLI.
The shim test skips with a message when Node is absent; `VIBE_REQUIRE_NODE=1` makes that
a failure.

## Two glob dialects

`vibe_core::glob::glob_match` is path-aware (`*` stops at `/`) for spec `applies:` globs.
The flow write policy has its own matcher, in which `*` crosses `/`.

## Changed-path scans use NUL output scoped to the project

The Stop gate runs `git -C <root> rev-parse --is-inside-work-tree --show-prefix`, then
`git -C <root> status --porcelain -z -uall -- .`. It parses records by NUL, consumes the
origin field of an `R` or `C` record, strips the prefix and drops entries outside it.
Porcelain v1 paths are relative to the top level, so a scan without the prefix strip misses
every change in a nested project. A stat error other than "not found" blocks (fail closed).
