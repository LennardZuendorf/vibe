---
name: debug
description: >-
  Use when the cause of a defect cannot be read from the code, or on /vibe:debug.
user-invocable: true
argument-hint: "<symptom>"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# debug — find a cause and prove it

Diagnosis only: it ends with a proven cause, and it changes nothing for good. `quick` fixes and verifies.
You conduct and hold the request and the verdicts, not the logs. `vibe debug` counts the runs.

<SUBAGENT-STOP>
A dispatched debugger follows [agents/debugger.md](agents/debugger.md), not this file.
</SUBAGENT-STOP>

## Start or resume

1. Run `vibe debug note`. It prints the notes and the counts of an open session: resume from them.
   Another symptom than the open one: ask which to work on. There is one session per checkout.
2. Read the cursor with `vibe flow status`. From `idle`, run `vibe flow state set quick.triage`. In a
   `quick.*` state, stay there. In any other state, say that `debug` does not run inside it, leave the
   cursor alone, and stop. A failed check in `feature.impl` uses `superpowers:systematic-debugging`.
3. No session: run `vibe debug start <slug>` (a-z, 0-9, `-`). Then `vibe debug note` with the symptom
   and the session directory that `start` printed.

## Dispatch

One debugger at a time: two would share the tree, the ports and the data. Claude Code offers
`vibe:debugger`; any other host gives a general subagent the text of [agents/debugger.md](agents/debugger.md).
Without subagents, say so and do the step inline, once.

Set the model on every dispatch. The repository's instructions name it; without them the debugger is a
worker, and the next one after a failed attempt is strong.

The packet: the symptom in the user's words, the expected behaviour, how to reproduce as far as it is
known, the session directory, the notes (what was ruled out), and any answer from the user word for word.

## The hand-back

Record each one: `vibe debug note --result <STATUS> "<one line>"`.

| Status | Holds | You |
|---|---|---|
| `ROOT_CAUSE` | file, line, mechanism, the batches, what was ruled out, what a test must force | accept or refuse it |
| `NEEDS_USER` | numbered steps and one question only the user can answer | ask it, then dispatch again with the answer word for word |
| `NOT_FOUND` | what was ruled out, what is open | dispatch again on the strong tier |
| `BLOCKED` | the missing tool, access or approval | get it, or ask |

A debugger that dies counts as `DIED`, a cause you refuse as `REFUSED`, a fix that does not hold as
`NOT_FIXED`. After `NEEDS_USER`, record what the user saw with `vibe debug run --manual failed|clean`
(no other `run` flags; it is always a `fails` batch).

**Giving up.** Stop and report at the second `NOT_FOUND`, the third failed attempt (`NOT_FOUND`,
`REFUSED`, `NOT_FIXED`, `DIED`) or the third question to the user; `note` then prints `limit reached:
stop`. Never ask the same question twice. In a run without a user, the question is the final answer.
Run `vibe debug clean` before you report. The session stays, so a later chat can resume it. Name the
reproducer files that stay. If the user gives up for good, [remove them](#remove-the-reproducer) first.

## Accepting a cause

All three, checked by you:

1. `vibe debug clean --check` finds no probe and no unexpected changed file. A reproducer is expected.
2. `vibe debug report --brief` shows the failing batch, and the contrast batch if one is claimed. vibe
   counted these runs, not the debugger.
3. The cause names one place and explains both batches.

What these do not see: the probe search uses `git grep -I`, which skips files Git treats as binary
(also by a `-diff` attribute), and it does not search untracked files in submodules or nested
repositories. `clean --check` lists changed files of the top checkout only, not of repositories inside it,
and no ignored files. So a clean result is not proof that nothing is left: the review reads the diff too.

The builder's test is the stronger check: a test that forces the cause must fail before the fix. If it
passes, the cause is refused.

## After an accepted cause

- Run `vibe flow state set quick.fix`; `quick` continues at its fix step. Hand the builder the cause, the reproducer and the check. The
  session stays open for the proof: `vibe debug run --as proof` repeats the failing command in the
  directory where it failed and prints `proven:` or `not proven:`. It counts runs of that command in
  that directory only. For a failure recorded only by hand
  it prints `by hand:`: the user repeats the steps, then `vibe debug run --manual clean`. After
  `proven:`, [move the reproducer out](#remove-the-reproducer) before the review. After the verdict,
  `vibe debug end`.
- The user only asked why: answer with the cause and the counts, [remove the reproducer](#remove-the-reproducer),
  run `vibe debug end`, then `vibe flow state set idle`.
- The fix does not hold: record `NOT_FIXED` and dispatch again. The cursor stays in `quick.fix`.

## Remove the reproducer

`vibe debug clean --check` lists what changed since start. Touch only the files that a debugger reported
as created; report any other. A reproducer that became the regression test stays.

- After a fix: move the files to a temporary folder outside the tree after `proven:` and before the review,
  so the review sees the tree that ships. If the work returns to `quick.fix`, put them back for the proof.
- Without a fix: delete them before `vibe debug end`, which drops the record of the files at start.
