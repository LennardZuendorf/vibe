---
type: decision
updated: 2026-12-29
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

**Instead of:** a set of skills the agent must pick from, load and combine.

Amends [D12](d12-orders-in-the-skill.md): orders per state apply only while a cursor is
active. Amends [D45](d45-superpowers-first-feature-layer.md): Superpowers is the first
filler of the slots, not a requirement. Amends [D47](d47-router-tooth.md): loading a
skill is no longer a precondition for an edit.

**Status:** planned for M2.

**Amended by [D66](d66-flow-is-the-engine.md):** the kind of work leads to one of four workflows, `task`, `quick`, `strategy` or `config`; a review or a question is answered directly.
