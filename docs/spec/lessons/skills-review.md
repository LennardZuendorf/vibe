---
type: lessons
description: Skill, agent and docs text, and the review step.
applies: ["*/SKILL.md", "*/checks.md", "*/agents/**", flow/content, docs/*.md, README.md, crates/vibe-flow/src/review]
updated: 2027-01-01
---

### Test documentation against the code it describes
**Pattern:** Two prose copies agreed with each other and both were wrong about the policy; a hand-typed word list missed half the state names.
**Rule:** When prose restates an enforced rule, compare it with the enforcer, rule by rule. When a guard bans a set of names, read the set from the file that defines it and assert a floor on its size.
**Tags:** docs, guards, flow
**Date:** 2026-10-14

### A skill description must name the small work it covers
**Pattern:** A skill passed every design prompt and missed "just fix it" until its description named small fixes.
**Rule:** Put the smallest trigger in the description, in the user's words. The agent chooses from that text alone; the body cannot repair a miss.
**Tags:** skills, docs
**Date:** 2026-10-14

### A reviewer CLI runs the change it reads
**Pattern:** With the documented disable flags set, a reviewer CLI still loaded files and config from the hostile copy, and one ran the change's code and read the stored login.
**Rule:** Treat every file, name and config in the copy as executable input. A documented disable flag does not prove isolation: probe each host with hostile fixtures against a mock model, and keep the probe as a test.
**Tags:** review, hosts, guards
**Date:** 2026-12-24

### Test a published step by failing each command in it
**Pattern:** Posting instructions passed three reviews, yet a missing `sha256sum` compared empty with empty and sent text nobody had seen.
**Rule:** Treat a shell block in a skill as code. Run it against stubs that fail one command at a time. Assign a value before you compare it, so that a failure stops the block.
**Tags:** skills, review, safety, bash
**Date:** 2026-12-25

### A workflow skill names every cursor move it needs
**Pattern:** `quick` left its cursor moves to the orders in `flow`. It never said to set `quick.verify`, and its reviews passed the gap.
**Rule:** When you write or change a workflow skill, walk it state by state as an agent that loaded only that skill. Every move has its command in the text.
**Tags:** skills, flow, feature.verify
**Date:** 2026-12-31

### An error message is untrusted text too: fence any tool
**Rule:** An error message is untrusted text too: fence any tool output before it goes into a prompt, on the failure path too. A subprocess error can carry a file name that the change chose.
**Tags:** skills-review
**Date:** 2027-01-01
