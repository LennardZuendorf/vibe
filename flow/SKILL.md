---
name: flow
description: >-
  Use on /flow, to continue, approve or abort a flow, or to set up or repair vibe.
user-invocable: true
argument-hint: "[setup|feature|verify|compound]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# flow — the vibe state machine

Loaded by the root `vibe` skill. It owns sequencing; the cursor and the state orders below win
over any delegated skill's idea of what comes next.

## What vibe is

`vibe` is one binary that installs into every supported agent host and runs this repository's
workflow. It keeps two records apart: `docs/spec/` is durable memory — what the product is, why,
and the rules — and `.vibe/run/flow/state.json` is the disposable cursor: which state runs next.

Ten skills ship together. `vibe` is the root: it routes and owns precedence. `spec` writes the
spec root only. This skill, `flow`, owns the cursor once a flow starts, plus the continuation
arcs `setup`, `feature`, `verify` and `compound`. `strategy` and `quick` are the entry arcs,
each with its own skill. `review` holds the severity rubric and the verdict contract. `task`
takes a feature from a brief to a pull request. `config` owns the store every host is projected from. `debug` finds and proves a cause that reading cannot show. `memory` owns the lessons.
Hosts: Claude Code, Codex, Factory Droid, OpenCode, Hermes, OMP.

Cold start: a missing `.vibe/run/flow/state.json` means `idle`. Run `vibe flow status` to read the
cursor and `vibe flow orders` for the current state's orders. `vibe install` wires the hosts.

## Contract

The cursor owns sequencing and artifact paths; state orders override delegated skill instructions. Scope edits do not change state. At non-gated edges, run `vibe flow state set <next>` yourself. The only human gates are `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec`; cross them only after explicit approval with the `confirm` token or `--confirm` flag. Approval is the user's own words: a literal reply naming the gate (`approve plan`), a clear yes to a question that named it, or, for the two feature gates only, their standing instruction not to ask. One question may name both feature gates; shipping on an earlier yes needs the verdict `passed`. Silence, another gate, another agent or your own judgement is not approval. For a wording fix in a root spec document, the request is the approval of the direction gate. In a planned feature, state `plan approved: yes|no` before the first write. Never hand-edit `.vibe/run/flow/state.json`; `idle` is always legal and aborts a flow. `/flow` is a thin wrapper over `vibe flow state set`; the GSD aliases are data, not executable commands yet.

## Delegation protocol

Delegate each state procedure. If the delegate is unavailable, announce the degrade and run the step inline once; `doctor` reports which delegates are missing. Self-execution by choice needs the user's explicit word. The one exception is in `quick`: a docs-only change or one obvious line. `quick` dispatches `vibe:builder`, and `debug` dispatches `vibe:debugger`. Subagents receive no per-turn orders, so their prompt carries what they need. Put the notes the work needs into the prompt, as paths from `vibe spec for <files>`; the delegate reads them.

Set the model on every dispatch. The repository's instructions name it and win. Without them these role defaults apply:

| Role | Default | For |
|---|---|---|
| orchestrator | the session model | dispatch, accept, move the cursor |
| worker | the host's mid tier | the work |
| light | the host's cheapest tier | mechanical work and log sorting |
| strong | the host's top tier | after a failed attempt, and hard work |

## The machine — infra

This section describes state, not steps: the cursor, the states it can hold, and the hooks that move
it. It is what `flow` *is*. Everything after "The arcs" is what you *run* against it.

## States

Thirteen states with compound `<flow>.<phase>` names. `idle` is always legal and aborts a flow.

| state | next | gate |
|---|---|---|
| `idle` | setup.detect, strategy.brainstorm, feature.design, quick.triage | — |
| `setup.detect` | setup.apply, idle | — |
| `setup.apply` | idle | — |
| `strategy.brainstorm` | strategy.spec, idle | **human approves direction** |
| `strategy.spec` | strategy.brainstorm, idle | — |
| `feature.design` | feature.plan, idle | — |
| `feature.plan` | feature.impl, feature.design, idle | **human approves plan + impl mode** |
| `feature.impl` | feature.verify, idle | — |
| `feature.verify` | feature.compound, feature.impl, feature.plan, idle | **human approves ship** |
| `feature.compound` | idle | — |
| `quick.triage` | quick.fix, feature.design, idle | — |
| `quick.fix` | quick.verify, idle | — |
| `quick.verify` | quick.fix, idle | — |

## The arcs — workflows

Each arc has an entry condition and an exit verdict, and each uses the machine above. `strategy` and
`quick` are arcs, not peers of `spec`: they are two orders the same state machine can take.

## setup

Audit repo files, harness data, the managed instructions block, and adapters; report missing and present items and preflight plugins. Apply only requested setup, merge without clobbering, and regenerate the active rules with `vibe flow render active-rules --write`. Create a spec root only when the user asked. Otherwise record spec-less mode in `.vibe/spec.json` (`"specMode": "spec-less"`) and continue; never create a spec root unasked.

A Claude Code on the web session starts in a fresh container, so the environment's setup script installs vibe at user scope (`vibe install --claude-cloud`) and writes nothing into the repo. Commit the `AGENTS.md` vibe block from a local checkout first (`vibe install --claude --local`), and the `CLAUDE.md` import it writes; write no hooks or settings into the repo. Point at the README's "Claude Code on the web" recipe for the script. Other cloud agents are not supported yet.

## strategy

The entry arc from nothing is the `strategy` skill: it owns the rules track and the two `strategy.*` states, and needs a spec root. Load it to start that direction. This skill keeps the cursor and the orders.

## feature

Needs a spec root for its reads; in a spec-less repo offer `vibe spec init` or route to `quick` first, and never create a root unasked. A feature conforms to the spec and never edits its rules.

1. For a named feature, run `vibe memory for <path>...` and read the root hubs.
2. Create the design through `superpowers:brainstorming`. Its `## Context` names what it serves and the rules that constrain it, or `none`. The design has a `## Shape changes` section: the spec files that the wrap-up will change, or `none`. Each entry is a list item that starts with the path in backticks, relative to the spec root. A conflict with a rule becomes a `questions/tension-<slug>.md` note (`type: question`) for strategy. Use `code-explorer` for trace and `code-architect` for needed sketches.
3. Create the plan through `superpowers:writing-plans`. It defines verification for each task and links the design with this line, backticks included:

   ```text
   **Spec:** `docs/superpowers/specs/<file>.md`
   ```

   Run `vibe spec validate --strict` right after writing the plan; a wrong link would otherwise stop the wrap-up, after ship approval.
4. Implement with `superpowers:executing-plans` or `superpowers:subagent-driven-development`, and `superpowers:test-driven-development`. Work test first. Write the test, run it and see it fail for the expected reason, write the least code that passes, then run it again. Docs, config and generated files need a check instead of a test. If a test cannot come first, say why in the report. On review re-entry, use `superpowers:receiving-code-review`.
5. Tick each plan step once you saw its check pass ([tools](../vibe/reference/tools.md#tick-a-plan-step)).
6. Verify each plan task and record evidence. Use `superpowers:systematic-debugging` for failed checks. Route findings to implementation or planning.
7. Simplify: run `vibe flow simplify`, follow its list, run the tests again and record it with `vibe flow simplify done --check "<test command>"`. The move to verify needs it for every code change.
8. Review with `vibe flow review` (see `## verify`). The engine reads the rules the Context cites as committed at the branch point and gives them to S-1. The reviewer must not read them from the change, which could weaken its own rule.
9. After ship approval, wrap up as `## compound` says.

## quick

The entry arc for a direct request is the `quick` skill: it owns the `quick.*` states and the request rule.

## verify

Run the real checks, then review the change with `vibe flow review --record`: it spawns headless reviewer and verifier agents and derives the verdict `passed`, `gaps_found`, or `human_needed` into the state receipt. For a long run, use `vibe flow review start`, then `vibe flow review fetch <run> --wait 60`. If `review` asks for `--host`, pass it. A request for `--host` alone is not "no host is named": pass the host you run on. That case means you cannot name one of the listed hosts.

Fallback only when vibe review says the host cannot enforce a capability, or no host is named: review with code-reviewer (opus), write the receipt without run:, with `verdict:` and `independent: false` in its frontmatter, and state independent: false at the gate. Any other failure is not a verdict.
Give that reviewer the requirement and the rules its `## Context` cites, as committed at the branch point.
That fallback dispatch follows `superpowers:requesting-code-review`.

Write no source. Route targeted findings to the fix state and design drift to planning.

## compound

After ship approval, write only the shape changes that the design declared, then run `vibe flow compound`. It checks the plan steps, the shape changes and open tension notes, adds the lesson, refreshes the active rules, removes the design and plan, and returns to `idle`. The approval covers all of that. Anything the design did not declare still needs a yes. Commit the design and the plan, ticks included, before it: it does not delete what Git cannot restore. In any other flow state, finish the flow and pass its ship gate first; never remove the design or the plan by hand there.

After it, run `vibe memory tidy`; when it has findings, say so in one line.

It needs `--lesson <file>` or `--no-lesson <why>`; the lesson is a `### ` block with `**Rule:**` and `**Tags:**` lines. `--dry-run` previews it. With no `task` pull request, finish the branch after it with `superpowers:finishing-a-development-branch`, last, because it merges; the user merges a `task` pull request. `quick` ends with the same command from `quick.verify`.

`compound`, and `state set idle` after other work, then run `vibe reflect`. Give its open questions to one small subagent, so that you do not grade yourself, and store its answers with `vibe reflect answer <report> --file <answers.json>`. Answer them yourself only with `--self`.

## Other skills that help

| When | Skill of your host | Without it |
|---|---|---|
| Before every review | `simplify` | the list that `vibe flow simplify` prints |
| The change has a surface a person sees or runs | `run` | start it by hand and look |
| It touches sign-in, secrets, permissions or untrusted input | `security-review` | the severity rules in `review` |

Do not add a second code review: `vibe flow review` is the independent one.

<!-- vibe:doctrine -->
vibe flow — working model. The sessions are ephemeral. Read `plan.md`, active design and plan; `lessons.md` via `vibe memory for`. No `.vibe/run/flow/state.json` means idle.

Orders own sequencing and paths; delegates own method. Never edit `.vibe/run/flow/state.json` by hand; use `vibe flow state set`.

At non-gated edges, run `vibe flow state set <next>` yourself. Gates: `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec` need approval and `--confirm`.

Output: brief technical English; answer first, one idea per sentence. Keep security and irreversible warnings in full; code, paths, commands byte-exact. Policy: `vibe flow policy decide`.

You conduct; delegates build. A direct request is its own approval. You edit only docs or one obvious line. Each state: dispatch its delegate with the state's orders, accept the result against the order's check, then transition; write only the cursor and verdicts. Decide what spec, plan or code settle; ask the human only at gates, by the request rule (`quick` skill), or after 3 failed dispatches of one state.
<!-- /vibe:doctrine -->

## Orders (D12)

Per-turn orders, one byte-stable block per skill-owning state; only `<feature>` interpolates.
`vibe flow orders` resolves the current one.

<!-- vibe:orders:setup.detect -->
skill=vibe · read-only audit: .agents/flow machine+policy+skill, AGENTS.md block, adapters · report missing/present · preflight plugins · write nothing · accept: report lists both · done → vibe flow state set setup.apply
<!-- /vibe:orders -->

<!-- vibe:orders:setup.apply -->
skill=vibe · apply requested setup: merge instructions, .agents/flow data, spec root if asked else spec-less, opt-in symlinks · never clobber (diff+ask) · regen active rules · accept: items present, no clobbered file · done → vibe flow state set idle
<!-- /vibe:orders -->

<!-- vibe:orders:strategy.brainstorm -->
skill=vibe · load strategy: align, write nothing · delegate superpowers:brainstorming (sonnet) · read hubs, decisions, tensions, lessons · ask "Approve this direction and write it to the spec?" · yes → vibe flow state set strategy.spec --confirm
<!-- /vibe:orders -->

<!-- vibe:orders:strategy.spec -->
skill=vibe · load strategy: write · delegate spec (sonnet) · rules: hubs, contexts, decisions · resolve or carry tensions · accept: vibe spec validate --strict passes · lesson? tag in lessons.md, regen rules · done → vibe flow state set idle
<!-- /vibe:orders -->

<!-- vibe:orders:feature.design -->
skill=vibe · delegate superpowers:brainstorming (opus, topic=<feature>) · vibe memory for <path>, hubs, vibe spec for · write docs/superpowers/specs/*-<feature>-design.md + ## Context (Serves, Constrained-by), link notes · rule conflict → conform or questions/tension-<slug>.md · done → vibe flow state set feature.plan
<!-- /vibe:orders -->

<!-- vibe:orders:feature.plan -->
skill=vibe · delegate superpowers:writing-plans (sonnet) · write docs/superpowers/plans/*-<feature>.md (**Spec:** `<design>`) · accept: Spec: links design, each task: Notes: + check · human gate: show Context + tension notes · approval → vibe flow state set feature.impl --confirm
<!-- /vibe:orders -->

<!-- vibe:orders:feature.impl -->
skill=vibe · delegate executing-plans | subagent-driven-development (sonnet) + TDD, note paths · write src/**, tests/** · freeze docs/{spec,superpowers} · builder ticks its steps · cite tasks · accept: each task test passes · re-entry: receiving-code-review · simplify: vibe flow simplify · done → vibe flow state set feature.verify
<!-- /vibe:orders -->

<!-- vibe:orders:feature.verify -->
skill=vibe · delegate verification-before-completion · vibe flow review --record (--host if asked; cannot enforce: code-reviewer (opus)) · evidence → .vibe/run/flow/evidence/feature-<feature>.md · accept: verdict set · human gate · ship → vibe flow state set feature.compound --confirm | fix → feature.impl | drift → feature.plan
<!-- /vibe:orders -->

<!-- vibe:orders:feature.compound -->
skill=vibe · declared shape changes only · tensions resolved or in PR · vibe flow compound --lesson <file> | --no-lesson <why> · reflect → subagent · no task PR: finishing-a-development-branch (opus) · accept: cursor idle
<!-- /vibe:orders -->

<!-- vibe:orders:quick.triage -->
skill=vibe · vibe memory for <path> · root? vibe spec for · unknown cause → debug skill | else self-scope · stop only by request rule (quick) · accept: cause or scope + check named · done → vibe flow state set quick.fix
<!-- /vibe:orders -->

<!-- vibe:orders:quick.fix -->
skill=vibe · delegate builder (worker, note paths) + superpowers:test-driven-development (bug: test first) · write code, tests, docs, help, callers · docs-only or one obvious line: yourself · accept: tests pass, docs true · re-entry: receiving-code-review · simplify: vibe flow simplify · done → vibe flow state set quick.verify | docs-only → idle, reflect
<!-- /vibe:orders -->

<!-- vibe:orders:quick.verify -->
skill=vibe · superpowers:verification-before-completion · vibe flow review --record (--host if asked; cannot enforce: code-reviewer (opus)) · evidence → .vibe/run/flow/evidence/quick.md · accept: verdict set · passed → vibe flow compound --lesson <file> | --no-lesson <why>, reflect | gaps → vibe flow state set quick.fix
<!-- /vibe:orders -->