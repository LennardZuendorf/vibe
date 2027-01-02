---
name: flow
description: >-
  Use on /flow to inspect or move the cursor, or to set up or repair vibe.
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
spec root only. This skill, `flow`, owns the `setup` states and their orders. `task`, `strategy` and
`quick` each hold their own states, orders and procedures. `vibe flow` keeps the shared cursor. `review` holds the severity rubric and the verdict contract. `task`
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

The entry arc from nothing is the `strategy` skill: it owns the rules track and the two `strategy.*` states, and needs a spec root. Load it to start that direction. It holds their orders and moves. This skill keeps the cursor.

## feature

Load `task` for `feature.*` orders and procedures, including verify and compound.

## quick

The entry arc for a direct request is the `quick` skill: it owns the `quick.*` states, their orders and moves, and the request rule. This skill keeps the cursor.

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

Per-turn orders use one byte-stable block per state. `vibe flow orders` resolves the current state from
its owner and interpolates `<feature>`. Task, Strategy and Quick hold their own orders.

<!-- vibe:orders:setup.detect -->
skill=vibe · read-only audit: .agents/flow machine+policy+skill, AGENTS.md block, adapters · report missing/present · preflight plugins · write nothing · accept: report lists both · done → vibe flow state set setup.apply
<!-- /vibe:orders -->

<!-- vibe:orders:setup.apply -->
skill=vibe · apply requested setup: merge instructions, .agents/flow data, spec root if asked else spec-less, opt-in symlinks · never clobber (diff+ask) · regen active rules · accept: items present, no clobbered file · done → vibe flow state set idle
<!-- /vibe:orders -->
