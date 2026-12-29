---
type: decision
updated: 2026-12-29
---

- **D46 — Promote, then delete.** At compound, durable facts from a feature's superpowers artifacts are promoted into the layered spec and lessons; `vibe-spec promote <feature> --done` then deletes the artifacts and refuses if `docs/spec/` is unchanged since the branch base; `check-drift --pre-merge` fails while any `docs/superpowers/**` file remains.
  - **Amended 2026-12-25.** Wrap-up is one command, `vibe flow compound`, which promotes nothing: you still write the facts, and it checks that they were written (the `promote --done` check) and deletes the documents. A feature with no durable fact closes with `--no-facts "<reason>"` instead of a made-up edit, and a change of only blank lines or whitespace no longer counts as a promotion ([workflow surface](../parts/flow/flows/workflow-surface.md)).
  - **Amended by [D65](d65-task-runs-end-to-end.md):** in a task, wrap-up follows a passed review and the pull request feedback, because the review of a fix needs the design. `vibe task finish` does it once, at the very end, with a lesson or the reason there is none, instead of `vibe flow compound`, which stays for quick work.
