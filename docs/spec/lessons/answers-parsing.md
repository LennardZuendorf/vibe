---
type: lessons
description: What a command parses, matches and reports.
applies: [crates/vibe-spec/src, crates/vibe-flow/src, crates/vibe/src/cmd, crates/vibe/src/ui, crates/vibe-core/src/glob.rs, crates/vibe-core/src/json.rs]
updated: 2027-01-01
---

### Markdown scanners must skip fenced code
**Pattern:** A plan query counted checkboxes inside examples, so a finished task stayed `in-progress`.
**Rule:** Track backtick and tilde fences in every line scanner, and test it on this repository's real plans.
**Tags:** spec, planning, rust
**Date:** 2026-10-15

### An empty answer must say why
**Pattern:** `plan` returned zero rows with exit 0 for a plan written as the docs teach.
**Rule:** Accept every format the reference teaches. When the answer is empty, name the file and the accepted formats on stderr.
**Tags:** cli, spec, planning
**Date:** 2026-11-23

### One owning check per problem
**Pattern:** Three checks reported the same file, and a loose name match let a write pass that the status never showed.
**Rule:** When a new check covers a file, exclude it from the old one, and test that one bad input gives one finding. Gate a write on the same resolved set that the answer reports.
**Tags:** spec, guards, review
**Date:** 2026-11-30

### Keep JSON types apart
**Pattern:** `jq -r` and string conversion turned `false`, `null` and `5` into feature names.
**Rule:** Check the type before you convert. Test null, false, true, zero and their string forms.
**Tags:** flow, bash, rust
**Date:** 2026-11-04

### Bound every backtracking matcher
**Pattern:** `*a*a*a*a*b` took 4.9 s in a matcher that runs in a hook.
**Rule:** Remember failed positions, and pin a hostile pattern under a time bound.
**Tags:** rust, hooks, performance
**Date:** 2026-10-14

### Unknown is not unchanged
**Pattern:** The status screen read "Git did not answer", "too many files to check" and "the folder went silent" as "nothing changed", and asked for approval of work that was still moving. Reviews found it four times, in four places.
**Rule:** Give a value that can be missing its own state, and carry it to the last line that prints it. Never fall back to zero, clean, still or the last good answer without saying so. Test each source with a failure, a timeout and a limit.
**Tags:** cli, review, tests, feature.verify
**Date:** 2026-12-25
