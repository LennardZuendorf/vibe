---
type: platform
updated: 2026-12-24
---

# Adapter Contract

A host adapter translates files, commands and hooks. It owns no workflow state and grants no authority.

## Hooks

One plugin per host carries all hooks. Each hook runs `vibe hook <event> --host <id>` with the absolute path written at install ([D26](../decisions/d26-hook-shim-and-discovery.md)).

| Event | What it does |
|---|---|
| `session-start` | Projects the store into the host's files; adds spec and flow context when the repository has them |
| `prompt` | Adds the current flow state and orders while a cursor exists |
| `pre-tool` | Write guard and spec check; the only event that can block a write |
| `post-tool` | Warns about shell writes, checks an edited spec file |
| `stop` | Checks changed specs and, in verify states, the evidence |

Hooks fail open, except for a proven guard block.

## Per host

| Host | Carrier of the hooks | Status |
|---|---|---|
| Claude Code | plugin `hooks.json` | supported |
| Codex | plugin manifest; the user trusts it once in `/hooks` | supported |
| OpenCode | TypeScript shim `vibe.ts` | supported; no Stop that can force a continue; a release install brings no skills or `/flow` |
| Factory Droid | plugin `hooks.json` | supported |
| OMP | TypeScript shim | supported |
| Hermes | marked blocks in `config.yaml` | supported; Stop fires only after edits; a release install brings no skills |

Any other agent that reads `AGENTS.md` gets the rules as prose. Known gaps per host: [the vibe binary](../tech/cli/cli-binary.md). Install paths: [installer](../areas/installer.md).

Headless review is separate from these adapters. Only Claude Code, Codex and OpenCode can run it, with limits per host ([independent review](../tech/flow-review.md)).

## Instructions

`vibe install` and `vibe config sync` write the store's `AGENTS.md` into the global instruction file of each host. OpenCode and Hermes have no such file and read the store text through the shim or hook. The house rules use this path ([D58](../decisions/d58-present-everywhere.md)).
