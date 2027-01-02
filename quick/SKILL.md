---
name: quick
description: >-
  Use when asked to change something now: a bug, typo, rename, flag or feature, to triage a bug, or on /quick.
user-invocable: true
argument-hint: "[triage|fix|verify]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# quick — the direct-request track

The arc for a change the user asked for: a fix, a typo, a rename, a new flag or command.
`vibe` routes here. This skill owns the three `quick.*` states, their orders and moves, and the
request rule. `vibe flow` keeps the cursor. It works with or without a spec root.

## The request rule

<!-- vibe:request -->
A direct request is its own approval: finish it with its tests, docs, help text, callers and requested interface changes, however many files that takes.
Stop only when data would be lost or a step cannot be undone, even on request; two readings lead to different results and the repo does not settle which; a recorded decision conflicts; or it needs a contract change nobody asked for. Change nothing and ask one question naming the options.
<!-- /vibe:request -->

A planned feature, and work the user wants planned or taken to a pull request, belong to `task`; spec rules belong to
`strategy`.

## Who does the work

You conduct: hold the request and the verdicts, dispatch, and accept. You edit yourself in one case only: a
docs-only change or one obvious line, with its test if it is code. Everything else goes to the `builder`.
Claude Code offers `vibe:builder`; any other host gives a general subagent the text of
[agents/builder.md](../flow/agents/builder.md). Without subagents, say so and do the step inline, once.
Set the model on every dispatch ([roles](../vibe/SKILL.md#delegation)); the builder is a worker: the model the
repository's instructions name, else the host's mid tier.

## The order

1. Triage. Run `vibe flow state set quick.triage`. Run
   `vibe memory for <path>...` for the files in scope. With a spec root, also run
   `vibe spec for <path>...` and read what it lists.
   Name the scope and the check that proves it. For a defect, find the root cause, not the symptom.
   When the cause cannot be read from the code, load [debug](../debug/SKILL.md): it proves the cause
   with runs, and you continue at the fix step. Claude Code offers `vibe:debugger` for the runs. If the user only asked why, answer with the cause and
   the counts, remove the reproducer files the debugger created, run `vibe debug end`, then
   `vibe flow state set idle`.
2. Fix. Run `vibe flow state set quick.fix`, then dispatch the builder with a direct change: the request,
   or the cause and its reproducer, and the check, and the note paths. It uses `superpowers:test-driven-development`.
   Work test first. Write the test, run it and see it fail for the expected reason, write the least code that passes, then run it again. Docs, config and generated files need a check instead of a test. If a test cannot come first, say why in the report.
   A bug gets one reproducing test first. After a diagnosis, that test forces the cause; if it passes
   before the fix, the cause is refused. Then update everything the change makes
   untrue or incomplete. Run the check again yourself before you accept the result. With a spec root, a
   note may go to `docs/spec/quick/<slug>.md`. A direct request that states the new behaviour may update that requirement. Every other requirement change goes through strategy.
   Edit no other root spec line: that is `strategy`. Code that disagrees with a requirement you were not
   asked to change: report it and change neither. On review re-entry, use `superpowers:receiving-code-review`. A fix that does not hold
   after a diagnosis goes back to the debugger from `quick.fix`, as [debug](../debug/SKILL.md) says.
3. Simplify: run `vibe flow simplify`, follow its list, run the tests again and record it with
   `vibe flow simplify done --check "<test command>"`. The move to verify needs it for every code
   change. Run user-facing changes and inspect the result. Check security-sensitive changes against the review rubric.
4. Verify. A docs-only change needs no review: check it, run `vibe flow state set idle`, and go to step 6.
   `vibe flow compound` does not run for it. Put a lesson from it in your final report; it goes
   into `lessons.md` only with a later change. Otherwise run
   `vibe flow state set quick.verify`, run the real checks (`superpowers:verification-before-completion`), then `vibe flow review --record`; if it asks for `--host`, pass it. A request for `--host` alone is not "no host is named": pass the host you run on. That case means you cannot name one of the listed hosts.
   The receipt is `.vibe/run/flow/evidence/quick.md`.
   While a debug session is open, `vibe debug run --as proof` is one of the real checks. A `not proven:`
   result sends the work back to `quick.fix`. A `by hand:` result is not a failure: the failure was
   recorded by hand, so ask the user to repeat the steps. If it is gone, `vibe debug run --manual clean`
   is the proof; if not, record `--manual failed` and go back to `quick.fix`.
   After `proven:` and before the review,
   [move the reproducer out of the tree](../debug/SKILL.md#remove-the-reproducer).
   After the verdict `passed`, run `vibe debug end`.

Fallback only when vibe review says the host cannot enforce a capability, or no host is named: review with code-reviewer (opus), write the receipt without run:, with `verdict:` and `independent: false` in its frontmatter, and state independent: false at the gate. Any other failure is not a verdict.
(in quick there is no gate: state it in the reported verdict)

5. Wrap up a change that went through `quick.verify`. Run `vibe flow compound --lesson <file>` if a durable lesson surfaced, else
   `vibe flow compound --no-lesson "<why>"`. The lesson is a `### ` block with `**Rule:**` and
   `**Tags:**` lines. It goes to `lessons.md` with a spec root, to the receipt without one. The
   command returns to `idle`. Then run `vibe memory tidy`; when it has findings, say so in one line.
6. Reflect. After `vibe flow compound`, and after a docs-only change went to `idle`, run `vibe reflect`. Give its
   open questions to one small subagent, so that you do not grade yourself, and store its answers with
   `vibe reflect answer <report> --file <answers.json>`. Answer them yourself only with `--self`.

## When to break off

- Restoring intended behaviour, of any size, stays in `quick`. So does new behaviour that was asked for outright.
- New behaviour that needs a plan, a redesign, or three failed attempts that point at the architecture:
  ask the user, then use `task`. It starts at `feature.design` and has its one approval question. From
  `quick.triage`, run `vibe flow state set feature.design <feature>`. From `quick.fix` or `quick.verify`,
  run `vibe flow state set idle` first, then that command.
- A broken recorded decision, or a new rule: `strategy`. Run `vibe flow state set idle`, then
  `vibe flow state set strategy.brainstorm`.

## Exit verdict

Done means the new test failed before the change and passes now, or the named check passes;
nothing the change touched is left untrue; and the receipt records `passed`, from the review or
from the fallback above (docs-only: no receipt).

Report the verdict. `gaps_found` routes back to
`quick.fix` with the finding named, and so does `human_needed` unless the fallback applies; never
leave the cursor in `quick.verify` without a verdict. One case differs: `human_needed` because no
reviewer could run leaves no finding to fix. Stop, tell the user why, and keep the state.

## Resume or abort

`vibe flow status` prints where the work is and `vibe flow orders` prints what the current state asks for:
continue from that step. `vibe flow state set idle` aborts from any state. Never hand-edit
`.vibe/run/flow/state.json`.

## Orders (D12)

Per-turn orders, one byte-stable block per state. `vibe flow orders` prints the current one.

<!-- vibe:orders:quick.triage -->
skill=quick · vibe memory for <path> · root? vibe spec for · unknown cause → debug skill | else self-scope · stop only by request rule (quick) · accept: cause or scope + check named · done → vibe flow state set quick.fix
<!-- /vibe:orders -->

<!-- vibe:orders:quick.fix -->
skill=quick · delegate builder (worker, note paths) + superpowers:test-driven-development (bug: test first) · write code, tests, docs, help, callers · docs-only or one obvious line: yourself · accept: tests pass, docs true · re-entry: receiving-code-review · simplify: vibe flow simplify · done → vibe flow state set quick.verify | docs-only → idle, reflect
<!-- /vibe:orders -->

<!-- vibe:orders:quick.verify -->
skill=quick · superpowers:verification-before-completion · vibe flow review --record (--host if asked; cannot enforce: code-reviewer (opus)) · evidence → .vibe/run/flow/evidence/quick.md · accept: verdict set · passed → vibe flow compound --lesson <file> | --no-lesson <why>, reflect | gaps → vibe flow state set quick.fix
<!-- /vibe:orders -->
