---
type: decision
updated: 2026-12-25
---

- **D19 — Rust, static, zero runtime deps.** Cargo workspace with `vibe-core` shared internals; no tool crate depends on another; deps allowlisted. Supersedes D14.

- **Amended by [D64](d64-one-status-screen.md).** The `vibe` crate may use three terminal crates for the status screen.
