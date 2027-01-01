# AGENTS.md — `spec/` (Vibe Spec half)

Scoped guide for working **inside `spec/`**, the bundled spec framework. The
repo-root [`AGENTS.md`](../AGENTS.md) is canonical; this file only adds what is
local to this half. Read the root guide first.

## What lives here

Markdown skills and agents, and two model harnesses. The
`vibe-spec` binary (`crates/vibe-spec/`) does the work the skills call. Ships to
targets as `.agents/skills/spec/`.

| Path | Role |
|---|---|
| `SKILL.md` | Skill router — entry point the agent loads |
| `feature.md` | Guide for fallback feature authoring |
| `reference/` | Templates + per-doc authoring references |
| `agents/` | Claude Code agents (`spec-promoter.md`, `spec-scout.md`, `spec-validator.md`, `spec-consolidator.md`) |
| `tests/` | `evals/` and `pressure/`, run by hand against a model — **source-only, never ships** |

## Working here

- Bash MUST use `set -euo pipefail`; MUST be shellcheck-clean.
- Do not hardcode the repo root by counting `../` hops — self-locate by upward
  marker search (`docs/spec` / `.git`).
- `tests/` and this `AGENTS.md` are pruned by `install.sh` on copy — they are
  contributor artifacts, not part of the shipped skill.
- Skill prose follows the authoring standard in the repo's tech spec: a rule lives
  in one file, a description says when to use the skill.

## Verify

```bash
cargo test -p vibe-spec                  # the vibe-spec binary
cargo test -p vibe-spec --test shipped_docs   # the skill's templates and examples validate
cargo test -p vibe --test frontmatter         # skill and agent frontmatter, links
bash spec/tests/pressure/run.sh          # pressure harness; needs the claude CLI
```
