---
type: tech
applies: ["crates/vibe-flow/**", "crates/vibe/**", ".vibe/run/flow/**"]
updated: 2026-12-29
---
# Headless independent review
Status: not built as written. A different engine shipped, with its own finding format; [independent review](flow-review.md) records what exists. Retiring this note belongs to strategy.
Design for requirement 8, [independent review](../concepts/requirements.md), decided in [D53](../decisions/d53-one-orchestrator-session-guided.md). It reuses the [trusted verification receipt](flow-trusted-verification.md) and adds no second mint path.
## Review is a check
The Flow writer spawns the reviewer itself, as one entry in the approved scope's check list marked `kind: review`. The receipt already records each check's argv, cwd, exit code and output digest as observed, and re-derives `candidate.worktree` before the first check and after the last. A reviewer that mutates the tree therefore invalidates its own receipt, on every host, with no host sandbox needed.
A receipt whose review check ran as a writer-spawned process distinct from the implementing session is `review.independent = true`. Any other receipt keeps `independent = false` and fails `verification_not_independent` at a scope that requires it.
## Dispatch
One adapter per host: `dispatch(prompt, cwd, scope) -> exit + output`. The prompt carries the approved plan units and the diff range of the candidate. The adapter runs the host non-interactively with stdin closed (a headless CLI inside a read loop eats the loop's input) and a read-only scope. Which host command and which read-only flags work is proven per host in [#106](https://github.com/LennardZuendorf/vibe/issues/106), not assumed here.
The default reviewer host differs from the implementer's host when two hosts are configured. That is a recommendation, not an enforced rule: one host can review its own work in a fresh session.
## Findings
The reviewer returns JSON on stdout: a list of `{severity, file, line, claim, evidence}`, `severity` is `blocking` or `advisory`. The producer parses it against a `review-findings` schema.
- Any `blocking` finding makes the verdict `gaps_found` and sends quick work back to `quick.fix`; a task stays in `task.reviewing`. In a task the agent may overrule a finding with a reason, which the pull request shows first ([D65](../decisions/d65-task-runs-end-to-end.md)).
- Unparseable output, a spawn failure or a timeout is `inconclusive`, a refusal, never a pass.
- Findings are data. They are shown to the human and the implementer and never injected as orders.
## Binding and tasks
The review receipt binds the same candidate, plan, scope and revision as the verification receipt, and its `receipt_id` joins the approval that closes the work. A candidate change invalidates both.
`vibe task review` reviews the one checkout of the task. A task across several repositories is not supported.
## Decided
- Findings inform. Whoever sets one aside, you or the agent in a task, gives a reason, and it is recorded.
- Independent means a separate, fresh process the writer spawns. A different host is the default recommendation, not a rule.
- The findings schema is versioned with the receipt schema.

[Trusted verification](flow-trusted-verification.md)
