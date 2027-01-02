---
type: concept
updated: 2027-01-02
---

# Carriers and hosts

Vibe is one product with one binary. It reaches an agent host through three carriers, from most to least portable:

1. **Files.** Global and repository instructions, skills, MCP definitions and the spec itself. Every host reads these, so every capability has a file form. This is the main path: the house rules arrive as a file ([D58](../decisions/d58-present-everywhere.md)).
2. **Verbs.** The CLI, which the session calls from the shell, and a thin MCP façade over the same functions. One verb surface serves every host.
3. **Hooks.** Convenience where a host provides them: repository facts at session start, guards on some writes. Nothing correctness-critical depends on a hook. A hook will add the block for the folder's case; the core is complete without it, except on OpenCode and Hermes, which get it through their shim or hook ([D69](../decisions/d69-instruct-injects-root-rules.md), not built).

A host adapter declares which carriers it supports. Doctor reports the result and never calls a capability active before the host confirms it.

Supported hosts: Claude Code, Codex, OpenCode, Factory Droid, Hermes and OMP ([D52](../decisions/d52-one-product-four-concerns.md)). A new host is a new adapter against the same contract; no concern changes.

Install success is not enforcement. A host is enforcing only when its hooks are loaded and trusted by that host.
