# Writing `plan.md`

The hub that answers **where to**: the long-term direction in a few paragraphs.

**Holds:** where the product is heading, what comes before what and why, and what is deliberately
later.

**Stays out:** tasks, feature rows, dates, status and backlog (an issue tracker holds those); the
plan of one feature (`docs/superpowers/plans/`, or [feature-docs.md](feature-docs.md) in the
fallback layer).

## Template

```markdown
---
type: hub
updated: {YYYY-MM-DD}
---

# Plan

## Direction

{Where the product is heading, and what that rules out for now.}
```

## Good

```markdown
## Direction

Solo freelancers first: one person, one currency, no roles. Teams come only once a single user
can close a year without a spreadsheet, so no design assumes a second user yet.
```

## Bad

```markdown
## Direction

| Item | Status | Due |
|---|---|---|
| Refunds | IN PROGRESS | Friday |
```

Bad because it is a status board that is wrong by next week and steers no design.
