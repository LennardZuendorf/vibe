# Spec model: proposed rule text

**Status: proposed. Not applied, not approved.** Plan: [spec model](2026-12-31-spec-model-design.md). The direction and the four rule changes were approved on 2026-12-31. This wording was not.

## D44, layered spec layout

Before:

> kind folders created on demand (`areas/`, `flows/`, …). Lowercase-kebab unique names, relative markdown links, typed frontmatter (`code:` on areas, `applies:` on tech), hub ≤80 lines, note ≤60; over budget splits, never trims.

After:

> kind folders created on demand (`contexts/`, `areas/`, `flows/`, …). Lowercase-kebab unique names (a context's `README.md` excepted), relative markdown links, typed frontmatter (`code:` on contexts and areas, `applies:` on tech), hub ≤150 lines, note ≤200; over budget splits, never trims. A hub may hold short content of its own under the fixed headings `vibe spec init` seeds; longer content moves to a note.

## D56, the spec is context

| Before | After |
|---|---|
| "requirements, concepts and principles, and long-horizon lifecycle milestones" | "requirements, concepts and principles, and long-term direction" |
| "Rules are principles, requirements, decisions and milestones. Only `strategy.spec` and `setup.apply` write them." | "Rules are principles, requirements and decisions. `strategy.spec` and `setup.apply` write them. A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy." |
| "The root plan holds milestones and current focus." | "The root plan holds long-term direction, with no milestones, items or status." |

The "Carried" clause changes too, because `spec-engine` retires the check it describes.

Before: "*Carried.* The `check-drift` plan-row rule (every live fallback feature folder named in the root plan) contradicts the backlog clause. It retires in a follow-up; until then fallback features keep their row. Policy guards the hubs and `decisions/`; rule notes under `concepts/` rely on the orders and review until a follow-up guards them."

After: "*Carried.* Policy guards the hubs, `decisions/` and `contexts/`; rule notes under `concepts/` rely on the orders and review until a follow-up guards them."

## D36, spec agents

Before: "Two spec agents (`spec-promoter`, `spec-health`) with explicit frontmatter and write paths, …"

After: "Four spec agents (`spec-promoter`, `spec-validator`, `spec-scout`, `spec-consolidator`) with explicit frontmatter and write paths, … `spec-scout` finds the notes that apply and `spec-validator` checks the tree and a spec change; neither writes. `spec-consolidator` proposes merges and applies only what you approved, keeping every requirement and decision."

`spec-health` becomes part of `spec-validator`.

## D55, spec tools for agents

The decision gains one paragraph:

> **Amended 2026-12-31.** The agent set has a third tool, `spec_for`. It is read-only and lists the notes that cover the given paths. Why: an agent looks up context the same way it follows a plan, without the CLI.

## D62, autopilot and `task`

New paragraph after the decision line:

> **Scope:** this rules an unattended run: you brief it and leave, and vibe drives the host. A task in the session you work in follows [D65](../../spec/decisions/d65-task-runs-end-to-end.md): after your one approval it pushes the task branch and opens a pull request, on any repository.

Before: "**Instead of:** a loop of vibe's own, and the guided task-to-PR workflow. Guided is removed. Its open question, early GitHub writes, is answered here: they follow the leash."

After: "**Instead of:** a loop of vibe's own, and the guided recipe of 0.9.0, which is removed. Early GitHub writes of an unattended run follow the leash."

D65's "Amends" line also gains D62.

## plan.md

Title "vibe — Plan". The milestone paragraph and "Current focus" become:

> vibe stays a thin layer around the agents you already use. The host does the work; vibe adds what the host lacks.
>
> Memory comes first. A repository keeps its durable knowledge in one place, in domain terms, and an agent finds the part that covers the code it edits. The spec holds facts and agreements; tasks and status stay outside it.
>
> Work runs end to end. In your session, one approval takes a feature from a brief to a pull request. Later you can brief it, leave, and come back to checked work or one clear question.
>
> Trust comes from proof. Checks run, something that did not write the change reviews it, and evals measure whether vibe helps more than a plain agent.

The closing note says the plan holds no milestones, backlog or feature status. It keeps a link to the milestone table until session 5 moves it. In `product.md`, "Build order lives in [plan.md](plan.md)" becomes "Direction lives in [plan.md](plan.md)".

## Tension notes

- `tension-task-end-to-end.md`: delete, settled by the D62 change. Its proposed M3 row is not added.
- `2026-12-28-task-end-to-end-strategy-design.md`: delete. D65 replaced it.
- `tension-compound-knowledge.md`: D58 stays undecided. Delete on this branch only; `claude/kind-ride-wene2g` holds an identical copy. While it exists, `vibe flow compound` refuses.
