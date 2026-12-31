# Lessons, spec cleanup, compound and injection

Status: draft, not approved. Rewrites the paused compound-knowledge design.

## Context

- Serves: an agent gets the lessons that fit its work, and the spec stays small enough to use.
- Constrained by: D44 (spec layout, one lessons file), D56 (strategy writes rules), D58 (hooks add only repo facts), D60 (a skill load is no precondition for an edit). See `docs/spec/questions/tension-compound-knowledge.md`.

## Today

- `lessons.md`: one file, 71 entries, matched only by free tags that mix areas and flow states.
- Agents get a five-entry digest in `AGENTS.md` and the lessons tagged with the current state. Nothing matches by path or agent.
- `docs/spec/`: 124 markdown files, 33 of them 12 lines or fewer. A note over 60 lines must split into a folder with a hub, and each decision is its own file.
- `vibe reflect` checks process. `vibe flow compound` writes lessons. They are separate steps.

## Goals

1. Lessons are typed entries that match an agent's paths, flow state and type. A new topic or field needs no change to consumers.
2. The spec gains no noise: few files, few folders, and a tool in the `spec` skill that cleans up what is there.
3. All workflows share one wrap-up: reflect, then compound.
4. vibe pushes matching lessons into agents and subagents.

Non-goals: limits on size in KB; a database or embeddings; a memory store outside the repo.
Anti-goals: one file per lesson; cleanup that drops a rule without the user seeing it.

## Approaches

- A: one `lessons.md` with match fields. No new files, but one file holds everything.
- **B (picked): a few topic files with typed entries.** Precise matching, bounded files.
- C: one file per lesson. Flexible, too many files.

## Design

### 1. Lessons

`docs/spec/lessons.md` keeps lessons that apply everywhere. `docs/spec/lessons/<topic>.md` holds the rest, at most 8 files (builder's starting topics: rust, git, ci, spec, review, install, tests). No folder hub.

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

`Rule` is required and is the only injected part (my call: at most 300 characters). `Applies` overrides the file default. `When`, `Agents`, `Level` (`hint` default, `must`), `Source`, `Pinned-by` are optional. `Pattern`, `Tags` and `Date` stay, so `lessons-for` keeps its results; the `AGENTS.md` digest reads topic files too. Tag-only entries stay valid, and stage 2 ships a migration. Unknown fields warn and are ignored. The entry id is the heading slug. No cap on lesson count.

### 2. Less noise, and `tidy`

Structure rules:
- A long note is not split just for length. My call: the note limit goes from 60 to 200 lines. Hubs stay at 80.
- Decisions live in a few topic files, each decision a heading that keeps its `D<n>` id.
- My call: noise findings (small folders, tiny notes, over 8 topic files, dead globs) appear only in the `tidy` report. `validate` and `--strict` stay as they are, so no user's repo starts to fail. Old layouts stay valid. Folders that the layout defines (`questions/`, `parts/<part>/`, `features/<f>/`) are not findings.

Tooling in the `spec` skill (`/spec tidy`, guide `spec/tidy.md`):
- `vibe spec tidy` reports, read-only: file count per folder, tiny notes, one- or two-note folders, superseded decisions, resolved questions, duplicate lessons, dead globs.
- `vibe spec tidy merge <note>... --into <note>` moves the text under headings, rewrites every link and code reference to the old path, removes the sources and runs validate. It previews unless given `--write`.
- `vibe spec tidy remove <note> --because <text>` removes a note and its links.
- The agent proposes a plan from the report. The user approves it once. The CLI does the moves.
- Runs on request. The wrap-up prints one line when validate finds noise. It never cleans by itself.
- It refuses on a dirty tree, so Git can undo any run.
- My call: a run that touches decisions or hubs needs `strategy.spec` or `setup.apply` (D56). Decisions are merged, never removed, and keep their ids.

First run on this repo (open, see the question to the user): merging only the decisions gives about 85 files from 124; under 60 also needs merges in `tech/`, `concepts/` and `parts/`.

### 3. One matcher

`vibe spec for [<path>...] [--state] [--agent] [--topic] [--task <feature> <n>] [--json]`. Order: `must` before `hint`, closest glob, newest, id. At most 5 lessons and 3 spec-note links (notes match by their `applies:`), 1,500 characters; a `must` is never cut. `lessons-for` keeps working.

### 4. Injection

A rule is: `on` (session, prompt, state, subagent, read, edit, review), a match (`paths`, `states`, `agents`), `from` (lessons, notes, text, file) and `mode` (`show`, or `stop-once` for `must`). vibe ships the rules; `vibe.json` `inject` adds or disables them. `vibe inject list|preview` shows what would fire. My call: Claude Code first; other hosts get the events they support and skip the rest. Once per agent, no network, fails open, 50 ms p95. The builder agent also gets lessons with `spec_plan`.

### 5. One wrap-up

Every arc (feature, strategy, quick, task) ends the same way. My call: strategy and task gain this step; a guest repo has none (D61); candidates live in one checkout, so the wrap-up runs before the workspace is removed.
1. `vibe reflect` checks the process.
2. Candidates are collected in `.vibe/run/flow/candidates.jsonl` from review findings, user corrections (`vibe flow learn "<text>"`), the agent and PR comments (`vibe flow compound --pr <n>`).
3. Each is kept, merged or dropped (`vibe flow learn list|keep|merge|drop`). The matcher shows the closest existing lessons.
4. `vibe flow compound` is the only writer and refuses while a candidate is undecided. An aborted flow keeps its candidates for the next wrap-up.

## Stages

Each is its own plan and ships alone.
1. `tidy`, the structure rules, and one cleanup of this repo's spec.
2. Lesson format, migration of the 71 entries, matcher.
3. Injection.
4. Shared wrap-up, with a `recall` eval (at least 4 of 5 and better than a plain agent). Paid evals need maintainer approval.

## Rule changes needed (strategy gate)

D44: lesson topic files, note limit, grouped decisions. D58: hooks may add lessons. D60: showing a lesson is not a skill load.

## Left to the builder

Module layout, output wording, the exact dedupe heuristic, the topic assignment in the migration (reviewed by the user).
