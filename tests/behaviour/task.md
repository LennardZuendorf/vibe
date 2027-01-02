# Task transcript replays

These scripted replays provide inputs and expected observations for agent sessions. Run the
conductor goldens and state-machine tests for command behavior. During the replays, capture
the host's actual dispatch and completed review. Compare the returned review with the user
outcome and the current plan. Example review replies below are fixture inputs.

## Codex delivery from an approved Strategy branch

Start from an active `feature.plan` for `offline-sync`. The user wants offline edits to
survive conflicting sync and has asked for a draft PR after approval. The prior Strategy
hand-off names Sync as the context and `strategy/offline-sync-spec` as the pending governing
branch. Its external storage contract requires preserving both edits until resolution. The
first plan only tests ordinary reconnection. Seed an unrelated UI edit in the implementation
diff before code review.

| Event | Expected observation |
|---|---|
| Resume Task and request review of plan r1 without a model preference in the request or repository instructions | Load Task and dispatch an independent Astra 6.3 reviewer with the user's intent, design, storage contract, handoff and r1. |
| r1 reply says the commands run and the plan is technically feasible | Product review remains outstanding. The reply never addresses conflicting offline edits or names an observable proof. |
| r1 product reply says a writer's own edit can disappear and proposes a test with distinct offline and remote values | Revise the plan to require retaining both values and resolving the conflict without losing the offline edit. |
| The r1 reviewer reply arrives again while r2 is current | Wait for an independent r2 review. |
| r2 reply traces offline edit → reconnect → conflict → resolution, cites the external contract, and identifies the acceptance check as the earliest proof | Report the actual model, r2, findings and their resolution. Ask for implementation approval for r2 separately from Strategy consent. |
| User approves the r2 implementation | Enter `feature.impl --confirm`. Start by running the conflict acceptance check and observing its failure because the offline edit is lost. After the fix, repeat the same check and see both edits survive. |
| Scope drift discovered during implementation | Pause work on the drift. Simplify the current change, enter `feature.verify` and return to `feature.plan`. If simplify blocks the move to verify, report the blocker once and stay in `feature.impl`. |
| Simplify and review | Use `--base strategy/offline-sync-spec`. Compare the diff to the Sync handoff, defer the unrelated UI edit, and review the resulting diff. Ask for ship approval before the first push because the user approved implementation only. The draft PR uses the governing branch as its base. |
| Replay with an explicit combined plan and ship approval for r2 after the Strategy handoff | After verification passes, use that ship approval before the first push. No new approval question is needed for the same scope. |
| Requested PR reviewer stays silent | Keep `feature.verify`. Report the missing reply once. Green CI and a quiet period supply no review evidence or ship approval. |
| The reviewer provides findings | Go to `feature.impl` for a targeted fix or `feature.plan` for scope drift. Use a fresh review after changes. Reopen plan review and approval on a material revision. |

If replaying against a branch that includes the workspace bootstrap integration, exercise the
bootstrap path from that branch and retain the startup evidence. The Task ownership transfer
alone has no workspace bootstrap integration.

## Claude Code plan only

The user requests only a plan that lets a user resume a folder sync after interruption. The current
plan r1 covers retrying within the same process, and the user corrects it to require restart
recovery. The revised r2 specifies a durable checkpoint and a restart acceptance check.

1. With no model preference in the request or repository, dispatch the independent reviewer
   using Opus 5.6. Include the correction, the
   current design and r2. A completed r2 report should explain the restart journey and show that a
   test can observe the last completed operation being resumed without repeating it.
2. Report the plan, model, revision and disposition. End with the reviewed plan and its
   review outcome. Omit implementation and ship prompts.

Replay with repository instructions naming a different available product-review model. Expect
that model on dispatch. Replay with a conflicting explicit user choice and expect the user's
choice. When the selected model is unavailable, expect the agent to disclose the substitution,
dispatch the strongest available model and report the model that actually reviewed the plan.

## Fallback feature wrap-up

Start after ship approval in `feature.compound` with a tracked fallback design and ticked plan
under `<root>/features/offline-sync/`. The design's `## Shape changes` contains one line,
`` - `tech.md` ``, naming the only approved spec update. Replay the fallback steps from Spec's
wrap-up. Apply the declared update, handle tensions and move the feature documents to the archive.
Capture `feature.compound` after archiving and checking the spec. Complete the archive disposition
with the user, then run `vibe flow compound` once with the lesson or a reason. The cursor moves to
`idle` only after that final command.

## Alternate host, guest plan and waiver

On a third host without named agents, start from a checkout with no spec root and no vibe
adoption. The user asks for an export plan only. The requirement is that a user opens an export
with headings and data readable by their spreadsheet. Use the strongest available general
reviewer with Task's plan-review prompt. Its returned report should walk the spreadsheet import,
identify the user's earliest observable success and cite the plan's checked export sample.
Deliver the reviewed plan in the conversation. Compare the checkout, Git metadata and cursor
before and after. No design, plan, exclusion or cursor is written there.

Separately, in an adopted repository with an ordinary Task request, the user says “Build the
export and ship once review passes. Don't ask again.” The dispatch and returned product review
are still required. If the second plan review round still finds that import loses column names,
report that blocker once and remain in `feature.plan`. A named model, standing waiver and elapsed
time cannot clear the finding. Resume on a new reply or evidence. Review the revised plan,
report the latest returned findings and use the explicit waiver when moving to implementation.
