---
type: decision
updated: 2026-12-22
---

- **D26 — Hook shim and discovery.** The hook command is the absolute `vibe` path written at install: `vibe hook <event> --host <id>`. Nothing is discovered at run time and nothing is downloaded. Hooks fail open, except a proven guard block. (Amended: this replaced a `bin/hook.sh` shim with five discovery tiers and a bash fallback.)
