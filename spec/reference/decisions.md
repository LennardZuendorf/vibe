# Writing `decisions/`

One note per choice that governs later work, linked from a hub.

**Holds:** the decision, why, and the rejected option. `applies:` lists the files it governs, when
it governs some.

**Stays out:** how the code works now ([tech.md](tech.md)); a choice nobody would reopen; who said
what and when. A replaced decision is rewritten or removed: Git keeps the history.

## Template

```markdown
---
type: decision
updated: {YYYY-MM-DD}
---

# {Choice}

**Decision:** {what is chosen}.
**Why:** {the reason that would have to change}.
**Instead of:** {the rejected option}.
```

## Good

```markdown
# Use SQLite

**Decision:** store each workspace in one SQLite file.
**Why:** one user writes, and a backup is a file copy.
**Instead of:** a client-server database.
```

## Bad

```markdown
# Database

We discussed several databases last sprint and will probably use SQLite for now.
```

Bad because it is meeting history with a hedge: no rejected option and no reason to hold it to.
