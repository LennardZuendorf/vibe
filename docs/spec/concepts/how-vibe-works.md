---
type: concept
updated: 2027-01-02
---

# How vibe works

This is the target model. Each part names the milestone that delivers it. What runs today is described in [tech](../tech.md).

## Five kinds of work (M2)

The house rules tell the agent to ask vibe for a work order before it starts. The agent names the kind of work:

| Kind | You say | The work order asks for |
|---|---|---|
| Fix | "this is wrong" | a failing test first, the smallest fix, the check |
| Build | "add this" | the change, its tests, the docs that mention it |
| Investigate | "why does this happen" | an answer with evidence, no change |
| Review | "check my change" | findings from a fresh reviewer, no change |
| Continue | "pick up where we were" | the unfinished task, its state and the next step |

Your request is the approval. The agent stops only for the four reasons in [D59](../decisions/d59-the-request-is-the-approval.md). Two cases keep a plan gate: you asked for a plan, or spec rules change. Those use the [flow](../parts/flow/flow.md) and its cursor.

## Three ways to be present

- **Guest (M2).** The default in any repository. vibe reads the repository's rules, writes nothing of its own, and keeps its notes in your store ([D61](../decisions/d61-a-guest-leaves-no-trace.md)). A guest uses vibe for changing files and for investigating, reviewing or continuing work ([D69](../decisions/d69-instruct-injects-root-rules.md), not built).
- **Adopted (today).** The repository holds a spec root. It owns the durable facts, and vibe reads and checks them.
- **Autopilot (M4).** You brief a task and leave. vibe drives the host in its own worktree until the work is checked, or parks it with one question ([autopilot](../parts/cli/concepts/task-to-pr.md)).

## How trust works

- An agent's report is a claim. Checks that vibe runs are evidence.
- Evidence belongs to the exact change. Any edit makes it stale.
- A reviewer did not write what it reviews. Its findings inform you; you decide.

## Four concerns

The code has four parts ([D52](../decisions/d52-one-product-four-concerns.md)). You should not need to know them to use vibe.

- **Memory:** what is true and why. Specs, decisions, lessons.
- **Flow:** the state of planned work, evidence and review.
- **Steering:** the house rules and shared configuration in every host.
- **Tasks:** one status screen over every piece of work. The host or the agent makes the worktrees.
