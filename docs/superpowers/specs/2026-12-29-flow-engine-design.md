# Flow is only the engine — design

Status: **direction agreed on 2026-12-29, approval comes with the plan.** Plan: [flow-engine](../plans/2026-12-29-flow-engine.md).

First of two. The [task design](2026-12-28-task-end-to-end-design.md) stands on it.

## Context

**Serves:** [D66](../../spec/decisions/d66-flow-is-the-engine.md), [D61](../../spec/decisions/d61-a-guest-leaves-no-trace.md) (a guest leaves no trace), requirement 5 (work resumes from files).

**Constrained by:** D12, D20, D27, D45, D46, D54, D56, D60, D64, D65.

## In short

`flow` keeps the state machine, the write rules and their CLI. It stops knowing which workflow it serves. Each workflow owns its own instructions. Plans, reviews and the cursor also work in a repository without vibe.

## Why

- "Infrastructure skills and workflow skills are not on the same level." Today the `vibe` route table lists `flow`, `spec` and `review` beside `quick` and `task`, and the `flow` skill holds whole workflows.
- The engine names workflow states in its Rust code: `hook.rs`, `inject.rs`, `machine.rs`, `requires.rs` and `status.rs`. A new workflow would need edits in all of them.
- A plan in a repository with only `docs/superpowers/` cannot be read: every plan command stops with `no_spec_root`.
- Reviews and the simplify pass write `.vibe/run/` into repositories that never asked for vibe.

## Goals

- A new workflow is data plus a skill. The engine's code stays as it is.
- Plans can be read, ticked and closed in every Git repository.
- vibe's run files stay out of a repository that has not adopted vibe.
- The engine answers three questions that a workflow needs: does a review still count, how many reviews failed in a row, what does the wrap-up miss.

**Not goals:** new states, a new `vibe task`, removing `feature.*`, renaming `vibe flow` commands. The first three belong to the task design.

## Approaches

| | What | Trade-off |
|---|---|---|
| 1 | Give `task` a state system of its own | No engine work. Two places to look for the state, and D66 rules it out |
| 2 | Add `task.*` names to the code beside `feature.*` | Fast. Doubles the names the engine must know |
| **3** | **Put a role on each state in the machine data, then let workflows bring their states** | **Chosen.** A careful migration first, small steps after it |

## The design

### 1. Plans without a spec root (Task 1)

If a repository has `docs/superpowers/` but no spec root, these commands work: `feature status`, `feature read`, `feature task`, `promote --done` and the two MCP tools. Everything else still answers `no_spec_root`. Hooks behave as before, so nobody gets vibe's routing text because of a folder.

`promote --done` in a shallow clone names the real way out: `git fetch --unshallow`.

**Lessons work without a spec root too.** They go to the lessons library in your private store, never into the repository. `vibe spec lessons-for <tag>` answers from there.

### 2. Plans always live in `docs/superpowers/` (Task 2)

The design and the plan live in `docs/superpowers/specs/` and `docs/superpowers/plans/` of the checkout, in every repository. That is where the Superpowers skills write, and nothing redirects them. In a repository that adopted vibe they are committed. In a guest they are local files and never committed; the [task design](2026-12-28-task-end-to-end-design.md#in-a-repository-without-vibe) says how.

- **A project already registered in the private store** is looked up in the checkout first. The store is asked only when the checkout does not have the feature. Plans that are in the store today can still be read, ticked and closed.
- **Closed plans can still be read.** `promote --done` deletes the design and the plan. `feature status` and `feature read` then answer from history, marked `closed`, for a feature that was closed on this branch. A guest needs no history, because its files stay on disk. A review of a late fix finds its requirements without restoring files. A closed plan cannot be ticked.
- If history cannot be read, the answer is `unknown`, never "no plan".

### 3. Run files outside guest repositories (Task 3)

The whole run folder moves for a guest: cursor, ledger, lock, warnings, reminder marker, simplify pass and reviews. It lies in vibe's state folder, one per checkout.

- **A guest** has none of these: the vibe block in `AGENTS.md`, `.vibe/spec.json`, a spec root, a machine of its own, a cursor in the repository.
- A checkout that already has run files in the state folder keeps them there, also after it adopts vibe. No review gets lost.
- An idle cursor in a guest counts as "no flow", so vibe stays silent.
- Untracked files under `.vibe/run/` never count as part of a reviewed change. Otherwise a note written during a review would make that review old.

### 4. Three answers (Task 4)

| Question | Answer |
|---|---|
| Does this review still count? | Yes if the code files are the ones it saw and nothing blocks after the overruled findings are set aside. A tick, a note or a document does not make it old. New code does, also from a merge of the base branch |
| How many reviews failed in a row? | Failed runs with different code since the last clear pass, or since a point the caller names |
| What does the wrap-up miss? | Declared spec files that did not change, open tension notes, old active rules |

A review from an older vibe, or one that Git tracks, does not count. The message says why. `vibe flow compound` uses the same wrap-up checks and keeps its behaviour.

### 5. Roles and drivers (Task 5)

Two new fields in `state-machine.json`:

- **`role`** says what a state is for: `plan`, `build`, `verify`, `close`, or nothing. Code asks for the role and never for a state name.
- **`driver`** names the command that moves a state. States without it move with `vibe flow state set`, as today. States with it refuse a move by hand:

```text
$ vibe flow state set task.building
refused: task.building follows from facts
next: vibe task
```

The engine gets one public function, "drive to this state". It uses the same lock, gate check and ledger as `state set`. `idle` stays legal from everywhere.

**Write rules** get one new pattern, `@code`. It matches every code file inside the checkout, by the same test the simplify pass uses. Today's `src/*` and `tests/*` miss `lib/` and `app/`. A `@code` rule that says nothing about the current state lets the next rule decide, so existing states keep their rules.

**A repository with its own machine file** keeps its data. If it lacks a whole group of states, such as `task.*`, that group comes from the binary: states, gates, write rules and orders together. A half-known group is never mixed.

### 6. Orders move to their owners (Task 6)

An order is the short text an agent gets each turn while a state is active.

| Orders of | Move to |
|---|---|
| `quick.*` | `quick` skill |
| `strategy.*` | `strategy` skill |
| `setup.*`, and the setup steps | `config` skill |
| `feature.*` | stay in `flow` until the task design replaces them |

The machine already links each state to a skill, so only the link and the text move. The size limits stay: 400 bytes per order, 275 on average.

### Direction of dependencies

- `vibe` (hooks, workflows) calls `vibe-flow` and `vibe-spec`. These two never link each other.
- A test fails if Rust source in `vibe-flow` names a `feature.` or `task.` state. The one exception is a table that gives old machine files their roles.

## What blocks, and the way out

| Refusal | Way out |
|---|---|
| Moving a driven state by hand | the command it names, or `vibe flow state set idle` |
| Closing in a shallow clone | `git fetch --unshallow` |
| Closing a plan that Git does not hold | commit it, then repeat |
| A review that no longer counts | run the review again |

None leads back to itself: each way out changes the fact that caused the refusal. All existing gates of `quick`, `strategy` and `feature` stay.

## Upgrade

- **Cursors** at any state of today keep working. No state is renamed or removed here.
- **Plans in the private store** stay there and keep working. New ones go to the checkout.
- **Repositories with their own machine file** lack `role`. The compatibility table fills it in for the known names, for one release.
- **Guests that already have `.vibe/run/`:** a cursor there keeps the checkout as it is. Without a cursor, new files go to the state folder and the old folder is left alone.
- **Task workspaces** are not touched here.
- **This repository:** `.agents/flow` links to `flow/`, so its data can be newer than the installed binary. Rebuild after each pull request.

## Proof

- **Freeze first.** Before Task 5, record today's answers of the write guard and the Stop gate for every state and a list of paths. The new code must give the same ones.
- A guest test compares the full file list and `.git/info/exclude` before and after a simplify pass and a review.
- A lesson saved in a repository without a spec root is found by its tag, and the repository has no new file.
- A feature that is in the checkout and in the private store is read from the checkout. One that is only in the store is still found.
- A test repository with an old machine file runs `quick` and `strategy` with the new binary.
- Every refusal above has a test that runs the printed way out.

## Build

Three sub-sessions, stacked, one pull request each:

| Branch | Tasks | On top of |
|---|---|---|
| `claude/engine-1-plans` | 1, 2 | `claude/task-end-to-end` |
| `claude/engine-2-run-files` | 3, 4 | `claude/engine-1-plans` |
| `claude/engine-3-roles` | 5, 6 | `claude/engine-2-run-files` |

Each leaves `main` working. The engine can be released alone. Tasks 1 and 2 touch `vibe-spec`, Tasks 3 and 4 touch `vibe-flow`; they are stacked for simple merging, not because one needs the other.

## Known limits

- `@code` treats everything under `docs/`, and every `.md` file except `SKILL.md`, as a document. Code kept there is not protected.
- Shell writes to guarded paths only warn, and only when vibe recognises them.
- The standalone `vibe-flow` binary does not compute facts. It prints the last state it was given.

## Calls made

The maintainer decided that designs and plans always live in `docs/superpowers/` of the checkout, because telling an agent to use Superpowers but to put the files elsewhere does not work well, and that they are never committed in a repository without vibe. The rest are mine; tell me if one is wrong:

1. Closed plans are read from history. Nobody restores files for a late fix.
2. A checkout keeps its run files where they started, also after it adopts vibe.
3. A missing group of states comes whole from the binary, even in a repository with its own machine file.
4. `@code` steps aside for states it does not mention, so `quick` and `strategy` feel no difference.
5. `setup` stays a pair of states. Only its texts move to `config`.

## Shape changes

The spec already describes the target state. Each note carries a status line "**Planned (D..):**" until the work is built. The task named here changes or removes that line.

- `tech/spec/spec-root-discovery.md` — Task 2 removes the line
- `tech/rust/rust-flow-runtime.md` — Task 6 removes the line
- `concepts/engine-module-boundaries.md` — Task 5 removes the line
- `platform/file-layout.md` — Task 3 shortens it: the run folder is built
- `tech/rust/rust-flow-gates.md` — Task 5 shortens it: drivers are built
- `parts/flow/flows/workflow-surface.md` — Task 6 shortens it: roles, drivers and orders are built
- `parts/flow/areas/flow-tool.md` — Task 6 shortens it: `setup` and the orders have moved
