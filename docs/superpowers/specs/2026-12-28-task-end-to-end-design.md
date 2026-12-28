# `vibe task`, end to end — design

Status: **rough draft, still in brainstorming. Not a proposal and not approved.** The plan does not exist yet.

## Context

**Serves:** the maintainer's request of 2026-12-28: `task` guides an agent through a whole feature, built by subagents. Also D53 (one orchestrator session), D56 (the spec is context) and requirement 8 (independent review).

**Constrained by:** D12, D27, D36, D45, D46, D51, D53, D54, D55, D56, D59, D60, D62, D63.

Three recorded decisions conflict with this design. The [tension note](../../spec/questions/tension-task-end-to-end.md) lists them, and strategy must settle them first.

## Goal

You give a brief. The session explores, asks what is unclear, plans, gets your yes, builds test-first, reviews, fixes, opens a pull request, answers its feedback and hands you a PR that is ready to merge. You merge.

`task` is one skill, a few reference files and four subagents. The main session orchestrates. Subagents do the work. [Superpowers](https://github.com/obra/superpowers) gives the method for most steps.

## Not in this design

- Unattended autopilot (#106, #275, #276). It can reuse this flow later.
- Merging, releases, force-push.
- The 0.9.0 code.
- A builder as a native agent on hosts other than Claude Code. They get the same text another way (see Agents).

## What was checked

"Run" means executed on 2026-12-28 with `vibe` 0.10.0 in a scratch store, with a stub in place of the paid host. "Read" means read in the source.

| Briefing or question | Result | How |
|---|---|---|
| `start` prints the next step and stops | True. It prints `next: cd <ws> && claude`. The agent is only told that `brief.md` exists | run |
| No builder agent ships | True. Only `spec-promoter` and `spec-health` ship, and only on Claude Code | read |
| No eval shows an agent running dispatch | True. No case, scorer or recorded result mentions it. `dispatch` prints orders, a model and a write surface, but no feature, plan or task | run, read |
| 0.9.0's two checks always refused | True. `strategy_disposition` and `delivery_disposition` returned an error with no way past. Its tests called inner functions, and its end-to-end test wrote the state file by hand | read |
| #278 removed the flow for autopilot | True. It also removed the whole workflow section of the skill | read |
| Ticking works over CLI and MCP | True since #296. Parallel ticks in one folder all land. Shipped text says "Workers do not tick" in 3 places, and a test pins one | read |

**New: the parts do not work together in a task workspace.** A better skill text alone would fail, because no feature can pass review there.

| # | In a workspace | Result (run) |
|---|---|---|
| A | `vibe flow review --record` | `no base ref found` |
| B | The same with `--worktree` | The design is searched in the member repository. S-1 cannot run, so the verdict is always `human_needed` |
| C | `vibe flow compound` | Refuses: `this folder is no Git repository`. Wrap-up is by hand |
| D | `feature.impl` to `feature.verify` without a simplify pass | Passes with a warning |
| E | `vibe spec validate --strict` right after `start` | Exit 1, `No spec files found in spec/`. The flow tells every plan author to run it |

Also read, not run: the ship gate does not check there that the review still matches the code.

## The flow

```mermaid
flowchart TD
  S["brief, issue or chat"] --> X
  X["feature.explore<br/>explorers check the request against code and spec"] --> D
  D["feature.design<br/>session asks you what is open, then a planner writes the design"] --> P
  P["feature.plan<br/>planner writes the plan, plan reviewer checks it, planner adjusts"]
  P -->|"you approve plan and consent"| I
  I["feature.impl<br/>one builder per task, test first, ticks its steps"] --> V
  V["feature.verify<br/>simplify, checks, vibe review"]
  V -->|findings| F["feature.fix<br/>builder fixes, at most 3 rounds"]
  F --> V
  V -->|"passed, PR wanted"| R["feature.pr<br/>push, draft PR, wait for CI and comments"]
  R -->|real problem| F
  R -->|quiet and green| C["feature.compound<br/>wrap up, push, CI green, mark ready"]
  V -->|"passed, no PR"| C
  C --> Z["You get a PR that is ready to merge"]
```

| Your step | State | Who works | Method |
|---|---|---|---|
| Check the request against code and spec | `feature.explore` (new) | 1 to 3 `task-explorer` (Haiku), or feature-dev's `code-explorer` (Sonnet) for a deep trace | `dispatching-parallel-agents` |
| Completeness, questions, solution | `feature.design` | session talks to you; feature-dev's `code-architect` compares approaches when there is a real choice; `task-planner` writes the design | `brainstorming` |
| Plan, plan review, final plan | `feature.plan` | `task-planner` (Opus), then `plan-reviewer` (Opus, fresh) | `writing-plans`; Superpowers has no plan reviewer, so vibe ships one |
| Approval | gate | you | |
| Build | `feature.impl` | `task-builder` (Sonnet), one per plan task, plus a reviewer per task when the plan is big | `test-driven-development`, `subagent-driven-development` |
| Review | `feature.verify` | `vibe flow review`, in its own processes | `verification-before-completion` |
| Fix and review again | `feature.fix` (new) | `task-builder` with the findings | `receiving-code-review` |
| PR and its feedback | `feature.pr` (new) | session pushes and answers; `task-builder` fixes | `receiving-code-review` |
| Ready to merge | `feature.compound`, then `idle` | session | `vibe flow compound` |

**Why wrap-up comes after the PR feedback.** Wrap-up deletes the design and the plan. The review of a feedback fix needs them. So they are visible in the PR until the last commit.

### Rules per step

- **Explore.** Explorers answer four questions: what exists, which spec rules apply, what the request contradicts, what is missing. They return file and line, never a file dump.
- **Ask.** Questions that the code or the spec answers are not asked. The rest comes in one short list, each with a recommendation. Then no more questions until the approval.
- **Plan review.** The reviewer looks for requirements without a task, tasks without a real check, names that do not match between tasks, and steps that an agent would have to guess. At most 2 rounds. What stays open goes to you with the plan.
- **Approval.** One message shows the plan in short, open points and what the consent covers. See Consent.
- **Build.** The session gives the builder a task number and the plan's place, nothing more. After each report it checks the diff and runs the task's check itself. If that check fails, it unticks the step.
- **Big or small.** With 1 or 2 plan tasks, the review at the end is the only review. From 3 tasks, or when tasks build on each other's interfaces, each task also gets the task review of `subagent-driven-development`. Its final review is dropped, because `vibe flow review` is the independent one.
- **Review.** The reviewer is fresh in every round. It gets the list of findings that were already decided, so it does not raise them again without a new case.
- **Three rounds.** The fourth move from `feature.verify` to `feature.fix` is refused until you say yes. Feedback on the PR has its own 3 rounds. The ledger counts them, not the agent.
- **PR.** Follow the repository's template. Before a push or `gh pr create` is repeated, look at the remote branch and the open PRs first. Never force-push.
- **Feedback.** A comment is a claim to check. A bot thread is answered and resolved. A person's thread that you or the agent reject is answered and stays open. A comment never widens the task.
- **Waiting.** Use the host's PR events where they exist. Otherwise `gh pr checks --watch` in the background, then one look at the comments. No answer after 30 minutes: report the state and stop. A later session resumes from the cursor.
- **Ready to merge** means: CI is green on the last commit, the last review passed, and no thread is open except rejected ones from people. Then the draft is marked ready, if the consent covers it.

Ideas taken from [ponytail's task-to-PR skill](https://github.com/DietrichGebert/ponytail) (MIT): one consent up front that names every write to GitHub, a new reviewer per round, the list of decided findings, and the rule for people's threads. Ideas only, no copied text. It has no plan file, no TDD and no wait for CI; those come from your steps.

### Consent

Today the skill needs a separate yes for each commit, push and PR. That stops an end-to-end run at least three times. Instead, the plan approval names what it covers:

> Approve the plan? This also covers: commits on `task/<id>`, pushing that branch, opening a draft PR, answering its comments, marking it ready. Not covered: merging, force-push, other branches.

You can strike any part. Without the push part, the run ends at a reviewed local branch.

**Ship gate.** The same consent also passes the ship gate, but only for a review with the verdict `passed`. `human_needed` and every dismissed blocking finding still come to you.

**No approval wanted.** If the brief says so, the agent passes the gate with `--confirm --words "<your words>"`. The ledger keeps the words. This is a record, not proof: an agent could make them up. D59 already says that about `--confirm`.

## Agents

They live in `tasks/agents/`.

| Agent | Model | May | May not |
|---|---|---|---|
| `task-explorer` | Haiku | read, search | write anything |
| `task-planner` | Opus | write the design and the plan | write code, ask you, approve |
| `plan-reviewer` | Opus | read | write anything |
| `task-builder` | Sonnet | write code and tests, tick its steps, commit on the task branch | approve a gate, change the spec, push, start agents |

**The builder's order is one line:** "Build task 3 of `login-fix`. Workspace: `/path`." It then:

1. loads the plan with `spec_plan` or `vibe spec feature status`, and reads its task, the global constraints and the design;
2. loads `superpowers:test-driven-development`, or follows the short form in its own text;
3. writes the test, sees it fail, writes the code, sees it pass;
4. ticks each step right after its check passed;
5. reads its own diff, commits, and reports `DONE`, `DONE_WITH_CONCERNS`, `NEEDS_CONTEXT` or `BLOCKED` (the Superpowers words).

**feature-dev and the builder.** You asked for a builder that relies on feature-dev and starts no other agents. feature-dev's method is to start agents and ask the user, so a builder cannot run it. The design uses its explorer and architect before the build, and the builder gets their result through the plan.

**The limits are text plus a stop for accidents.** The tool list leaves out the agent tool and every connector. A hook refuses `git push`, `gh pr`, gate moves and spec edits from the builder. A script can still get around the hook, as the push test behind D62 showed. Only withheld credentials would be a wall, and that is #275.

**Other hosts.** An install delivers agent files only to Claude Code. On Codex, Droid and OMP the same files lie in the skill folder, and the session gives them to a normal subagent as its instructions. OpenCode and Hermes get no skills from an install today, so they get nothing from this change.

**One builder at a time per repository.** Superpowers forbids parallel implementers in one checkout, because of conflicts. Claude's own worktree isolation does not help: it starts from the default branch, so it misses the task's earlier commits. In a workspace with several repositories, builders for different repositories run in parallel.

## Workspace or current folder

The flow is the same in both. `task` creates a workspace when the work spans repositories, must not touch the current checkout, or you ask for one. It stays in the current folder when that is already an isolated branch, as in a cloud session.

## Suggestions from the other agent

| Suggestion | Recommendation |
|---|---|
| Session-run first, autopilot later | **Yes.** It matches D53 and needs no credential work. Autopilot can start the same skill |
| Do not restore the 0.9.0 code, take the diagram and two safety ideas | **Yes.** About 6,500 lines went into it and it never ran. The exact-change binding still exists for reviews and only needs to work in workspaces (D). "Look before retry" becomes two tested commands in the skill |
| Add an end-to-end eval | **Yes, in two parts.** A free test in CI that walks the whole flow with public commands only, and a paid case that you start. Only the free one can stop a cleanup from removing the flow unnoticed |
| Retire dispatch once an eval shows the builder being chosen | **Yes.** The skills stop naming it now. The command goes after the paid case shows a builder in every run |

## Conflict with "round two"

`docs/superpowers/specs/2026-12-25-round-two-design.md` on `claude/keen-fermat-ir3xa6` was never approved. This design does not use it. If you approve this one, these parts of it are void:

| Round two | This design |
|---|---|
| A5: `dispatch --task <id>`, a packet that says "do not move the cursor or tick" | No new dispatch. The builder loads its task and ticks it. It still does not move the cursor |
| A6: `flow next --json` answers `dispatch`, `verify`, … | Not built. The cursor and the plan already answer it |
| A7: "the session that saw the check pass ticks" | The agent that saw the check pass ticks. The session checks again and unticks if needed |
| A8: `dispatch` in a member worktree points to the workspace | Not needed without dispatch |
| W8: "Workers in separate worktrees do not tick: two ticks in one task conflict on merge" | True for a plan inside each worktree. A workspace has one plan in its root, so ticks do not conflict |
| K3, assumption 1: five skills; `vibe`, `spec`, `flow` and `config` go away | The eight skills stay |

"Workers do not tick" also stands in the design [skills-and-mcp](2026-12-25-skills-and-mcp-design.md), which you **did** approve on 2026-12-25. This design reverses that sentence on your new request.

## Conflicts with recorded decisions and issues

| Record | Conflict | Proposal |
|---|---|---|
| D62 | It rejects "the guided task-to-PR workflow" and lets only autopilot push | Amend: the ban is on a runtime of vibe's own. A session you work in may push and open a draft PR with your consent |
| D27, D59 | A gate needs a literal reply at the gate | Amend: words given up front count, and the ledger keeps them |
| D46, D56 | Wrap-up follows ship approval directly | Amend: the PR feedback sits between them |
| D36 | "Two spec agents" | No conflict. The task agents are not spec agents. The tech note gets a sentence |
| D45, D60 | Superpowers fills slots and is not required | Conforms. Each step has a fallback |
| D63 | A change to skills ships against a recorded paid eval | You decide when to run it |
| #138, #106, #275 | #138 lets vibe push, not the worker, and needs #106 and #275 | Stays valid for autopilot. This design covers the session-run part |
| #139, M4 | The end-to-end run is planned for 1.0, and M1 is the current focus | You decide where it belongs (question 6) |

## Shape changes

- `parts/flow/flows/workflow-surface.md`
- `parts/cli/concepts/task-to-pr.md`
- `tech/flow-review.md`
- `tech/cli/cli-worktree.md`
- `tech/cli/cli-status.md`
- `tech/spec/spec-subagents.md`
- `tech/evals.md`

The decisions themselves change in a strategy step before the build, not in the wrap-up (D56).

## Known limits

- Hooks follow the folder in which the host started. A session that starts a workspace from another folder gets no per-turn orders for it. The skill therefore uses `vibe flow --root <workspace>`, as today.
- A repository with its own copy of the state machine does not see the new states.
- While a PR waits for feedback, the folder is mid-flow. `vibe task remove` refuses, and other work needs another workspace.
- `vibe flow review` shows a reviewer the first 4,000 lines of a diff. The planner should keep a task below that, or split it.
- Whether agents follow the skill to the end is unproven until the paid eval ran.
