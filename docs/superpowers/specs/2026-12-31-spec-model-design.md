# One refactor of `spec` and `strategy`

Status: draft, not approved. "My call" marks what the user has not decided. It replaces the structure parts of the [2026-12-28 draft](2026-12-28-compound-knowledge-design.md); lessons and injection stay there.

## Goal

Refactor the two skills together: what a repository's spec holds, and how strategy changes it.

A repository keeps its durable knowledge in one place: why it exists, what it must do, how it is built and where it is heading. An agent finds the part it needs to plan or build. It works for a tiny repository and a large one, in domain-driven design words.

**The spec holds facts and agreements only.** No checkboxes, no status fields, no requirement IDs, no roadmap items, no task lists, no history.

## Spec and progress

The spec can be ahead of the code: a requirement may be agreed before it is built. An agent treats it as the agreed target. The strategy report names what is not built yet (see the strategy flow), not the spec. If a build shows that a requirement is wrong, the agent says so and the fix goes through strategy.

The model prescribes no pull request sequence. How the work is split is the user's choice for each feature.

## Words

| Term | In the spec | Lives |
|---|---|---|
| Domain and subdomains | The business problem, and where to invest | `product.md` |
| Bounded context | Where one model and its language hold: purpose, terms, invariants, code paths | `contexts/<context>/README.md` |
| Capability | What the context lets someone do, and its requirements | `contexts/<context>/<capability>.md` |
| Ubiquitous language | Terms per context. A term with two meanings says what it is not | The context's README |
| Context map | Who is upstream, which pattern, through which contract | `tech.md`, from two contexts on |
| Published language | Schemas that other contexts or programs rely on | `tech/` |
| Concept | How or why something works across contexts. No requirements | `concepts/` |

A context is not a service or a folder of code. `tech.md` has a short table of which deployables hold which contexts. A repository starts as one context and needs no folder; it splits when a term changes meaning or a model needs its own rules.

## Four homes

| Question | Home | Holds | Must not hold |
|---|---|---|---|
| Why | `product.md` | Problem, domain, users, what makes it distinct, success measures, constraints, assumptions, non-goals, principles | Features, tech, dates |
| What | `contexts/`; product-wide requirements in `product.md` | Requirements with scenarios | Design, tasks, status |
| How | `tech.md`, `tech/`, `decisions/` | Boundaries, deployables, shared contracts, commands that are not obvious, decisions with reasons | Directory dumps, field lists, tutorials |
| Where to | `plan.md` | The direction in a few paragraphs: what matters next and why (my call) | Milestones, items, status, dates |

A requirement, in the grammar the validator already reads:

```markdown
### Requirement: Uninstall keeps user files
vibe SHALL delete only paths that it recorded.

#### Scenario: A user file in a shared folder
- WHEN the user runs `vibe uninstall`
- THEN the user's file stays
```

The title is its name, and others cite it by that name. A decision keeps its reason and the rejected option. A line goes in only if an agent would act differently without it and cannot read it from the code.

## How agents use it

| Moment | Reads | Writes |
|---|---|---|
| Strategy | All hubs, decisions, open questions | Contexts, requirements, decisions, direction, on approval |
| Planning | `product.md`, matching contexts, `tech.md`, cited decisions | A `Context` section; each plan task names its notes |
| Building, dispatched or not | The notes its task names | Nothing |
| A small direct change | Matching notes | The requirement, if the request changes it, in the same change (my call) |
| Review | The cited requirements | Findings |
| Wrap-up | The changes and the spec | Corrections, the lesson |

**Lookup.** `vibe spec for <path>` returns every note whose `code:` or `applies:` matches, the context README first. No match means unknown, not unrestricted: the agent says so.

## The strategy flow

It follows what the `task` rework settled: the workflow owns the path and the machine holds the cursor and gate (D65); one approval that names what it covers; skill text first, engine later. The two states and the gate stay. No new states or commands.

**Core, every time:**

| Step | State | Does |
|---|---|---|
| 1. Align with you | `strategy.brainstorm` | Domain first (contexts, terms, how they relate), then requirements and direction. Nothing is written |
| 2. You approve | gate | "Approve this direction and write it to the spec?" For a wording fix, your request is the approval |
| 3. Write | `strategy.spec` | Write the spec, settle tensions, validate |

**When it helps:**

| Extra | When |
|---|---|
| `spec-scout` | The spec is too large to read directly |
| Two fresh reviewers: one against your words, one for what to cut | A new or split context, or a direction across several features |
| `spec-reviewer` | Requirements or decisions changed |
| Push and pull request | You ask and there is a remote; the approval question then names them |
| Issues for the features | Only when you ask (my call) |

**Unbuilt requirements.** The strategy report, or its PR text, names what is agreed and not built. An agent that finds a requirement with no code says "agreed, not built", not "bug". Dropping a feature means strategy removes its requirements. Guest repositories have no strategy flow.

**Into the task flow.** `/vibe:task` takes the brief or issue as before. The spec change must be on the task's base branch before the task branch starts, because the review reads cited rules as they were there. A stacked branch passes `--base <strategy branch>`.

**Back from the task flow.** A wrong requirement becomes a tension note. The feature conforms, or it pauses: go to `idle`, settle the rule on its own branch and merge it, bring the base into the feature branch, delete the note, then pass the plan gate again. No tension is carried: wrap-up refuses while any exists.

**A small direct change** may update a requirement in a context and shows the old and new text in its report. A product-wide requirement goes through strategy.

**Files that move with `spec/strategy.md`:** its links in `spec/SKILL.md`, `spec/feature.md`, `spec/README.md` and `spec/AGENTS.md`, the payload list in `crates/vibe/build.rs`, and the lesson example that `crates/vibe-spec/tests/shipped_docs.rs` reads from it.

**Before the first feature here:** a strategy run has to settle the two tension notes, because every wrap-up is refused while they exist. It also settles D62 against the shipped `task` skill, and `plan.md`, which still names M1.

## Who owns what

| Skill | Owns | Changes |
|---|---|---|
| `spec` | What a spec holds: homes, words, guides, templates, lookup, validation, the two new subagents | Gains the references. Loses every "how to decide" text |
| `strategy` | How the spec changes: align, approve, write, and its optional extras | Becomes the only home of that flow. Points to the `spec` guides for format |

`spec/strategy.md` goes. Today it repeats the `strategy` skill on writing order, tensions and repositories without a spec root. Its writing guidance moves to the `spec` guides, its flow to the `strategy` skill. Each rule then has one home.

## What the `spec` skill gains

- **References:** one guide each for product, contexts, tech, direction and decisions, with a template and a good and a bad example. One tiny example tree. A review checklist.
- **Subagents:** `spec-promoter` and `spec-health` stay. New: `spec-scout` (finds what applies) and `spec-reviewer` (checks a spec change against the guide and the code).

## CLI, MCP and wiring

**CLI.** One new command, `vibe spec for <path>`: every note whose `code:` or `applies:` matches, the context README first; no match says so. The validator accepts `contexts/`. `init` seeds the new headings.

**MCP.** Still `spec_plan` and `spec_tick`. `spec_plan` also shows each plan task's notes. No MCP lookup: the builder has a shell.

**`vibe:task`.** Explore runs the lookup. The design's `## Context` links the notes. Each plan task has a `Notes:` line. `task-builder` reads those notes and runs the lookup on its files. Wrap-up corrects changed facts.

**`vibe:vibe`.** Requirement and direction changes route to `strategy`, document mechanics to `spec`. It says to look notes up before changing code. "Milestones" leaves its table.

**`vibe:quick`** and the `quick.*` orders read the lookup and may update a requirement the request changes.

**Default `AGENTS.md`** (`flow/reference/templates/AGENTS.md`, installed by `vibe install`). "read what covers your area" becomes "run `vibe spec for <path>` on what you edit and read what it returns. No match means unknown, not unrestricted." It ships with the command and must stay within the block's 200-word test.

## What it costs

Both skills change in the same steps.

| Step | `spec` | `strategy` | Shows |
|---|---|---|---|
| 1 | Validator learns `contexts/`, write rule, limits (hubs 150, notes 200) | State exits stop saying "carried" | Old trees stay clean. Released first, because an older binary rejects the folder under `--strict` |
| 2 | Guides, templates, lookup, one context of this repository | New flow; `spec/strategy.md` removed; milestones out | One strategy run and three planning tasks here find the right requirements and invent none |
| 3 | `spec-scout`, `spec-reviewer` | Uses them as optional extras | The reviewer finds planted errors |
| 4 | Clean up this repository's spec | Settles D62, the tension notes and `plan.md` | Fewer files, no lost rule |

The two tension notes are settled before step 2, or no feature here can wrap up.

Proposed contexts for this repository (my call): Memory, Flow, Steering, Tasks, the concerns of D52.

## Rule changes

| Rule | Change |
|---|---|
| D44 | `contexts/`, new limits, hubs may hold short content |
| D56 | A small direct change may update a requirement. "Milestones" leave the list of rules. Strategy still writes the rest |

## Open

Does `plan.md` keep a short direction text, or should it go? The current milestone table would move to issues either way.
