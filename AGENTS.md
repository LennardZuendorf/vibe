# AGENTS.md — vibe kit Engineering Guide
<!-- vibe-spec: literal-file -->

<!-- vibe:instructions:start -->
<!-- Managed by vibe; replaced on setup.apply / install.
     Content outside these markers, including vibe:active-rules, is user-owned. -->
## Start here: vibe
<!-- vibe:route -->
vibe is the entry point for this project. Invoke `vibe` before you read files, plan or edit (`vibe:vibe` in some agents); it picks the workflow and resumes active work.
Skip it for a plain question. Load `vibe` only if it is absent from the current main session. Scoped workers follow their dispatch packet.
<!-- /vibe:route -->
**No `vibe` skill?** If `vibe` is on PATH, run `vibe flow status` and `vibe flow orders`. Otherwise say so and work without it. Do not install vibe or imitate its state files.

Always:

- A direct request is its own approval. Finish it, with its tests and docs.
- Ask first only if data would be lost, a step cannot be undone, two readings give different results, a recorded decision conflicts, or it needs a contract change nobody asked for.
- Get explicit user approval before implementing a planned feature, shipping it, or changing spec rules.
- If the repository has a spec root (`docs/spec/` or `.spec/`), read what covers your area. Never create one unasked.
- Never hand-edit `.vibe/run/flow/state.json`.
- Others may be editing: touch only your own files.
- Done means the checks ran and you quote their output.
<!-- vibe:instructions:end -->

> This repository builds vibe kit itself. The sections below are this repo's own
> dogfood guide (user-owned prose). The generic vibe-flow contract that ships to
> every install target lives in the managed `vibe:instructions` block at the
> top — it is byte-identical to `flow/reference/templates/AGENTS.md` and is
> replaced on every `setup.apply` / install, so edit the template, not the block.

**Repository:** vibe — self-hosting bash/Markdown/JSON workflow harness (in active build).
**Canonical:** this file. `CLAUDE.md` symlinks here.

## Prime Directive

**Read the spec, then finish the request.**

1. **READ** — `docs/spec/` first; it settles most questions.
2. **EXECUTE** — a direct request is its own approval (see **Working model**).
3. **VERIFY** — run the checks before claiming done.
4. **GATES** — planned features (plan→impl, verify→ship) and strategy direction need approval.

- MUST read `docs/spec/` before writing code.
- MUST NOT write a planned feature's code before its plan is approved.
- MUST NOT invent filenames or state files the repo does not have (see **Dogfood status**).

The **vibe flow** (state machine, hooks, per-turn routing) is what this repo is building.
It is **not** a prerequisite for doing work here. Follow the managed block above and the
`vibe` skill unless your task is explicitly to implement flow machinery.

## Dogfood status

Know what exists before you read or create files.

| Path | Status |
|---|---|
| `docs/spec/` | **Live** — primary source of truth; read `plan.md` and the notes for your area |
| `.agents/skills/spec/` | **Live** — spec skill; validation runs `vibe-spec` (`crates/vibe-spec/`) |
| `AGENTS.md` / `CLAUDE.md` | **Live** — this guide; `CLAUDE.md` → `AGENTS.md` |
| `.agents/flow/state-machine.json` | **Present** — static flow definition (data to edit when building flow) |
| `.agents/flow/state.example.json` | **Present** — template for the cursor file |
| `.vibe/run/flow/state.json` | **Often absent** — gitignored runtime cursor; missing is normal |
| `.vibe/run/flow/evidence/` (`flow/evidence/`) | **Often absent** — gitignored `*.verify` receipts (`feature-<feature>.md`, `quick.md`); written during verify, missing is normal |
| `.agents/skills/flow/` | **Present** — workflow skill (SKILL.md router + phase files) |
| `.claude/{commands,skills,settings.json}` | **Present** — this repo's own Claude Code wiring: links to the shipped skills and `/flow`, and `vibe hook` for the five events. They stand down when the user-level plugin `vibe@vibe` is enabled, so hooks run once. Without `vibe` on `PATH` they do nothing; build it with `cargo install --path crates/vibe` |
| `crates/vibe/payload/`, `crates/vibe/build.rs` | **Live** — the plugin payload the `vibe` binary embeds (Claude, Codex, Droid trees, OpenCode/OMP shims) plus the allowlisted `spec/` and `flow/` skill files |
| `install.sh` | **Live** — POSIX bootstrapper only: fetches and verifies the `vibe` release tarball; then run `vibe install` |
| **`flow.json`** | **Does not exist** — never expect, read, or create this file |
| Per-turn inject / D12 orders-in-skills | **Live** — orders sourced from linked `vibe` skill via `vibe flow orders` |

When in doubt, read [docs/spec/plan.md](docs/spec/plan.md) for spec-vs-repo gaps.

## Task routing

Route by **intent**, not by flow cursor.

| Intent | Load first | Write surface |
|---|---|---|
| Understand the project | `docs/spec/product.md`, `docs/spec/tech.md` | — |
| Build a named feature | `docs/superpowers/specs/*-<feature>-design.md` + `docs/superpowers/plans/*-<feature>.md` (default); `docs/spec/features/<feature>/` only as the fallback | per feature Scope |
| Direct request | the relevant feature spec; no new doc needed | what it takes |
| Spec / plan work | `.agents/skills/spec/SKILL.md` | `docs/spec/**` per write rules |
| Build flow machinery | `docs/spec/tech.md` + `.agents/skills/flow/` | `flow/`, `flow` skill |
| Build adapters / hooks | `docs/spec/tech.md` + `crates/vibe/` | `crates/vibe/{src,payload,tests}`, `install.sh` |
| Build AGENTS.md provisioning | `flow/reference/templates/AGENTS.md` | the template, `crates/vibe-flow/src/agents_md.rs` |
| Set up or repair harness | `.agents/skills/vibe/SKILL.md` | `.agents/**`, managed blocks |

`flow` skill phases are **helpers** for their domains. Read the matching feature spec first;
the skill does not override `docs/spec/`.

## Target harness

This is the **end-state** the repo is building. Reference the root
[product.md](docs/spec/product.md) and [tech.md](docs/spec/tech.md) — not for ordinary feature work.

- **Cursor:** `.vibe/run/flow/state.json` — `{flow, phase, feature, updated}`; create from
  `state.example.json` only when testing transitions.
- **Machine:** `.agents/flow/state-machine.json` — static states, skills, legal `next`.
- **Transitions:** only via `vibe flow state set <flow.phase> [feature]` (`vibe-flow state set` is the same command);
  never edit `state.json` by hand.
- **Routing:** per-turn orders live in the `vibe` skill (D12, `## Orders` in `SKILL.md`); the machine
  holds the `skill` link, not prose. `vibe flow orders` resolves the current state's orders.
- **Adapters:** hooks read `.agents/flow`, not `.claude/state.json`.

`.claude/` is a runtime adapter — not canonical.

## Repo layout

```text
flow/                  # flow skill source: router, machine, content
spec/                  # spec skill source: guides, reference, agents, tests
crates/                # Rust workspace: vibe (CLI, installer, embedded plugin payload), vibe-core, vibe-spec, vibe-flow
contracts/             # schemas and golden fixtures
tests/                 # umbrella suite, literal behaviour transcripts, skills lint
docs/spec/             # durable memory (hubs, lessons.md, kind folders, features/)
docs/superpowers/      # superpowers-layer specs and plans (the default feature layer)
.agents/skills/        # compatibility symlinks to spec/ and flow/
AGENTS.md              # this file (canonical)
CLAUDE.md              # symlink → AGENTS.md
```

## Conventions

- Bash MUST use `set -euo pipefail`; MUST be shellcheck-clean.
- Scripts MUST be deterministic, idempotent, graceful-degrade (warn, never hard-fail).
- State machine is **data** — edit `state-machine.json`, not prose duplicates.
- Paths and commands stay byte-exact.
- Prefer editing existing files. Do not create files without necessity.
- Do not add comments that narrate the obvious.

## Boundaries

**Always**
- Read `docs/spec/` before code.
- Run `vibe-spec validate --strict` before claiming work is done.
- Cite plan unit IDs in tests and commits during impl.
- Respect feature **Scope** tables — do not implement another feature's units.

**Ask first**
- Root spec edits outside strategy / compound / setup.
- Gated edges (plan→impl, verify→ship); other transitions auto-advance.
- Adding dependencies or deleting files the request does not call for.

**Never**
- Expect or create `flow.json`.
- Treat missing `state.json` as an error for normal work.
- Edit `state.json` by hand.
- Edit inside `<!-- vibe:active-rules:* -->` markers.
- Clobber user-owned content outside managed blocks.
- Treat `.claude/` as canonical.

## CI and tests

CI runs only what the changed files can affect. The contract is [docs/spec/tech/ci.md](docs/spec/tech/ci.md). Keep it that way:

- **One pull request workflow.** Add a step or job to `ci.yml`, never a second workflow for pull requests. Scheduled checks go in
  `weekly.yml`; `release.yml` runs on tags.
- **Shared names only.** Jobs are `changes`, `spec`, `lint`, `test`, `test (macos)`, `e2e` and `ci`. `ci` is the one check a ruleset requires.
- **The rules say what to skip.** They live in `scripts/changes.sh`. When you add a top-level folder, add a
  rule and a case in `scripts/changes.test.sh`. A path without a rule runs everything.
- **Tests have a place.** Rust tests sit in their crate, script suites in `tests/*.sh`, runs with a real agent in
  `eval/`. Name a test after the behaviour it covers.
- **Test the product.** Do not add tests that pin docs wording, source text or the shape of CI. Skill and
  template text ships to users, so its rules may have tests.
- **Run `task check` before you push.** It picks the same checks as a pull request.

## Commits

Conventional Commits. Imperative, lowercase, ≤50-char subject, no trailing period.

```text
feat(flow): add inject hook wiring
fix(spec): correct feature frontmatter check
docs(agents): rewrite instruction set
```

## Spec layout

Hubs: `docs/spec/{product,tech,design,plan}.md`; each lists its notes in `children:`.
`docs/spec/lessons.md` holds tagged lessons; read them with `vibe-spec lessons-for <tag>`.
Kind folders hold the notes: `areas/`, `concepts/`, `decisions/`, `parts/`,
`platform/`, `questions/`, `tech/`.
Fallback features: `docs/spec/features/<feature>/{product,tech}.md` required;
`design.md`, `plan.md`, `research.md` optional.

<!-- vibe:active-rules:start -->
<!-- Generated from the spec lessons.md by `vibe flow render active-rules --write`. Do not edit
     by hand; edit lessons.md and re-run during compound. Top 5, pinned first. -->

### Active Rules

- 📌 **A guard is only as strong as the capability it bans, not the spelling it matches** — When a guard is evaded, do not add a pattern for the evasion. State the invariant as "no module may obtain X by any means unless allowlisted" and enforce a mechanical property that holds for any syntax. Match the whole comment-stripped file, pin exemptions by exact line and count, and list the evasions you tried against your own fix.
- 📌 **Porting a script destroys the oracle that proves the port — freeze it first** — Before you replace an implementation, save its predecessor's behaviour as fixtures or a frozen copy and compare against it. Start with anything that can block, delete or halt. Where the old code disagrees with itself, follow the fail-safe branch and pin the difference.
- **Do not make the ship review wait for a later step** — Before the review, write each check result into the plan with its commit. Name the steps that come after the gate when you ask for approval, so that one answer also covers `human_needed` for them.
- **Review a direction as a whole, from two sides** — Before you ask for approval of a direction or a large plan, give the whole package to two agents that wrote none of it. One checks it against the user's literal words, one asks what can go or come later and how early you learn that it works.
- **Name the state in which a guarantee is false, then test it** — For a claim that others will trust, list the ways Git or the host can make it untrue (sparse, submodules, filters, replace refs, HEAD moving) and test or document each.
<!-- vibe:active-rules:end -->

<!-- vibe:rules -->
_Managed by vibe — rendered from the `agents-md` channel by `vibe flow render agents-md --write`. Edit the blocks or `vibe.json`, not this region._

## Write invariants

Every write this harness restricts is one rule in `content/policy.json`. The
list below is RENDERED from that file — the same data
`vibe flow policy decide` enforces — so the prose and the enforcer cannot
disagree. Edit the rules, never this text.

- `.vibe/run/flow/state.json`, `.agents/skills/vibe/state.json`, `.agents/flow/state.json` — otherwise: block — state.json is written only via vibe flow state set, never by direct edit
- `.spec/lessons.md`, `.spec/lessons/*` — `feature.compound`, `setup.apply`, `strategy.spec`, `quick.verify`: allow; otherwise: block — .spec/lessons.md is writable only during feature.compound, setup.apply, strategy.spec, or quick.verify (current: the current state)
- `docs/spec/lessons.md`, `docs/spec/lessons/*` — `feature.compound`, `setup.apply`, `strategy.spec`, `quick.verify`: allow; otherwise: block — docs/spec/lessons.md is writable only during feature.compound, setup.apply, strategy.spec, or quick.verify (current: the current state)
- `.spec/tech.md`, `.spec/design.md`, `.spec/plan.md` — `strategy.spec`, `setup.apply`: allow; `feature.compound`: warn — .spec root specs in feature.compound take only the shape changes the approved design declared; rules are strategy-owned (D56) (current: the current state); otherwise: block — root .spec specs are writable only during strategy.spec or setup.apply; feature.compound warns (current: the current state)
- `docs/spec/tech.md`, `docs/spec/design.md`, `docs/spec/plan.md` — `strategy.spec`, `setup.apply`: allow; `feature.compound`: warn — docs/spec root specs in feature.compound take only the shape changes the approved design declared; rules are strategy-owned (D56) (current: the current state); otherwise: block — root docs/spec specs are writable only during strategy.spec or setup.apply; feature.compound warns (current: the current state)
- `.planning/*` — `idle`: allow; otherwise: block — .planning/ is GSD's state store — vibe reads it as context and never writes it; route edits through GSD's own commands
- `docs/spec/decisions/*`, `.spec/decisions/*` — `strategy.spec`, `setup.apply`: allow; otherwise: warn — decisions are rules; only strategy writes them (D56) — raise docs/spec/questions/tension-<slug>.md instead (current: the current state)
- `.spec/features/*` — `feature.impl`, `quick.fix`: warn — .spec/features edits are frozen during impl/fix — route back to feature.design/plan to change scope (current: the current state); otherwise: allow
- `docs/spec/features/*` — `feature.impl`, `quick.fix`: warn — docs/spec/features edits are frozen during impl/fix — route back to feature.design/plan to change scope (current: the current state); otherwise: allow
- `docs/superpowers/specs/*` — `feature.impl`, `quick.fix`: warn — superpowers design docs are frozen during impl/fix — route back to feature.design to change scope (current: the current state); otherwise: allow
- `CLAUDE.md`, `AGENTS.md` — otherwise: warn — CLAUDE.md/AGENTS.md active-rules block is generated by vibe flow render active-rules --write; edits inside the markers are overwritten next compound
- `src/*`, `tests/*` — `feature.impl` (root): warn — if you are the root, dispatch a delegate for src and tests edits in this state (current: the current state); `feature.verify`: warn — verify writes no src — route findings back to impl (vibe flow state set feature.impl); `quick.verify`: warn — verify writes no src — route findings back to fix (vibe flow state set quick.fix); `quick.triage`: warn — triage writes no src — only marked probes and one reproducer are allowed (current: the current state); `feature.impl`, `quick.fix`, `setup.apply`: allow; otherwise: warn — source/test edits outside an impl/fix state (current: the current state)
- `.spec/product.md`, `docs/spec/product.md` — `strategy.spec`, `setup.apply`: allow; `quick.fix`: warn — A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy. (current: the current state); `feature.compound`: warn — product.md in feature.compound takes only the shape changes the approved design declared. A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy. (current: the current state); otherwise: block — product.md is writable only during strategy.spec or setup.apply; quick.fix and feature.compound warn. A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy. For such a request run vibe flow state set quick.triage (from idle), then vibe flow state set quick.fix (current: the current state)
- `.spec/contexts/*`, `docs/spec/contexts/*` — `strategy.spec`, `setup.apply`: allow; otherwise: warn — contexts/ holds requirements. A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy. (current: the current state)

Check a path before writing it:

```bash
vibe flow policy decide <path>
```

## Delegating to sub-agents

Model tiers for ANY delegated work — Agent-tool calls and Workflow-script `agent()`
calls alike. Set the `model` parameter explicitly on every call; never omit it
(omission silently inherits the session model):

- `light` — mechanical bulk work: renames, boilerplate, format conversion, log triage.
- `worker` — default for well-specified implementation, exploration and per-task review.
- `strong` — architecture, adversarial or final review, genuinely tricky work:
  concurrency, subtle algorithms, gnarly debugging.

When unsure between tiers, pick the cheaper and escalate on failure.

## Dynamic workflows (Workflow tool)

Applies to ALL sessions, any model. Dynamic workflows do not need to be avoided —
reach for the Workflow tool when a task has 3+ independent parallelizable subtasks or
would benefit from a pipeline/judge panel.

Opt-in: unless your human partner already asked for orchestration in their own words,
plan first — propose the workflow in one or two sentences with the rough shape and
cost, and wait for their reply; their "yes" is the opt-in.

**Agent models inside workflow scripts:** every `agent()` call MUST set the `model`
parameter explicitly, chosen per "Delegating to sub-agents" above. The repository's
own instructions name the model for each tier.

## Delegation policy (maintainer)

Maintainer rules on top of the shipped tiers.

- Tier models: `light` = `haiku`, `worker` = `sonnet`, `strong` = `opus`.
- `fable` — rare; only when independence from your context is the point (e.g. adversarial review of your own plan or a large diff). ALWAYS check with the maintainer first — never spawn one unprompted.
- Never use `fable` agents in a dynamic workflow, not even with approval. A Fable review happens AFTER the workflow completes, as a standalone Agent-tool call (ask first).
- If ultracode is NOT on for the session (no "ultracode" keyword, no toggle, no orchestration request in the maintainer's own words), plan first — propose the workflow with rough shape and cost, and wait for the maintainer's reply; their "yes" is the opt-in. If ultracode IS on, invoke directly.
<!-- /vibe:rules -->

<!-- vibe-spec:router:start -->
Spec owns where work is recorded; superpowers process skills own how it is done.
Before changing behaviour, structure or docs, invoke the `spec` skill.
It routes the work to the spec root (`vibe-spec root` prints it).
Check the tree with `vibe-spec validate`.
If `vibe-spec` is not on PATH, build it (`cargo build -p vibe-spec`) or see the spec skill.
<!-- vibe-spec:router:end -->

<!-- coding-environment:start -->
## Coding environment (applies across /home/agent/projects)

This repo is one of the repos in the shared coding environment at `/home/agent/projects`.
**Read `/home/agent/projects/AGENTS.md` before you touch code — it is not optional.** It carries
the cross-repo rules: work inside a repo (never in a Paseo worktree), spec first with its two
human gates, never push to a default branch or open a PR unless explicitly asked, verify before
claiming, and never commit secrets. Where that file and this one disagree, this repo's rules win.
<!-- coding-environment:end -->
