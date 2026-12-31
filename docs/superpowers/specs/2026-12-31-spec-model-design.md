# The spec model: what a spec holds and how agents use it

Status: draft, not approved. "My call" marks what the user has not decided. It replaces the structure parts of the [2026-12-28 draft](2026-12-28-compound-knowledge-design.md); lessons and injection stay there.

## Goal

A repository keeps its durable knowledge in one place: why it exists, what it must do, how it is built and where it is heading. An agent finds the part it needs to plan or build. It works for a tiny repository and a large one, in domain-driven design words.

**The spec holds facts and agreements only.** No checkboxes, no status fields, no requirement IDs, no roadmap items, no task lists, no history.

## How a big feature moves

| Step | Pull requests | Spec |
|---|---|---|
| 1. Align on strategy and domain design | 1 | Writes the contexts, terms, requirements and decisions |
| 2. Implement | n | Read. A plan and its tasks live in `docs/superpowers/`, not in the spec |
| 3. Clean up | 1 | Corrects facts that the build changed, records the lesson, deletes the designs and plans |

So the spec is ahead of the code between step 1 and step 3. An agent treats a requirement as the agreed target. What is not built yet is in the plan, not in the spec. If a build shows that a requirement is wrong, it says so and the fix goes through strategy.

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
| Cleanup | The merged changes and the spec | Corrections, the lesson |

**Lookup.** `vibe spec for <path>` returns every note whose `code:` or `applies:` matches, the context README first. No match means unknown, not unrestricted: the agent says so.

## The skill

- **References:** one guide each for product, contexts, tech, direction and decisions, with a template and a good and a bad example. One tiny example tree. A review checklist.
- **The flow above** written into the `spec`, `strategy` and `task` skills.
- **Subagents:** `spec-promoter` and `spec-health` stay. New: `spec-scout` (finds what applies) and `spec-reviewer` (checks a spec change against the guide and the code).

## What it costs

| Step | Work | Shows |
|---|---|---|
| 1 | Validator learns `contexts/`, a write rule for it, limits raised (hubs 150, notes 200). Released first, because an older binary rejects the folder under `--strict` | Old trees stay clean |
| 2 | Guides, templates, the lookup, the three-step flow, and one context of this repository | Three real planning tasks find the right requirements and invent none |
| 3 | The two subagents | The reviewer finds planted errors |
| 4 | Clean up this repository's spec | Fewer files, no lost rule |

Proposed contexts for this repository (my call): Memory, Flow, Steering, Tasks, the concerns of D52.

## Rule changes

| Rule | Change |
|---|---|
| D44 | `contexts/`, new limits, hubs may hold short content |
| D56 | Only the small-direct-change row above. Strategy still writes requirements |

## Open

Does `plan.md` keep a short direction text, or should it go? The current milestone table would move to issues either way.
