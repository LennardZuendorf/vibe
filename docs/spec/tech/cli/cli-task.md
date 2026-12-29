---
type: tech
applies:
  - "crates/vibe/**"
  - "tasks/**"
updated: 2026-12-29
---

# The task command (`vibe task`)

**Planned (D65, D66):** nothing of this note is built. Today `vibe task start|list|status|remove|archive` manages task workspaces.

`vibe task` records what happened to one feature in one checkout and says what comes next ([D65](../../decisions/d65-task-runs-end-to-end.md)). It starts no agent. How to work is in the `task` skill.

| Command | Effect |
|---|---|
| `vibe task [--json]` | Shows goal, phase, plan, review and the next action. Records nothing |
| `start <slug> "<goal>"` | Records slug, goal and branch. In a guest repository it adds `/docs/superpowers/` to `.git/info/exclude`. The same slug again resumes a task or reopens an ended one |
| `approve "<words>"` | Records your words for the one open question it names: the plan, one more fix round, a check only a person can do, or going on without a review |
| `note "<text>"` | Records a decision, an assumption or a check for the pull request text |
| `review` | Runs [flow's review](../flow-review.md) for this task, numbers the findings and counts the round |
| `overrule <n> "<why>"` | Finding `n` no longer counts. The next reviewer is told, and the pull request text shows it first |
| `pr` | Marks this code as going to the pull request and prints its text. Run it before every push there |
| `finish --lesson <file>` or `finish --no-lesson "<why>"` | Wraps up and ends the task, once, at the very end (below) |
| `drop "<why>"` | Ends the task unfinished |

Exit 0 done, 1 refused or findings, 2 usage; `review` also exits 3 when it is incomplete. A refusal changes nothing and names the way out. Plan steps are ticked with [`vibe spec tick`](../spec/spec-feature-tools.md) or the MCP tool.

## Facts and phase

`<run folder>/task/<slug>.json` holds goal, branch, approval, notes, overruled findings, accepted words, the pull request mark and the end. Design and plan are in `docs/superpowers/` of the checkout, [in every repository](../spec/spec-root-discovery.md). It is local and no proof. [Flow runtime](../rust/rust-flow-runtime.md) says where the run folder is.

The phase is computed, first match wins: no approval, no plan or a plan without steps is `task.planning`; open plan steps are `task.building`; a pull request mark is `task.pr`; anything else is `task.reviewing`.

- vibe settles the cursor on this phase before a `vibe task` or `vibe flow` command, a hook or a tick uses it. The status screen computes it and writes nothing.
- If the cursor cannot be written, the computed phase counts, with a warning. If a fact cannot be read, the phase is `unknown`, and editing code stays blocked.
- A task belongs to its branch. On another branch nothing is computed, and vibe names the branch it belongs to.
- Changed task titles in an approved plan need a new approval, unless you waived it. Ticks and step texts do not.
- `idle` sets a task aside and keeps its facts. `start <slug>` takes it up again.

## What blocks

| Blocked | Way out |
|---|---|
| `start` on the default branch, on no branch, or beside another open task or flow | `git switch -c task/<slug>`; finish, drop or set the other work aside, or use another worktree |
| Code edits and `review` before the plan is approved | `approve` with your words |
| `pr` or `finish` without a clear review of this code | review again, `overrule`, or your words |
| `review` for a 4th fix round | your words, or `overrule` what is left |
| `finish` in an adopted repository: uncommitted design or plan, shallow clone, unknown branch base, invalid spec | commit them; `git fetch --unshallow`; `git remote set-head origin -a`; fix the listed errors |

The edit block acts on edit tools; shell writes only warn. A round is a review of changed code after findings. A clear review starts the count again. Your words allow one more round each time. Everything else warns and goes into the pull request text as an open point: open steps, a missing simplify pass, uncommitted files.

## Finish

Run it once, at the very end: CI is green, no thread is open, and the declared shape changes are written. It ends the task and sets `idle`. vibe does not check CI itself.

- **Lesson.** `--lesson <file>` or `--no-lesson "<why>"`, one is required, as for `vibe flow compound`. The lesson goes to `lessons.md` of the spec root. Without one it goes to the lessons library in your private store, never into the repository.
- **Gaps.** It lists a declared shape change that is missing and an open tension note, and closes anyway. It renders the active rules in an adopted repository. At the end it runs `vibe reflect` with the checks in `tasks/checks.md`, as `vibe flow compound` does; that reports and blocks nothing.
- **Documents.** With a spec root it removes the design and the plan; you commit and push that as the last commit. In a guest repository, or if Git ignores `docs/superpowers/`, it leaves both files, which are in no commit.
- **Late work.** If CI turns red or a comment comes late, `vibe task start <slug>` reopens the task. The review then reads the closed design from history, or from the local file.
