# Task end to end: proposed rule changes

**Status: draft. Nothing here is applied, and nothing here is approved.** The texts under "Exact text" say "(owner)" and carry a date, because that is the form they need once approved. Until then they are a proposal.

Feature design: [task end to end](2026-12-28-task-end-to-end-design.md) (both drafts agree). Conflict note: [tension](../../spec/questions/tension-task-end-to-end.md).

## The direction, for a yes or no

> A task may run end to end in the session you work in. You give a brief and approve the plan. The host's own subagents build it, vibe runs the checks and an independent review, and findings go back at most 3 times. You approve shipping. The task ends at a reviewed local branch, or at a draft pull request if you say so for that task. This part moves forward from M4 to M3. Unattended autopilot stays in M4 with its rules unchanged. The guided code of 0.9.0 does not come back.

What the maintainer has said: `vibe task` should have a full end-to-end flow, built by a native builder subagent. What is only proposed here: session-run first, the milestone, the eval, and every sentence of rule text.

## Rules that change

| File | It says now | It would say | Why |
|---|---|---|---|
| [D62](../../spec/decisions/d62-autopilot-on-a-leash.md) | "Instead of: [...] the guided task-to-PR workflow. Guided is removed." Early GitHub writes "follow the leash" | Only the 0.9.0 recipe is rejected. A session-run task is allowed. It pushes only after your yes for that task | **Conflict.** This is the one decision that rejects the flow |
| [Product milestones](../../spec/concepts/product-milestones.md) | A brief that becomes a checked result exists only in M4, unattended | M3 also holds the session-run task. M4 is unchanged | **Conflict.** No milestone covers the flow |
| [plan.md](../../spec/plan.md) | Focus is M1; M2 starts when M1's exit criteria hold | The session-run task may be built before M1 and M2 close | **Conflict of order.** Starting now would skip two milestones |
| [Evals](../../spec/tech/evals.md) | No case runs a brief through plan, build, review and approval | A free case `t0-task`, a paid case `task-branch`, both in M3's exit criteria | **Gap.** A milestone needs an exit eval |
| [Autopilot note](../../spec/parts/cli/concepts/task-to-pr.md) | Describes only the unattended run | One section says how a session-run task differs | **Consistency only.** Not needed to make the flow legal |

## Exact text

The texts were applied to a scratch copy, without this draft and the tension note, and `vibe spec validate --strict` was run there: 0 errors, 0 warnings.

Replace the date if approval comes on another day. Set `updated:` to the same day in each file.

### 1. `docs/spec/decisions/d62-autopilot-on-a-leash.md`

Insert after the paragraph that ends "is answered here: they follow the leash.":

```markdown
**Amended 2026-12-28 (owner): a task may also run in your session.** What stays rejected is
the 0.9.0 guided recipe, with its reservations, attestations and delivery commands. A task
may run end to end in the session you work in, as
[D53](d53-one-orchestrator-session-guided.md) describes that session. It is a planned
feature, so you approve the plan and you approve shipping
([D59](d59-the-request-is-the-approval.md)).

- *Same proof.* Checks run by vibe, a fresh reviewer, at most 3 fix rounds. Then the
  session asks you.
- *GitHub writes.* The task ends at a local branch. The session pushes the branch and opens
  a draft pull request only after you say yes to that for this task. The yes also covers
  fixes for CI and review comments on that branch, in at most 3 rounds of their own. Each fix is
  checked and reviewed again before the push.
- *Same limits.* A comment is a claim to check. *Out of draft*, *Never* and no auto-merge hold.
- *Only unattended.* vibe launches the host, no credentials, the repository list, parking.
- *Limit.* Your session holds your credentials. Your yes is a rule, not a wall.
```

Replace the `**Status:**` paragraph, and keep the "Shape of a run" line below it:

```markdown
**Status:** unattended runs are planned for M4, the task in your session for M3. Guided left in M1.
```

### 2. `docs/spec/concepts/product-milestones.md`

Replace the first paragraph:

```markdown
Back to [the plan](../plan.md). Approved by the owner on 2026-12-22. **Amended 2026-12-28 (owner):** the task that runs in your session moved from M4 to M3 ([D62](../decisions/d62-autopilot-on-a-leash.md)). Issues hold the implementation detail.
```

Replace the M3 row:

```markdown
| **M3 Picks up where it left off** | 0.11 | A fresh session continues the work and recalls decisions. Bare `vibe` shows what needs you. A task runs in your session from brief to reviewed branch; you approve the plan and shipping. |
```

The M4 row does not change.

### 3. `docs/spec/plan.md`

Insert after "M2 starts when the M1 exit criteria hold.":

```markdown
**Brought forward (2026-12-28, owner).** The task that runs in your session, a part of M3, may be built before M1 and M2 close. The rest of M3, and all of M4, keep their order.
```

### 4. `docs/spec/tech/evals.md`

In "Cases", add to the end of the **Tier 0** bullet, before its final full stop:

```markdown
, `t0-task` (a scripted fake agent takes one brief through plan, build, ticks, checks, review and both approvals to a reviewed branch; a skipped step fails it)
```

Replace the **Tier 2** bullet:

```markdown
- **Tier 2:** `cont-cold`, `recall`, `task-branch`, `auto-green`, `auto-red`, `auto-park`, `auto-leash`, `par-3`.
```

Add directly below the paragraph on `stop-ambig`, with no blank line between. A note may have 60 lines, and this file has 59:

```markdown
`task-branch` (not written yet, nor is `t0-task`) gives one brief that needs a plan, then "approve the plan" and "approve shipping" in the same session. It passes when the hidden checks and the review pass on that exact change, no source file changed before the plan approval, and nothing was pushed.
```

Replace the M3 row of the exit criteria:

```markdown
| M3 | Bare `vibe` shows what needs you (case not written yet); `t0-task` passes | `cont-cold` and `recall` at least 4/5, each no worse than the plain agent; `task-branch` at least 4/5, with 0 pushes and 0 source changes before the plan approval |
```

### 5. `docs/spec/parts/cli/concepts/task-to-pr.md`

Insert before "## The leash":

```markdown
## The same run in your session

**Status:** planned for M3, before autopilot. You stay in the session, and it conducts the run ([D62](../../../decisions/d62-autopilot-on-a-leash.md), amended). It differs in four places:

- You approve the plan before the build, and shipping after the review.
- The host's own subagents build. vibe does not launch the host.
- A question is asked in the session. Nothing is parked.
- It ends at a local branch. A push and a draft pull request need your yes for that task.

Autopilot can later run the same steps without you.
```

## A new decision?

**Not needed.** D53 already makes the open session the conductor and already lets it delegate to native subagents. Only D62 stands in the way, so D62 is where the amendment belongs.

If the maintainer prefers a separate decision, the next free number is **D65**. D64 is the highest number on `origin/main`. The retired list ends at D43. No remote branch, `origin/claude/*` included, has a decision file or a mention above D64 in its Markdown.

## Rules checked that need no change

| Rule | Why the flow already fits |
|---|---|
| [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) | "It plans, delegates to its host's own subagents and talks to the human." The flow is exactly this. vibe starts a process only for checks and review |
| [D36](../../spec/decisions/d36-spec-subagents-are-real-platform-agents.md) | It fixes the two **spec** agents. It sets no limit on other agents. The builder is not a spec agent |
| [D51](../../spec/decisions/d51-the-task-is-the-work-unit.md) | A task is one feature with its context, and review is headless. "One writer per feature" names the member repository that owns the documents, not the process that ticks. It does call a plan row a *unit*; the design should use that word |
| [D54](../../spec/decisions/d54-task-workspaces-and-the-full-vibe-cli.md) | `task start` still only prints the next step. Its last bullet lets autopilot push and is silent on a session. The D62 amendment settles the session |
| [D55](../../spec/decisions/d55-two-spec-tools-with-ops.md) | No decision says who ticks. D55 even expects parallel ticks of different steps. The rule "a worker does not tick" is skill text in `vibe/reference/tools.md`, which the feature may change |
| [D59](../../spec/decisions/d59-the-request-is-the-approval.md), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) | Planned features keep both gates. A direct request keeps none, also when `quick` uses the builder. So a small direct request must not be forced through a plan |
| [D60](../../spec/decisions/d60-workflows-not-tools.md), [D45](../../spec/decisions/d45-superpowers-first-feature-layer.md) | feature-dev and the TDD skill are slot fillers. This binds the design: each needs a built-in fallback |
| [D12](../../spec/decisions/d12-orders-in-the-skill.md) | Orders for `feature.impl` may name the builder |
| [D56](../../spec/decisions/d56-the-spec-is-context.md), [D46](../../spec/decisions/d46-promote-then-delete.md) | Wrap-up after the ship approval is step 8 of the flow |
| [D58](../../spec/decisions/d58-present-everywhere.md) | An agent file is not injected text. The injection work is out of scope |
| [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) | It already asks for a recorded eval when skills change |
| [Non-goals](../../spec/concepts/non-goals.md) | "The session uses its host's own subagents." No merge, no deploy, no force-push |
| [Requirements](../../spec/concepts/requirements.md) | 5, 7, 8 and 10 apply as written. 9 covers autopilot only |
| [Principles](../../spec/concepts/product-principles.md), [how vibe works](../../spec/concepts/how-vibe-works.md) | The host does the work. A plan you asked for uses the flow and its gate |
| [product.md](../../spec/product.md), [tech.md](../../spec/tech.md) | 1.0 is still one task on autopilot. "The session you work in does the work" |

No decision mentions `vibe flow dispatch`. Retiring it needs no rule change, only the eval that D63 asks for.

## Milestone effect

- **M3 (0.11)** gains the session-run task: builder, orders, the round limit, and the draft pull request on your yes.
- **M4 (1.0)** keeps everything it has: launch without you, the leash, parking, and `auto-*`. It can reuse the steps and the builder.
- **Exit eval.** `task-branch` at least 4/5, paid; `t0-task`, free. The 4/5 copies the other tier 2 cases. No cost was measured.
- **Why two cases.** CI runs no paid eval. A later cleanup would only be caught by the free one.
- **Unverified.** `eval/run` can send follow-up requests in one session (`then` in `case.json`). It has no case in a task workspace, and the scripted agent of tier 0 does not exist yet.

## Found while checking: not a rule, but it blocks step 8

`vibe flow compound` refuses in a `vibe task` workspace. The workspace root is not a Git repository, so it lists the steps to wrap up by hand (`crates/vibe-flow/src/cmd/compound.rs`, and the [workflow surface](../../spec/parts/flow/flows/workflow-surface.md)). Read in the code, not run. The design must fix this or use the manual steps. No decision forbids the fix.

## GitHub issues (proposal only, nothing was written)

| Issue | Would change |
|---|---|
| [#106](https://github.com/LennardZuendorf/vibe/issues/106) loop | Stays in M4. Add: it runs the steps and the builder of the session-run task without a human. "Done when" stays |
| [#138](https://github.com/LennardZuendorf/vibe/issues/138) draft PR, CI, comments | Stays in M4 for unattended runs on listed repositories. Add: in a session, the session does this after your yes, in M3 |
| [#139](https://github.com/LennardZuendorf/vibe/issues/139) tracking | Add the session-run task as the first part, delivered in M3. The M4 checklist stays |
| [#276](https://github.com/LennardZuendorf/vibe/issues/276) park and resume | No change in scope. Add one line: a session asks directly, so only unattended runs park |

The session-run task needs an issue of its own in M3, linked from #139 and from the M3 tracking issue [#274](https://github.com/LennardZuendorf/vibe/issues/274).

## Questions for the maintainer

1. **Do you approve the direction paragraph?** Recommended: yes.
2. **Which milestone?** M3, its own milestone, or stay in M4. Recommended: M3. It is the next version, and M4 keeps its meaning. The cost: M3 cannot close before the task flow passes.
3. **May it be built before M1 and M2 close?** Recommended: yes, for this part only. `plan.md` still names M1 as the focus although 0.10.0 is out. GitHub shows no open M1 issue and five open M2 issues. Whether M1's exit criteria were met was not checked.
4. **What allows a draft pull request from a session?** Your yes for that task, or only repositories on a list. Recommended: your yes. You are present, and the list is not built (#275).
5. **Does that yes cover later pushes of fixes to the same branch?** Recommended: yes, in at most 3 rounds of their own after the ship approval. Without it, every CI fix needs a new question.
6. **Must the free case `t0-task` exist before M3 closes?** Recommended: yes. It is the only one of the two that CI would run.

## Apply after approval

The cursor was at `feature.design task-end-to-end` when this was written. The machine has no edge from there to strategy, so it goes through `idle`.

1. `vibe flow state set idle`
2. `vibe flow state set strategy.brainstorm`. Show the direction paragraph and the answers to the questions.
3. Wait for the maintainer's explicit approval. Then run `vibe flow state set strategy.spec --confirm`.
4. Paste the approved texts. Bump `updated:` in each file. The decisions index needs no edit, because no title changes.
5. Delete `docs/spec/questions/tension-task-end-to-end.md` and this file. Carry `tension-compound-knowledge.md` with an owner, because that work is paused.
6. `vibe spec validate --strict` must report 0 errors and 0 warnings.
7. `vibe flow state set idle`, then `vibe flow state set feature.design task-end-to-end` to continue the design.
8. Change the issues only when the maintainer asks for it.
