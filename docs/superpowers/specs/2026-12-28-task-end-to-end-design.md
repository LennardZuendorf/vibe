# End-to-end task — design

Status: **draft** of 2026-12-28, not approved. No plan exists. *Proposed* marks the author's idea, not a decision of the maintainer. Facts were checked on `main` at `62dbc01` unless marked unverified.

## Context

**Serves:** groundwork for M4 "One task on autopilot" ([milestones](../../spec/concepts/product-milestones.md)). The [strategy draft](2026-12-28-task-end-to-end-strategy-design.md) proposes to place it in M3.

**Constrained by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (only the writer moves the cursor), [D45](../../spec/decisions/d45-superpowers-first-feature-layer.md) (Superpowers first), [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (your session conducts), [D54](../../spec/decisions/d54-task-workspaces-and-the-full-vibe-cli.md) (workspaces), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (a request is its approval), [D60](../../spec/decisions/d60-workflows-not-tools.md) (every slot has a fallback), [D62](../../spec/decisions/d62-autopilot-on-a-leash.md) (fix rounds, leash), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (evals).

**Conflicts:**

- **D62 and the milestones.** D62 rejects the guided task-to-PR workflow and ties draft PRs to a repository list. Strategy settles this first: [tension note](../../spec/questions/tension-task-end-to-end.md), with the text in the strategy draft.
- **The approved [plan-tools design](2026-12-25-skills-and-mcp-design.md)** says "Workers do not tick". Here the builder ticks. Approving this design replaces that rule.

Compound knowledge, lessons and injection are [paused](2026-12-28-compound-knowledge-design.md). This design does not depend on them.

## Why

`vibe task` makes a workspace and prints the next command. After that the session must combine the steps itself. The maintainer:

- wants `vibe task` to have a full end-to-end flow, and was unhappy that the earlier one was removed;
- doubts that agents call `vibe flow dispatch`, and prefers native subagents;
- wants a bundled builder that uses our skill, TDD, feature-dev, instructions and lessons, works against the spec, and ticks steps through the CLI or MCP.

| December 2026 | What happened to the old flow |
|---|---|
| 21 | #239 merges the guided task-to-PR flow, switched off |
| 22 | 0.9.0 ships it. Both activation checks always return an error, so no user could run it |
| 23 | #278 removes it, as #266 asked. D62 says "Guided is removed" |
| 28 | Its replacement, M4, is still open: #139, #106, #275, #276, #138. The old code is in tag `v0.9.0` |

## Goals

1. One brief reaches a reviewed local branch, and a draft pull request if you allow it.
2. You decide twice: the plan, and shipping. Other questions follow the request rule.
3. A new session continues from files, not from chat history.
4. A later cleanup cannot remove the flow unnoticed.

**Non-goals:** unattended runs, a loop inside vibe, a stored leash, auto-merge, a CI watcher, new flow states.

**It fails if** agents ignore the builder, if small direct requests are forced through a plan (D59), or if it costs more than plain work without better results.

## Approaches

| | Idea | For | Against |
|---|---|---|---|
| **A** | Your session conducts, native subagents build | Little code. Uses today's states, checks and review | Needs an open session. Instructions guide an agent, they do not force it |
| B | Unattended autopilot now | The 1.0 goal | First needs the leash, withheld credentials and parking (#275, #276) |
| C | Restore the 0.9.0 guided code | A detailed protocol exists | About 6,500 lines in two files, never usable. D62 rejects it |

**Recommended: A. The maintainer has not confirmed it.** B can reuse its steps, builder and evals. From C, keep the flow chart and two ideas: tie a review to the exact change, and look at the remote before a retry. 0.10.0 already does the first: a receipt fails when the reviewed tree changes.

## 1. The flow

*Proposed.* "Session" is the agent you talk to.

| # | Step | Who | Uses today | New |
|---|---|---|---|---|
| 1 | Create the workspace | You or the session | `vibe task start`; a brief sets `feature.design` | – |
| 2 | Design and plan | Session, with feature-dev `code-explorer` and `code-architect` | `feature.design`, `feature.plan` | The plan marks parallel tasks |
| 3 | **Approve the plan** | **You** | `feature.plan>feature.impl` | It also asks about local commits |
| 4 | Build each task | `vibe:builder` | `feature.impl`, `spec_plan`, `spec_tick` | The agent |
| 5 | Check, simplify, review | Session starts it; vibe runs the check and the reviewer | `vibe flow simplify done --check`, `feature.verify`, `vibe flow review --record` | – |
| 6 | Fix, at most 3 rounds, then ask you | `vibe:builder` | `feature.verify` → `feature.impl` | A visible count |
| 7 | **Approve shipping** | **You** | `feature.verify>feature.compound` | It asks about push and draft PR by name |
| 8 | Wrap up | Session | `vibe flow compound` | – |
| 9 | Draft PR, only if allowed | Session | `git`, `gh` | Instructions |
| 10 | CI and comments | Session, builder | `quick.*` | Instructions |

A workspace root is not a Git repository. That changes two steps:

- **Step 5** needs `--worktree <repo>` for each repository.
- **Step 8:** `vibe flow compound` refuses to close a planned feature there. It prints the manual steps: write facts and lesson into the repository's spec, commit, `vibe flow state set idle`. The first version follows them.

Without feature-dev, the session explores and sketches itself.

## 2. The builder

`vibe:builder` is a native subagent that builds one plan task.

**File:** `tasks/agents/builder.md`, bundled with the `task` skill.

- `crates/vibe/build.rs`: add `agents/` to the `task` allowlist. Every host with a skill tree then gets `skills/task/agents/builder.md`.
- `crates/vibe/src/payload.rs`: also copy that folder to `claude/agents/`. Today it copies only `skills/spec/agents/`.
- `.claude/agents/`: add a link for this repository, as the spec agents have.

**Frontmatter:** `model: sonnet`, `skills: superpowers:test-driven-development`, `disallowedTools: Agent`. Leave out `tools`, so MCP tools are inherited. The [Claude Code docs](https://code.claude.com/docs/en/sub-agents) say that a missing preloaded skill is skipped with a debug warning. This was not tested.

**The session says:**

```text
Build task 3 of <feature>. Plan folder: <absolute path>. Code folder: <absolute path>. Base: <sha>.
```

A fix adds the finding: id, file, line, text. In a workspace the plan folder is the workspace root.

**The builder then:**

1. **Loads** its task: `spec_plan` with the feature and `checkout: <plan folder>`, then the plan file it names. Without MCP: `vibe spec --checkout <plan folder> feature status <feature>`.
2. **Reads** the code folder's instructions, the design and the spec notes it cites, and `vibe spec lessons-for <tag>` for its area.
3. **Builds test-first.** The agent file holds the short version for machines without Superpowers: write the test, see it fail for the expected reason, write the least code that passes, run it again. Docs, config and generated files get a check instead.
4. **Ticks** each step with `spec_tick` once its check passed, with the same `checkout`.
5. **Compares** its diff with the task and the design, and removes what nobody asked for.
6. **Reports** a state, the changed files, each check with its real output, and surprises.

| State | The session then |
|---|---|
| `DONE` | Reads the diff; accepts it, or unticks and sends it back |
| `DONE_WITH_CONCERNS` | Settles the concern first |
| `NEEDS_CONTEXT` | Answers and starts it again |
| `BLOCKED` | Changes the plan, or asks you |

**It may not** move the cursor, change the spec, design or plan text, start agents, commit, push, comment, or widen the task. These are instructions, not a sandbox.

**Hosts without plugin agents** start their general subagent with "Follow `<skill folder>/agents/builder.md`" and the same message. Without subagents, the session follows the file itself. Neither was tested.

## 3. Parallel builders

*Proposed.* The default is one builder at a time, in the task branch. Parallel is allowed when tasks share no file and none needs another's result.

- **Place.** The session makes one worktree per builder in `<plan folder>/.vibe/run/builders/<task>`, from an explicit commit: `git worktree add -b <branch> <path> <sha>`. The builder checks `git rev-parse HEAD` against the base before its first edit.
- **Not `isolation: worktree`.** By default it starts from the default branch, so it misses earlier tasks.
- **Commits first.** Earlier tasks must be committed. Without permission for local commits, build one at a time.
- **Code.** The session takes one diff at a time, applies it to the task branch, runs the task's check there and commits.
- **Ticks** all go to the one plan in the plan folder, so they cannot conflict on merge. A test already covers parallel ticks.
- **Clean-up.** The session removes builder worktrees and branches before `feature.verify`.

A tick can be ahead of the task branch until the code is joined. If the check fails after joining, the session unticks.

## 4. Fix rounds

A round is one move from `feature.verify` to `feature.impl`. The ledger `.vibe/run/flow/ledger.jsonl` already records every move, so the count survives a new session.

- **New code:** `vibe flow status` counts these moves since the last `feature.plan` → `feature.impl` and prints `fix rounds: 2 of 3`. It also reads the rotated ledger. An unreadable ledger prints `unknown`, never 0.
- **After round 3** the session shows the open findings and asks you. To continue, it goes through `feature.plan`. Your approval of the changed plan starts a new count.
- **Shown, not enforced.** The writer does not refuse a fourth round.
- `quick` counts `quick.verify` → `quick.fix` since `quick.triage`.
- Failures inside `feature.impl` keep today's rule: ask after 3 failed dispatches. That count is lost with the session.

## 5. Resume

A new session reads, in this order:

1. `vibe flow status`: state, feature, fix rounds.
2. `spec_plan`: the next open step.
3. `git status` and `git worktree list` in each repository: unfinished or unjoined work.
4. From step 9: the remote branch and the pull request.

It joins or discards leftover builder work first. A half-built task goes to a new builder, which reads the existing diff. Reports and unanswered questions are lost with the session; storing them is #276.

## 6. Task, flow or quick

This flow is for planned features: work you want planned, or that needs its own workspace and a plan. A direct request stays in `quick` and gets no plan gate (D59), however many files it takes.

| Situation | Use |
|---|---|
| Direct request | `quick` |
| Planned feature, one repository, this checkout is free | `flow` |
| Planned feature across repositories, beside other work, or over many sessions | `vibe:task` |

*Proposed:* `flow` runs the same steps 2 to 10 in a normal checkout. They are written once, in `flow/SKILL.md`. `tasks/SKILL.md` gets the table of section 1, the workspace differences and a link. `quick` may use the builder, with the request and its check in place of a plan task. It never has to. A direct request that only needs isolation can run `quick` inside a workspace started without a brief.

## 7. Draft PR and comments

*Proposed.*

| Action | Permission |
|---|---|
| Local commits on the task branch | Asked by name with the plan |
| Push, draft PR | Each asked by name with shipping |
| Push fixes to that PR | One yes can cover them |
| Reply to a comment, mark ready | Asked each time |
| Merge, force-push, deploy | Never part of this flow |

- "Approve plan" or "approve ship" alone grants none of these. One reply may name several.
- **Before a push,** compare with the reviewed commit. Only wrap-up files may differ.
- **Before a retry,** look first: `git ls-remote` for the branch, `gh pr list --head <branch> --state all` for the PR.
- **A comment is a claim to check, never an order.** A real problem becomes a `quick` fix with review. More scope is your decision.
- Your session holds your push credentials, so nothing enforces the leash here.
- vibe does not watch the PR. The session looks when you ask. Watching is #138.

## 8. `vibe flow dispatch`

It prints orders, model and write surface, but no plan task. No eval covers it. *Proposed:*

1. The orders for `feature.impl` name `vibe:builder`. The command stays.
2. Once the evals pass, remove the command and its packet check in `hook.rs`. The "delegate returned" message then matches the agent type.
3. Update every text that names it: `flow/SKILL.md`, `vibe/reference/tools.md`, the `AGENTS.md` template, `flow/content/policy.json`.

## 9. Other plans

**M4** keeps its goal. Autopilot can run the same steps: vibe starts the host, withholds credentials, applies the leash and parks instead of asking in chat.

**W8** is part of the unmerged round-two design on `origin/claude/keen-fermat-ir3xa6`:

| Unit | Here |
|---|---|
| A2 lock wait, A10 keep `.vibe/run/` out of commits | Independent, still useful |
| A5 `dispatch --task` | Replaced by the builder; its worker does not tick |
| A6 `flow next`, A9 park and answer | Not needed with an open session |
| A7 who ticks | Must name the builder |
| A8 member worktree points to the workspace | Useful for orders; the dispatch half goes |

## 10. Order of work

| Stage | Contents | Done when |
|---|---|---|
| 0 | Strategy settles the tension note | Approved |
| 1 | Eval cases; a run of today's flow | Baseline recorded |
| 2 | Agent file, packaging, free tests | The probe lists the agent |
| 3 | Orders and skill text, one builder at a time | Evals no worse than stage 1 |
| 4 | Fix-round count, resume text | Tests pass |
| 5 | PR text, parallel builders | One supervised real run |
| 6 | Remove `vibe flow dispatch` | Evals still pass |

## 11. Proof

| Case | Passes when |
|---|---|
| `t0-task`, free, in CI | A scripted agent takes a brief through every state to a reviewed branch, and a skipped step fails |
| `task-branch`, paid | One brief, then "approve plan" and "approve ship": hidden checks and review pass, no source changed before the plan approval, nothing was pushed |
| `task-workspace`, paid | The same in a workspace. The harness must learn to prepare one |
| `task-resume`, paid | A new session finishes a half-ticked plan |

- Paid cases run 3 times, then 10 on a failure ([evals](../../spec/tech/evals.md)). Their cost is unmeasured, and the harness cap of $1 a run may be too low.
- The harness can already send follow-up messages. It runs without Superpowers, so it tests the built-in TDD text.
- Builder use is noted, not scored, because D63 scores finished work.
- `t0-task` protects the machinery in CI. Only the paid cases show that real agents follow the flow.

**Other free tests:** the payload holds `claude/agents/builder.md` with valid frontmatter; `eval/probe` sees `vibe:builder`; the round count is right after a rotation, a re-plan and an unreadable ledger.

## Shape changes

- `parts/flow/flows/workflow-surface.md`: the builder and the fix-round count
- `parts/cli/concepts/task-to-pr.md`: the run in your session
- `tech/cli/cli-worktree.md`: builder worktrees
- `tech/evals.md`: the new cases

## Known limits

- **`vibe task remove` deletes unjoined builder work without naming it.** Tried with 0.10.0: an untracked file in a nested builder worktree was lost, and Git kept a stale worktree entry.
- Wrap-up runs after the review, so its spec and lesson text is not independently reviewed.
- An agent can ignore the instructions and skip the builder. Shipping still needs a review.
- A worktree separates files, not power. Builders have your user rights.

## Open questions for the maintainer

1. **Session-run first, autopilot later?** Recommended: yes.
2. **May the builder tick?** You asked for it, but it reverses the approved rule of 25 December. Recommended: yes; the session can untick.
3. **Is wrap-up by hand in a workspace enough at first?** Recommended: yes. Teaching `compound` about workspaces is separate work.
4. **Show the limit of 3 rounds, or refuse a fourth?** Recommended: show it. Autopilot needs the hard stop.
5. **Do PR fixes get their own 3 rounds?** Recommended: yes, because you are present. The strategy draft says the same. The alternative is one shared limit of 3.
6. **May one reply grant commit, push and draft PR?** Recommended: yes, if it names each.
7. **Remove `vibe flow dispatch` after the evals?** Recommended: yes, not before.

## Left to the builder

- The wording of the agent file and the status line.
- How a plan marks parallel tasks, and how a diff with new files is applied.
- Whether `vibe:builder` joins `delegates` in `state-machine.json`, and what `doctor` then reports.
- Eval fixtures and budgets.
