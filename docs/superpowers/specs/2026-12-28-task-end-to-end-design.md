# `task`: from a brief to a mergeable PR — design

Status: **direction agreed on 2026-12-29, approval comes with the plan.** Plan: [task-end-to-end](../plans/2026-12-28-task-end-to-end.md).

Second of two. It stands on the [engine design](2026-12-29-flow-engine-design.md).

## Context

**Serves:** [D65](../../spec/decisions/d65-task-runs-end-to-end.md), [D66](../../spec/decisions/d66-flow-is-the-engine.md), requirement 5 (work resumes from files), requirement 8 (independent review).

**Constrained by:** D12, D20, D27, D36, D45, D46, D53, D54, D55, D56, D59, D60, D61, D62, D63, D64.

## In short

You give a brief and approve one plan. The session then runs subagents until a pull request is ready to merge. vibe works out the phase from what happened. The agent reports events; it never sets a phase.

## Why

`task` was meant to guide an agent through a whole feature. It shrank to folder management, which agents already do themselves. The end-to-end flow of 0.9.0 never ran, because two of its checks always refused. `flow` meanwhile delivers features beside `task`, so there are two ways to do one thing.

## Goals

- One brief leads to a pull request that is ready to merge, in every Git repository.
- You are asked at the start, and once for the plan. Subagents do the work.
- A new session, or one with a compacted context, continues at the right place.

**Not goals:** managing worktrees or folders, tasks across several repositories, unattended autopilot (#139), merging.

**It would be a failure if** the commands became a burden the agent skips, if a refusal could last for good, or if vibe grew a loop that drives agents.

## Approaches

| | What | Trade-off |
|---|---|---|
| 1 | Skill text only | Smallest. A new session cannot tell whether it was fixing or waiting |
| 2 | Ten steps that the agent sets, in a state file of its own | The earlier version of this design. Each step repeats a fact and can contradict it, and it is a second state system |
| **3** | **Four phases on flow's machine, worked out from facts** | **Chosen.** Nothing to forget. Facts do not show whether the agent works, waits or is stuck |
| 4 | A command that drives the agents | What 0.9.0 tried. D53 and D65 rule it out |

## The four phases

```mermaid
flowchart LR
  S(["vibe task start"]) --> P["planning"]
  P -->|"plan exists and is approved"| B["building"]
  B -->|"every step is ticked"| R["reviewing"]
  R -->|"vibe task pr ran on a clear review"| Q["in pull request"]
  Q -->|"vibe task finish"| Z(["ended"])
  Z -->|"red CI or a late comment: start again"| Q
  B -->|"plan tasks changed"| P
  R -->|"a step is unticked"| B
  Q -->|"a step is unticked"| B
```

The first line that matches wins:

| Phase | Facts | State |
|---|---|---|
| planning | no approval, no plan, or a plan without steps | `task.planning` |
| building | the plan has open steps | `task.building` |
| in pull request | `vibe task pr` has run | `task.pr` |
| reviewing | anything else | `task.reviewing` |

- **A fix is not a phase.** New code makes the review old, and the next action becomes "review". In a pull request the phase stays the same.
- **When it is worked out:** before every `vibe task` and `vibe flow` command, after `vibe spec tick`, and in the hooks for prompt, session start and file writes. The status screen works it out too, but writes nothing.
- **Two checks on the way:** leaving planning needs your approval, and `vibe task pr` needs a clear review. Steps back are free, and a task that returns to the pull request after a tick is not checked twice.
- **If a fact cannot be read** the phase is `unknown`, and code stays locked. It never becomes "done".
- **On another branch** nothing is worked out. vibe says `this task belongs to task/csv-export`.

## Who does what

| Phase | The session | Subagents | Superpowers, feature-dev, host skills | Without them | Commands |
|---|---|---|---|---|---|
| planning: explore | reads the answers, asks you one short list | 1 to 3 `task-explorer` (Haiku) | `dispatching-parallel-agents`; feature-dev `code-explorer` for a deep trace | four fixed questions | `start`, `vibe spec lessons-for`, `note` |
| planning: write | shows you the plan | `task-planner` (Opus), then a fresh `plan-reviewer` (Opus), at most 2 rounds | `brainstorming`, `writing-plans`; feature-dev `code-architect` for a real choice | templates in the reference | `approve` |
| building | hands out one task at a time, runs its check again | `task-builder` (Sonnet) | `subagent-driven-development`, `test-driven-development`; `systematic-debugging` when a check fails | short test-first form in the agent | `vibe spec tick` or `spec_tick` |
| reviewing | simplifies, runs the checks, tries the goal as a user | the review's own agents, then `task-builder` for fixes | `verification-before-completion`, `receiving-code-review`; host skills `simplify`, `run`, `security-review` | the lists that vibe prints, fix rules in the reference | `vibe flow simplify`, `review`, `overrule` |
| in pull request | pushes, waits, answers, wraps up | `task-builder` for fixes | `receiving-code-review` | the same rules | `pr`, `review`, `finish` |

**Superpowers skills end by starting the next one.** The task skill overrides that: `brainstorming` does not start `writing-plans` and asks for no approval of its own, `writing-plans` does not ask for an execution mode, `subagent-driven-development` creates no worktree and uses `task-builder`, and nothing ends in `finishing-a-development-branch`.

### Planning

- Explorers and the planner first read the lessons for the area: `vibe spec lessons-for <tag>`.
- Explorers answer: what exists, which spec rules apply, what the brief contradicts, what is missing. They return assumptions with evidence, and you correct them instead of answering an interview.
- Design and plan go to `docs/superpowers/specs/` and `docs/superpowers/plans/` of the checkout, in every repository. That is where the Superpowers skills write; nothing is redirected. Both are committed on the task branch, except in a repository without vibe (below).
- A choice that can be undone is taken and noted. A choice that cannot, or one about what the product should do, is asked: one short list, plain words, a recommendation each.
- The plan reviewer checks that every requirement and decision reaches a task, nothing was dropped quietly, each task has a check that can fail, names match, and no step needs a guess.
- If parts could be built side by side, the planner proposes separate tasks, each with its own branch and PR.
- The approval message is short: goal, tasks, open points, the split, and what the yes covers.
- **You waive the approval** by saying so in the brief. The session then runs `approve` with those words right after `start`.

### Building

- The order is one line: "Build task 3 of `csv-export`." The builder reads the task itself.
- It writes the test, sees it fail, writes the code, sees it pass, ticks the step, commits and reports `DONE`, `DONE_WITH_CONCERNS`, `NEEDS_CONTEXT` or `BLOCKED`.
- It fixes bugs in its way and reports them. It stops for a change of architecture, a new dependency or a wider scope.
- The session runs the check again. If it fails, it unticks the step.
- From 3 plan tasks on, each task also gets the task review of `subagent-driven-development`. Its final review is dropped, because the vibe review is the independent one.
- One builder at a time.

### Reviewing

- Each review starts a fresh reviewer. It gets the findings that were already decided.
- **A fix round** is a review of changed code after findings. After 3 rounds that still have findings, the session asks you. A clear review sets the count back to 0. This count replaces the engine's limit of 5 reviews per feature.
- **You or the agent may overrule a finding,** a blocking one too, with a reason. The next review hears it. The PR text and the final report show it first.
- **"The reviewer could not run"** is no verdict. The session tries again first, then asks you.
- Your words for a check only a person can do also count in later rounds, as long as the reason and the checks are the same.

### In pull request

- Before each push: no secret in the diff, never force, never the default branch. Before a push or `gh pr create` is tried again, look at the remote branch and the open PRs.
- The PR starts as a draft. The session waits with the host's PR events, else with `gh pr checks --watch` in the background. After 30 minutes without news it reports and stops; the next session continues.
- A comment is a claim to check. It never widens the task. A bot's thread is answered and resolved. A person's thread that the agent rejects is answered and stays open.
- vibe cannot tell a comment fix from a merge of the base branch. So the skill counts rounds here: after 3 fixes for the same problem it asks you.
- **Wrap-up** comes once, at the very end, when CI is green and no comment is open. The session writes the declared spec changes, then runs `vibe task finish`. It checks, saves the lesson, renders the active rules, closes the documents and ends the task. The session commits, pushes and waits for green CI again.
- **The lesson** is a rule that will help the next task, with tags. Without one, the session says why. It goes to the spec root's `lessons.md`, or to your private store when there is no spec root.
- **Reflect.** `finish` ends as `vibe flow compound` does: `vibe reflect` compares the session with the checks of the `task` skill, and one small subagent answers its open questions. It reports and never blocks. `tasks/checks.md` gets rows for the new workflow; the rows about workspaces go.
- **Ready** means: the task is finished, the last commit is green, the last review is clear, and no thread is open except rejected ones of people. Then the draft is marked ready. A repository without checks counts as green, and the report says so.
- **Without GitHub** the same commands run, with no push. The report says `no pull request possible` and names the reviewed branch.

### In a repository without vibe

The design and the plan are local files there and are never committed. "Without vibe" is what the engine design calls a guest.

- `vibe task start` adds `/docs/superpowers/` to `.git/info/exclude`. That file belongs to your clone and is never shared, so nobody commits the documents by accident.
- `vibe task pr` warns if a commit of the branch contains them.
- `finish` leaves the files where they are and says so. The PR holds only the change itself.
- A late fix reads them from disk.

**After the approval the task stops only for** something that cannot be undone, a change of scope, three fix rounds without success, or a review without a clear pass that the agent cannot settle with a reason.

## The commands

| Command | What happened | Refuses when |
|---|---|---|
| `vibe task [status] [--json]` | nothing; it shows where the task is and what comes next | never |
| `vibe task start <slug> "<goal>"` | work began, or resumes | default branch, no branch, another open task or flow |
| `vibe task approve "<words>"` | you answered the open question | nothing waits for you |
| `vibe task note "<text>"` | a decision, an assumption or a check worth telling | no task |
| `vibe task review [--host <id>]` | this code was reviewed. Findings get numbers | not approved, default branch, a 4th fix round |
| `vibe task overrule <n> "<why>"` | a finding does not count | unknown number, no reason |
| `vibe task pr` | this code goes to the PR. Prints the PR text | the review is not clear for this code |
| `vibe task finish --lesson <file>` or `--no-lesson "<why>"` | the task has ended: lesson saved, active rules rendered, design and plan removed (left on disk without vibe), cursor `idle` | the review is not clear for this code, or neither option is given |
| `vibe task drop "<why>"` | you gave up. Branch and plan stay | no reason |

- **Exit codes:** 0 done, 1 refused or findings, 2 usage, 3 could not tell.
- **`approve` answers one of four questions** and prints which: the plan (or a waiver), one more fix round, checks only a person can do, or going on without a review.
- **Changing the plan's task titles** after approval needs a new one, unless you waived it. Ticks and step texts do not.
- **Finding numbers** run on through the task, so 2 never changes its meaning.
- **No PR address is recorded.** `gh pr view` finds the PR by its branch.
- **`finish` lists gaps and ends anyway:** a declared spec file without a change, or an open tension note. In the pull request phase `vibe task` lists them already, so they can be fixed before. What is left goes in the report.
- **After the end** `vibe task` on this branch still prints what is left: commit, push, wait for CI, mark the PR ready.
- **`vibe spec tick <slug> <task> <step>`** is the short way to tick, `--undo` takes it back. It prints the step's text.

**Status:**

```text
task    csv-export · branch task/csv-export · reviewing
goal    Export invoices as CSV
plan    approved 2026-12-29 "looks good, go" · 6 of 6 steps
review  2 findings · fix rounds used 0 of 3
        1  must_fix    src/export.rs:41  empty list writes no header
        2  should_fix  src/export.rs:77  amounts are not localised
pr      not yet
next    fix, commit, then: vibe task review
        or: vibe task overrule <n> "<why>"
```

**Refusal:**

```text
$ vibe task pr
refused: src/export.rs changed after the last review
next: vibe task review
```

### One task, from brief to merge

This repository has adopted vibe, so both documents are committed and `finish` removes them.

```bash
git switch -c task/csv-export
vibe task start csv-export "Export invoices as CSV"
vibe task note "Assumption: UTF-8 with BOM, because Excel is the target"
# planner writes, reviewer checks, commit both documents, show the plan
vibe task approve "looks good, go"

# per step: test, code, tick, commit
vibe spec tick csv-export 1 1

vibe flow simplify
vibe flow simplify done --check "cargo test"
vibe task review                        # exit 1: findings 1 and 2
# fix finding 1, commit
vibe task overrule 2 "The API returns raw numbers by contract"
vibe task review                        # exit 0
vibe task pr > "$TMP/pr.md"
git push -u origin task/csv-export
gh pr create --draft --title "Export invoices as CSV" --body-file "$TMP/pr.md"

# new session, a comment is right: fix, commit
vibe task                               # where am I, what next
gh pr view --comments
vibe task review && vibe task pr > "$TMP/pr.md"
git push && gh pr edit --body-file "$TMP/pr.md"

# green and quiet: write the declared spec changes and the lesson
vibe task pr > "$TMP/pr.md"             # still clear: only documents changed
vibe task finish --lesson "$TMP/lesson.md"
git add docs AGENTS.md && git commit -m "docs: wrap up csv-export"
git push && gh pr edit --body-file "$TMP/pr.md"
gh pr checks --watch && gh pr ready
```

Then you merge.

## What blocks, and the way out

| Block | Way out |
|---|---|
| Start on the default branch or on no branch | `git switch -c task/<slug>` |
| Start beside another task or flow | finish or drop it, set it aside with `vibe flow state set idle`, or use another worktree |
| Editing code while planning | get the approval. For an unrelated edit: set the task aside, then `vibe task start <slug>` resumes it |
| Review before approval | `vibe task approve` with your words |
| A 4th fix round | your words, for one more round each time, or overrule what is left with reasons |
| `pr` or `finish` without a clear review | review again, overrule, or your words |
| `finish` without a lesson option | `--lesson <file>` or `--no-lesson "<why>"` |
| `finish` with an invalid spec | fix the errors it lists |
| `finish` when the branch base is unknown | `git remote set-head origin -a`; without a remote `git branch main <your default branch>` |
| `finish`: documents not committed, or a shallow clone. Neither applies without vibe | commit them; `git fetch --unshallow` |
| Setting `task.*` with `vibe flow state set` | `vibe task` |

Everything else only warns, and unsettled points show in the PR text: open steps, a missing simplify pass, uncommitted files.

**The loops, walked through:**

- *Plan and approval.* Changed titles ask again. Ticks never do.
- *Review and fix.* It ends with a clear review, with overruled findings, or with your words. Overruling the last finding clears the review without another run.
- *Reviewer cannot run.* Try again, then your words let the task go on.
- *Base branch merged in.* New code makes the review old. One new review follows, and no fix round, because the last one was clear.
- *Red CI or a late comment after the end.* `vibe task start <slug>` on the same branch opens the task again, with its approval. Then fix, `vibe task review`, `vibe task pr`, `finish`, push. The review reads the closed design from history, or from disk without vibe. Nothing is restored. If there is no new lesson, `--no-lesson` says so.
- *A repository whose CI fails while planning documents remain.* That one failure is expected before the wrap-up and goes away with it.

## State

- **The cursor** says that a task is active and holds its phase. **The facts file** `task/<slug>.json` beside it holds goal, branch, approval, notes, overruled findings, accepted words, the PR mark and the end. Ticks and reviews stay where they are.
- Both are local and ignored by Git. A facts file that Git tracks is refused, so a change cannot bring its own approval.
- **A lost container** loses the facts. Plan and ticks survive in Git once they are pushed. Without vibe they are lost too, and the plan is written again. `start` finds the plan, also a closed one, and you approve once more. The review runs again.
- It is a record, not proof. An agent could write words you never said.
- **One task per checkout.** For a second one use another worktree.
- **One reminder line** per prompt: `task csv-export · building 3/6 · run: vibe task`.

## PR text

`vibe task pr` prints it from the record, in this order: overruled findings with their reasons (when there are any), the goal, what was built (the review's summary, else the plan's task titles), how it was checked (the simplify pass's check, the review verdict, open points), decisions and assumptions, and a mermaid chart when there is a flow to show. The chart is the newest `vibe flow review --diagram` run; your one approval covers that extra run.

The agent may improve the text. A PR template of the repository wins. The text never holds your approval words or a local path.

## Subagents

| Agent | Model | May | May not |
|---|---|---|---|
| `task-explorer` | Haiku | read, search | write |
| `task-planner` | Opus | write design and plan | write code, ask you, approve |
| `plan-reviewer` | Opus | read | write |
| `task-builder` | Sonnet | write code and tests, tick, commit | record approval, change the spec, push, open a PR, start agents |

- A builder cannot run feature-dev, because that starts agents and asks the user. Its explorer and architect work before the build.
- A hook stops the builder's `git push`, `gh pr`, `vibe task approve` and spec edits. The session does those. A script can get around it; only withheld credentials would be a wall (#275).
- Only Claude Code gets agent files. On Codex, Droid and OMP the session gives the same text to a normal subagent. OpenCode and Hermes get no skills from an install today.

## Routing

| You ask for | Workflow |
|---|---|
| "Build X", planned and delivered; an issue to a PR; only a plan | `task` |
| A small direct change | `quick` |
| Rules and decisions | `strategy` |
| Agent setup, or vibe in a repository | `config` |

`flow`, `spec` and `review` are no routes. "Review this PR" and "what does the spec say" stay possible as direct questions. "Continue" and "abort" go to the workflow that owns the active work. The `flow` skill shrinks to about 50 lines: what the cursor is, its commands, how to repair it.

`vibe --help` groups commands by layer. `vibe review` becomes a hidden alias of `vibe flow review`. `vibe flow dispatch` goes once an eval shows that agents use the builder.

## What goes

All code for task folders, their registry and worktrees (estimate: 12,000 lines, half of them tests). Then the `feature.*` states with their gates, receipts and tests; they work until the last part is merged.

## Upgrade

- **A cursor at `feature.*`:** `vibe task` takes it over. The slug is the feature, the goal comes from the plan. An approval at the old gate counts, marked "words not kept". The review runs again. Without a feature name it asks for `start`.
- **A repository with its own machine file** gets the `task.*` states from the binary. Its `feature.*` states work for one more release.
- **An older vibe on a `task.*` cursor** prints a general line. `vibe flow state set idle` works, and the facts stay.
- **`~/vibe-tasks` folders are not touched, but need care.** Their design, plan and brief are in no Git repository. The release notes say to run `vibe task archive` **before** the upgrade. For one release `vibe doctor` lists them with the Git command that removes them.

## Proof

- **Free, in every CI run.** One test walks the whole way with public commands only, against a local remote and a scripted reviewer: no approval, a finding, a fix, an edit after the review, a 4th round, PR feedback, wrap-up with a lesson, red CI after the end, a reopened task. It runs every printed way out. It also deletes the facts file and resumes, and starts each command with a stale cursor.
- **Paid, only when you start it.** One case: a brief "end to end, no approval needed" must give a pushed branch, a working feature with a test, and a PR text with goal and checks. It also counts whether the builder was used.

## Build

Sub-sessions, stacked, one pull request each:

| Branch | Tasks | On top of |
|---|---|---|
| `claude/task-1-cut` | 7 workspaces go | `claude/engine-3-roles` |
| `claude/task-2-state` | 8 states, facts and phase · 9 `start`, `approve`, `note`, `drop`, takeover, `spec tick` | `claude/task-1-cut` |
| `claude/task-3-review` | 10 `review`, `overrule`, `pr` · 11 `finish`, lesson, reopening · 12 hooks, status screen | `claude/task-2-state` |
| `claude/task-4-skill` | 13 agents, task skill, routing, small `flow` skill; the takeover of old cursors goes live | `claude/task-3-review` |
| `claude/task-5-cleanup` | 14 `feature.*` goes, the free walk, the eval case | `claude/task-4-skill` |

- **`task-1-cut` can start at once, beside the engine,** from `claude/task-end-to-end`. It needs nothing from it. Both touch `inject.rs`, `compound.rs`, the status facts and some skill texts, so `claude/engine-3-roles` is merged into it before its pull request.
- No release between `task-1-cut` and `task-5-cleanup`.

## Earlier proposals

- Taken: session-run first and autopilot later (it can start the same skill); the 0.9.0 code stays out, except that a review is tied to the exact change and GitHub is checked before a retry; an end-to-end eval, plus the free test; `vibe flow dispatch` goes after the eval.
- **"Round two"** (`claude/keen-fermat-ir3xa6`, never approved) is not used. Void are A5 ("do not tick"), A6 (`flow next`), A7 (only the session ticks), A8 (dispatch in worktrees), T1 and T2 (workspace repairs) and assumption 1 (five skills). "Workers do not tick" also stands in [skills-and-mcp](2026-12-25-skills-and-mcp-design.md); D65 reverses it.

From [ponytail](https://github.com/DietrichGebert/ponytail) (MIT) come the one consent for all GitHub writes, a fresh reviewer per round, the list of decided findings and the rule for people's threads. From [gsd-core](https://github.com/open-gsd/gsd-core) (MIT) come assumptions first, asking by reversibility, the decision check and the deviation rules. Ideas only, no copied text.

## Known limits

- Facts show the next action, not intent. "Reviewing" looks the same whether the agent works or is stuck.
- On a host without the write hook, nothing stops code before the approval until `vibe task review`. Shell writes only warn everywhere.
- In a repository without vibe, a lost container also loses the design and the plan.
- vibe does not check CI. Whether the last commit is green is up to the session.
- The spec already describes the target, so the wrap-up cannot notice a status line that nobody removed.
- A review shows at most 4,000 lines of a diff. The planner keeps a task below that, or says why not.
- A push to a public repository can be copied before anyone removes it. That is why secrets are checked first.
- Whether agents follow the skill to the end is unproven until the paid eval ran.

## Calls made

The maintainer decided that design and plan always live in `docs/superpowers/` of the checkout, because telling an agent to use Superpowers but to put the files elsewhere does not work well, and that they are never committed in a repository without vibe. The rest are mine; tell me if one is wrong.

1. `finish` needs a clear review, like `pr`.
2. vibe counts failed reviews in a row. Rounds after PR comments are counted by the skill.
3. `finish` ends the task even with gaps, and reports them. `vibe task` shows them before.
4. A late fix reads the design from history, or from disk without vibe. Nothing is restored.
5. A task that has ended is opened again with `start`, not with `review`.
6. A lost container costs one more approval.
7. "Only a plan" is a task that you stop after the plan.
8. The paid eval is defined but not run.
9. `start` writes the line into `.git/info/exclude`, and it stays there after `finish`.

## Shape changes

The spec already describes the target state. Each note carries a status line "**Planned (D..):**" until the work is built. The task named here removes that line; earlier tasks shorten it.

- `tech/cli/cli-remembered-folders.md` — Task 8
- `tech/cli/cli-binary.md` — Task 9
- `tech/spec/spec-feature-tools.md` — Task 9
- `parts/cli/cli.md` — Task 9
- `tech/flow-review-summary.md` — Task 10
- `tech/cli/cli-task.md` — Task 11
- `tech/cli.md` — Task 11
- `tech/cli/cli-status.md` — Task 12
- `concepts/how-vibe-works.md` — Task 13; the milestones stay named
- `concepts/story.md` — Task 13
- `parts/cli/concepts/task-to-pr.md` — Task 13; autopilot stays planned
- `parts/flow/flow.md` — Task 13; the cursor for direct requests stays planned
- `parts/flow/areas/flow-tool.md` — Task 13
- `platform/file-layout.md` — Task 13
- `tech/rust/rust-flow-gates.md` — Task 13
- `tech/spec/spec-subagents.md` — Task 13
- `tech.md` — Task 14
- `concepts/architecture-overview.md` — Task 14
- `parts/flow/concepts/flow-contract.md` — Task 14
- `parts/flow/flows/workflow-surface.md` — Task 14
- `platform/adapter-contract.md` — Task 14
- `platform/layers.md` — Task 14
- `tech/cli/cli-degrade-testing.md` — Task 14
- `tech/evals.md` — Task 14
- `tech/flow-review.md` — Task 14
