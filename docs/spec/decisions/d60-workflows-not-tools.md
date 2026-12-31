---
type: decision
updated: 2026-12-31
---

# D60 — Workflows, not tools

**Decision:** there are five kinds of work: fix, build, investigate, review and
continue. Each is served as one filled-in work order.

- *Content.* A work order holds the goal, the repository's rules, where to start, the
  check command, when it is done and when to stop.
- *Who classifies.* The calling agent names the kind, because it has read the request.
  vibe prints the kind it used, so a wrong guess costs one line.
- *Honest hints.* Files that vibe found by name are marked as likely, not as facts.
- *Slots.* Plugins such as Superpowers fill slots for design, plan, test, debug and
  review. Every slot has a built-in fallback, so no plugin is required.

**Why:** an agent should not have to choose between vibe's skills and commands. In
probes with a stub command, a short routing rule made the agent ask for the work order
in 12 of 12 work requests, and in 0 of 4 plain questions.

**Amended by [D67](d67-debug-is-diagnosis.md):** `debug` is a skill of its own, for diagnosis only. The fix belongs to `quick`.

**Instead of:** a set of skills the agent must pick from, load and combine.

Amends [D12](d12-orders-in-the-skill.md): orders per state apply only while a cursor is
active. Amends [D45](d45-superpowers-first-feature-layer.md): Superpowers is the first
filler of the slots, not a requirement. Amends [D47](d47-router-tooth.md): loading a
skill is no longer a precondition for an edit.

**Status:** planned for M2.

**Amended 2026-12-31:** showing a lesson is not a skill load. It makes no skill a precondition
for an edit. Not built.
