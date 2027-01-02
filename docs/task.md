# Task

Use Task when you want a feature planned or delivered as a pull request. Ask your agent for
the outcome, constraints and acceptance checks. For example, “Plan and build CSV export on
the invoice list. Use the existing visibility rules and test an account that can see only one
team's invoices.” If those rules need a decision, settle it through [Strategy](strategy.md).
For a bounded change you want done directly, ask [Quick](quick-debug.md).

## From brief to approval

The agent explores the relevant code and spec, writes a design in `docs/superpowers/specs/`,
then prepares a plan in `docs/superpowers/plans/`. The design links the rules it must conform to.
Each plan task points to notes found by `vibe spec for` for the files in scope. A separate plan
reviewer checks the plan.

The default question is “Approve plan and approve ship for `<feature>`: build it, push this
branch, open the PR and wrap up once the review has passed?” A yes covers building, commits,
pushing the task branch, the PR and its feedback, and wrap-up after review passes. If you
approve only the plan, the agent asks again before pushing. Discuss any scope expansion with
the agent before it proceeds. The approval authorizes an ordinary push of the task branch.

## Build, review and handover

1. The main agent dispatches one builder at a time. The builder writes the
   regression test first when applicable, runs checks and ticks verified plan steps.
2. The agent simplifies the diff, reruns checks and records an independent review with
   `vibe flow review --record`. Findings can send the work back for fixes and another review.
3. The agent pushes the reviewed branch and opens a draft PR. It works through CI and review
   feedback, then wraps up approved changes to the spec's description and any durable lesson.
   You get the PR, its evidence and the remaining decisions. You merge it.

On the regular adopted-repository path, [Flow](flow.md) tracks the feature gates and receipts.
A repository without a spec root uses the guest path through Quick states and keeps Task's
temporary documents out of the committed changes. Resume with `vibe flow status`, then read the
plan ticks, approval record and PR. The [Task skill](../tasks/SKILL.md) covers guest mode,
feedback and wrap-up.
