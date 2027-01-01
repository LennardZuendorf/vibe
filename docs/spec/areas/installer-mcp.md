---
type: area
code:
  - "crates/vibe/src/payload.rs"
  - "crates/vibe/src/adapters/hermes.rs"
updated: 2027-01-01
---

# The MCP server per host

Part of [Installer](installer.md). The server itself: [Projects and MCP](../tech/spec/spec-projects-mcp.md).

## Registration

The server is called `vibe` and serves `spec_plan`, `spec_for`, `spec_tick`, `memory_for` and `memory_learn`. No plugin host gets a user config file edited for it.

- OpenCode: the shim adds it when neither your config nor the store has a `vibe`, also when the store file is missing or broken.
- Hermes: added only with vibe's hooks, and when the store has no server `vibe`. When `mcp_servers` cannot take it (for example `mcp_servers: {}`) and the store has no other server for Hermes, install skips it with a note and still writes hooks and skills. With another Hermes server in the store, the Hermes install is refused as a whole.
- A store entry `vibe`, even one limited to other harnesses, stands in for it on OpenCode and Hermes.
- A server of your own called `vibe` wins on Codex, Droid, OpenCode and Hermes. Claude Code shows both, unless the command is identical. OMP was not tested with a different command.
- OMP offers the server as one tool with subcommands.

## Switching it off

There is no install flag; each host has its own switch.

| Host | Switch | Checked |
|---|---|---|
| Claude Code | toggle `plugin:vibe:vibe` off in `/mcp`; kept per project as `disabledMcpServers: ["plugin:vibe:vibe"]` | run on 2.1.358 |
| Codex | `[plugins."vibe@vibe".mcp_servers.vibe]` with `enabled = false` | run on 0.180.0 |
| Droid | `{"mcpServers":{"vibe":{"disabled":true}}}` in your `mcp.json` | run on 1.42.0 |
| OpenCode | `"mcp":{"vibe":{"enabled":false}}` | run on 1.19.6 |
| OMP | `"disabledServers":["vibe:vibe"]` in `~/.omp/agent/mcp.json` | run on 19.8.14 |
| Hermes | a store entry `vibe` with `enabled: false`, then `vibe config sync` | unit test, not run on Hermes |

The runs were on 2026-12-25 on the real CLIs in isolated homes.

- Codex loses its switch when the plugin is removed and added again, so at each vibe upgrade.
- Never write a bare `[mcp_servers.vibe]` with only `enabled = false`: Codex then does not start.

Store entry, in `~/.config/vibe/mcp.json`: `"vibe": {"command": "vibe", "args": ["spec", "mcp", "--stdio"], "enabled": false}`. `vibe config sync` also projects it elsewhere:

- On Codex and Droid it becomes your own server `vibe`, disabled, which wins over the plugin's: `vibe` is off there too.
- On OMP it is a separate disabled entry `vibe`; the plugin's `vibe:vibe` stays on. Claude Code gets no entry, so its server stays on.

## Limits

A rebuild with the same version number does not refresh an installed Claude Code, Codex or Droid plugin. A release does.
