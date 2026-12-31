# One refactor of `spec` and `strategy`

Status: approved in the planning session on 2026-12-31. The question was "Do you approve this plan, including the four rule changes (D44, D56, D36 and D62), and should I start session 1 as a separate session that brings you the rule text before merging?" The answer was "yes". "My call" marks choices that answer covers. The exact rule text still needs the user's yes. Lessons and injection stay in the [2026-12-28 draft](2026-12-28-compound-knowledge-design.md).

## Goal

A repository keeps its durable knowledge in one place: why it exists, what it must do, how it is built and where it is heading. It is written in domain-driven design words, and an agent can find the part that covers the code it edits. It works for small and large repositories.

**The spec holds facts and agreements only.** No checkboxes, status fields, requirement IDs, roadmap items, task lists or history. `design.md` and existing tools stay.

## Words

| Term | In the spec | Lives |
|---|---|---|
| Domain and subdomains | The business problem, and where to invest | `product.md` |
| Bounded context | Where one model and its language hold: purpose, terms, invariants, code paths | `contexts/<context>/README.md` |
| Capability | What the context lets someone do, and its requirements. Inherits the context's `code:` | `contexts/<context>/<capability>.md` |
| Ubiquitous language | Terms per context. A term with two meanings says what it is not | The context's README |
| Context map | Who is upstream, which pattern, through which contract | `tech.md`, from two contexts on |
| Published language | Schemas that other contexts or programs rely on | `tech/` |
| Concept | How or why something works across contexts. No requirements | `concepts/` |

A context is not a service or a folder of code; `tech.md` says which deployables hold which contexts. A repository starts as one context with no folder, and splits when a term changes meaning or a model needs its own rules.

## Homes

| Question | Home | Holds |
|---|---|---|
| Why | `product.md` | Problem, domain, users, success measures, constraints, assumptions, non-goals, principles |
| What | `contexts/`; product-wide requirements in `product.md` | Requirements with scenarios |
| How | `tech.md`, `tech/`, `decisions/` | Boundaries, deployables, contracts, decisions with the rejected option |
| Where to | `plan.md` | Long-term direction in a few paragraphs (my call) |
| Look and tone | `design.md`, optional | Interface and wording rules |

A requirement keeps the grammar the validator reads today: `### Requirement: <title>`, a SHALL sentence and at least one scenario. The title is its name. A line goes in only if an agent would act differently without it and cannot read it from the code.

## Who may change a requirement

One rule, used word for word in `strategy`, `quick` and D56:

> A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy.

- A feature never edits a requirement. Wrap-up writes only the shape changes its design declared.
- An agent that finds code and requirement disagreeing reports it and edits neither.
- A requirement may be agreed before it is built. An agent that finds no code for one says so; it checks Git history or asks, and does not call it a bug.
- "Code is truth" then covers descriptions (`tech.md`), not requirements.

## Lookup

`vibe spec for <path>...` prints one line per note: path, title and what matched. It accepts paths that do not exist yet.

- `code:` says what a note describes (ownership); `applies:` says what a rule governs. Both use one syntax: an entry without `*` or `?` is a file or a folder prefix, any other is a `vibe_core::glob` glob over the whole path. Paths are relative to the project root. A value is a list or one comma-separated line.
- An entry that matches no tracked file is reported by `check-drift`, not `validate`, so strict runs do not fail on agreed, unbuilt code.
- Order: context README, its capabilities, then exact files, then more literal leading segments, then entries starting with `**` in their own group. Shared files list every owning context.
- One function in `vibe-core` does the matching. The lessons design uses the same one; whichever ships first builds it. Hook injection belongs to that design, not to this plan.
- It always ends with `product.md` and `tech.md`, and lists the decisions and concepts the matched notes link.
- With no matching context it says "no context owns this path", even when broad notes match.

## Existing repositories

Nothing is moved automatically, and old folders stay valid. The new content rules apply to `contexts/`.

| Today | When the repository moves |
|---|---|
| `areas/`, `flows/`, `parts/` | Become contexts and capabilities. An area goes when its context is written |
| `platform/` | Into `tech/` |
| `features/<f>/` | Temporary, deleted at wrap-up as today |
| Status tables, sequences, milestones | To issues, or deleted |
| `decisions/`, `questions/`, `lessons.md`, `concepts/` | Unchanged |

The drift check that requires a `plan.md` row for every feature folder is retired before any guide says to drop the table.

## The skills

| Skill | Owns |
|---|---|
| `spec` | What a spec holds: homes, words, guides with examples, lookup, validation |
| `strategy` | How it changes. The only home of that flow |

`spec/strategy.md` goes: its format guidance moves to the `spec` guides, its flow to `strategy`. The new guides replace the current ones, which still ask for a feature list as roadmap, implementation phases and requirement IDs. One tiny example tree. Subagents: `spec-promoter` and `spec-health` stay; `spec-scout` finds what applies and `spec-reviewer` checks a spec change.

**Strategy flow.** Same two states and gate, no new commands.

1. Align with you: domain first, then requirements and direction. Nothing is written.
2. You approve: "Approve this direction and write it to the spec?" For a wording fix your request is the approval.
3. Write, settle tensions, validate, and name what is agreed but not built.

Only when they help: `spec-scout` for a large spec; two fresh reviewers for a new or split context or a direction across features; `spec-reviewer` when requirements or decisions changed; a pull request or issues when you ask.

A rule change must be at the branch point of a feature for its review to see it. A wrong requirement found mid-feature becomes a tension note; the feature conforms, or waits for strategy.

## Wiring

- **CLI:** `vibe spec for`. The validator accepts `contexts/`. `init` seeds the new headings.
- **MCP:** still `spec_plan` and `spec_tick`. `spec_plan` also shows each plan task's notes.
- **`vibe:task`:** explore runs the lookup; the design links the notes; each plan task has a `Notes:` line; `task-builder` reads them and looks up its own files.
- **Every dispatch and review:** the dispatcher puts note paths in the packet, and review looks up the changed files.
- **`vibe:vibe`:** requirement and direction changes go to `strategy`, document mechanics to `spec`; look notes up before changing code.
- **`vibe:quick`:** reads the lookup and follows the requirement rule above.
- **Default `AGENTS.md`:** "read what covers your area" becomes "read what covers your area; `vibe spec for <path>` lists it", so it still works without the command. The block has 198 of 200 words, so five words must go elsewhere without dropping a rule.

## Rule changes

| Rule | Change |
|---|---|
| D44 | `contexts/`, limits (hubs 150, notes 200), hubs may hold short content |
| D56 | The requirement rule above; "milestones" leave the list of rules |
| D36 | Four spec agents, not two |
| D62 | Settle it against the shipped `task` skill, which pushes after one approval |

## Sessions

| # | Session | Runs | Scope | Check that can fail |
|---|---|---|---|---|
| S0 | rules | `strategy` | The four rule changes, both tension notes, `plan.md`, the "my call" items | No tension note left; `check-drift --pre-merge` passes. Merged first |
| T1 | `spec-engine` | `task` | Validator, limits, lookup, plan notes, write rule, drift row retired | A context fixture passes `--strict`; an unmatched path says so |
| T2 | `spec-strategy-skills` | `task` | Guides, templates, example, strategy flow, two subagents, remove `spec/strategy.md` | The example validates; the reviewer finds planted errors |
| T3 | `spec-lookup-wiring` | `task` | `task`, `quick`, `vibe` skills, orders, `AGENTS.md` block | Word test passes; an eval fails when a needed requirement is missed |
| S4 | migrate this repo | `strategy` | One context first, then the rest; milestones out | Every listed decision and requirement has a home; `--strict` is clean |

Order: S0, T1, then T2 and T3, then S4. T2 and T3 build in parallel and finish one after the other, because both write `CHANGELOG.md` and the lessons.

- **The new binary** is needed after T1: hooks and wrap-up use the installed one. Install from source or release it.
- **Evals** (D63): T2 and T3 name the spend in their approval question. No current case covers lookup.
- **S4 starts with a trial:** one context, three planning tasks, one direct fix, one dispatched worker and a read-only lookup pass over a large repository. Stop if it fails.
- No session may be named `spec-model`: wrap-up would delete this file.

Proposed contexts here (my call): Memory, Flow, Steering, Tasks.

## Scope added on 2026-12-31

Relayed from the planning session, not confirmed by the user in the building session. The user's words there: "I want refactored spec rules, skills, structure, references, cli & mcp and subagents (i.e. validator and consolidator) at the end". This section wins over the text above.

| Area | Change | Session |
|---|---|---|
| Subagents | `spec-scout` (finds what applies, read-only), `spec-validator` (the planned `spec-reviewer`, also takes over `spec-health`, read-only), `spec-consolidator` (finds stale, duplicate and orphaned content, proposes merges, applies only what the user approved, keeps every requirement and decision) and `spec-promoter`. Removing `spec-health` moves all its callers | T2 |
| CLI | Besides `vibe spec for`, a read-only `vibe spec tidy` report: files per folder, tiny notes, duplicate or superseded content, dead `code:` and `applies:` entries. The consolidator reads it. No command deletes | T1 |
| MCP | `spec_for` joins `spec_plan` and `spec_tick` in the agent set (amends D55). Other tools are unchanged | T1 |
| References | One guide per home with a template, a good and a bad example; a tiny example tree; a review checklist | T2 |

Moving this repository's own spec stays outside the stack.
