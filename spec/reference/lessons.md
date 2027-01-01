# Writing `lessons.md`

`lessons.md` is the self-improvement log. It records implementation mistakes so they do not repeat. Add at wrap-up; prune in place. Sessions read matching entries with `vibe-spec lessons-for <tag>`, not the file, so tag each entry with the area it protects.

**Never edit during implementation.** Capture mid-flight thoughts elsewhere. Promote them to lessons at wrap-up, as pattern + rule.

**Stays out:** history of what happened beyond the pattern, rules a decision already holds, and
"be more careful".

## Template

```markdown
### <Short description of the mistake>
**Pattern:** <What went wrong and why>
**Rule:** <The concrete rule that prevents it from happening again>
**Tags:** <tag>, <tag>
**Date:** YYYY-MM-DD
```

`**Tags:**` is a comma-separated list; `vibe-spec lessons-for <tag>` matches whole tags and `vibe-spec validate` warns (SF16) on an entry without the line. Add `**Pinned-by:** <the check that enforces the rule>` as a fifth line only when a test or gate enforces it; pinned entries sort first in the active-rules digest.

**Be specific.** "Be more careful" is not a lesson.

**Prune when stale.** Delete a lesson that references code that no longer exists.

## Good

```markdown
### Refund tests passed against a stale fixture
**Pattern:** the fixture had no second refund, so the limit was never exercised.
**Rule:** a money limit has a test that crosses it in two steps.
**Tags:** billing, testing
**Date:** 2026-10-24
```

## Bad

```markdown
### Be careful
**Rule:** test things properly.
```

Bad because nothing in it can be applied, and with no tags no session finds it.
