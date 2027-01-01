# Spec engine (T1)

The code half of the [spec model](2026-12-31-spec-model-design.md): its § Lookup, § Words, § Wiring and "Scope added on 2026-12-31" rows for the CLI and MCP. This file records only what that design leaves open. The [proposed rule text](2026-12-31-spec-model-rules-design.md) is not applied yet; this feature assumes it is approved and merged first (S0) and edits no rule.

## Context

**Serves:** [product](../../spec/product.md): Memory, durable knowledge an agent can find.

**Constrained-by:** [D44](../../spec/decisions/d44-layered-spec-layout.md) (layout and budgets, as S0 changes it), [D55](../../spec/decisions/d55-two-spec-tools-with-ops.md) (agent tool set, as S0 amends it), [D56](../../spec/decisions/d56-the-spec-is-context.md) (rules and the carried plan-row clause), [tech](../../spec/tech.md) (`vibe-core` depends on no other vibe crate; schemas are contracts).

## Decisions

Each is a recommendation taken where the model design did not choose.

### Validator

- `contexts/` exists at the root only, not under `parts/`. A context is `contexts/<context>/README.md` (`type: context`); a capability is any other `.md` beside it (`type: capability`). `contexts/README.md` is an optional folder index. A loose file in `contexts/` or a deeper folder is SF30.
- A context README takes the note budget (200), not the hub budget: it holds terms and invariants.
- A context needs `code:` (SF33). A capability that declares `code:` gets an SF33 warning: it inherits, and two sources of ownership would drift. A capability without a sibling README gets SF33.
- SF33 no longer checks that a `code:` path exists, for areas too. It still refuses a malformed path (`..`, `\`, `:`). Existence is `check-drift`'s job.
- `code:` and `applies:` split a scalar on commas. Lists stay as they are.
- The promote checklist sends shape changes to `contexts/`, or to `areas/` when the tree has `areas/` and no `contexts/`.
- `init` seeds these headings, each empty under the hub's intro line: product `Problem`, `Domain`, `Users`, `Success measures`, `Constraints`, `Assumptions`, `Non-goals`, `Principles`, `Requirements`; tech `Boundaries`, `Deployables`, `Context map`, `Contracts`; plan `Direction`; design `Interface`, `Wording`. Existing files are never touched.

### Lookup

- The matcher is a new `vibe_core::scope` module. It returns a rank, so ordering is the same for every caller, including the lessons design.
- `matched` is the entry that hit, `always` for the two hubs, or `linked from <note>`.
- A path outside the project is a usage error. An absolute or cwd-relative path is made project-relative first.
- "No context owns this path" is said per path, also in a repository that has no `contexts/` yet.

### Write rule: what the hooks allow

A hook sees a path and a state, never whether an edit changes a requirement. So it allows the file and states the rule.

| File | `strategy.spec`, `setup.apply` | `quick.fix` | Other states |
|---|---|---|---|
| `product.md` | allow | **warn** (was block) | unchanged: `feature.compound` warns, the rest block |
| `contexts/**` | allow | warn | warn |

- Recommended: a direct request that changes a requirement runs in `quick.fix`, as `quick` already does for any change. From `idle`, `product.md` stays blocked; the reason names the way (`vibe flow state set quick.triage`, then `vibe flow state set quick.fix`).
- `contexts/**` warns and does not block, like `decisions/`. A feature still writes declared shape changes there.
- Two new policy rules, so 12 become 14. `product.md` leaves the two root-spec rules.
- Rejected: allow by content diff (a hook cannot tell a requirement from a description reliably), and a new `quick` state (a contract change for one file).

### Plan-row rule

- Recommended: retire all of it, in every layout: `check-drift` rules (a) and (d) and validate's SF28. They are one rule, and the S0 text of D56 drops its carried clause because this feature retires the check.
- The `check-drift` JSON keeps `features`, now always empty, so readers do not break. The id `SF28` stays accepted in `.vibe/spec.json` and never fires.
- Rejected: keep it for flat legacy roots. That keeps the frozen transcripts but leaves two behaviours; the changed transcript lines are pinned one by one instead.

### Dead entries and tidy

- An entry is dead when it matches no `git ls-files` path. It is a warning in both `check-drift` modes, never an error. Without Git, or with `spec-only` scope, the check reports that it was skipped, but only when the tree has a `code:` or `applies:` entry.
- `tidy` always exits 0 when it could read the tree. It reports:
  - files per folder;
  - tiny notes: at most 5 non-blank body lines, headings and frontmatter not counted;
  - duplicates: the same `### Requirement:` title in two places, or two notes with the same body;
  - superseded: a decision whose heading or bold title line says `superseded`;
  - dead `code:` and `applies:` entries.
- No semantic similarity. The consolidator (T2) judges meaning.

### Plan notes

`spec_plan` gives each task `notes`: the text after the first `Notes:` or `**Notes:**` line in the task's section, fences skipped, else `null`. Table plans give `null`.

### Out of scope

Guides, skills and `AGENTS.md` text (T2, T3), hook injection, and moving this repository's own spec.

## Shape changes

- `tech/spec.md` links the new lookup note.
- `tech/spec/spec-lookup.md` new: `spec for`, its order, `tidy`.
- `tech/spec/spec-adherence.md` contexts, budgets, SF33, SF28 gone.
- `tech/spec/spec-feature-tools.md` `spec_for`, `notes` in `spec_plan`.
- `tech/spec/spec-projects-mcp.md` tool counts.
- `tech/spec/spec-openspec-safety.md` `check-drift` without plan rows, with dead entries.
- `tech/contracts/contracts-spec-json.md` `for` and `tidy` answers.
- `areas/installer-mcp.md` the agent set has three tools.
