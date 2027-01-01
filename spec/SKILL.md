---
name: spec
description: >-
  Use when writing or editing a design, plan, PRD or other spec document, or to check the spec. Rules and decisions: strategy.
user-invocable: true
argument-hint: "[strategy|feature [<feature>]|interview [<feature>]|promote <feature>|diff <feature>|health|research <feature>|lessons-for <tag>|product|tech|design|plan|lessons|setup|validate]"
compatibility: "Required: vibe-spec. Optional: none."
---

# spec

<SUBAGENT-STOP>
If you were dispatched as a subagent for a specific task, skip this skill. Your dispatch
prompt holds your orders.
</SUBAGENT-STOP>

## Overview

**Core principle:** the spec holds current decisions, never history or backlog. Code is truth
for descriptions: when code and a description disagree, fix the description in the same change.
When code and a requirement disagree, report it and edit neither.

`<root>` is the directory `vibe spec root` prints. Bundled commands are run, not read.

`vibe` owns routing; this skill owns the spec layer once routed here.

<HARD-GATE>
Do not write code, plans or design docs before § Routing has a row for the work.
A reply is not a route.
</HARD-GATE>

## Codex guarded writes

When the Codex spec tooth is active, use the dedicated skill read described in
[README.md](README.md#codex-guarded-writes) before editing a guarded path.

## The Rule

1. Load this skill when `vibe` routes spec work here, or the user names the spec, a PRD,
   a design doc, a plan or a roadmap.
2. Run `vibe memory for <path>...` for the paths you touch, and read that
   area's hub. [memory](../memory/SKILL.md) owns the lessons.
   No root: work spec-less and do not create one. If the message names a broken config or a missing configured path, fix that first.
3. Route the work by the table below. Announce the route in one line.
4. Write only where the route says. Nowhere else.
5. Finish: bump `updated:` on every spec you edited, then run `vibe spec validate`.
   Strategy additionally requires current independent Spec Review for the final candidate.
   Spec-less: skip.

## Routing

| Work | Do this | Writes |
|---|---|---|
| Strategy: direction, principles, requirements, decisions, architecture, design language, contexts | Load `strategy` | per `strategy` |
| Feature, new or structural | Load `task`; it loads `flow`, so that the cursor moves, and runs `superpowers:brainstorming`, then `superpowers:writing-plans`; topic = feature name; conform to spec rules. | `docs/superpowers/specs/`, `docs/superpowers/plans/` |
| A wording fix in a root spec document (a hub or a decision) | Load `strategy`; the request is the approval | per `strategy` |
| A change asked for outright, outside those documents: bug, typo, flag, small feature | Load `quick` | per `quick` |
| Implementing an approved plan | Follow the plan; the design doc is frozen. | code and tests |
| Question (not design: "how should we build X" is a feature) | Answer from the spec and the code | nothing |
| Feature wrap-up | Follow § Wrap-up | declared shape changes, `lessons.md` |
| Fallback | Load [feature.md](feature.md) and run it | `<root>/features/<feature>/` |
| No spec root (spec-less) | Create none; setup and quick only; offer `vibe spec init` for strategy or feature | code; receipt in `.vibe/run/flow/evidence/` |

**Not for:** explaining unchanged code, running tests, git housekeeping, formatting data.

Fallback only when: superpowers is not installed, your human partner says *self*,
`.vibe/spec.json` sets `"featureLayer": "vibe"`, or OpenSpec interchange is
required.

A planned feature → feature. Spans every feature → strategy. A change asked for outright is
`quick`, whatever its size. Otherwise, two rows fit → the heavier.

A wrapped-up feature has no folder: route to its live surface, never restore it.

**$ARGUMENTS:**

| Argument | Action |
|---|---|
| `interview [<feature>]` | Fallback only: run [feature.md](feature.md) steps 1–2 yourself |
| `research <feature>` | Fallback only: open `<root>/features/<feature>/research.md` |
| `promote <feature>` | Run § Wrap-up |
| `diff <feature>` · `lessons-for <tag>` · `validate` | Run `vibe spec scan-merges <feature>` · `vibe spec lessons-for <tag>` · `vibe spec validate` |
| `health` | Run the spec-validator agent (§ Roles and dispatch) |
| `product` · `tech` · `design` · `plan` · `lessons` | Load that root doc and follow its links |
| `setup` | Run [reference/setup.md](reference/setup.md) |
| `strategy` · `feature [<feature>]` · _(none)_ | Route by the table above |

## Red Flags

Do not skip routing for a small fix, defer spec work until after code, or edit a frozen design during implementation. Superpowers handles method; this skill chooses the record. **Any of these thoughts means: stop, invoke this skill, route.**

## Layers

Each home answers one question. Its guide says what it holds and shows an example.

| Question | Home | Guide |
|---|---|---|
| Why, and product-wide requirements | `product.md` | [product](reference/product.md) |
| What: bounded contexts, capabilities, terms, requirements | `contexts/` | [contexts](reference/contexts.md) |
| How: boundaries, deployables, contracts | `tech.md`, `tech/`, `concepts/` | [tech](reference/tech.md) |
| Which choice, and what was rejected | `decisions/` | [decisions](reference/decisions.md) |
| Where to: long-term direction | `plan.md` | [plan](reference/plan.md) |
| Look and tone (optional) | `design.md` | [design](reference/design.md) |
| What went wrong once | `lessons.md`, `lessons/<topic>.md` | [memory](../memory/SKILL.md) |

A **context** is where one model and its language hold, not a service or a code folder. A
**capability** is what it lets someone do. A **requirement** is `### Requirement: <title>`, a SHALL
sentence and a scenario. A **concept** explains how or why across contexts and has no requirements.

Before changing code, `vibe spec for <path>...` lists the notes that cover it.

`vibe spec root --json` prints `layout`.
- **layered** (what `vibe spec init` creates): the four hubs `product|tech|design|plan.md`
  are `type: hub`, ≤150 lines, with short content and links. Detail lives in typed notes (≤200 lines)
  under `areas/ flows/ concepts/ platform/ tech/ decisions/ questions/`,
  `contexts/<context>/` (root only) or `parts/<part>/`. A topic is a folder note, never a root `*-<topic>.md`.
  Read [reference/layered.md](reference/layered.md) before you add a note.
- **flat** (legacy): the root docs in [reference/setup.md](reference/setup.md) § Flat layout apply.

Root layer: persistent, current only.

Feature layer: branch-scoped, deleted before merge:

- Default: `docs/superpowers/{specs,plans}/YYYY-MM-DD-<feature>*.md` (design, plan).
- Fallback: `<root>/features/<feature>/{product,tech}.md`, optional `design.md`, `plan.md` (unit IDs `<feature>/n`), `research.md`; rules in [feature.md](feature.md).

Rules: read before write; root specs stay high level; one concern per doc (product
docs no code, tech docs no UX opinion); link parent ↔ child both ways; load
only what the task needs.

## Wrap-up

Todo each step; mark done once its check passes.

In the default (superpowers) layer, with the cursor in `feature.compound` (`vibe flow status`):
1. Write the shape changes that the design declared in `## Shape changes`. Ship approval
   covers them; no second approval. Never rules (D56).
2. Settle each `questions/tension-*` note: resolve it in strategy or move it to the PR body; delete it.
3. Commit the design and the plan, ticks included. Run `vibe flow compound`;
   [flow](../flow/SKILL.md#compound) has its options.
4. Last, with no `task` pull request: invoke `superpowers:finishing-a-development-branch` for the git
   close-out only. The user merges a `task` pull request.

The steps below wrap up by hand. `promote --done` deletes the design and the plan, so use them only:

- with the cursor `idle`, for work that was built outside a flow;
- in `feature.compound`, when `vibe flow compound` refuses a global spec store or a root without
  Git. Follow the steps that its refusal prints, not step 4 below;
- in `feature.compound`, for the fallback layer. `compound` keeps its documents: do steps 1 and
  3–6, then `vibe flow compound` with the lesson of step 2, then step 7.

In any other flow state, do not wrap up by hand. Finish the flow and pass its ship gate first.

With the cursor `idle`, `vibe flow policy decide <path>` may block `lessons.md` and the root hubs.
Do not write a blocked file: put the lesson in your report, and take a hub change to `strategy`.

1. Preview: `vibe spec promote <feature> --dry-run`; promote only declared shape
   changes, never rules (D56). Get a yes; apply via spec-promoter.
2. Lesson: append one tagged entry to `<root>/lessons.md` only when a durable rule
   surfaced ([memory](../memory/SKILL.md) § Format).
3. Resolve each `questions/tension-*` note in strategy or move it to the PR body; delete it.
4. Remove the feature layer: superpowers → `vibe spec promote <feature> --done`
   (commit the plan and design first; it refuses what git cannot restore;
   add `--no-facts "<why>"` when the wrap-up changes nothing in the spec root);
   fallback → `git mv <root>/features/<feature> <root>/archive/<feature>`.
5. Check: `vibe spec validate` and `vibe spec check-drift --pre-merge`. Fix and
   re-run until both exit 0.
6. Fallback only: ask your human partner to delete `<root>/archive/<feature>/`.
7. Last, with no `task` pull request: invoke `superpowers:finishing-a-development-branch` for the git
   close-out only.

## Roles and dispatch

- spec-promoter ([agents/spec-promoter.md](agents/spec-promoter.md), model sonnet): preview and apply, step 1 of the fallback steps.
- spec-scout ([agents/spec-scout.md](agents/spec-scout.md), model haiku): what applies to some paths, when the spec is too large to read here.
- spec-validator ([agents/spec-validator.md](agents/spec-validator.md), model sonnet): `/spec health`, or a change to requirements or decisions. Give it the change and the path of [reference/review-checklist.md](reference/review-checklist.md).
- spec-consolidator ([agents/spec-consolidator.md](agents/spec-consolidator.md), model sonnet): duplicate, tiny or stale notes. Show its proposals and get a yes. The apply runs in `strategy.spec`: after that strategy approval (`strategy` skill), dispatch again with "apply: <numbers>" and those proposals' text.

Dispatch the promoter with the feature name; show the dry run; after a yes, dispatch again
with "apply: yes". `DONE` or `DONE_WITH_CONCERNS` →
use the report; `NEEDS_CONTEXT` → supply it, re-dispatch once; `BLOCKED` or a second
`NEEDS_CONTEXT` → do the step yourself. You run `--done` (fallback step 4).

## Commands

Each job's tool and command: [tools](../vibe/reference/tools.md).
Run `vibe spec promote` and `vibe spec init` from the project root; other
commands find the spec root from anywhere.

If `vibe` is not on `PATH`: say "vibe is not installed", name the fix (install
vibe kit, then run `vibe install`) and do not install it yourself:

- `<root>` without the binary is `docs/spec/` if present, else the legacy flat root.
- No validator runs; say "validation unavailable" in the finish line; never claim a pass.

## Config

Read [reference/setup.md](reference/setup.md) § Config (`.vibe/spec.json` keys `featureLayer`,
`suggest`, `superpowers`) before you route. It also holds `/spec setup` and the flat layout.

## Current Project State

Run `vibe spec list-specs` before you route. Without the binary, see § Commands.