---
type: decision
updated: 2026-12-22
---

- **D47 — Router + tooth.** The spec skill carries a trigger-only, assertive description; a spec-owned `SessionStart` hook injects a short `using-spec` router; a spec-owned `PreToolUse` hook blocks edits under the spec root and `docs/superpowers/**` unless the matching skill was loaded in the session; it fails open on unreadable input and honours an owner-set `"tooth": "warn"`. **Amended by [D60](d60-workflows-not-tools.md):** loading a skill is not a precondition for an edit. The tooth is planned to warn by default; today it blocks. The router stays until evals pass without it.
