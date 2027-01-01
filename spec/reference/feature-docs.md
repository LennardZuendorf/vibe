# Writing Feature Docs

The fallback feature layer, `<root>/features/<feature>/`. Read this when [feature.md](../feature.md)
sends you here. The root layer has its own guides, one per home:
[product](product.md) · [contexts](contexts.md) · [tech](tech.md) · [decisions](decisions.md) · [plan](plan.md) · [design](design.md).

---

## Feature product: `features/<name>/product.md`

Where feature-level UX and requirements live. **Short-lived** — created during DESIGN, archived after the feature ships.

Sections:
- **Scope** — Owns / Does not own table; explicit boundaries vs neighbour features
- **Why this feature exists** — the problem this feature solves, in one paragraph
- **Requirements** — numbered, testable
- **User experience** — what the user sees and does, with concrete examples
- **Outputs** — what the feature produces
- **Non-goals** — feature-scoped non-goals
- **Open questions** — feature-scoped questions

Link to feature `plan.md` in the header when present. Planning conventions: § Feature plan rules.

Frontmatter:
```yaml
---
type: feature-product
feature: <name>
sibling: tech.md
parent: ../../product.md
updated: YYYY-MM-DD
---
```

### OpenSpec frontmatter (optional)

Feature `product.md` files may include a machine-readable `requirements:` list in their YAML frontmatter. This is **opt-in** — files without it pass `vibe-spec validate` unchanged.

```yaml
requirements:
  - id: R1
    title: "Login with email"
    strength: SHALL
    scenarios: 2
  - id: R2
    title: "Password reset flow"
    strength: SHALL
    scenarios: 1
```

Fields:
- `id` — short stable ID (referenced in plan.md unit `Depends` column and Requirements Trace)
- `title` — requirement title (matches `### Requirement: <title>`)
- `strength` — RFC-2119 keyword: SHALL / MUST / SHOULD / MAY
- `scenarios` — expected count of `#### Scenario:` blocks under this requirement

No tool reads this list. `vibe-spec validate` reads the requirement headings and the scenario blocks in the body, not these fields.

---

## Feature tech: `features/<name>/tech.md`

Where feature-level architecture lives. **Short-lived** — created during DESIGN, merged into root + archived after COMPOUND.

Sections:
- **Files** — what gets created or modified, with paths
- **Contract / API** — interfaces, types, function signatures
- **Implementation detail** — algorithms, data flow, code examples
- **Performance budget** — if applicable
- **Open questions** — feature-scoped technical questions

Mark cross-cutting sections with `<!-- merge -->` ... `<!-- /merge -->` so the COMPOUND merge tooling can promote them into root `tech.md`. Feature-specific detail is not marked and stays in archive.

Frontmatter:
```yaml
---
type: feature-tech
feature: <name>
sibling: product.md
parent: ../../tech.md
updated: YYYY-MM-DD
---
```

---

## Feature design: `features/<name>/design.md`

Where feature-level UX and interaction detail lives. **Short-lived** — created during DESIGN, merged or archived after COMPOUND.

Sections:
- **Design rules** — feature-scoped constraints agents must follow
- **User flows** — key paths, states, and transitions
- **Interaction detail** — controls, feedback, empty/error states
- **Copy and tone** — labels, messages, agent-facing language when relevant
- **Open questions** — feature-scoped design decisions still open

Optional: include token overrides in frontmatter when this feature diverges from root tokens.

Frontmatter:
```yaml
---
type: feature-design
feature: <name>
sibling: product.md
parent: ../../design.md
updated: YYYY-MM-DD
---
```

---

## Feature plan rules

These govern how work is sliced and named. They exist to keep features independent.

### 1. Interdependence — features couple as whole boxes, never as slots

A feature is a closed, deliverable, testable box. Dependencies exist **between boxes**, never between units inside different boxes.

- A feature plan's unit `Depends` column lists **same-feature units only** (`vibe-flow/2` depends on `vibe-flow/1`).
- Cross-feature order is a whole-feature gate: it starts when the upstream feature is merged. No partial locks, no "after unit X of feature Y".
- Contracts between features are **shipped artifacts** (files, scripts, APIs) delivered by the upstream feature's acceptance — not living edges between mid-arc units.
- Parallel feature work is allowed **only** when neither feature waits on the other.

> Smell: you want `featureA/3` to depend on `featureB/5`. Fix: move the work to one owner, or serialize the whole features (see rule 2).

### 2. Feature slicing — closed, deliverable, testable

Slice until each feature can be delivered and tested on its own.

- **Deliverable:** feature `DONE` = a defined artifact set exists and passes the feature's acceptance check.
- **Testable:** every feature names a test surface (`tests/<feature>/...` or equivalent) in its plan.
- **Closed scope:** the plan only touches paths the feature `product.md` Scope table owns.
- **Split** when two features would edit the same paths mid-arc, or you keep needing a cross-feature unit dependency.
- **Grow** when work is one vertical slice through one layer — keep it in the owning feature instead of half-in-a-neighbour.
- **Merge** when two "features" always ship together and one's last unit is the other's prerequisite — they are one box.

### 3. Naming — path-shaped IDs

Units are `feature-slug/n` (e.g. `vibe-flow/1`, `agent-instructions/3`). The path reads as what it is; no opaque prefix table.

- `n` is an integer assigned **once** and **never renumbered** on reorder — add a new `feature/n` for new work.
- An optional **Seq** column carries rewriteable execution order *within* a feature; the ID itself does not imply order.
- Cite IDs in commits and tests during impl: `feat(flow): vibe-flow/1 add orders blocks`.
- Legacy IDs (old `PREFIX+N`) survive only as a one-time alias footnote for git grep — never as live ordinals.

---

Human gate: the feature unit tables MUST be approved before `impl`.

---

## Sub-feature promotion — flat siblings, not nesting

When a large feature decomposes into pieces that each need their own product/tech docs, **promote them to sibling feature folders** — never nest `feature/subfeature/n`.

```text
ai-input/           product.md tech.md plan.md   → ai-input/1, ai-input/2
ai-input-suggest/   product.md tech.md plan.md   → ai-input-suggest/1 …
ai-input-offline/   product.md tech.md plan.md   → ai-input-offline/1 …
```

Decide where a sub-piece goes:

| Sub-piece is… | Goes where |
|---|---|
| Just implementation steps | `feature/n` units in the same plan |
| Demoable alone, needs its own product/tech docs | A new **sibling** feature folder |

Heuristic: once a feature exceeds ~5–8 units or wants more than one integration boundary, split it into siblings. The only edge between them is a whole-feature gate (`ai-input-suggest` depends on `ai-input`), never `ai-input-suggest/1` depends on `ai-input/3`.

---

## Unit table columns

| Column | Purpose |
|---|---|
| **ID** | Stable `feature/n` — never renumbered |
| **Seq** | Optional rewriteable execution order within the feature |
| **Summary** | One line — what ships |
| **Depends** | Prior **same-feature** units only (`—` when none) |
| **Verification** | Observable evidence — command, test path, behaviour check |

Pair each unit with observable evidence. Verify phase checks this table, not agent assertions. Cross-feature ordering is **not** a column here.

---

## Feature boundaries

Every feature `product.md` includes a **Scope** table:

| | |
|---|---|
| **Owns** | Paths, scripts, contracts this feature may write |
| **Does not own** | Neighbour features and root concerns — explicit negatives prevent bleed |

Feature plans do not redefine product scope — they reference `product.md`.

---

## Standard feature doc headers

Consistent cross-links across the feature folder:

```markdown
**Parent:** [../../product.md](../../product.md)   # or ../../tech.md in tech.md
**Architecture:** [tech.md](tech.md)              # product.md
**Requirements:** [product.md](product.md)        # tech.md
**Design:** [design.md](design.md)                # when present
**Plan:** [plan.md](plan.md)                      # when present
**Related:** [../other-feature/product.md](../other-feature/product.md)  # when coupled
```

---

## Feature plan sections

1. **Units** — full `feature/n` unit table (same-feature deps only)
2. **Feature gate** — which upstream feature must be merged before this one starts (one line)
3. **Spec vs implementation** — feature-scoped gaps
4. **Verification** — evidence per unit
5. **Open questions** — planning blockers only

Template: [templates/feature-plan.md](templates/feature-plan.md)

---

## Feature plan frontmatter

```yaml
---
type: feature-plan
feature: <name>
sibling: tech.md
parent: ../../plan.md
updated: YYYY-MM-DD
---
```

---

## Example (feature plan)

A complete feature `plan.md` (heading per unit, Requirements Trace, one status enum):

````markdown
---
type: feature-plan
feature: example
sibling: tech.md
parent: ../../plan.md
updated: 2026-10-24
---

# Feature: Example — Implementation Plan

Two units: the first ships the data model, the second ships the command that uses it.

**Parent:** [../../plan.md](../../plan.md)
**Requirements:** [product.md](product.md)
**Architecture:** [tech.md](tech.md)

---

## Requirements Trace

| ID | Requirement | Units |
|---|---|---|
| R1 | [Store entries](product.md#requirement-store-entries-r1) | example/1 |
| R2 | [List entries](product.md#requirement-list-entries-r2) | example/2 |

---

### example/1 — Data model

**Goal:** entries persist between runs.

**Requirements:** R1

**Dependencies:** —

**Files:**

```
src/store.ext    # entry store
```

**Test scenarios:**

- A saved entry is present after a restart.

**Verification:** `tests/example/run.sh` exits 0.

---

### example/2 — List command

**Goal:** the list command prints stored entries.

**Requirements:** R2

**Dependencies:** example/1

**Files:**

```
src/list.ext    # list command
```

**Test scenarios:**

- The list command prints every stored entry.

**Verification:** `tests/example/run.sh` exits 0.
````

Status of a unit or feature is one of `NOT STARTED | IN PROGRESS | BLOCKED | DONE`.

---

## OpenSpec frontmatter (optional)

Feature `plan.md` files may include a machine-readable `units:` list in their YAML frontmatter. This is **opt-in** — files without it pass `vibe-spec validate` unchanged.

```yaml
units:
  - id: "spec-skill-improvements/1"
    title: "SKILL.md metadata enrichment"
    status: planned
    requires: []
  - id: "spec-skill-improvements/2"
    title: "Subagent role profiles"
    status: planned
    requires: ["spec-skill-improvements/1"]
```

Fields:
- `id` — stable `<feature>/<n>` ID (matches `### <feature>/<n>` heading in plan body)
- `title` — unit title
- `status` — planned / in-progress / done
- `requires` — list of same-feature unit IDs this unit depends on (cross-feature order is a whole-feature gate, never here)

`vibe-spec validate` does not error on absence. Tooling can compute dependency graphs and status summaries from this list without parsing markdown tables. Adoption rule: opt-in per file; reference docs note the convention as optional.
