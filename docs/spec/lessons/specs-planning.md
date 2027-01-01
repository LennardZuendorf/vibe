---
type: lessons
description: Specs, plans and wrap-up.
applies: [docs/spec, docs/superpowers, spec]
updated: 2027-01-01
---

### Finish compound before you call a branch ready
**Pattern:** Features merged with their plans still in the tree and no lesson, while validation passed.
**Rule:** Promote the missing facts, remove the feature's design and plan, and run `vibe-spec validate --strict` and `vibe-spec check-drift --pre-merge` on the final tree.
**Tags:** spec, release, feature.compound
**Date:** 2026-11-03

### Validate and query after every spec or plan edit
**Pattern:** Edits left a stale `updated:`, notes over 60 lines, an absolute `Spec:` path, and a plan the query read as empty.
**Rule:** Bump `updated:`, run `vibe-spec validate --strict`, then `vibe-spec plan --feature <name>`, and check the task count. Write `Spec:` paths relative to the repository. Cite another feature's unit as `<feature> unit-n`.
**Tags:** spec, planning, docs, strategy.spec, feature.plan
**Date:** 2026-11-29

### Check exact plan text against the tests that bind it
**Pattern:** Plans dictated text that broke a size budget and fixtures that failed at an earlier stage.
**Rule:** Before a plan is approved, try its exact text and each intermediate stage against the existing tests and shellcheck.
**Tags:** planning, feature.plan
**Date:** 2026-10-14

### Review a direction as a whole, from two sides
**Pattern:** Each plan had passed its own review. Two fresh reviewers then read spec, designs and plans together and found a missing end, a wrong base and a build order that would show last whether agents follow the skill.
**Rule:** Before you ask for approval of a direction or a large plan, give the whole package to two agents that wrote none of it. One checks it against the user's literal words, one asks what can go or come later and how early you learn that it works.
**Tags:** strategy.spec, feature.plan, planning, review
**Date:** 2026-12-29

### Do not make the ship review wait for a later step
**Pattern:** A review with no findings ended `human_needed` twice. It could not run the check command, and the plan left spec edits to the wrap-up, which only starts after the review.
**Rule:** Before the review, write each check result into the plan with its commit. Name the steps that come after the gate when you ask for approval, so that one answer also covers `human_needed` for them.
**Tags:** review, planning, feature.verify, feature.plan
**Date:** 2026-12-30
