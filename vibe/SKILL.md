---
name: vibe
description: >-
  Use when starting any work in a vibe repository: a fix, feature, review, plan, resume or setup. Load it first.
user-invocable: true
argument-hint: "[spec|flow|strategy|quick|review|task|config|debug]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# vibe

## What this is

vibe is a workflow harness for coding agents. One cursor decides where the work is, and eight
capability skills carry it: `spec`, `flow`, `strategy`, `quick`, `review`, `task`, `config` and `debug`.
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
4. If the work needs two skills, load both: `spec` before `flow`, `flow` before `review`.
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
| config data | `.vibe/spec.json`, `vibe.json` at the root — the schema lives in `docs/spec`, not in a skill |

**Workflows** are sequences with an entry condition and an exit verdict. They use infra; they are not infra.

## Which skill loads when

Take the first row that matches. When the work also needs a later row, load that one too.

| The request | Load | It owns |
|---|---|---|
| About the active flow (continue, approve, abort, where it stands), `/flow`, or set up or repair vibe in a repository | `flow` | the cursor, the state machine, the gates and the per-turn orders |
| Plan a feature, or deliver one as a pull request: a wanted plan, a brief or an issue; continue one; start a workspace for work that needs isolation, runs in parallel, or spans repositories or sessions; or list, resume, archive or remove a task workspace | `task` | the path from a brief to a pull request, and task workspaces |
| Change direction, principles, requirements, decisions, milestones or other spec rules, or settle a tension note | `strategy` | the strategy track and the two `strategy.*` states |
| Write or edit a requirement, PRD, design, plan, roadmap or decision, or anything under the spec root or `docs/superpowers/` | `spec` | the spec layer and its routing table (`strategy.md`, `feature.md`) |
| Review or verify a change, branch or pull request | `review` | the review contract, severity and the evidence rule |
| Change or check vibe's install, sync, drift, agents, MCP servers, skills or shared instructions | `config` | where each host keeps its copy, and what `vibe doctor` compares |
| Find why a defect happens when the cause cannot be read from the code, or `/vibe:debug` | `debug` | the diagnosis: reproduce, probe, count the runs, accept a cause; `quick` then fixes |
| Any other change to code or docs: a bug, a typo, a rename, a flag, a command, a feature asked for outright | `quick` | the quick track, its states and the request rule |

Choose the workspace before design: before new work, check `vibe task list --json` and resume
matching work from its `flow_root`. A single-repository change otherwise stays in the current
checkout. An unregistered repository stays there unless the user asks to register it.
Outside Git, explicitly invoke the installed Task skill with the workspace ID to resume.

`config` appears in both lists on purpose: it is **a workflow whose subject is infra**. Loading it means
*changing* the state that the other rows *read*.

`strategy` and `quick` are the entry arcs: load them when the work starts from nothing. `flow`
takes over once the cursor moves. `spec` and `flow` are not alternatives. `flow` sequences the
work and hands its spec states to `spec`; `spec` decides what the rules are, `flow` decides when
they are written. `review` is called by `flow`'s verify state, and can also be loaded directly to
review a change outside a flow. `task` runs a flow from a brief to a pull request; it does not replace it.

**If two rows seem to fit, ask:**

- `quick` or `task`? Did they ask for the change, or for a feature to be planned first or taken to a pull request? The change is `quick`, whatever its size, unless it needs isolation, runs in parallel, or spans repositories or sessions: that is `task`.
- `strategy` or `spec`? Does it change a rule, or a document that follows the rules? A rule is `strategy`.
- `flow` or `task`? Are they steering the active flow, or asking for a feature to be planned or delivered? Steering is `flow`; the rest is `task`.

## The tools

vibe has one CLI and one small MCP server over the same files.

- **Plans:** use the MCP tools `spec_plan` and `spec_tick` when your tool list has them. If not, use the CLI. No step needs MCP.
- **Everything else is CLI:** `vibe flow` for the cursor, orders, gates and reviews, `vibe spec` for lessons and checks, `vibe task` and `vibe config`.
- **In a worktree,** pass its path as `checkout` in every MCP call. In a `vibe task` workspace pass the workspace root instead: [why](reference/tools.md#in-a-worktree-or-another-folder).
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