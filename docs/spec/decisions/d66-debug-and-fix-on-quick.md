---
type: decision
updated: 2026-12-28
---

# D66 — Debug is debug-and-fix on the quick states

**Decision.** `debug` is a debug-and-fix skill on the quick states. It has no states of its own.

| State | Subagent | Accepted when |
|---|---|---|
| `quick.triage` | debugger: reproduce, log, find the cause | the cause has evidence |
| `quick.fix` | fixer: a failing test, then the fix | the test passes |
| `quick.verify` | proof run and the shared review; probes removed | proof and review hold |

The debugger runs on the worker tier and moves to strong after a failed attempt ([D65](d65-orchestrator-first.md)).

**Break-off.**

| The work | Goes to |
|---|---|
| restores intended behaviour, any size | `quick` |
| needs isolation, parallel work, several repositories or several sessions | `task`: the same steps in its own workspace |
| is new behaviour or a redesign, or three failed attempts point at the architecture | `feature.design`, after asking the user |
| breaks a recorded decision or needs a new rule | `strategy` |

**Amends** [D60](d60-workflows-not-tools.md): `debug` is a skill of its own.

**Status:** not built.
