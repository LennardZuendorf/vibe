# The task flow works: design

**Goal:** `/vibe:task` takes one feature from a brief to a pull request that is ready to merge, on the `feature.*` states and commands that vibe has today.

## Context

- Serves: [D65](../../spec/decisions/d65-task-runs-end-to-end.md).
- Constrained by: [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (one orchestrator session), [D56](../../spec/decisions/d56-the-spec-is-context.md) (the spec is context), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (the request is the approval), [D61](../../spec/decisions/d61-a-guest-leaves-no-trace.md) (a guest leaves no trace).
- First of three pull requests. Then `task-hold` (fix what real runs show) and `workspace-cut` (remove the workspaces).

## The flow

| Step | State | Who | How |
|---|---|---|---|
| Explore | `feature.design <name>` | 1 to 3 Haiku `Explore` agents; `feature-dev:code-explorer` for a deep trace | the brief against code, spec and lessons; every answer has a file and line |
| Design | same | main session with the user | `superpowers:brainstorming`; `feature-dev:code-architect` for a real choice; one short list of questions, each with a recommendation |
| Plan | `feature.plan` | main session writes, `plan-reviewer` (Opus) checks, at most 2 rounds | `superpowers:writing-plans`, `vibe spec validate --strict`, commit both documents |
| Approval | plan gate | the user, once | "Approve plan and approve ship for `<feature>`: build it, push this branch, open the PR and wrap up once the review has passed?" The words go into the plan: `**Approved:** <date> "<words>"` |
| Build | `feature.impl --confirm` | one `task-builder` (Sonnet) at a time | `superpowers:subagent-driven-development` with TDD; the builder ticks and commits; the session runs each check again |
| Simplify | `feature.impl` | builder edits | `vibe flow simplify`, then `vibe flow simplify done --check "<cmd>"` |
| Review | `feature.verify` | separate reviewers | `vibe flow review --record` |
| Fix | back to `feature.impl` | builder | `superpowers:receiving-code-review`, then simplify and review again; three failed rounds: ask |
| PR and feedback | `feature.verify` | session; builder fixes in `feature.impl` | push, draft PR; review again before every push |
| Wrap up | `feature.compound --confirm` | session | declared shape changes, `vibe flow compound --lesson <file>` or `--no-lesson "<why>"`, push, wait for CI |
| Hand over | `idle` | session | "Ready to merge", overruled findings first. The user merges |

## Choices

- **Today's states.** New `task.*` states and commands were designed and set aside: too much before one real run.
- **Two agent files, no explorer.** Haiku `Explore` and `feature-dev` cover exploring.
- **The gate refuses `gaps_found` even with `--confirm`.** Overruling is `vibe flow review dismiss <id>` and another recorded review.
- **The PR opens in `feature.verify`.** The steps back to `feature.impl` are free, and `vibe flow compound` can only be last.

## Limits

- One repository per task. The flow does not run inside a `vibe task` workspace.
- Without a spec root, or in a repository without vibe, the steps run on `quick.*`. The review cannot check the design there, and the lesson goes into the report. PR 2 tries this for real.
- It is guidance. Only the gates, the simplify pass and the review record are enforced.

## Shape changes

- `parts/flow/flows/workflow-surface.md` — one question may cover both feature gates; the PR opens in `feature.verify`.
- `tech/flow-review.md` — the agent may set a finding aside with a reason, which the PR shows.
- `tech/spec/spec-subagents.md` — `task-builder` and `plan-reviewer`, their models and limits.
- `decisions/d65-task-runs-end-to-end.md` — status: built in #307.
