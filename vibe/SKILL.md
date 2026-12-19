---
name: vibe
description: >-
  Use this ALWAYS at the start of the main session in a Vibe-managed repository. Load it before
  reading files or acting, including for read-only questions. Routes build, fix, refactor, design, plan,
  review, verify, setup, config, workspace, task resume, /flow and “what next” requests. Honor
  the active cursor. Scoped subagents follow their dispatch packet.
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

vibe is the entry point for the main session in every Vibe-managed repository. Load it once at
session entry, including for read-only work. It checks which capability skills the request needs
and respects any active Flow cursor. Its capability skills are `spec`, `flow`, `review`, `task`
and `config`.

<SUBAGENT-STOP>
If you were dispatched for a scoped unit, use the dispatch packet. Follow its project rules,
scope, skill, proof and check commands. Return the requested evidence to the conductor.
</SUBAGENT-STOP>

## The Rule

1. Load `vibe` once at main-session entry in a managed repository, before reading files,
   planning or acting. If the root skill is already loaded, continue with its route.
2. Classify the request with the table below and announce the route in one line.
3. Load each capability skill the route requires. When the request spans these skills, load
   `spec` before `flow` and `flow` before `review`.
4. For a read-only explanation, use the relevant sources after loading `vibe`. An explanation
   alone needs no Flow transition.
5. If the work needs a spec and the repository has no spec root, report that it is spec-less.
   Keep the work repo-local and offer `vibe spec init` once.

## Infra and workflows

**Infra** holds the state and rules that workflows use. Run `vibe doctor` to check it.

| Infra | What it holds |
|---|---|
| `spec` | The spec root, decisions, features, milestones and write rules. |
| `flow` machine | The cursor, state machine and hooks that enforce the workflow. |
| Config data | `.vibe/spec.json`, `.vibe/flow.json` and `.vibe/instruct.json`. Find their schemas in `docs/spec`. |

**Workflows** use this infrastructure. Flow's arcs have an entry condition and an exit verdict.
Config can inspect drift and manage the settings workflows use.

## Which skill loads when

| The work | Load | How to use it |
|---|---|---|
| Requirements or Spec artifacts | `spec` | Read the matching hub and lessons. Use Spec's routing table for requirements, rules, decisions, milestones, design, plans and edits under the spec root or `docs/superpowers/`. |
| Quick | `flow` | Follow the Quick arc for bounded work. |
| Strategy | `spec` then `flow` | Use Spec for requirements and decisions and Flow for the Strategy arc and its human gate. |
| Setup, active verification or a cursor question | `flow` | Read the active state and run `vibe flow orders`. Follow its sequence, permitted writes and human gates. |
| Standalone Feature | `flow` | Use the Feature arc with Spec and Review at the current checkout. |
| End-to-end single-checkout Feature brief or issue when the guided Feature recipe is disabled | `flow` | Use the standalone Feature arc. |
| End-to-end single-checkout Feature brief or issue when the guided Feature recipe is enabled | `task` | Use the guided Feature recipe. |
| Guided task ID when the guided Feature recipe is enabled | `task` | Use the guided resume action. |
| Install or repair Vibe configuration | `config` | Use `vibe config status` for projection and drift. Use Config for the store, sync, skills, MCP servers, shared instructions and installation. |
| Review or verify a change | `review` | Use its requirements, diff and finding checks. Invoke it through Flow in verify, or use it directly for standalone review. |
| Owned workspace or owned task ID | `task` | Use the shipped workspace verbs. Read `vibe task status <id> --json` before resuming Flow at the registered workspace root. |

The guided Feature recipe is disabled in this release. Use the standalone Feature route for
single-repo work and the owned workspace route for existing workspace IDs. Honor an active
cursor when selecting a route. Outside Git, explicitly invoke the installed Task skill with
the workspace ID to resume.

Spec owns requirements and artifacts. Flow sequences the work, calls Spec for its spec stages
and calls Review for independent verification. Task supplies the workspace for its Flow run.
Config manages the settings those skills use.

## Red Flags

| Thought | Reality |
|---|---|
| "Too small for a skill" | Small work routes too. One-line fixes and typos included. |
| "I'll read the file first" | Route first. This skill tells you which files matter. |
| "I know which skill I need" | Then naming it costs one line. The cursor may disagree. |
| "I'll load `spec` directly, it's a spec change" | `vibe` owns routing. Load it, then `spec`. |
| "The user only asked a question" | Load `vibe` for explanations and route design questions to `spec`. |

<!-- vibe:route -->
vibe is the entry point for this project. Invoke `vibe` before you read files, plan or act, including for read-only requests.
Load `vibe` only if it is absent from the current main session. Follow current Flow orders for active work in the selected checkout. A read-only explanation needs no Flow transition.
Scoped workers follow their dispatch packet.
<!-- /vibe:route -->
