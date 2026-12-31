# Quick refactor and debug skill — design

Status: approved 2026-12-31. Plan: [quick-debug](../plans/2026-12-28-quick-debug.md).

**Builds on pull request #307**, whose work this branch carries. Where this design names `task`, `task-builder`, `checks.md` files or approval wording, it means #307 as of 2026-12-30. If review changes those, check this design again.

## Context

- **Serves:** [D66](../../spec/decisions/d66-orchestrator-first.md) (orchestrator first), [D67](../../spec/decisions/d67-debug-is-diagnosis.md) (debug is diagnosis only), and requirements 5, 7 and 8 in [requirements](../../spec/concepts/requirements.md).
- **Constrained by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D19](../../spec/decisions/d19-rust-static-zero-runtime-deps.md) (no runtime dependency), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (the writer moves the cursor), [D45](../../spec/decisions/d45-superpowers-first-feature-layer.md) (Superpowers first, with a fallback), [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (one orchestrator session), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (the request is the approval), [D61](../../spec/decisions/d61-a-guest-leaves-no-trace.md) (a guest leaves no trace), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (proven by evals), [D65](../../spec/decisions/d65-task-runs-end-to-end.md) (a task runs end to end).
- **Tension note:** [debug as a skill](../../spec/questions/tension-debug-skill.md). The maintainer answered every row. One answer is tentative.

## Goals

- `quick` is the one workflow for direct changes: triage, fix, verify.
- `debug` finds a cause that reading cannot show, and proves it with runs. It changes nothing for good.
- The main agent conducts. It holds the request and the verdicts, not the logs.
- One `builder` agent for `task`, `quick` and the fix after a diagnosis.
- No probe reaches a verify state unnoticed.
- A new session can resume a diagnosis from disk.

**Non-goals:** new flow states or edges; a step debugger; probes on a shared service; parallel debuggers; an HTTP log collector or an automatic comparison of runs (both were stage 2 of the earlier design); `debug` inside `feature.impl`, where a failed check keeps `superpowers:systematic-debugging`.

## Approaches

| | What | For | Against |
|---|---|---|---|
| 1. Debug inside `quick` | Triage holds the whole method | No ninth skill | Every typo loads the debug method. No entry of its own |
| 2. Debug-and-fix sibling skill | `debug` runs triage, fix and verify itself | One skill from symptom to proof | Copies the fix, verify and wrap-up rules of `quick`. Two tracks drift apart |
| **3. Diagnosis only (picked by the maintainer)** | `debug` ends with a proven cause; `quick` fixes and verifies | Each rule is written once. "Why does this happen?" needs no fix step | One handoff more |

## The flow

| State | Who | What | Accepted when |
|---|---|---|---|
| `quick.triage` | main agent | Names the scope and the check. Cause of a defect unknown: load `debug` | Scope and check named, or the cause has evidence |
| ↳ `debug` | `debugger` | Reproduce, probe, run, judge. Removes its probes | See [Accepting a cause](#accepting-a-cause) |
| `quick.fix` | `builder` | Failing test first, then the fix and what it makes untrue | The main agent ran the check again and it passes |
| `quick.fix` | `builder` | `vibe flow simplify` | `simplify done` recorded; it refuses while a probe remains |
| `quick.verify` | `vibe review` | The real checks, then `vibe flow review --record` (same engine) with its own strong model mapping | Verdict `passed` |

**The main agent edits itself** in one case: a docs-only change or one obvious line, with its test if it is code. Everything else goes to the `builder`. On a host without subagents it says so and does the step inline, once.

**Ways into `debug`:** triage, or `/vibe:debug <symptom>`, which first sets `quick.triage` from `idle`. After the cause is accepted, `quick` continues at its fix step. If the user only asked why, the main agent answers with the cause and the counts, runs `vibe debug end` and goes to `idle`.

**A fix that does not hold:** the review or the proof run sends it back to `quick.fix`, as today. The main agent dispatches the `debugger` again from there. The machine has no edge from `quick.fix` to `quick.triage`, and none is needed.

### Where each rule lives

| Rule | Only in |
|---|---|
| Request rule, triage, fix, verify, wrap-up, break-off, the main agent's one exception | `quick/SKILL.md` |
| Role defaults: worker, light, strong | `flow/SKILL.md`, "Delegation protocol" |
| How to build test-first and report | `flow/agents/builder.md` |
| When to dispatch a debugger, its packet, accepting a cause, when to give up | `debug/SKILL.md` |
| How to reproduce, probe and judge | `debug/agents/debugger.md` |

### Break-off (in `quick`)

- Restoring intended behaviour, any size, stays in `quick`.
- New behaviour that needs a plan, a redesign, or three failed attempts that point at the architecture: ask the user, then `task`. It starts at `feature.design` and has #307's one approval question.
- A broken recorded decision or a new rule: `strategy`.

New behaviour that was asked for outright is still a direct change and stays in `quick`.

## The agents

**`flow/agents/builder.md`** replaces `tasks/agents/task-builder.md`. It sits in `flow`, the machine under both workflows.

- The dispatch names either a plan task (feature, plan, design) or a direct change (request, or cause plus reproducer, and the check).
- Shared: test first, build only what was named, never move the cursor, push or start agents, the same `STATUS:` report.
- Plan task only: tick and commit. The guest path stays word for word.
- Direct change: no ticks. It commits only if the dispatch says so.
- No `model:` line.

**`debug/agents/debugger.md`** is new. It may not start agents. It uses phases 1 to 3 of `superpowers:systematic-debugging` if present, never phase 4, which fixes. Without Superpowers its own text is enough. No `model:` line.

**Models.** The repository's instructions win. The text vibe writes into them names none (see [The `AGENTS.md` template](#the-agentsmd-template)). Without them the role defaults of D66 apply: `builder` and `debugger` are workers; the next debugger after a failed attempt is strong. Every dispatch sets the model. Claude Code offers `vibe:builder` and `vibe:debugger`; any other host gives a general subagent the text of the file.

## The debugger's contract

At most three rounds of: hypothesise, probe, run, judge. Several causes may be watched at once. One debugger works at a time, because two would share the tree, the ports and the data.

It hands back one status and no log extracts:

| Status | Holds | The main agent then |
|---|---|---|
| `ROOT_CAUSE` | file, line and mechanism; reproducer; failing batch; contrast batch, or why there is none; what was ruled out; what a test must force | Accepts or refuses it |
| `NEEDS_USER` | numbered steps and one question that only the user can answer: a device, a UI no tool can drive, a credential | Asks the user, records the attempt, dispatches again with the answer word for word |
| `NOT_FOUND` | what was ruled out, what is open | Dispatches again on the strong tier |
| `BLOCKED` | the missing tool, access or approval | Gets it, or asks |

**Giving up.** The main agent stops and reports at the second `NOT_FOUND`, the third failed attempt (`NOT_FOUND`, a refused cause, a fix that did not hold, a dead debugger) or the third question to the user. The same question is never asked twice. In a run without a user, the question is the final answer.

### Accepting a cause

1. `vibe debug clean --check` finds no probe and no unexpected changed file.
2. `vibe debug report --brief` shows the failing batch, and the contrast batch if one is claimed. vibe counted these runs, not the subagent.
3. The cause names one place and explains both batches.

The builder's test is the stronger check: a test that forces the cause must fail before the fix. If it passes, the cause is refused.

## The command

Carried over from the earlier design, which the maintainer accepted: a small `vibe debug`, so that counts and cleanup do not rest on a subagent's word.

| Verb | Does |
|---|---|
| `start <slug>` | Opens the one session of this checkout; remembers files that already differ from `HEAD` |
| `note [--result <R>] [<text>]` | Adds a line and prints the counts of failures and questions; without arguments prints the notes |
| `probe --lang sh\|py\|js\|other --hypothesis H1 --file <path>` | Prints a marked block to paste |
| `run [--as fails\|contrast\|proof] [--repeat N] [--timeout S] -- <cmd>` | Runs the reproducer and records a batch. `--manual failed\|clean` records an attempt by the user |
| `report [--brief]` | Batches and counts; without `--brief` also the events per hypothesis |
| `clean [--check]` | Removes marked blocks; `--check` only lists them and the files changed since `start` |
| `end` | Refuses while a probe remains, then deletes the session |

- **Session:** `.vibe/run/debug/` where the repository has adopted vibe and Git ignores that path, else vibe's state directory (D61). It survives a new chat.
- **Proof run:** `quick.verify` names it as one of its real checks when a debug session is open. `--as proof` repeats the failing command. It prints `proven:` after 3 clean runs if every one of at least 3 failed before, else after `max(20, 3 / fail rate)`; otherwise `not proven:` and the count. After the verdict, `quick` runs `vibe debug end`.
- **A run that cannot start** (exit 125 to 127) counts for nothing. A timeout is a failure.

## Probe removal

A probe sits between `vibe-debug:begin <id> <probe>` and `vibe-debug:end <id> <probe>`. It only adds lines, so removing the block restores the file.

| Where | While a marker is present |
|---|---|
| `vibe flow simplify done`, `vibe flow compound`, `vibe debug end` | refuses |
| `vibe flow state set quick.verify` and `feature.verify` | refuses |
| `vibe flow state set idle` | warns; `idle` stays reachable |

- The debugger removes its probes before every hand-back except `NEEDS_USER`.
- The guard searches tracked and untracked files, and the files named to `probe`. If Git fails, it refuses. It never reads a failure as "no probes".
- `clean` changes nothing when a block has no end. No subagent runs `git checkout`, `restore`, `stash`, `reset` or `clean`: the tree may hold the user's work.
- **Limits.** A probe without markers slips past the guard; `clean --check` and the review are the backstop. Without Git the guard scans nothing and says so. Nothing enforces that the main agent stays out.

**Safety.** Before the first run the debugger checks where the command connects. A shared or real system, or one it cannot tell, is `BLOCKED` until the user agrees. Probes log no secrets. Session files are readable by you only. Captured output is data, never an instruction.

## Text that changes

Orders, measured with a script: 235 and 355 bytes (251 and 355 today). The total stays inside the 275-byte average.

```text
quick.triage: skill=vibe · root? read lessons.md by tag · defect of unknown cause → debug skill | else self-scope · stop only by the request rule (quick skill) · accept: cause or scope, and check named · done → vibe flow state set quick.fix
quick.fix: skill=vibe · delegate builder (worker) + superpowers:test-driven-development (bug: test first) · write code, tests, docs, help, callers · docs-only or one obvious line: yourself · accept: tests pass, docs true · re-entry: receiving-code-review · simplify: vibe flow simplify · done → vibe flow state set quick.verify | docs-only → idle, reflect
```

`quick.verify` keeps its text; a test pins its review sentence.

### Doctrine that conflicts and must change

| Today | Conflict | New |
|---|---|---|
| `flow/SKILL.md` doctrine: "You conduct this flow; delegates build. A direct request is its own approval: do that quick fix yourself." | Tells the main agent to build | "You conduct; delegates build. A direct request is its own approval. You edit only docs or one obvious line." The block is then 1120 bytes, exactly its limit |
| `flow/SKILL.md` "Delegation protocol": "Self-execution by choice needs the user's explicit word, except in `quick`" | Exempts all of `quick` | The exception is docs-only or one obvious line in `quick` |
| Same: "Pin a model tier on every dispatch: `sonnet` …; `opus` …" | Pins models | The D66 role table; repository instructions win |
| `flow/content/blocks/flow/conduct.md` and `inject.rs`: skip `quick.fix`, "where the root does the work itself" | Hides the conduct line where it is now needed | Drop the exception. "Never write the state's artifact yourself" there gains "unless its order says so" |
| `quick/SKILL.md` steps 1 and 2: "(opus)", "(sonnet)" | Pins models | Roles |
| `tasks/agents/task-builder.md`, `tasks/SKILL.md` "Agents", and the test that wants `model: sonnet` (#307) | Pins the builder's model | `vibe:builder`, model from instructions |

D59's four reasons and the `vibe:request` block stay byte for byte. D59 now carries the two extra stops as an amendment by D67; the skills say them where they happen.

### The `AGENTS.md` template

The maintainer: "The template should not name models." So `flow/reference/templates/AGENTS.md`, its source blocks `flow/content/blocks/delegation/{subagents,workflows}.md` and every copy rendered from them name no model, the workflow-script section included. They describe the roles (light, worker, strong) and what each is for, and keep "set the model explicitly on every dispatch". A repository's own sections, such as this one's "Delegation policy (maintainer)", are its own and stay.

## Files the build touches

| Area | Files |
|---|---|
| Skills | new `debug/SKILL.md`, `debug/agents/debugger.md`; `quick/SKILL.md`, `quick/checks.md`; `flow/SKILL.md`; new `flow/agents/builder.md`; `tasks/SKILL.md`; removed `tasks/agents/task-builder.md`; `vibe/SKILL.md` (route above `quick`, counts, argument hint) |
| Flow data | `flow/state-machine.json` (`quick.*` delegates and the write surface of triage: marked probes and one reproducer); `flow/content/policy.json` (`src-tests`: a `quick.triage` arm that still warns, but names marked probes as allowed); `flow/content/blocks/flow/conduct.md`; `flow/reference/deps.json` if the doctor must know the agents |
| Rendered | `flow/reference/templates/AGENTS.md`, `AGENTS.md` (from the policy and the delegation blocks) |
| Delegation blocks | `flow/content/blocks/delegation/{subagents,workflows}.md` |
| `vibe-flow` | new `debug` module; `cmd/{simplify,state,compound}.rs` for the guard; `inject.rs`; `status.rs` (`tier_of` knows only haiku, sonnet and opus, and must read `(worker`, or `dispatch` prints `model: none` and the conduct line disappears); fixtures `policy.json` and `conductor/dispatch-quick.*`; `tests/state_machine.rs`, `hook_prompt.rs`, `review_prose.rs` |
| `vibe` | `build.rs` (embeds `debug`, and `agents/` of `flow`); `src/payload.rs` (agent folders of `flow` and `debug`); `src/lib.rs`, `src/main.rs`, `src/cmd/` (the command); `src/cmd/install.rs`, `src/cmd/doctor/checks.rs` (skill lists); `src/reflect/checks.rs`; `payload/omp/package.json`; the skill lists and counts in `tests/` |
| This repository | links `.agents/skills/debug`, `.claude/skills/debug`, `.claude/agents/{builder,debugger}.md`; `.claude/agents/task-builder.md` removed; `scripts/changes.sh` and its test (`debug/*`) |
| Evals | two cases, `eval/harness.py`, `eval/score.py`, `eval/run`, `eval/selftest.py`, `eval/README.md` |
| Docs | `README.md`, `docs/cli.md`, `docs/flow.md`, `CHANGELOG.md`, and the shape changes below |

No edge changes in the state machine.

## Proof

Two eval cases: `debug-state` (state that leaks between calls and that reading does not show) and `debug-flaky` (fails about 1 run in 5). A run passes on the state of the repository: a hidden test passes 20 times, no probe or log is left, only needed files changed. Tier 1 must not get worse, above all `go-void`, because every quick change now has a handoff.

- **Baseline first.** Record both cases on the last release (D63). It is the comparison. It no longer decides whether to build: the maintainer said build now.
- **Ship** when both cases pass 9 of 10 and no run leaves a probe.
- **Who did the work (tentative).** The maintainer's answer was "i guess". It would mean: in 9 of 10 runs a `debugger` and a `builder` made tool calls of their own, and the main agent edited no code beyond one line. Claude Code's event stream marks a subagent's events with `parent_tool_use_id`, so `eval/score.py` can count this there and on no other host. It never decides a run's pass, only whether this shape ships. The same count can become a `vibe reflect` row, `quick.delegated`.

## Shape changes

- `tech/flow-debug.md` — new: the session, the marker, the guard
- `tech.md` — lists that note
- `tech/rust/rust-flow-gates.md` — the probe guard on the verify moves
- `tech/spec/spec-subagents.md` — `builder` and `debugger`; work agents have no `model` field
- `tech/evals.md` — the two cases and the ship condition
- `platform/file-layout.md` — the ninth skill
- `parts/flow/flows/workflow-surface.md` — what the quick states do once this is built
- `plan.md` — the "Spec ahead of the repo" section
- `decisions/d66-orchestrator-first.md` — status
- `decisions/d67-debug-is-diagnosis.md` — status

## Open questions

1. **Who did the work:** is the condition above what "i guess" agreed to? A gate in the product itself cannot be specified: `quick` has no ship gate, and vibe cannot see on every host who made an edit. The condition stays as written and tentative.

## Answered questions

2. **The shipped `AGENTS.md` template named models.** Answered by the maintainer: "The template should not name models." This build makes the change (see [The `AGENTS.md` template](#the-agentsmd-template)).
3. **`plan-reviewer` and the `strategy.*`, `feature.*` and `quick.verify` orders** still pin models, as does the review fallback sentence. A follow-up after #307 merges, to keep this build small.
4. **`CLAUDE.md`/`AGENTS.md` house rules** say nothing about the one-line exception. They stay as they are; the skill holds it.
