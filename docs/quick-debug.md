# Quick and Debug

Use Quick for a bounded direct request. Tell your agent what should change and, when you
know it, how to check the result. For example, “Fix the invoice export header so it says
‘Issued at’. Keep the column order and add a regression check.” Your request authorizes that
scope. If you want a plan or PR workflow, use [Task](task.md). If a rule needs a decision, use
[Strategy](strategy.md). A direct request that states the new behavior may update that
requirement.

## Make and verify a direct change

Quick reads the relevant notes from `vibe spec for` and the lessons from `vibe memory for`,
identifies the check and delegates code changes to a builder. For code, it checks the fix,
simplifies the diff and records review through [Flow](flow.md). Docs-only work can finish
after its own checks. You get the change, the checks run and any remaining finding or lesson.

## Diagnose a defect that needs runtime evidence

Describe the symptom, steps and environment, for example “Invoice export intermittently
returns an empty file for the same filter.” Ask the agent to diagnose it or start with
`/vibe:debug <symptom>` in Claude Code. The debugger reproduces the failure, uses temporary
marked probes to test hypotheses, records counts and hands back the cause or the evidence
still needed. When only you can reproduce the symptom, supply the missing observation and
repeat the same steps after a fix.

Debug keeps one session per checkout. It uses `.vibe/run/debug/` in an adopted repository
when Git ignores that path, and the per-user Vibe state directory elsewhere. After a fix,
`vibe debug run --as proof` repeats the failing command and counts clean runs in its original
directory. A result marked `by hand:` needs you to repeat the reproduction and confirm the outcome.

`vibe debug clean` removes detected marked probes. Read the diff as well. A detected probe
blocks verification and session close. Quick runs its checks and review, then closes the
session after a passing verdict.

See [debug commands](cli.md#debug--vibe-debug) and the [probe guard and proof details](flow.md#debug-sessions-and-probes).
