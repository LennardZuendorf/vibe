---
type: decision
updated: 2027-01-02
---

- **D22 — Provider payload contract.** flow writes `.vibe/run/inject/<provider>.json` (level/edge/session/events); instruct also reads manifest-declared command providers.
  - **Amended by [D69](d69-instruct-injects-root-rules.md):** when `instruct` ships, workflow registration replaces provider registration. Today's flow provider stays until then.
