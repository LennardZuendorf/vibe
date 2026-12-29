---
type: concept
updated: 2026-12-29
---

# Requirements

vibe 1.0 must meet these ten. Most are not met yet; the [milestones](product-milestones.md) say when.

1. **One install, one upgrade.** They cover the binary, every supported agent and the house rules. They touch only what vibe owns, and your own configuration survives.
2. **House rules everywhere.** They reach every supported agent in every repository, in 300 words or fewer.
3. **One work order per request.** It holds the goal, the repository's rules, the check command, when it is done and when to stop.
4. **A guest writes nothing.** In a repository that has not adopted vibe, vibe writes nothing of its own, and nothing of vibe is ever committed. The only files it leaves in the folder are the local, uncommitted design and plan of a task.
5. **Work resumes from files.** An unfinished task continues in a fresh session from files alone.
6. **One owner per durable fact.** The spec root in adopted repositories, your private store elsewhere.
7. **vibe runs the checks.** Results are recorded against the exact change. A changed file makes them stale.
8. **Review is independent, and every code change gets one.** Something that did not write the change reviews it, in a fresh read-only process. Size does not matter. Docs-only changes need none.
9. **Autopilot stays on the leash.** It never goes past what the repository allows ([D62](../decisions/d62-autopilot-on-a-leash.md)).
10. **Behaviour changes are measured.** A change to rules, skills, hooks or work orders is compared with an [eval baseline](../tech/evals.md) before release.
