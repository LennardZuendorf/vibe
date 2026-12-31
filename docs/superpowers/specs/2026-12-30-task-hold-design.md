# The task flow holds: design

**Goal:** what the first real runs of `/vibe:task` broke is fixed, and it works in a repository without vibe.

## Context

- Serves: D65.
- Constrained by: D61 (a guest leaves no trace).
- Second of three pull requests, after `task-flow`.

## Choices

- **Real runs decide the content.** The list from PR 1 comes first. The other tasks are gaps found while planning.
- **The simplify pass is the gap, not the review.** The review already goes stale on every file that Git does not ignore, lock files and docs included (`tree_is_current`). The simplify pass skips every `.md` except `SKILL.md` (`is_code` in `simplify.rs`), so a changed agent file or skill reference needs no pass. Lock files stay out: they are generated.
- **No eval case yet.** It would need a scorer for finished work and a paid run. It becomes an issue.
- **No `vibe task review`.** `vibe flow review`, `simplify` and `compound` take `--base`.

## Shape changes

- `parts/flow/flows/workflow-surface.md` — which text files need a simplify pass.
- `tech/flow-review.md` — the Stop gate lets the turn end on `human_needed`.
- `tech/cli/cli-store.md` — the payload fingerprints in `targets`.
- `areas/installer.md` — a changed payload reinstalls the plugin.
