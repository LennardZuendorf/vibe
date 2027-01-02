---
name: vibe
description: >-
  Use when starting any work in a vibe repository: a fix, feature, review, plan, resume or setup. Load it first.
user-invocable: true
argument-hint: "[spec|flow|strategy|quick|review|task|config|debug|memory]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# vibe

## What this is

vibe is a workflow harness for coding agents. One cursor decides where the work is, and nine
capability skills carry it: `spec`, `flow`, `strategy`, `quick`, `review`, `task`, `config`, `debug`
and `memory`.
This skill is the entry point. It owns the cursor, states the precedence, and points at the one
capability skill the request needs. Load that skill after this one, never instead of it.

<SUBAGENT-STOP>
If you were dispatched as a subagent for a specific task, skip this skill. Your dispatch prompt
holds your orders.
</SUBAGENT-STOP>

## The Rule

1. Invoke this skill before you read files, plan, answer "how should X be built", or write code —
   in any permission mode, including for a one-line fix or a typo.
2. Read `vibe flow status` and `vibe flow orders` first. On resume follow the resolved
   local procedure, including custom overrides. A legacy machine can point to `vibe`
   while its orders name a successor. Load only that owner. If orders are missing,
   use Flow recovery before proceeding. Classify idle work with the table below and
   announce the route in one line.
3. Load that capability skill and follow it. This skill does not restate its rules.
4. With a spec root, before you change code, run `vibe spec for <path>...` and read what it lists.
5. The main session takes the owning workflow’s moves. Load `flow` for inspection or recovery.
6. No spec root is a supported state, not an error: say "spec-less", keep the work repo-local,
   and offer `vibe spec init` once.

## Infra and workflows

Two kinds of thing live here, and confusing them is what makes the surfaces feel tangled.

**Infra** is the state and rules a workflow reads and writes. It is true before you start and after you
finish, and `vibe doctor` is what checks it:

| Load | It owns |
|---|---|
| `spec` | the rules: the spec root, decisions, features, what may be written where |
| Rust `vibe flow` | cursor storage, transitions, gates, hooks and evidence |
| config data | `.vibe/spec.json`, `vibe.json` at the root — the schema lives in `docs/spec`, not in a skill |

**Workflows** are sequences with an entry condition and an exit verdict. They use infra; they are not infra.

## Which skill loads when

Take the first row that matches. When the work also needs a later row, load that one too.

| The request | Load | It owns |
|---|---|---|
| About the active flow: continue, approve, abort or where it stands | the owner of the state that `vibe flow status` prints: `task` for `feature.*`, `quick` for `quick.*`, `strategy` for `strategy.*`, `config` for `setup.*`, else `flow` | that state's orders and moves |
| `/flow` | `flow` | inspection, recovery and forwarding to the owner |
| Change direction, principles, requirements, decisions or an inherited boundary, or settle a tension. The direct Quick requirement exception still applies. | `strategy` | the strategy track and the two `strategy.*` states |
| Plan a feature, or deliver one as a pull request: a wanted plan, a brief or an issue; or continue one | `task` | the five `feature.*` states and feature delivery |
| "Remember this", or "clean up the lessons" | `memory` | the lessons: format, lookup, capture and cleanup |
| Write or edit a PRD, design, plan or other spec document, or check the spec | `spec` | what a spec holds, lookup and validation |
| Review or verify a change, branch or pull request | `review` | the review contract, severity and the evidence rule |
| Set up or repair a repository, change or check vibe's install, sync, drift, agents, MCP servers, skills or shared instructions | `config` | where each host keeps its copy, and what `vibe doctor` compares |
| Find why a defect happens when the cause cannot be read from the code, or `/vibe:debug` | `debug` | the diagnosis: reproduce, probe, count the runs, accept a cause; `quick` then fixes |
| Any other change to code or docs: a bug, a typo, a rename, a flag, a command, a feature asked for outright | `quick` | the quick track, its states and the request rule |

`config` appears in both lists on purpose: it is **a workflow whose subject is infra**. Loading it means
*changing* the state that the other rows *read*.

`strategy`, `quick` and `task` own their states. `task` owns feature planning, delivery and resume.
`config` owns repository setup and repair. `spec` says what a spec holds, and
`strategy` decides when its rules change. The verify states call `review`, which can also review a
change outside a flow.

Read `vibe flow status` before routing a work request. Resume active work in its current state.
When idle, an explicit Strategy brief with a spec root starts directly with
`vibe flow state set strategy.brainstorm` under the Strategy skill. An explicit feature brief
within approved boundaries uses the ordinary `feature.design` entry. An undecided brief can stay idle
while you clarify its intent. Announce the chosen entry and preserve the current phase on
resume.

**If two rows seem to fit, ask:**

- `quick` or `task`? Did they ask for the change, or for a feature to be planned first or taken to a pull request? The change is `quick`, whatever its size. A feature to plan first or to deliver as a pull request is `task`.
- `strategy` or `task`? An inherited boundary change goes to Strategy even for one feature, including a combined direction, roadmap and delivery brief. Work within approved boundaries goes to Task.
- `strategy` or `spec`? Does it change a requirement or direction, or how a document is written? A requirement or direction is `strategy`.
- `flow` or `task`? Are they steering the active flow, or asking for a feature to be planned or delivered? Steering takes the first row; the rest is `task`.

## Delegation

The main session asks the user, dispatches workers, checks their results and
moves the cursor. Give each worker its scope, relevant notes, instructions and
expected evidence. Set the model explicitly. Repository preferences win.
Use the session model to orchestrate, a light worker for mechanical checks,
a mid-tier worker for ordinary changes and a strong worker for difficult work.
Follow Task’s product-review model guidance when reviewing a plan.

## The tools

vibe has one CLI and one small MCP server over the same files.

- **Plans:** use the MCP tools `spec_plan`, `spec_for` and `spec_tick` when your tool list has them. If not, use the CLI. No step needs MCP.
- **Everything else is CLI:** `vibe flow` for the cursor, orders, gates and reviews, `vibe spec` for checks, `vibe memory` for lessons, and `vibe config`.
- **In a worktree,** pass its path as `checkout` in every MCP call.
- **Tick** a plan step as soon as you saw its check pass. Builders tick their own steps.

Before your first plan read, tick or spec check, read [reference/tools.md](reference/tools.md). It has the tool and the command for each job.

## Red Flags

| Thought | Reality |
|---|---|
| "Too small for a skill" | Small work routes too. One-line fixes and typos included. |
| "I'll read the file first" | Route first. This skill tells you which files matter. |
| "I know which skill I need" | Then naming it costs one line. The cursor may disagree. |
| "I'll load `spec` directly, it's a spec change" | `vibe` owns routing. Load it, then `spec`. |
| "The user only asked a question" | "How should we build X" is design, not a question. |

<!-- vibe:route -->
vibe is the entry point for this project. Invoke `vibe` before you read files, plan or edit (`vibe:vibe` in some agents); it picks the workflow and resumes active work.
Skip it for a plain question. Load `vibe` only if it is absent from the current main session. Scoped workers follow their dispatch packet.
<!-- /vibe:route -->