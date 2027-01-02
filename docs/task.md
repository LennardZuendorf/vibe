# Task

Use Task when you want a feature planned or delivered as a pull request. Ask your agent for
the outcome, constraints and acceptance checks. For example, “Plan and build CSV export on
the invoice list. Use the existing visibility rules and test an account that can see only one
team's invoices.” If those rules need a decision, settle it through [Strategy](strategy.md).
For a bounded change you want done directly, ask [Quick](quick-debug.md).

## From brief to approval

The agent explores the relevant code and spec, writes a design in `docs/superpowers/specs/`,
then prepares a plan in `docs/superpowers/plans/`. The design links the rules it must conform to.
Each plan task points to notes found by `vibe spec for` for the files in scope. Independent product
and technical reviews check the current plan. For product review, the agent follows your explicit
model choice, then repository instructions, then [Task's host defaults](../tasks/SKILL.md#plan-review).
If the selected model is unavailable, the agent discloses the substitution. The agent reports the
model used, plan revision, findings and their disposition. Material changes are reviewed again.
This applies to plan-only and guest plans and to approval waivers. A plan-only request ends with
the reviewed plan.

```mermaid
flowchart LR
    brief[Brief and user corrections] --> plan[Design and plan]
    plan --> review[Independent product and technical review]
    review -->|findings| plan
    review -->|plan-only request| done[Reviewed plan]
    review -->|current plan| approval[User approval to implement]
    approval --> build[Build]
    build --> verify[Verify and review]
    verify -->|targeted fixes| build
    verify -->|scope drift| plan
    verify -->|passed| ship[User ship approval]
    ship --> pr[Push and open PR]
    pr -->|feedback requires changes| build
    pr -->|feedback resolved| wrap[Wrap-up]
```

The default question is “Approve plan and approve ship for `<feature>`: build it, push this
branch, open the PR and wrap up once the review has passed?” A yes covers building, commits,
pushing the task branch, the PR and its feedback, and wrap-up after review passes. If you
approve only the plan, the agent asks again before pushing. Discuss any scope expansion with
the agent before it proceeds. The approval authorizes an ordinary push of the task branch. A Strategy handoff requires separate
Task approval. Material plan changes require renewed review and approval.

## Build, review and handover

1. The main agent dispatches one builder at a time. The builder writes the
   regression test first when applicable, runs checks and ticks verified plan steps.
2. The agent simplifies the diff, reruns checks and records an independent review with
   `vibe flow review --record`. Findings can send the work back for fixes and another review.
3. The agent pushes the reviewed branch and opens a draft PR. It works through CI and review
   feedback, then wraps up approved changes to the spec's description and any durable lesson.
   You get the PR, its evidence and the remaining decisions. You merge it. PR feedback is separate
   from plan and ship approval. Missing reviewer feedback leaves the work resumable.

Scope PRs by business capability and owning domain. Move unrelated changes to follow-ups. Keep
governing spec and implementation in separate PRs. Stack dependent work on its prerequisite and
recheck against the actual base after it moves. For contract changes, ship a compatible provider
first, migrate consumers separately, then retire the old shape. Explain an atomic exception and
its compatibility evidence in the PR.

Vibe routes and coordinates the cursor; Task owns the `feature.*` procedures and orders. On the
regular adopted-repository path, [Flow](flow.md) tracks the feature gates and receipts.
A repository without a spec root uses the guest path through Quick states and keeps Task's
temporary documents out of the committed changes. Resume with `vibe flow status`, then read the
plan ticks, approval record and PR. The [Task skill](../tasks/SKILL.md) covers guest mode,
feedback and wrap-up.
