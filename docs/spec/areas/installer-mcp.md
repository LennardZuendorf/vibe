---
type: area
code:
  - "crates/vibe/src/payload.rs"
  - "crates/vibe/src/adapters/hermes.rs"
updated: 2026-12-25
---

# The MCP server per host

Part of [Installer](installer.md). The server itself: [Projects and MCP](../tech/spec/spec-projects-mcp.md).

## Registration

The server is called `vibe` and serves `spec_plan` and `spec_tick`. No plugin host gets a user config file edited for it.

- OpenCode: the shim adds it when neither your config nor the store has a `vibe`, also when the store file is missing or broken.
- Hermes: added only with vibe's hooks, and when the store has no server `vibe`. When `mcp_servers` cannot take it (for example `mcp_servers: {}`), install skips it with a note and still writes hooks and skills.
- A store entry `vibe`, even one limited to other harnesses, stands in for it on OpenCode and Hermes.
- A server of your own called `vibe` wins on Codex, Droid, OpenCode and Hermes. Claude Code shows both, unless the command is identical. OMP was not tested with a different command.
- OMP offers the server as one tool with subcommands.

## Switching it off

There is no install flag; each host has its own switch.

| Host | Switch |
|---|---|
| Claude Code | toggle `plugin:vibe:vibe` off in `/mcp` (kept per project) |
| Codex | `enabled = false` under `[plugins."vibe@vibe".mcp_servers.vibe]` in `config.toml`; lost at a vibe upgrade |
| Droid | toggle it off in `/mcp` |
| OpenCode | your own `mcp.vibe` with its command and `"enabled": false`, or the store entry below |
| Hermes | the store entry below, then `vibe config sync` |
| OMP | `"disabledServers": ["vibe:vibe"]` in `~/.omp/agent/mcp.json` |

Store entry, in `~/.config/vibe/mcp.json`: `"vibe": {"command": "vibe", "args": ["spec", "mcp", "--stdio"], "enabled": false}`. It is projected like any store server.

On Codex never write a bare `[mcp_servers.vibe]` with only `enabled = false`: Codex then does not start.

The Claude Code, Codex and Droid switches follow their documentation and the OMP one its configuration format; none was run here.

## Limits

A rebuild with the same version number does not refresh an installed Claude Code, Codex or Droid plugin. A release does.
