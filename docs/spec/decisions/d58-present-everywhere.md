---
type: decision
updated: 2027-01-02
---

# D58 — Installed once, present everywhere

**Decision:** vibe owns one short page of house rules in the global instructions of
every supported agent. Hooks add facts about the repository at session start, and one
line while work is active. Nothing else is injected.

- *One source.* The page is a managed region in your store's `AGENTS.md`. Each agent
  gets it through the projection of [D48](d48-global-store-and-projection.md). Text
  you wrote outside the region is never changed.
- *Budget.* The house rules take 300 words or fewer. Session start adds a few lines of
  repository facts and a resume line. The prompt hook stays silent unless work is active.
- *Timing.* A hook makes no network call and starts no process.
- *Proof.* An install counts as present when the agent's real first request contains
  the page. A file on disk is not proof.

**Why:** a global install of 0.9.0 gave an agent no working instruction. The file was
delivered, but it held a placeholder, and the hooks are silent in a repository without
vibe.

**Instead of:** an instruction runtime with tiers, sources and its own sync, and rules
repeated in every repository.

Replaces D23, D25, D31, D32 and D43. Amends [D12](d12-orders-in-the-skill.md): the house
rules do the routing. Amends D48: session start may carry instruction text.

**Status:** the page ships ([house rules](../tech/cli/cli-store.md)). The repository facts
and the resume line at session start are planned for M3; in M2 the work order gives the facts.

**Amended 2026-12-31:** hooks may also add the lessons that match the work, at session start and
at later events, within a budget. The timing rule above still holds. Not built
([design](../../superpowers/specs/2026-12-28-compound-knowledge-design.md)).

**Amended by [D69](d69-instruct-injects-root-rules.md):** the page becomes a core in the global files plus one case block
from a hook, within the same 300 words. Not built.
