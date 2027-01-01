---
name: memory
description: >-
  Use when asked to remember something, to record or look up a lesson, or to clean up the lessons.
user-invocable: true
argument-hint: "[<rule>|for <path>|tidy]"
compatibility: "Required: vibe. Optional: none."
---

# memory: the lessons

A lesson is a rule learned from a mistake, so that it does not repeat. This skill owns the lessons:
their format, lookup, capture, compound and cleanup. Other memory is not in scope.

## Where they live

`lessons.md` holds the lessons that apply everywhere. `lessons/<topic>.md` holds the rest: at most 8
topic files and no folder inside `lessons/`.

| The repository | The lessons are in |
|---|---|
| has a spec root in the checkout | that root, reviewed and committed like code |
| is a global-first spec project | its spec root in the vibe store |
| does not use vibe spec | `<store>/memory/<repo-key>/`; nothing is written into the repository |

`<store>` is `$VIBE_STORE`, else `~/.config/vibe`. It is local: it is not committed or synced.

## Format

```markdown
### <Short description of the mistake>
**Pattern:** <What went wrong and why>
**Rule:** <The concrete rule that prevents it from happening again>
**Tags:** <tag>, <tag>
**Date:** YYYY-MM-DD
```

The heading gives the lesson its id: lower case, with `-` between the words. `Rule` is required and
has at most 300 characters. Be specific: "be more careful" is not a lesson.

| Field | Meaning |
|---|---|
| `**Applies:**` | paths the rule governs, comma-separated; it replaces the topic's `applies` |
| `**When:**` | flow states in which it counts |
| `**Agents:**` | agents it is written for |
| `**Level:**` | `hint` (default) or `must`; a `must` comes first and is never cut |
| `**Source:**` | where it came from |
| `**Pinned-by:**` | the test or gate that enforces it; only when one does |
| `**Tags:**` | words that `vibe spec lessons-for <tag>` matches whole; `vibe flow compound` needs the line |

`vibe spec validate` warns (SF16) on an entry without a `Rule` line; a missing `Tags` line is fine.

A topic file starts with frontmatter. Its `applies` holds for every entry without its own:

```markdown
---
type: lessons
description: Git reads and writes.
applies: [crates/vibe-flow/src/candidate.rs, scripts/*.sh]
updated: 2026-12-31
---
```

## What makes a lesson

A rule that a later session can apply, such as:

```markdown
### Refund tests passed against a stale fixture
**Pattern:** the fixture had no second refund, so the limit was never exercised.
**Rule:** a money limit has a test that crosses it in two steps.
**Tags:** billing, testing
**Date:** 2026-10-24
```

Not a lesson: `**Rule:** test things properly.` Nothing in it can be applied, and with no `applies`
or tags no session finds it for the right work. Also keep out history beyond the pattern and rules
that a decision already holds.

## Look up

Run `vibe memory for <path>...` before you change those paths. They need not exist yet.
`--task <feature> <n>` takes the files a plan task lists. `--state`, `--agent` and `--topic` narrow
the answer. It gives at most five lessons; do not read the whole file instead.

## Capture

`vibe memory learn "<rule>" --applies <paths>` saves a lesson at once, also inside a flow. The first
line becomes the title. `--topic <topic>` saves to `lessons/<topic>.md`; a new topic takes
`--description <text>`. Without `--applies`, a lesson in a topic with no `applies` is saved with a
warning: no path finds it, so add the paths. When the user says "remember this", save it and say which file has it. In a
checkout, commit the file with the change.

## Compound

At wrap-up, keep a lesson only when a durable rule surfaced. In a flow, `vibe flow compound --lesson <file>`
adds it: a `### ` block with `**Rule:**` and `**Tags:**` lines. Without a flow, use `learn`. Edit a
lessons file by hand only in a state that `vibe flow policy decide <path>` allows.

Then run `vibe memory tidy`. When it has findings, print one line that says so. Never clean unasked.

## Clean up

1. Run `vibe memory tidy`. It reads only: duplicates, `applies` entries that match no file, topic
   lessons that no path finds, rules that are too long and near-empty topic files.
2. Propose one list of moves, merges and retirements, with the reason for each. Retire a lesson about
   code that no longer exists.
3. Get one approval of the whole list from the user. No lesson goes without the user seeing it.
4. Apply one command at a time, and commit each in a checkout:

| Command | Does |
|---|---|
| `vibe memory move <id> <topic>` | moves a lesson with the paths its topic gave it; `lessons` is `lessons.md` |
| `vibe memory merge <id> <into>` | removes `<id>`; `<into>` gains its tags and paths; refused when only `<id>` applies everywhere |
| `vibe memory retire <id>` | removes a lesson |

A lesson that applied everywhere takes the paths of the topic it moves to; `move` warns when there are none.
In a checkout these refuse a dirty tree, so Git can undo them. In the vibe store they keep each
changed file as `<file>.bak`. A rule that is too long is shortened by hand; the user reviews the text.
