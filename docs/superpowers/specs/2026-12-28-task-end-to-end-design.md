# `task`: from a brief to a mergeable PR — design

Status: **direction agreed with the maintainer on 2026-12-28, approval comes with the plan.** Plan: [task-end-to-end](../plans/2026-12-28-task-end-to-end.md).

## Context

**Serves:** [D65](../../spec/decisions/d65-task-runs-end-to-end.md), requirement 5 (work resumes from files), requirement 8 (independent review).

**Constrained by:** D20, D36, D45, D46, D53, D55, D56, D59, D60, D61, D62, D63, D64.

## Why

`task` was meant to guide an agent through a whole feature. It shrank to folder management, which agents already do themselves. The end-to-end flow in 0.9.0 never ran: two of its checks always refused.

## Goals

- One brief leads to a pull request that is ready to merge.
- You are asked at the start, and once for the plan. After that the task runs through.
- The main session orchestrates. Subagents do the work.
- A new session, or one with a compacted context, continues at the right step.

**Not goals:** managing worktrees or folders, tasks across several repositories, unattended autopilot (#139), merging.

**It would be a failure if** the state commands became a burden the agent skips, if a check could refuse for good again, or if vibe grew a runtime that drives agents.

## Approaches

| | What | Trade-off |
|---|---|---|
| 1 | Skill text only | Smallest. A new session cannot tell whether it was fixing or waiting, and nobody counts the rounds |
| 2 | More flow states | Reuses the gates. Ties `task` to the cursor and changes 16 states, 4 gates and many pinned tests |
| **3** | **Skill, subagents and a small CLI with its own state** | **Your choice.** Two ways to build a planned feature exist for a while: `task` and the flow's `feature.*` |
| 4 | A command that drives the agents | Most control. This is what 0.9.0 tried, and D62 rules it out |

## The steps

```mermaid
flowchart TD
  B["your brief"] --> X["explore<br/>cheap explorers check code and spec"]
  X --> D["design<br/>session asks what is open, planner writes"]
  D --> P["plan<br/>planner writes, plan reviewer checks, planner adjusts"]
  P -->|"you approve once, or waived it"| I["build<br/>one builder per task, test first, ticks its steps"]
  I --> R["review<br/>simplify, checks, vibe review"]
  R -->|findings| F["fix<br/>builder, at most 3 rounds"]
  F --> R
  R -->|passed| Q["pr<br/>push, open, wait for CI and comments"]
  Q -->|"real problem, at most 3 rounds"| F
  Q -->|"green and quiet"| W["wrap-up<br/>one last commit, CI green again"]
  W -->|"late comment or red CI"| F
  W --> Z["done: you merge"]
```

| Step | Who | Superpowers skill | Without it |
|---|---|---|---|
| explore | 1 to 3 `task-explorer` (Haiku). feature-dev's `code-explorer` (Sonnet) for a deep trace | `dispatching-parallel-agents` | the four questions below |
| design | session talks to you, `task-planner` (Opus) writes. feature-dev's `code-architect` when there is a real choice | `brainstorming` | question rules below |
| plan | `task-planner`, then `plan-reviewer` (Opus, fresh), at most 2 rounds | `writing-plans`. It has no plan reviewer | plan template in the reference |
| build | `task-builder` (Sonnet), one after another | `test-driven-development`, `subagent-driven-development` | short TDD form in the agent |
| review | `vibe flow simplify`, the checks, `vibe flow review` | `verification-before-completion` | the commands |
| fix | `task-builder` with the findings | `receiving-code-review` | fix rules in the reference |
| pr | session pushes and answers, `task-builder` fixes | `receiving-code-review` | the same rules |

**Superpowers skills end by starting the next one.** The task skill overrides that: `brainstorming` does not start `writing-plans`, `writing-plans` does not ask for an execution mode, and nothing ends in `finishing-a-development-branch`.

### Explore and ask

- Explorers answer four questions: what exists, which spec rules apply, what the brief contradicts, what is missing.
- They return **assumptions with evidence** and what goes wrong if one is false. You correct them instead of answering an interview.
- A choice that can be undone is taken and noted. A choice that cannot, or one about what the product should do, is asked: one short list, plain words, a recommendation each.

### Plan

- The planner writes the format that `vibe spec` reads and `spec_plan` shows.
- The plan reviewer checks: every requirement and every noted decision reaches a task; nothing was quietly dropped; each task has a check that can fail; names match between tasks; no step needs a guess.
- The approval message is short: goal, tasks, open points, and what the yes covers.

### Build

- The order is one line: "Build task 3 of `csv-export`." The builder loads the task with `spec_plan` or the CLI.
- It writes the test, sees it fail, writes the code, sees it pass, **ticks the step**, commits and reports `DONE`, `DONE_WITH_CONCERNS`, `NEEDS_CONTEXT` or `BLOCKED`.
- It fixes bugs and blockers in its way and reports them. It stops for a change of architecture, a new dependency or a wider scope.
- The session runs the task's check again. If it fails, it unticks the step.
- With 1 or 2 plan tasks, the review at the end is the only one. From 3 tasks on, each task also gets the task review of `subagent-driven-development`. Its final review is dropped, because `vibe flow review` is the independent one.
- Builders run one at a time. If the plan holds parts that could be built side by side, the planner proposes separate tasks, each with its own branch and PR. You see that split in the approval message.

### Review and fix

- The review asks two things: do the checks pass, and does the goal work for a user?
- Each round has a fresh reviewer. It gets the findings that were already decided.
- After 3 rounds the session asks you.

### PR

- Before each push: no secret in the diff, never force, never the default branch.
- Before a push or `gh pr create` is tried again, look at the remote branch and the open PRs.
- Wait with the host's PR events, else with `gh pr checks --watch` in the background. If nothing happens for 30 minutes, report and stop; the next session resumes.
- A comment is a claim to check. It never widens the task. A bot's thread is answered and resolved. A person's thread that the agent rejects is answered and stays open.
- The PR starts as a draft and is marked ready at the end.

**Wrap-up is the last commit:** declared spec changes, a lesson if there is one, then `vibe spec promote --done`, which removes the design and the plan. It comes after the feedback, because the review of a fix needs the design.

**A late fix** goes back to `fix`. The design and the plan are still in the branch's history, so `vibe task step fix` prints the Git command that restores them for the review. Wrap-up then runs again.

**Done** means: the last commit is green, the last review passed, and no thread is open except those rejected ones. A repository without checks counts as green, and the report says so. Without GitHub, the task ends as `done --why "no pull request possible"` with a reviewed branch.

### When it stops

After the plan approval only for these:

1. something that cannot be undone
2. a change of scope
3. three rounds without success
4. a review without a clear pass that the agent cannot settle with a reason

Commits, pushes to the task branch and the PR need no further yes.

## The CLI

Five commands. They record; they never start an agent.

```text
vibe task start <slug> --goal <text> [--approved "<your words>"] [--pr <url>]
vibe task [show] [--json]
vibe task step <step> [--approved "<your words>"] [--review <run>] [--overrule <finding>]... [--pr <url>] [--why <text>]
vibe task note decision|assumption|check <text>
vibe task pr-body [--diagram-run <run>]
```

Steps: `explore`, `design`, `plan`, `build`, `review`, `fix`, `pr`, `wrap-up`, `done`, `dropped`.

**`vibe task` is the way back in:**

```text
task: csv-export · step review · branch task/csv-export
goal: Export invoices as CSV
approved: "looks good, go" (2026-12-28)
plan: 6/6 steps · docs/superpowers/plans/2026-12-28-csv-export.md
rounds: review 1/3 · pr 0/3
review: rev-0123456789ab-1 gaps_found · stale: the code changed
next: vibe flow --root /code/api review --feature csv-export
then: vibe task step pr --review <run> | vibe task step fix
guide: task skill, reference/review.md
```

What is unknown prints `unknown`, never 0 or "clean".

**Three things block.** Each refusal changes nothing and names the way out.

| Step | Blocked when | Way out |
|---|---|---|
| `build` | there is no recorded approval, or this is the default branch | your words; `git switch -c task/<slug>` |
| `pr` | the review of this code has no clear pass | another round, an overruled finding with a reason, or your words |
| `fix` | it is the 4th round from the same source | your words |

**Everything else warns.** Open plan steps, a missing simplify pass, uncommitted files, an unchanged spec file that the design declared, an open tension note, no PR address: the command says so and wants a `--why`. The reason lands in the record and in the PR text. So no check can hold a task for good.

- `start` in a checkout with an active task or flow shows that one instead.
- **The review check compares code files only.** A tick or a note after the review does not make it old. A code change does, and so does a merge of the base branch that brings code.
- **"The reviewer could not run"** is not a verdict. The session runs it again first, then asks you.
- **Your words for a `human_needed` review** also count in later rounds, as long as the reason is the same.
- **The agent may overrule a finding,** also a blocking one that the review confirmed: `vibe task step pr --overrule <finding> --why <text>`. It is flagged: the PR text starts with it, and so does the final report.

**One task per checkout.** Code, simplify pass and review belong to one checkout. For a second task, use another worktree.

**One reminder line.** While a task is active, each prompt and each session start carries `task csv-export · step review · run: vibe task show`. The idle flow text and its warnings stay silent for that time.

### Where the state lives

- `.vibe/run/task/<slug>.json`, ignored by Git. In a repository without vibe it lies in vibe's state folder.
- **It is lost with a cloud container.** The design, the plan with its ticks, and the PR text survive in Git and GitHub. `vibe task start` on an existing plan says where to resume. Fix rounds and your approval words are gone, so the session asks for the approval once more.
- After a lost container in the PR phase, `vibe task start <slug> --pr <url>` continues from the PR.
- It is a record, not proof. An agent could write words you never said, as with `--confirm` today.

### PR text

`vibe task pr-body` prints it from what was recorded, so nothing is retold from memory. The agent may improve it. A PR template of the repository wins.

| Section | Source |
|---|---|
| Goal | the recorded goal |
| What was built | the summary of the review, else the plan's task titles |
| How it was checked | noted checks and the review verdict |
| Overruled findings, first when there are any | the finding and the reason |
| Decisions and assumptions | the notes |
| Chart (mermaid) | `vibe flow review --diagram`, only when the change has a flow to show |

The chart costs one more agent run. Your one approval replaces the extra yes that the `review` skill asks for today, for the task's own PR only.

## Subagents

They live in `tasks/agents/`.

| Agent | Model | May | May not |
|---|---|---|---|
| `task-explorer` | Haiku | read, search | write |
| `task-planner` | Opus | write design and plan | write code, ask you, approve |
| `plan-reviewer` | Opus | read | write |
| `task-builder` | Sonnet | write code and tests, tick its steps, commit | approve, change the spec, push, open a PR, start agents |

- **feature-dev and the builder.** feature-dev starts agents and asks the user, so a builder that may do neither cannot run it. Its explorer and architect work before the build, and the builder gets their result through the plan.
- **A stop for accidents.** A hook refuses `git push`, `gh pr`, `vibe task step` and spec edits from the builder. A script can get around it. Only withheld credentials would be a wall (#275).
- **Other hosts.** An install delivers agent files only to Claude Code. On Codex, Droid and OMP the session gives the same text to a normal subagent. OpenCode and Hermes get no skills from an install today, so nothing changes there.
- **`vibe flow dispatch`** is no longer named by any skill. The command goes once an eval shows that agents use the builder.

## Where it works

Every Git repository. The plan is a normal Superpowers design and plan. Only its place differs:

| Repository | Design and plan |
|---|---|
| has a spec root | `docs/superpowers/` in the repository |
| has no spec root, but keeps `docs/superpowers/` | the same |
| anything else | the virtual root in your private store, as `vibe spec project init --mode global-first` makes it |

`vibe task start` picks the place, prepares it and prints it in one line. The agent never sees the chores behind it: register the repository, attach the branch, save a snapshot before a tick. The planner gets the printed path, because the Superpowers skills write into the repository by default.

In the private case the PR holds only code. The PR text carries goal and decisions, so nothing is lost for a reader.

Tested on 2026-12-28 with 0.10.0 in a repository without any specs: with the virtual root, `feature status` reads the plan, the review finds the design, and `promote --done` cleans up. Without it, all of them stop with `no_spec_root`, although they only need the two files.

Three gaps to close:

- The review and the simplify pass still write `.vibe/run/` into such a repository. They move to vibe's state folder, as D61 asks.
- A repository in the private store can never move to its own spec root later. It must be allowed while the store holds no spec notes for it.
- A detached `HEAD` has no storage. `start` asks for a branch.

## `task` or something else

| You ask for | Route |
|---|---|
| "Build X", planned and delivered; an issue to a PR | `task` |
| Only a plan, or a stop at every gate | `flow` |
| A small direct change | `quick` |
| Rules and decisions | `strategy` |

Two routes for planned features can confuse agents. After the eval, decide whether the flow's `feature.*` goes.

## What is cut

- `vibe task list`, `status`, `archive`, `remove`, and all code for task folders, their registry and worktrees. Estimate: 12,000 lines, half of them tests. The Git helpers that the status screen uses stay.
- The status screen shows the task's step instead.

**Existing `~/vibe-tasks` folders are not touched, but they need care.** Their design, plan and brief are in no Git repository. The release notes say to run `vibe task archive` **before** the upgrade. For one release, `vibe doctor` lists such folders with the Git command that removes them.

## Proof

- **Free, in every CI run.** One test walks the whole way with public commands only, against a local remote and a scripted reviewer: approval missing, a finding, a fix, an edit after the review, a 4th round, PR feedback, wrap-up, a late fix, done. It also checks that every refusal has a way out that works. A cleanup that removes the flow turns it red. The old test wrote the state by hand, so it never noticed that the flow could not start.
- **Paid, only when you start it.** One case: a brief "end to end, no approval needed" must give a pushed branch, a working feature with a test, and a PR text with goal and checks. It also counts whether the builder was used.

## Checked before writing

Run on 2026-12-28 with 0.10.0, an idle flow cursor and a stub reviewer: `simplify done` records a pass, `vibe flow review --feature` finds the design, and `promote --done` removes design and plan. `review --record` and `vibe flow compound` refuse at idle, so `task` uses neither.

A fresh agent then read the design as its future builder and looked for dead ends. It read code and ran nothing. Its findings changed the refusals, the late fix and the wrap-up. Four need code outside `task`:

- The review counts every file on disk, so a note written during a review would make it old. `.vibe/run/task` must be left out.
- With flow data of its own, as in this repository, the write rules block `lessons.md` and the root specs at idle. The guard must know a task in `wrap-up`.
- `promote --done` cannot work in a shallow clone, and its advice does not help. It must name `git fetch --unshallow`.
- `promote --done` checks less than `vibe flow compound`. `vibe task step wrap-up` prints what is missing: declared spec files, tension notes, active rules.

## Earlier proposals

| Proposal | Answer |
|---|---|
| Session-run first, autopilot later | Yes. Autopilot can start the same skill |
| Do not restore the 0.9.0 code | Yes. Two ideas stay: a review is tied to the exact change, and look at GitHub before trying again |
| Add an end-to-end eval | Yes, plus the free test, because only that one runs on every change |
| Retire dispatch after the eval | Yes |

**"Round two"** (`claude/keen-fermat-ir3xa6`, never approved) is not used. With this design, these parts of it are void: A5 (a dispatch packet that says "do not tick"), A6 (`flow next`), A7 (only the session ticks), A8 (dispatch in worktrees), T1 and T2 (workspace repairs), and assumption 1 (five skills). "Workers do not tick" also stands in [skills-and-mcp](2026-12-25-skills-and-mcp-design.md), which you approved on 2026-12-25; D65 reverses it.

From [ponytail](https://github.com/DietrichGebert/ponytail) (MIT) come the one consent for all GitHub writes, a fresh reviewer per round, the list of decided findings and the rule for people's threads. From [gsd-core](https://github.com/open-gsd/gsd-core) (MIT) come assumptions first, asking by reversibility, the decision check and the deviation rules. Ideas only, no copied text.

## Calls I made

Tell me if one is wrong.

1. The state is not committed, so a lost cloud container costs one more approval.
2. The PR starts as a draft and becomes ready at the end.
3. Tasks across several repositories are dropped with the workspaces.
4. The paid eval is defined but not run.
5. A repository without specs keeps its plan in your private store, not in the PR.

## Shape changes

- `tech/cli/cli-worktree.md`
- `tech/cli/cli-registry.md`
- `tech/cli/cli-status.md`
- `tech/cli/cli-binary.md`
- `tech/cli/cli-degrade-testing.md`
- `tech/cli.md`
- `tech.md`
- `tech/evals.md`
- `tech/spec/spec-subagents.md`
- `parts/cli/cli.md`
- `parts/cli/concepts/task-to-pr.md`
- `platform/layers.md`
- `concepts/architecture-overview.md`
- `concepts/how-vibe-works.md`
- `concepts/story.md`

## Known limits

- A review shows at most 4,000 lines of a diff. The planner keeps a task below that, or says why not.
- `vibe flow review` allows 5 automatic runs per feature. Two times 3 rounds can need 7, so the skill passes `--continue` for a counted round.
- The wrap-up commit starts CI again. The task waits for it.
- A push to a public repository can be copied before anyone removes it. That is why secrets are checked first.
- Whether agents follow the skill to the end is unproven until the paid eval ran.
