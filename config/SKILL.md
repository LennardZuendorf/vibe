---
name: config
description: >-
  Use for repository setup or repair, or when changing agent setup (vibe install or sync, MCP servers, skills, instructions) or checking drift.
user-invocable: true
argument-hint: "[setup|repair|init|import-mcp|status|sync]"
compatibility: "Required: vibe. Optional: none."
---

# config

<SUBAGENT-STOP>
If you were dispatched as a subagent for a specific task, skip this skill. Your dispatch prompt
holds your orders.
</SUBAGENT-STOP>

## Overview

For repository setup or repair, use the setup states below. For shared host configuration, use the store.

Start with `vibe config status`, preview with `vibe config sync --dry-run`, then run `vibe config sync` to refresh user projections after editing the store. Refresh a repository projection with `vibe install --local` in that repository.

**Core principle:** one store, many hosts. `~/.config/vibe` is the source; every host's own
configuration is a projection of it. You edit the store, then run `vibe config sync`. You do not
edit `.claude/settings.json`, `.codex/config.toml` or Hermes's `config.yaml` to change what vibe
manages, because those files are output.

**Not for:** the spec (`spec`), the cursor (`flow`) or reviewing a change (`review`). This
skill owns the store and everything that installs from it.

## The store

One directory, four things:

| Path | Holds | Projects into |
|---|---|---|
| `AGENTS.md` | the root instructions every session should read | a marker-delimited block in each host's rules file (`CLAUDE.md`, `AGENTS.md`, `config.yaml`) |
| `mcp.json` | MCP server definitions, in file order | each host's own MCP list, through its CLI or its config block |
| `skills/` | the skills, one directory per skill holding `SKILL.md` | each host's skills directory |
| `store.json` | the record: enabled hosts, plugin list, extra skill sources | nothing — install, sync and doctor read it |

`vibe install` registers vibe's own MCP server. It is not an entry in your `mcp.json`.

`vibe config init` seeds the directory; `vibe config import-mcp <file>` adds servers from a
`{"mcpServers": {…}}` document, the shape Claude's `.mcp.json` already uses. Both are how a host's
existing configuration becomes store content the first time. After that, the store is the only
input that matters.

`store.json` is written by `vibe install`, and it is the one file in the store an agent should not
edit by hand: the CLI has no verb for every key, but a hand-edited key is a change no command
recorded, so `vibe uninstall` will not reverse it.

## Projection, not editing

`vibe install` writes each host's native form: an embedded plugin for Claude, Codex and Droid, a
`config.yaml` block for Hermes, a small `vibe.ts` hook shim for OpenCode and OMP. It also writes
the root instructions as a managed block, the MCP servers into the host's own list, and the skills
into the host's skills directory (a link where the host follows one, a copy where it does not).
Every file, link and plugin action it creates is recorded; that record is how `vibe uninstall`
removes exactly those and leaves the rest alone.

`vibe config sync` re-projects the store into the enabled hosts. Run it after every edit to the
store — `AGENTS.md`, `mcp.json` or `skills/`. `--harness claude,codex` limits a run;
a limited run does not stamp the store hash, so the session hook still refreshes the others.
`--dry-run` prints the plan and writes nothing.

`vibe config status` prints one row per host: block, hook, drift, skips, conflicts, mcp. It exits 0
even when something drifted — drift is information, not a failure — and exits 1 only when the store
itself does not parse. Read the four columns as ownership, not as errors:

- **drift** — the host file is no longer what the last sync wrote. If the store is right, `vibe
  config sync` is the fix. If the store is wrong, fix the store first; a sync from a wrong store
  writes the wrong thing correctly.
- **skips** — the host cannot take this item (a transport it does not support, a hook it has no
  event for, a skills path the user already owns). Report the reason; do not force it.
- **conflicts** — the host already defines something under the same name (its own MCP server, its
  own skill directory). The host's copy wins and vibe keeps it. Rename in the store or remove the
  host's copy deliberately; never delete it to make a row green.
- **mcp** — `ok`, `absent` or `out-of-date` for Claude's MCP list; `out-of-date` needs a sync.

One case is not a conflict: text edited *inside* the vibe markers is replaced on the next write,
with a note naming the file. That is why the block is the only part of a host's rules file vibe
touches — everything outside it is the user's and is preserved.

## Secrets

`vibe config import-mcp` turns secret-looking values into `${PLACEHOLDER}` references instead of
copying them: a field whose name contains `key`, `token`, `secret`, `password` or `auth`, and a
secret-looking URL query value, become `${VIBE_<SERVER>_<FIELD>}` (or `${K}` for a secret env var
named `K`). The literal is never written to the store. Every host resolves the reference from its
environment at run time, so the variable must be exported where the agent runs — `vibe config
status` and the import report name the variables to set, never their values. `--keep-literals` is
the escape hatch, and the one case where a secret reaches the store: say so when you use it.

## Scope

Global is the default: `~/.config/vibe` projected into each host's user-level configuration.

`vibe install --local [DIR]` adds a repository-scoped projection for `DIR` (the git root of the
current directory when omitted): the host's normal *project* config, the managed `AGENTS.md` block
and seeded flow cursor in the repository, skills under `.agents/skills/`, and the actions recorded
in `.vibe/run/install-state.json`. The store stays global; the local projection is what changes per
repository. A global `vibe config sync` does not refresh a local projection — re-run `vibe install
--local` in that repository after a store edit.

## Repository setup and repair

Read `vibe flow status` and `vibe flow orders`. Resume an active setup where it stopped. Leave another workflow's cursor alone. From idle run `vibe flow state set setup.detect`.

1. **Detect.** Audit the existing instructions, flow data, adapters and plugin prerequisites. Report what is present, missing or in conflict. Keep this audit read-only. For an audit alone, finish with `vibe flow state set idle`.
2. **Apply.** For requested changes run `vibe flow state set setup.apply`. Preview the local projection, then use `vibe install --local` for the requested hosts. Preserve unrelated content and existing spec settings. Show conflicting diffs and ask before overwriting. Create optional links only on request. Have the `spec` delegate initialize a missing spec root only when explicitly requested. Otherwise retain the existing root or the installer's spec-less mode.
3. **Check.** Regenerate the active rules with `vibe flow render active-rules --write`. Inspect the diff against the audit and verify the requested adapters and managed block. Report unresolved items and stay in setup.apply for repair. On success or explicit abandonment run `vibe flow state set idle`.

A Claude Code on the web session starts in a fresh container, so the environment's setup script installs vibe at user scope (`vibe install --claude-cloud`) and writes nothing into the repo. Commit the `AGENTS.md` vibe block from a local checkout first (`vibe install --claude --local`), and the `CLAUDE.md` import it writes; write no hooks or settings into the repo. Point at the README's "Claude Code on the web" recipe for the script. Other cloud agents are not supported yet.

## The rule

When a user says "add an MCP server", "make this rule apply in Codex too", or "why is Claude not
picking up my skill", the change goes in the store and through a sync. Hand-editing the host file
loses twice: the next sync overwrites the managed block or link, and until then `vibe config
status` reports drift that the user did not cause — the report then blames vibe for a change made
behind its back.

Red flags:

| Thought | Reality |
|---|---|
| "One line in `settings.json` is faster" | It is drift the next sync erases. Edit the store. |
| "The host's MCP file already has it, so it is configured" | `status` says `conflicts`; that copy is the host's and sync will keep it. |
| "`status` shows drift, so something is broken" | Drift means the store and the host disagree. Sync, or fix the store, then sync. |
| "`--keep-literals` is simpler" | It puts the secret in a file that gets backed up and shared. Use a placeholder. |
| "`--local` and the global store are the same thing" | `--local` adds a per-repository projection; the store is still `~/.config/vibe`. |

## Last step

After the change, run `vibe reflect --current`. It checks this session. Give its open questions to one small subagent, then store its answers with `vibe reflect answer <report> --file <answers.json>`. Answer them yourself only with `--self`.

## Orders (D12)

<!-- vibe:orders:setup.detect -->
skill=config · read-only audit of instructions, adapters, flow data and plugins · report gaps · repair → vibe flow state set setup.apply · audit → vibe flow state set idle
<!-- /vibe:orders -->

<!-- vibe:orders:setup.apply -->
skill=config · merge requested setup safely · preserve spec or initialize on request · refresh rules · verify no clobber · done → vibe flow state set idle
<!-- /vibe:orders -->
