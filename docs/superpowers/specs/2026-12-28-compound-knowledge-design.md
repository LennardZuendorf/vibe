# Lessons and memory

Status: approved on 2026-12-31, with the rule changes below. Rule changes written on 2026-12-31 on top of the spec-model rules; stage 1 next. Replaces the earlier compound-knowledge drafts.

## Context

- Serves: an agent gets the lessons that fit its work, and lessons stay easy to add and to clean up.
- Constrained by: D8 (lesson format lives in the spec skill), D44 (one lessons file), D52 (concerns behind narrow interfaces), D58 (hooks add only repo facts), D60 (a skill load is no precondition for an edit). See `docs/spec/questions/tension-compound-knowledge.md`.

## Today

- `lessons.md`: one file, 71 entries, matched only by free tags that mix areas and flow states.
- Agents get a five-entry digest in `AGENTS.md` and the lessons tagged with the current state. Nothing matches by path or agent.
- The `spec` skill owns the lesson format. No tool finds duplicates or dead lessons.
- `vibe reflect` checks process. `vibe flow compound` writes lessons. They are separate steps.

## Goals

1. Lessons are typed entries that match an agent's paths, flow state and type. A new topic or field needs no change to consumers.
2. One new skill, `memory`, owns lessons from capture to cleanup.
3. Lessons add few files, and `vibe spec validate` enforces the limit.
4. All workflows share one wrap-up: reflect, then compound.
5. vibe pushes matching lessons into agents and subagents.
6. A repo without vibe spec gets lessons too. They go to the vibe store, not into the repo.

Non-goals: any change to other spec documents (decisions, `tech/`, `concepts/`, `parts/`, note limits); a database or embeddings; a lessons library shared across repositories (issue #46).
Anti-goals: one file per lesson; cleanup that drops a lesson without the user seeing it.

## Approaches

- A: one `lessons.md` with match fields. No new files, but one file holds everything.
- **B (picked): typed entries with a shared matcher, in a few topic files.** Precise matching, bounded files.
- C: one file per lesson. Flexible, too many files.

## Design

### 1. The `memory` skill

- Owns: the lesson format, lookup, capture, compound, cleanup and the lesson injection rules.
- "Memory" means lessons for now. A later memory type gets its own entry type, not its own skill.
- `spec` keeps the rules and documents. It drops the lesson format and its lesson instructions and points here.
- `flow`, `quick`, `strategy`, `task` and `review` name the `vibe memory` commands for lookup and wrap-up. They load no second skill (D68). `vibe` routes "remember this" and "clean up the lessons" to `memory`.
- My call: the CLI is `vibe memory for|learn|tidy`. `vibe spec lessons-for` keeps working. It is the ninth skill, so the payload build and its eight-skill test change.

### 2. Lessons

**Where they live.**

| The repo | Lessons go to |
|---|---|
| has a spec root in the checkout | that root, reviewed and committed like today |
| is a global-first spec project | its spec root in the vibe store |
| does not use vibe spec | `<store>/memory/<repo-key>/`, and nothing is written into the repo |

`<store>` is the root `vibe config` uses (`$VIBE_STORE`, else `~/.config/vibe`). `<repo-key>` follows D61: the git remote, else the git directory. My call: outside Git, the folder path. All three places use the same format, matcher, `tidy` and injection. The store is local: it is not committed or synced, and a cloud container loses it when it ends. My call: no `--store` flag to keep lessons private in a repo that uses vibe spec.

In every place, `lessons.md` keeps the lessons that apply everywhere. `lessons/<topic>.md` holds the rest.

```markdown
---
type: lessons
description: Git reads and writes.
applies: [crates/vibe-flow/src/candidate.rs, scripts/*.sh]
updated: 2026-12-31
---
### Porting a script destroys the oracle
**Rule:** Freeze the old behaviour as fixtures before replacing it.
**Applies:** scripts/**
**When:** feature.impl, quick.fix
**Level:** must
```

- `Rule` is required and is the only injected part (my call: at most 300 characters).
- `Applies` overrides the file default.
- Optional: `When`, `Agents`, `Level` (`hint` default, `must`), `Source`, `Pinned-by`.
- `Pattern`, `Tags` and `Date` stay. Tag-only entries stay valid. Unknown fields warn and are ignored.
- The entry id is the heading slug. No cap on the number of lessons.
- Every reader and guard covers the topic files: `lessons-for`, the state orders, the `AGENTS.md` digest, `validate` and the write policy.
- `Tags` becomes optional.

`vibe spec validate` fails on more than 8 topic files or a folder inside `lessons/`, and warns on a missing `Rule`. No repo has `lessons/` today, so no existing tree starts to fail.

### 3. Cleanup

- In the vibe store there is no dirty-tree guard. `move|merge|retire` keep the previous file next to it.
- `vibe memory tidy` reports, read-only: duplicates, globs that match nothing, lessons with no match field, rules that are too long, near-empty topic files.
- The agent proposes merges, moves and retirements from the report. The user approves the list once.
- The agent applies the approved list with `vibe memory move|merge|retire <id>`. These refuse on a dirty tree, so Git can undo them.
- One existing rule is over 300 characters; the migration shortens it and the user reviews that.
- The wrap-up prints one line when the report is not empty. It never cleans by itself.

### 4. Paths: one base for lessons and spec

The same rules serve spec notes and lessons. The spec-model plan (`docs/superpowers/specs/2026-12-31-spec-model-design.md`, branch `claude/spec-refactor`) takes the same rules. Both were approved on 2026-12-31. Order: its rule change and `spec-engine` session first, then stage 1 here.

- Lesson files are exempt from its note limit of 200 lines.
- Its removal of `spec/strategy.md` moves format guidance to the `spec` guides. The `## Lessons` part goes to `memory`.

| Key | Meaning | Used on |
|---|---|---|
| `code:` | this note describes that code (ownership) | area and context notes; capabilities inherit it |
| `applies:` / `**Applies:**` | this rule governs those paths (relevance) | tech notes, lesson files and entries |

- One entry syntax for both keys. An entry with no `*` or `?` is literal: that file, or all below that folder. Any other entry is a glob over the whole path (`vibe_core::glob`): `*` and `?` stay in one segment, `**` crosses, `[...]` is a character class (`[!...]` negates). No braces, no `!` exclusions. So `app/[id]/page.tsx` is literal, but `[id]` inside a glob is a class.
- Entries and queries are relative to the project root, with `/`, without `./` or `..`. Hosts pass absolute paths; the lookup strips the root. A queried path need not exist.
- A value is a YAML list or one comma-separated line.
- Order: context README, then its capabilities, then exact file, then more literal leading segments, then entries that start with `**` in their own group.
- `check-drift` notes an entry that matches nothing; `validate` does not, because `--strict` would block unbuilt code and run output. Today 9 of 134 spec entries match no tracked file, mostly run output.
- One function in `vibe-core` does the matching. `vibe spec for`, `vibe memory for` and injection call it. The first stage to ship builds it.

### 5. Lesson lookup

`vibe memory for [<path>...] [--state] [--agent] [--topic] [--task <feature> <n>] [--json]`. Paths match as in section 4. Order: `must` before `hint`, closest path entry, newest, id. At most 5 lessons, 1,500 characters; a `must` is never cut.

**Recording.** `vibe memory learn "<text>"` and the MCP tool `memory_learn` record a lesson. Outside a flow they save it at once, to the place in section 2. Inside a flow they add a candidate for the wrap-up. The MCP tool `memory_for` is the lookup.

### 6. Injection

This extends the channels and blocks that `vibe.json` already configures; there is no second system. A lessons block adds a match (`paths` with the section 4 syntax, `states`, `agents`) and `mode` (`show`, or `stop-once` for `must`). Channels add the events `subagent`, `read`, `edit` and `review`, with their own budgets; the hook templates gain the subagent hook. `vibe inject list|preview` shows what would fire. A second block lists the spec notes for the path, from `vibe spec for`, as paths and titles. My call: this work ships those two blocks. Claude Code first; other hosts get the events they support. Once per agent, no network, fails open, 50 ms p95.

### 7. One wrap-up

Every arc (feature, strategy, quick, task) ends the same way:

1. `vibe reflect` checks the process.
2. Candidates are collected in `.vibe/run/flow/candidates.jsonl` from review findings, user corrections (`vibe memory learn "<text>"`), the agent and PR comments.
3. Each gets `vibe memory keep <id> --topic <t>`, `merge <id> <lesson>` or `drop <id>`. The matcher shows the closest existing lessons.
4. `vibe flow compound` writes all kept ones and refuses while a candidate is undecided.

My calls: compound also accepts `strategy.spec`, which it refuses today. Docs-only quick work runs the wrap-up only when a candidate exists. With a global spec store, compound writes the lessons into that store.

A repo without vibe spec gets the same wrap-up. Its candidates live in the state dir, so nothing lands in the repo (D61).

## Stages

Each is its own plan and ships alone.

1. Skill, format, matcher, the three places, `learn` and `for` (CLI and MCP), `tidy`, validation and the migration of the 71 entries.
2. Injection.
3. Shared wrap-up, with a `recall` eval (at least 4 of 5 and better than a plain agent). Paid evals need maintainer approval.

## Rule changes needed (strategy gate)

- D8: the lesson format moves from the spec skill to the `memory` skill.
- D44: topic files under `lessons/`.
- D52: its vocabulary calls the whole spec "Memory"; the note needs the new skill's place.
- D58: hooks may add lessons.
- D60: showing a lesson is not a skill load.
- D55: the agent tool set gains `memory_for` and `memory_learn`.
- Write policy: `move|merge|retire` may change lessons outside a flow, after approval.

## Left to the builder

Module layout, output wording, the duplicate heuristic, the topic assignment in the migration (reviewed by the user).
