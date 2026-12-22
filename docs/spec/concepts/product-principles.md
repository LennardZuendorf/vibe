---
type: concept
updated: 2026-12-22
---

# Product Principles

1. **The host does the work.** vibe has no model loop of its own. Autopilot drives the host's loop. A host is an adapter: it translates files, commands and hooks, and grants no authority.
2. **The request is the approval.** Stop for data loss, real ambiguity, a recorded decision, or a contract change nobody asked for ([D59](../decisions/d59-the-request-is-the-approval.md)).
3. **One work order beats many tools.** An agent never has to choose between vibe's parts.
4. **Files, then commands, then hooks.** Everything works from plain files that any agent can read. Hooks only add convenience. When something is missing, vibe says so in one line and carries on.
5. **Evidence, not claims.** vibe runs the checks. Something that did not write the change reviews it.
6. **Context is scarce.** Say little, at the right moment, once. A rule that code enforces is not repeated in prose.
7. **Leave repositories as you found them.** Their rules decide how code is written. vibe decides how work is run.
8. **For one person.** A command exists because you type it, or because a skill or a hook does. Otherwise it goes.
