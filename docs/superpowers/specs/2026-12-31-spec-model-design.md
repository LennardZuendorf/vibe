# The spec model: what a spec holds and how agents use it

Status: draft, not approved. It replaces the structure parts of the [2026-12-28 draft](2026-12-28-compound-knowledge-design.md). Lessons and injection stay in that draft. Cleanup of this repository comes after this model.

## Goal

A repository keeps its durable knowledge in one place: why it exists, what it must do, how it is built and where it goes. An agent finds the part it needs to plan or build. The maintainer can steer from it over months. It works for a tiny repository and a large one.

Non-goals: task lists, feature status, history, copies of what the code shows, a new layout that breaks existing specs.

## What the research says

| Finding | Source | So |
|---|---|---|
| LLM-written context files raised cost by about 20% and did not raise success; no effect was significant for developer-written ones either. Tools they named got used; repository overviews did not help | [Gloaguen et al.](https://arxiv.org/html/2602.11988v3) | Write only what an agent cannot read from the code |
| Agents follow stale lines: in one of three tested cases the stale command ran in 78 of 80 runs | [stale facts study](https://arxiv.org/pdf/2611.09802) | Every claim is checkable, and staleness is reported |
| Size and file splitting showed no detectable effect on compliance with one simple rule | [adherence study](https://arxiv.org/pdf/2605.10039) | A line limit is a weak reason to split (my reading) |
| Useful setups keep a short map and load depth on demand | [OpenAI](https://openai.com/index/harness-engineering/), [Claude Code memory](https://code.claude.com/docs/en/memory), [Kiro](https://kiro.dev/docs/steering/) | Index first, then the note that matches the files |
| Strong tools separate current truth from change records | [OpenSpec](https://github.com/Fission-AI/OpenSpec), [Spec Kit](https://github.com/github/spec-kit) | Keep feature documents temporary, as today |
| Specs with implementation detail may decay sooner (inferred, not measured) | [OpenSpec repo study](https://arxiv.org/html/2608.25202v4) | Behaviour and intent, not class names |

**Not shown by any study:** that business context, requirement documents or roadmaps help an agent. They are here because the maintainer needs them to steer. So they stay short and are read when planning, not loaded always. Most sources are 2026 preprints.

## Approaches

| | Idea | For | Against |
|---|---|---|---|
| A | Keep sorting by note type, add templates and subagents | No migration | One topic stays spread over several notes |
| **B (recommended)** | One note per capability holds its requirements, rules and code paths, grouped by DDD bounded context in a new `contexts/` folder | Matches domain-driven design. Existing specs stay valid | The validator, write rules and lookup must learn `contexts/` |
| C | Keep `areas/` for the capability notes | Uses what the validator already checks | Its words do not match domain-driven design |

A new folder affects only repositories that use it: they need the new binary.

## The model

### Words (domain-driven design)

| Term | In the spec | Lives |
|---|---|---|
| Domain and subdomains (core, supporting, generic) | The business problem, and where to invest | `product.md` |
| Bounded context | A boundary with its own language: purpose, terms, invariants, code paths | `contexts/<context>/README.md` |
| Capability | Its requirements | `contexts/<context>/<capability>.md` |
| Ubiquitous language | Terms are defined per context. There is no global glossary | The context's README |
| Context map | How contexts relate: upstream/downstream, anti-corruption layer, shared kernel | `tech.md` |
| Published language (events, APIs) | Contracts between contexts | `tech/` |
| Concept | How or why something works across contexts. No requirements | `concepts/` |
| Feature | One change. It lists the requirements it adds, changes or removes | `docs/superpowers/`, deleted at wrap-up |

A small repository is one context and needs no folder: its terms and requirements sit in `product.md`. `contexts/` replaces `parts/` and `areas/` in new specs. Both stay valid in existing ones.

### Four questions, four homes

| Question | Home | Holds | Must not hold |
|---|---|---|---|
| **Why** (business) | `product.md` | Problem, domain and subdomains, users, alternatives, what makes it distinct, success measures, constraints, assumptions, non-goals, principles | Features, tech, dates |
| **What** (requirements) | `contexts/<context>/<capability>.md`; product-wide ones in `product.md` under `## Requirements` | Requirements with IDs and scenarios, the area's rules, `code:` paths, checks | Design, tasks, change history |
| **How** (architecture) | `tech.md`, `tech/`, `decisions/` | System boundary, parts and their code paths, invariants, commands that are not obvious, decisions with reasons | Directory dumps, API field lists, tutorials |
| **Where to** (roadmap) | `plan.md` | Outcomes in Now / Next / Later, each with an exit criterion | Tasks, percent done, estimates, shipped history |

`design.md` stays for user-interface and tone rules. It is optional. `questions/` holds open points that strategy settles. `lessons.md` is unchanged here.

**What earns a `tech/` note or a decision.** A `tech/` note describes a contract or format that several contexts share, or that another program reads. Anything true for one context only moves into that context. A note that restates code goes. A decision stays while it forbids something; one that another decision replaced, or that only records past work, is retired to the index.

### Statements an agent can trust

One requirement, in the grammar the validator already reads, plus two new lines:

```markdown
### Requirement: INSTALL-3 — Keeps user files
vibe SHALL delete only paths that it recorded.
**Status:** active
**Check:** cargo test -p vibe --test cmd_uninstall

#### Scenario: A user file in a shared folder
- WHEN the user runs `vibe uninstall`
- THEN the user's file stays
```

- IDs are `<CAPABILITY>-<n>`, never reused. The prefix is chosen with the first requirement and kept when the block moves.
- `active` means true today. Planned behaviour is `proposed`. Removed behaviour is deleted; Git keeps it.
- `Check` names a test, a command, a metric or `manual`.
- Open points are written `[NEEDS CLARIFICATION: question]`, never guessed.
- A decision has `Status: accepted | superseded by D<n>`, its reason and the rejected option. Numbers stay.
- A roadmap outcome is `M<n>`, with `now | next | later | done`, the success measure it moves, the assumption it tests, the requirement IDs it delivers and its exit criterion. A `done` outcome stays until the next strategy review, then goes.
- An assumption is `untested | held | failed`, with a date and a link to the evidence.

### The admission test

A line goes in only if both are true: an agent would act differently without it, and it cannot be read from the code. The writer and the reviewer apply this test.

### Small and large

| Repository | Files |
|---|---|
| Tiny | The hubs and `lessons.md`. All requirements sit in `product.md`. Decisions are short entries in `tech.md` |
| Growing | A boundary with its own language gets a context; each capability in it gets a note. A decision with a real rejected option gets a `decisions/` note |
| Large or monorepo | One folder per context. Why and roadmap stay at the root. Note names and IDs carry the context (`web-auth`, `WEB-AUTH-3`), because names must be unique. The most specific `code:` path wins |

The same section headings apply at every size, so growing is moving a section, not rewriting it. Empty sections are left out.

`platform/`, `flows/` and `concepts/` stay valid. `concepts/` holds explanations that span contexts. The guides stop recommending the other two for new specs.

## How agents use it

| Moment | What is read | What is written |
|---|---|---|
| Strategy | All hubs, the decisions index, open questions. In order: outcomes against success measures, assumptions, open questions | Why, outcomes, requirements, decisions, on approval (D56) |
| Planning a feature | `product.md`, the contexts and capabilities whose `code:` matches, `tech.md`, cited decisions | A `Context` section (`Serves:`, `Constrained-by:`) and **requirement changes**: each added, changed or removed requirement, in full |
| Building | The area notes for the files touched, their checks | Nothing |
| Review | The cited requirements and rules | Findings |
| Wrap-up | The design's requirement and shape changes | Exactly those changes, once their checks pass. Nothing else |

**Plan approval covers the requirement changes.** That is how requirements stay true without a separate strategy session for every feature. A change that contradicts a principle or a decision still goes to strategy.

Finding the right note: a generated block in `AGENTS.md` lists the hubs and the contexts. `vibe spec for <path>` returns the matching notes. A scout uses it. Nothing relies on the agent choosing to open a skill.

## What the skill gets

**References** (`spec/reference/`): one guide per home (why, requirements, architecture, roadmap, decision), each with a template, one good and one bad example, and the admission test. Plus one tiny and one large example tree, and a review checklist. The flat-layout templates move to a legacy page. `vibe spec init` seeds hubs with these headings.

**Subagents.** `spec-promoter` and `spec-health` stay, with their names. New:

| Agent | Does | Writes | Model |
|---|---|---|---|
| scout | Returns the requirements, rules and decisions that apply to a task or path | Nothing | haiku |
| writer | Drafts a note or section by its guide | The spec root, inside the write rules | sonnet |
| reviewer | Checks a spec change against the guide and the code: invented facts, copies of code, unchecked claims | Nothing | sonnet |

A gardener, which finds stale and duplicate content and proposes merges, comes with the cleanup in stage 4.

## Compatibility and code changes

No file or folder is renamed or removed.

- New templates and guides, and `init` content.
- Raise the limits: hubs 80 to 150 lines, notes 60 to 200. A tree using them needs the new binary; older ones apply 80 and 60.
- New checks never fail a run, also under `--strict`: duplicate IDs, an `active` requirement without a check. They look only at blocks that have a `Status` line.
- Staleness (a `code:` file changed after the note's `updated:`) goes into `check-drift` as a report, not into `validate`. In this repository it would flag 7 of 8 area notes today.
- The `contexts/` folder in the validator, and a write rule for it and for `areas/`, which are unguarded today.
- `vibe spec for <path>`, and the generated map.

## Rule changes

| Rule | Change |
|---|---|
| D44 | New limits. "A hub holds only links" is not in D44 but in `spec/reference/layered.md` and `spec/SKILL.md`: hubs may now hold short content under fixed headings |
| D56 | The ship approval also covers the requirement changes that the approved design listed. `spec-promoter.md`, `spec/SKILL.md` and the promote checklist say the same |

## Stages

| # | Holds | Shows |
|---|---|---|
| 0 | Strategy amends D44 and D56 | Your yes to the two rule changes |
| 1 | Guides and templates, limits, `vibe spec for`, and one thin slice of this repository: `product.md`, `plan.md` and the installer as one context with its lifecycle requirements | See the test below |
| 2 | Scout, writer, reviewer | The reviewer finds planted errors |
| 3 | Checks, staleness report, write rule, map | |
| 4 | Gardener, then the rest of this repository's spec | Fewer files, no lost rule |

**Test after stage 1.** Three fixed planning tasks and one strategy question, run before and after, plus one tiny example repository. It passes when each plan cites the right requirement, invents none, and costs no more than 20% more. If it fails, we change the model before stage 2. Paid runs need your separate yes.

## Open questions

1. May a plan approval cover requirement changes (recommended), or must every requirement change go through strategy?
2. Business context inside `product.md` (recommended: no new root file, small repositories stay simple) or its own `business.md`?
3. May the hubs hold short content (recommended), or should they stay link lists?
