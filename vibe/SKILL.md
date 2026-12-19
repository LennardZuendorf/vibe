---
name: vibe
description: >-
  Build, fix, refactor, plan or review work in a vibe-managed repository. Use this ALWAYS as the entry point before reading files, planning or changing code. Routes the cursor and selects spec, flow, strategy, quick, review, task or config. Also use for setup, repair and /flow commands; not for explaining unchanged code.
user-invocable: true
argument-hint: "[spec|flow|strategy|quick|review|task|config]"
allowed-tools: Read, Edit, Write, Bash
compatibility: Required: vibe. Optional: bash, jq.
metadata:
  author: lennarddib
  version: "3.0"
---

# vibe

## What this is

vibe is a workflow harness for coding agents. One cursor decides where the work is, and seven
capability skills carry it: `spec`, `flow`, `strategy`, `quick`, `review`, `task` and `config`.
This skill is the entry point. It owns the cursor, states the precedence, and points at the one
capability skill the request needs. Load that skill after this one, never instead of it.

<SUBAGENT-STOP>
If you were dispatched as a subagent for a specific task, skip this skill. Your dispatch prompt
holds your orders.
</SUBAGENT-STOP>

## The Rule

1. Invoke this skill before you read files, plan, answer "how should X be built", or write code —
   in any permission mode, including for a one-line fix or a typo.
2. Classify the work with the table below and announce the route in one line.
3. Load that capability skill and follow it. This skill does not restate its rules.
4. If the request spans two rows, load both: `spec` before `flow`, `flow` before `review`.
5. No spec root is a supported state, not an error: say "spec-less", keep the work repo-local,
   and offer `vibe spec init` once.

## Infra and workflows

Two kinds of thing live here, and confusing them is what makes the surfaces feel tangled.

**Infra** is the state and rules a workflow reads and writes. It is true before you start and after you
finish, and `vibe doctor` is what checks it:

| Load | It owns |
|---|---|
| `spec` | the rules: the spec root, decisions, features, milestones, what may be written where |
| `flow` — the machine | the cursor, the state machine, the hooks that move it between states |
| config data | `.vibe/spec.json`, `.vibe/flow.json`, `.vibe/instruct.json` — the schema lives in `docs/spec`, not in a skill |

**Workflows** are sequences with an entry condition and an exit verdict. They use infra; they are not infra.

## Which skill loads when

| The work | Load | It owns |
|---|---|---|
| Requirements, rules, decisions, milestones, strategy, a feature design or plan, any edit under the spec root or `docs/superpowers/` | `spec` | the spec layer and its routing table (`strategy.md`, `feature.md`) |
| Starting a direction from nothing: principles, requirements, decisions, milestones, or a spec root that needs its rules | `strategy` | the strategy track and the two `strategy.*` states |
| A quick fix: a small change, a typo, a bounded repair without a spec root | `quick` | the quick track, its three states and the three-file bound |
| Running the machine — setup, feature, verify, compound — or reading/moving the cursor | `flow` | the cursor, the state machine, the gates, the per-turn orders and the continuation arcs |
| Reviewing or verifying a change: the rubric, the three stages, the verdict | `review` | the review contract, severity and the evidence rule |
| Work that spans repositories or needs its own folder, branch and cursor | `task` | task workspaces and their five verbs |
| End-to-end single-checkout Feature brief or issue when the guided Feature recipe is disabled | `flow` | the standalone Feature arc at the current checkout: `spec` decides the rules, `review` gives the verdict |
| End-to-end single-checkout Feature brief or issue when the guided Feature recipe is enabled | `task` | the guided Feature recipe, with `spec` and `review` inside its workspace |
| Guided task ID when the guided Feature recipe is enabled | `task` | the guided resume action |
| Agent configuration, store, sync, installation | `config` | where each host keeps its copy, and what `vibe doctor` compares |

The guided Feature recipe is disabled in this release. Use the standalone Feature route for
single-repo work and the owned workspace route for existing workspace IDs. Honor an active
cursor when selecting a route. Outside Git, explicitly invoke the installed Task skill with
the workspace ID to resume.

`config` appears in both lists on purpose: it is **a workflow whose subject is infra**. Loading it means
*changing* the state that the other rows *read*.

`strategy` and `quick` are the entry arcs: load them when the work starts from nothing. `flow`
takes over once the cursor moves. `spec` and `flow` are not alternatives. `flow` sequences the
work and hands its spec states to `spec`; `spec` decides what the rules are, `flow` decides when
they are written. `review` is called by `flow`'s verify state, and can also be loaded directly to
review a change outside a flow. `task` wraps a flow in a workspace; it does not replace it.

## Red Flags

| Thought | Reality |
|---|---|
| "Too small for a skill" | Small work routes too. One-line fixes and typos included. |
| "I'll read the file first" | Route first. This skill tells you which files matter. |
| "I know which skill I need" | Then naming it costs one line. The cursor may disagree. |
| "I'll load `spec` directly, it's a spec change" | `vibe` owns routing. Load it, then `spec`. |
| "The user only asked a question" | "How should we build X" is design, not a question. |

<!-- vibe:route -->
vibe is the entry point for this project. Invoke `vibe` before you read files, plan or act, including for read-only requests.
Load `vibe` only if it is absent from the current main session. Follow current Flow orders for active work in the selected checkout. A read-only explanation needs no Flow transition.
Scoped workers follow their dispatch packet.
<!-- /vibe:route -->