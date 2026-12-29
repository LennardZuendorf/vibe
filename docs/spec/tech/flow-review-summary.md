---
type: tech
applies: ["crates/vibe-flow/src/review/summary.rs", "crates/vibe-flow/src/review/pr.rs"]
updated: 2026-12-29
---
# Review summary and pull request diagram
**Planned (D65):** `vibe task pr` is not built; today every posting needs your yes to the exact text.
Parent: [tech](../tech.md). Related: [flow review](flow-review.md).

A review says what the change does and, on request, draws how it flows. None of this changes a finding, a stage, the verdict or the exit code.

## Summary
- S-2 may answer `summary` (`did`, `points`) for its worktree. S-1 may answer `unrelated`: what the change carries that the requirement does not ask for. They become `parts` and `unrelated` in `latest.json`, and "What this change does" in `report.md`.
- A missing or malformed field is left out. It never causes a retry. When an answer is not JSON at all, the retry asks S-1 and S-2 to leave these fields out.
- They stay out of the stage reports that S-3 reads.
- Limits, cleaning and drawing live in `review/summary.rs`. Reading a stored result applies them again.

## Diagram (`--diagram`)
- One more agent per worktree runs after the verifiers and before the live tree is read. It gets 1 attempt and at most 300 seconds. Any failure is a note in `diagrams`.
- Its brief holds the diff, the changed files, the sensitive paths and the branch-point instructions. It holds no finding, requirement, commit message or other worktree.
- It answers participants and messages as data. vibe writes all Mermaid syntax, generates the ids, and keeps only ASCII letters, digits, space and `. _ , ( ) / : -`. A diagram outside the limits is dropped whole.
- `commit` is the commit its scratch copy is. It is absent when anything was laid over the copy, or when the checkout is sparse. With a `commit`, the diff is made between two commits and reads no working file.
- When the branch point of that commit is no longer the run's, no agent starts.
- Reuse: a request with the flag takes only a run made with it. Such runs do not count toward `runs_per_feature`.

## `review pr-section <run> --head <commit>`
- It prints the diagram as a section for a pull request description; `--body <file>` prints that description with the section replaced or appended. It starts no agent and makes no network call. Exit 0, 2 for a refusal, 3 for an unreadable run; stdout is empty unless it exits 0.
- The section holds the diagram, the short commit and fixed text. Summary, findings, verdict, labels, notes and paths never enter it.
- It refuses a diagram without a `commit` or with another one than `--head`, a run store Git tracks, an ambiguous worktree, and an empty `--body` file.
- It replaces a section only when every line still has the shape vibe wrote, and refuses when a marker or a code fence leaves doubt. Every byte outside the section is kept.
- Limits: a generated section quoted in an HTML comment or `<pre>` counts as real, and one appended after an unclosed `<!--` or `<pre>` does not render.

## Posting
The agent posts, with the user's own `gh`, only when asked for that pull request and after the user's own yes to the exact text. The steps are in the `review` skill. For the pull request of a task, the plan approval is that yes, and `vibe task pr` prints the text, with the diagram when there is a flow to show. Escaping cannot stop a reviewer from writing something false, or something it read on the machine, into a name or a message: the user's look at the section is the guard.
