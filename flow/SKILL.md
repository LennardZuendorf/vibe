---
name: flow
description: >-
  Use on /flow to inspect the cursor, recover missing orders or find the active workflow.
user-invocable: true
argument-hint: "[status|orders|<flow.phase> [feature] [confirm]]"
compatibility: "Required: vibe. Optional: bash, jq."
metadata:
  author: lennarddib
  version: "3.0"
---

# Flow inspection and recovery

Run `vibe flow status` for the cursor and legal moves, then `vibe flow orders` for
the active procedure. Vibe coordinates the cursor. Return to the resolved owner
for continuation, approval, repair or abandonment. At idle, let Vibe route the request.

## setup

Use `config` for repository setup and repair.

## strategy

Use `strategy` for direction and changes to rules.

## feature

Use `task` for planning, implementation, verification and wrap-up.

## quick

Use `quick` for direct changes. It delegates diagnosis to `debug`.

## Recovery

Honor a local order override first. If orders are missing or the cursor is unreadable,
run `vibe doctor` and inspect `vibe flow state get`. Report the failed check and
preserve the current work. Never reset a damaged cursor to make a warning disappear.
For an explicit move, follow the owner's approval rules and use
`vibe flow state set <target> [feature] [--confirm]`. Relay any refusal without retrying.

<!-- vibe:doctrine -->
vibe flow — working model. Sessions are ephemeral. Read the active design and plan, and use `vibe memory for` for lessons from `lessons.md` and topic files. No `.vibe/run/flow/state.json` means idle.

Vibe coordinates the cursor. Resolve the owner's orders with `vibe flow orders`. Never edit `.vibe/run/flow/state.json` by hand. Use `vibe flow state set`.

At non-gated edges, run `vibe flow state set <next>` yourself. Gates: `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec` need approval and `--confirm`.

Output: answer first, one idea per sentence. Keep warnings in full and commands byte-exact. Policy: `vibe flow policy decide`.

You conduct. Dispatch scoped work and check the returned evidence. Follow the request rule in `quick` for direct changes. Discuss open choices with the user during brainstorming. A discussion reply never approves a later gate.
<!-- /vibe:doctrine -->
