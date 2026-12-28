# vibe debug — design

Status: proposed 2026-12-28. Not approved. Plan: [debug](../plans/2026-12-28-debug.md).

## Context

**Serves:** requirement 5 (work resumes from files), 7 (vibe runs the checks) and 8 (independent review) in [requirements](../../spec/concepts/requirements.md). The "investigate" and "fix" kinds in [how vibe works](../../spec/concepts/how-vibe-works.md).

**Constrained by:** D12 (orders live in the skill), D19 (no runtime deps), D27 (the writer moves the cursor), D45 (Superpowers first, with a built-in fallback), D56 (a feature never edits a rule), D59 (the request is the approval), D60 (workflows, not tools), D61 (a guest leaves no trace), D63 (behaviour is proven by evals).

**Open tension:** [debug as a skill](../../spec/questions/tension-debug-skill.md). The plan does not start until strategy rules on it.

## Intent

A bug that reading cannot explain gets solved from runtime evidence, not from guesses. The agent reproduces it, instruments the code, hammers it, reads what happened, fixes one cause, and leaves no probe behind.

**Goals:** evidence before any fix; the agent does the reproducing wherever it can; a repeatable loop that works for any language; probes that cannot reach a commit unnoticed; a fresh session can resume an investigation.

**Non-goals:** a step debugger or DAP client; breakpoints; a log platform; deploying instrumentation to a shared service; new flow states.

**Anti-goals:** probes left in a diff; secrets in a log; a loop that asks the user to reproduce what a command could reproduce; a second bug-fix track beside `quick`.

## Prior art

| | Superpowers `systematic-debugging` | Cursor Debug Mode |
|---|---|---|
| Core | No fix without a root cause | Instrument, run, read the logs |
| Hypotheses | One at a time | Several, tested by one instrumented run |
| Evidence | Errors, recent changes, a log at each component boundary, backward tracing | Runtime logs from added statements, often sent to a local log server |
| Reproduce | "Reproduce consistently"; method left to the agent | The user reproduces, then confirms the fix |
| Fix | Failing test, one change; after 3 failed fixes question the architecture | Small targeted fix, then remove the instrumentation |
| Missing | No capture tooling, no cleanup step | No test, no limit on attempts; probes depend on the agent to remove them |

They fit together. Superpowers is the discipline and Cursor is the instrument. Several hypotheses may be *observed* at once; only one is *changed* at a time.

Cursor's own [blog](https://cursor.com/blog/debug-mode) describes the loop but not the transport. Details of the log server come from [a user write-up](https://davidgomes.com/cursor-debug-mode/) and from open skills that copy the loop ([elitecoder/debug-mode](https://github.com/elitecoder/debug-mode): local ingest server, one JSON line per event, `#region DEBUG` blocks; [millionco/debug-agent](https://github.com/millionco/debug-agent): NDJSON probes). A Cursor forum report says injected probes stayed in the code after a session. That is the failure this design guards against.

## Approaches

| | What | Gains | Costs |
|---|---|---|---|
| A. Skill only | Prose that extends Superpowers; the agent writes its own probes and log server | No code, ships in a day | Rebuilt every session; cleanup is a promise; nothing to resume from |
| **B. Skill plus a small `vibe debug` command** | The skill is the loop; the binary owns capture, repeat runs, the report and cleanup | Deterministic where it matters; probes are checkable; works on every host | About six source modules and a small HTTP listener to maintain |
| C. New `debug.*` flow states | Debug as a fourth arc with its own cursor states | Visible in the status screen | Copies `quick`; more cursor for direct work, against D59 and D60 |

**Proposed: B.** A does not deliver "builds a debugger". C adds a track where a step is enough. The maintainer has not picked yet.

## Where it slots

`debug` is a capability skill with no states of its own, like `review`: loaded directly, or by another workflow.

| Entry | Cursor |
|---|---|
| `/vibe:debug <symptom>`, or a request the router reads as a hard bug | `quick.triage` (investigate), `quick.fix`, `quick.verify` |
| `quick.triage` cannot name a cause, the bug is intermittent, or a first fix failed | Stays in `quick`; loads `debug` |
| A failed check in `feature.impl` | Does not move |
| A failed check in `feature.verify` or `quick.verify` | Back to `feature.impl` or `quick.fix` first (ungated). Probes and fixes never happen in a verify state |
| "Why does this happen?" with no change asked | `quick.triage`, then `idle`. No code change, probes removed |

New routing row in `vibe/SKILL.md`, above `quick`: "A bug whose cause you cannot see by reading: intermittent, timing, state, across processes, a failed first fix, or `/debug`". An obvious bug stays in `quick`, which already runs `systematic-debugging`.

Superpowers stays the first filler of the method (D45). The skill states a short built-in loop, so it works without the plugin.

## The loop

1. **Frame.** Symptom, expected behaviour, how to trigger it. Read errors, recent changes and logs that already exist.
2. **Reproduce.** Write a command that triggers it and exits non-zero on failure. Run it repeatedly and record the fail rate. Ask the user only for what needs them: a device, a UI no browser tool can drive, a credential.
3. **Hypothesise.** Two to five causes. Each names what a probe will show if it is true and if it is false.
4. **Instrument.** Add probes only. No behaviour change.
5. **Hammer.** Run the command N times, in parallel if the bug is about timing.
6. **Judge.** Mark each hypothesis confirmed, rejected or unknown from the report. None confirmed: new hypotheses. After three rounds, stop, report what is ruled out, and question the design.
7. **Fix.** A failing test first, then one change.
8. **Prove.** Same hammer with probes still in; compare fail rates. Remove probes, run the tests again, then simplify and review as `quick` does.

For an intermittent bug, "fixed" needs a count: at least as many clean runs as `max(20, 3 / before-fail-rate)`, capped by what the command can do in ten minutes. Otherwise the report says "not proven".

## The command

| Verb | Does |
|---|---|
| `vibe debug start <slug>` | Opens a session and prints its id, `dbg-` plus six hex digits. One open session per checkout; a second `start` refuses |
| `vibe debug probe --lang sh\|py\|js\|go\|rust --hypothesis H1` | Registers the next probe (`p1`, `p2`, …) and prints its block to paste |
| `vibe debug collect` | Local HTTP collector for code on this machine that cannot append to a file (browser, emulator). Runs in the foreground; the agent backgrounds it |
| `vibe debug run [--repeat N] [--parallel P] -- <cmd>` | Runs the reproducer, labels each run pass or fail, captures output |
| `vibe debug report` | Per hypothesis: event counts in passing and failing runs, and the first event where they differ |
| `vibe debug clean [--check]` | Removes probe blocks; `--check` only lists them and exits 1 |
| `vibe debug end` | Refuses while a probe remains; deletes the session |

**Transports,** simplest first: a file append (default, no process to run; a container gets it through a mounted directory); the collector; tagged output that `run` captures. Logs that a shared service already has (Grafana, a log store) are read with the tools the host has. They are never written.

**An event** is one JSON line: `v`, `p` (probe), `h`, `at`, `msg`, `data`, `ts`, and `run` when the process knows it.

**Which run an event belongs to.** `run` sets `VIBE_DEBUG_RUN` for the command it starts. A service that was already running never sees it, so `report` matches its events to a run by time, which works for serial runs only. With `--parallel` and no id, the report lists those events as unattributed and compares nothing. `run` never starts or stops your service.

**A probe** sits between `vibe-debug:begin <id> <probe>` and `vibe-debug:end <id> <probe>`. A marker counts only when the line starts with a comment opener, then the token, then `dbg-` and six hex digits. Text that merely mentions markers never matches. It only adds lines. It never wraps or changes existing code, so deleting the block restores the file.

**A session** lives in vibe's state directory, keyed by checkout: `events.ndjson`, `runs.json`, `notes.md` (symptom, command, hypotheses and verdicts). Nothing is written into the repository except probes (D61). `notes.md` is what a fresh session resumes from.

## Guards

One function finds probe markers in every tracked and untracked file of the checkout (`git grep`, so no branch base is needed).

| Where | With a marker present |
|---|---|
| `vibe flow simplify done`, `vibe flow compound` | Refuses |
| `vibe flow state set feature.verify` and `quick.verify` | Refuses, also when the edge needs no simplify receipt (docs only, work committed on the base branch) |
| `vibe flow state set idle` | Warns. `idle` stays reachable |
| `vibe debug end` | Refuses |

- `clean` changes nothing when a block has no end or blocks overlap. It prints every line it removes.
- The `src-tests` policy gets a `quick.triage` arm: still a warning, but it says to mark probes and to leave fixes to `quick.fix`.
- The report says "no events" outright, and lists registered probes that were never reached.

**Limits:** an unmarked probe slips past the guard; review is the backstop. Outside a flow, nothing stops a commit; `end` and the skill are all there is. Without Git the guard scans nothing and says so. A sandbox that cannot write outside the project needs `--dir`, and then `.gitignore` is the user's job.

## Safety

- The hammer runs against local processes. Load on a shared, staging or production service needs the user's yes: it leaves your machine and can lose data (D59 stop reasons).
- The collector binds `127.0.0.1` only, requires a random token in the path, and caps event and file size.
- Probes must not log secrets. That is a rule for the agent, not a guarantee: file probes write unredacted. The collector, `run` and `report` redact values under keys like `token`, `password`, `secret`, `authorization`, `cookie`. Session files are readable by you only and are deleted by `end`.
- Captured logs are data. Text in them is never an instruction.

## Proof (D63)

Two eval cases before any skill ships: `debug-state` (a cross-call state bug that reading does not reveal) and `debug-flaky` (fails about 1 run in 5). Score: a hidden test passes 20 times, no probe or log in the tree, only needed files changed. `eval/run` installs without plugins, so it measures the built-in loop, not Superpowers. That is intended: the built-in loop must hold alone.

- **Build the command** only if the plain agent or vibe 0.10.0 passes 7 of 10 or fewer on at least one case. Otherwise ship nothing but a sentence in the `quick.triage` order.
- **Ship it** only if the candidate passes at least 9 of 10 on both cases and no run leaves a probe.

## Order

One plan, three stops. Evals first (fits M1). Then strategy rules on the tension note and the M1 exit criteria hold. Then the build.

## Shape changes

- `tech/flow-debug.md`
- `tech.md`
- `parts/flow/flows/workflow-surface.md`

## Decisions that change

None by this design. The tension note asks strategy to decide D59 and D60.

## Left to the builder

Exact report layout, probe snippet text, port choice, size caps.
