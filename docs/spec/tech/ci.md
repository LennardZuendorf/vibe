---
type: tech
applies:
  - ".github/workflows/**"
  - "scripts/check.sh"
  - "scripts/changes.sh"
  - "Taskfile.yml"
updated: 2026-12-25
---

# CI and tests

CI runs only what the changed files can affect. Each job of `ci.yml` calls
`scripts/check.sh <name>`, and `task <name>` runs the same thing locally.

| Job | Runs |
|---|---|
| `changes` | the change rules and their own test |
| `spec` | strict validation and drift, with the validator built from this source |
| `lint` | fmt, clippy `-D warnings`, `cargo-deny` on the pinned 1.88 toolchain, shellcheck, actionlint |
| `test` | the workspace tests on stable Linux, plus the installer, release-script, verdict and status screen suites |
| `test (macos)` | the same, only when OS-facing code, the status screen or the build changed |
| `e2e` | `eval/probe` |
| `ci` | the one check a ruleset requires; fails unless every picked job passed |

`weekly.yml` runs the OpenSpec validator, the Homebrew install check and the advisory audit.
Release workflows are in [Distribution](rust/rust-distribution-ci.md).

## Change rules

`scripts/changes.sh` serves CI and `task check`. A rule names what may be **skipped**, so a
forgotten path costs time and never safety. No rule, a failed comparison or a manual run
selects everything. A deleted file also runs `spec` and the prose tests, because it can break
a link. A new top-level folder needs a rule and a case in `scripts/changes.test.sh`.

## Where tests go

| Kind | Place |
|---|---|
| Rust unit and integration tests | `src/` and `tests/` of the crate |
| Shell suites for the installer, the release scripts and the status screen (`status-screen.test.sh`; the screen and its suite select `test (macos)`) | `tests/*.sh` |
| Literal behaviour transcripts | `tests/behaviour/` |
| Runs with a real agent | `eval/` |

Name a test after the behaviour it covers. Prose that ships to users may have tests for its
rules; do not pin other docs wording, source text or the shape of CI.
