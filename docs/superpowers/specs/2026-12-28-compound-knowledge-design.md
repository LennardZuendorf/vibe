# Compound knowledge, injection and builder — design

Status: draft, waiting for the maintainer's approval.

## Context

**Serves:** milestone M3 "Picks up where it left off" ([milestones](../../spec/concepts/product-milestones.md)): a fresh session recalls what earlier work taught.

**Constrained by:** [D15](../../spec/decisions/d15-content-is-data.md) (content is data), [D16](../../spec/decisions/d16-injection-is-trigger-classed.md) (budgets per trigger), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (only the writer moves the cursor), [D44](../../spec/decisions/d44-layered-spec-layout.md) (layout), [D56](../../spec/decisions/d56-the-spec-is-context.md) (features do not write rules), [D58](../../spec/decisions/d58-present-everywhere.md) (little is injected), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (no extra approvals), [D60](../../spec/decisions/d60-workflows-not-tools.md) (no skill load before an edit), [D61](../../spec/decisions/d61-a-guest-leaves-no-trace.md) (guests), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (evals).

**Conflicts:** D58, D44, D60 and [D36](../../spec/decisions/d36-spec-subagents-are-real-platform-agents.md). They are in [tension-compound-knowledge](../../spec/questions/tension-compound-knowledge.md). Strategy settles them before the build starts.

## Why

The maintainer wants finished work to leave knowledge that helps, and wants that knowledge put in front of the agent or subagent that needs it, not left for it to find.

Measured on `main` at `62dbc01`:

| Finding | Evidence |
|---|---|
| Most lessons never arrive | 68 lessons. 8 carry a flow-state tag and are injected; 5 are in `AGENTS.md`, one of them also tagged. The other 56 wait for a `lessons-for` call |
| Subagents get no lessons from vibe | `vibe flow dispatch` prints orders, model and write surface. Instructions name it, but no eval shows an agent running it |
| vibe has no agent that builds | It ships `spec-health` and `spec-promoter`. `vibe task` manages workspaces and has no worker |
| Wrap-up can be skipped | `strategy.spec` and docs-only `quick.fix` go straight to `idle`; `--no-lesson` takes any reason |
| Nothing collects what was learned | Review findings, corrections and PR comments are not inputs of `vibe flow compound` |
| Path lists exist and are not used | 40 spec notes have `applies:`; `vibe spec validate` only checks that it is there |
| Path lists are broad | A code file matches 11 notes at the median and 18 at most. `crates/vibe-spec/src/lessons.rs` matches 17, about 50,000 characters |

## Goals

1. Knowledge that applies to a path reaches the agent that works there, main or sub, without a request.
2. Every feature, strategy session and quick change ends with a decision on what it taught.
3. The number of knowledge files stays small, and validation enforces that.
4. One injection framework that vibe and each repository can add rules to.
5. A native `builder` subagent that works from the plan, the spec and the lessons, and ticks its own steps.

## Non-goals

- No return of the old instruction runtime: no tiers, remote sources or sync.
- No injection rule that runs a command or uses the network. A cloned repository must not gain a way to run code.
- No semantic search, embeddings or model call in a hook.
- No memory for guest repositories. That is [#46](https://github.com/LennardZuendorf/vibe/issues/46); it can reuse this format.
- No topic folder in a global spec store. It keeps one `lessons.md`.

**It fails if** agents get so much text that they skip it, or if wrap-up makes them invent lessons.

## Approaches

| | Idea | Trade-off |
|---|---|---|
| A | Add path lines to `lessons.md`, filter in today's hooks | Smallest. Lessons only, one long file that parallel branches all edit |
| **B** | One lookup over lessons and spec notes, delivered at fixed moments | More to build. Covers both kinds, main agent and subagents |
| C | Turn each lesson into a test or lint | Truly enforced, but many lessons are judgement |

The maintainer picked **B**, on the condition that it does not create a large number of files and that validation covers it. From C it takes one rule: a `must` lesson that is broken again gets a proposed check.

## 1. Where knowledge lives

**Few files.** A repository starts with one `lessons.md`. It may add topic files, `lessons/<topic>.md`, each holding many lessons. There is never one file per lesson. Readers always read them together, so existing repositories need no migration.

| File | Applies to | Reaches the agent |
|---|---|---|
| `lessons.md` | The whole repository | Always, through the rules block in `AGENTS.md` |
| `lessons/<topic>.md` | Files that match, or work that fits the description | By path, or when the agent picks the topic |
| Spec notes | Files that match | As links |

```markdown
---
type: lessons
description: Writing or fixing tests
applies: ["crates/*/tests/**", "tests/**"]
updated: 2026-12-28
---

# Testing

### Pin every ambient input a test reads
**Rule:** Use the shared test spawn helper. It clears the environment and sets HOME, config and PATH.
**Pattern:** Tests read the caller's PATH and passed or failed by machine.
**Level:** must
**Tags:** tests, hosts
**Date:** 2026-11-29
```

| Line | Meaning |
|---|---|
| `**Rule:**` | Required. The only part that is injected, with the heading |
| `**Applies:**` | Optional path globs. Replaces the file's `applies:` for this lesson |
| `**When:**` | Optional flow states, for lessons that no path describes, such as planning |
| `**Level:**` | `must` or `hint`. Missing means `hint` |
| `**Source:**` | Optional: `review <run>`, `pr <n>`, `user` |
| `**Pattern:**`, `**Tags:**`, `**Date:**`, `**Pinned-by:**` | As today |

- A flow state in `**Tags:**` keeps working as `**When:**`.
- A lesson's id is its heading as a slug. Ids are unique across all files.
- `description:` says in one line which work the topic is for. Agents see the list of topics, much like skills, and read one with `vibe spec for --topic <topic>`. That covers work without a file yet, such as planning.
- A repository without topic files keeps today's behaviour: the top five of `lessons.md` go into `AGENTS.md`.
- Spec notes stay as they are. Their `applies:` and `code:` lists join the lookup.

**This repository** moves its 68 lessons into at most 8 topic files and keeps at most 5 in `lessons.md`. Stale and duplicate lessons are merged or deleted on the way. The maintainer sees that diff in the pull request.

## 2. What validation enforces

New checks in `vibe spec validate`, from `SF37` up. They warn by default and are errors under `--strict` and in this repository.

| Check | Limit |
|---|---|
| Topic files | at most 10 |
| Lessons per topic file | at most 20 |
| `lessons.md` | at most 5 lessons once a topic file exists, because every agent pays for them |
| `must` lessons | at most 12 in total, at most 4 for any one tracked file, at most 2 for any one state |
| Rule length | at most 400 characters (today's longest is 336); 240 for a `must` |
| Shape | `type: lessons`; a `description:` of at most 120 characters; every entry has a rule; known `Level`; valid globs; unique ids |
| Reach | an entry in a topic file has paths or states, its own or the file's |
| Dead paths | each glob on a lesson matches at least one tracked file |
| Too broad | a `must` lesson may not apply to `**` or to a whole top-level folder |

The limits are defaults that `.vibe/spec.json` can lower or raise.

- **Existing repositories are not blocked.** The limits start when a repository has its first topic file. Before that, a `lessons.md` over 20 lessons gets a note that is no finding, so `--strict` still passes.
- **Wrap-up checks the result before it writes.** `vibe flow compound` runs these checks on the lesson files as they would look afterwards, for all three arcs. A full file is refused before the first write, until a lesson is merged or removed. That is what keeps the collection small. Quick wrap-up gets only these lesson checks, not the full spec validation, so an unrelated spec error cannot block a small fix.

## 3. One lookup

`vibe spec for [<path>...] [--topic <topic>] [--task <feature> <n>] [--state <state>] [--json]` answers "what applies here". With `--task` it takes the paths from the task's `**Files:**` block in the plan. Hooks, the MCP tools and review call the same code in-process.

**Order:** `must` before `hint`, then the closest glob (most literal path segments before the first wildcard), then the newest date, then the id.

**Budget** for one delivery: at most 5 lessons and 3 note links, 1,500 characters. A cut answer ends with `+N more: vibe spec for <path>`. `must` lessons are never cut: the limits in section 2 keep the four that can match one file inside the budget.

```text
vibe: applies to crates/vibe-flow/src/hook.rs
MUST Unknown is not unchanged — Give a value that can be missing its own state ...
- Pin every ambient input a test reads — Use the shared test spawn helper ...
read if relevant: docs/spec/tech/flow-review.md
```

Spec notes are links only. A glob that covers a whole top-level folder is broad: a hint or note matched only that way is left out on a file read, but `vibe spec for` still lists it.

## 4. The injection framework

One engine decides what text reaches an agent, when, and how firmly. It replaces the separate paths of today: the prompt channels, the state lessons and the `vibe-spec` probe become rules in it.

**A rule has four parts:**

| Part | Values |
|---|---|
| `on`, the moment | `session`, `prompt`, `state` (the cursor moved), `subagent`, `read`, `edit`, `review` |
| Match | `paths`, `states`, `agents`; each optional, all given ones must match |
| `from`, the text | `lessons`, `notes`, `topics` (the topic list), `text`, or `file` inside the repository |
| `mode` | `show` or `stop-once`; plus `max` characters and `repeat` (`once` per agent or `always`) |

A repository adds, changes or switches off rules in `vibe.json`:

```json
{
  "inject": {
    "payments": {
      "on": ["read", "edit"],
      "paths": ["src/payments/**"],
      "from": { "file": "docs/payments-rules.md" },
      "mode": "stop-once",
      "max": 800
    },
    "vibe.notes": { "enabled": false }
  }
}
```

**What vibe ships as rules:**

| Rule | On | Gives |
|---|---|---|
| `vibe.state` | `state` | Today's orders, and the lessons for that state |
| `vibe.topics` | `session`, `subagent` | The topic list, at most 10 lines |
| `vibe.lessons` | `read`, `edit` | Lessons that match the path |
| `vibe.notes` | `read` | Links to matching spec notes |
| `vibe.must` | `edit` | `stop-once` for a `must` lesson this agent has not seen |
| `vibe.review` | `review` | Lessons for the changed paths, read at the branch point |

- **In code** a moment, a source and a host adapter are separate types. A new source or host does not touch the engine.
- **To see it:** `vibe inject list` prints the active rules and where each comes from. `vibe inject preview --on edit --path <p> [--agent <name>]` prints exactly what an agent would get.
- **Existing `channels` and `blocks`** in `vibe.json` keep working. They load as rules.
- **Errors are visible.** `vibe doctor` and `vibe inject list` name a rule that does not parse. The hook skips it and runs the others.
- **Total budget.** One moment delivers at most 2,500 characters over all rules. Shipped `must` lessons go first; the rest is cut with a pointer.

**Stop once.** The edit is refused one time and the text is the reason; the same edit then passes. It is rare in Claude Code, which wants a file read before an edit, and that read already delivers the lesson. It mostly catches new files.

**Once per agent.** vibe records what an agent has seen, by session and agent id, under `.vibe/run/flow/`. A new, cleared or compacted main session clears its record.

**Hosts differ.** Claude Code supports every moment. Each other host gets the moments a probe shows to work, and `vibe inject list --host <id>` says which. Where a host does not name the subagent, the record is per session. There `must` lessons repeat once for each file, hints stay once per session, and the stop works once per session.

**Limits of the engine.** It fails open: an error never blocks an edit. It starts no process and uses no network. Its budget is 50 ms at the 95th percentile on this repository; a bare hook run takes 2.5 ms. It needs an adopted repository; a guest repository gets nothing.

**The review closes the loop.** Delivery proves that the agent was told, not that it obeyed. The reviewer checks the change against the same lessons, and a finding can name the lesson it breaks (`lesson`, an optional field in `review.schema.json`).

## 5. The builder

A native subagent, `vibe:builder`, builds one plan task. The host starts it like any other subagent. No packet has to be generated and passed on.

**Where it lives.** It is bundled with the `task` skill (`tasks/agents/builder.md`) and ships in the plugin beside the two spec agents. It works in a task workspace and in a normal checkout, so `flow` and `quick` can use it too.

**What the orchestrator says:** `Build task 3 of <feature>. The plan is in <folder>.` The agent does the rest:

1. **Load.** It asks `spec_plan` for the task. The answer now holds the task's steps, the matching lessons and the links to spec notes. Without MCP it runs `vibe spec for --task <feature> <n>`. So the lessons arrive with the task, on every host, even where no hook runs.
2. **Read** the linked spec notes and the code it will change.
3. **Build test-first,** with `superpowers:test-driven-development` preloaded. The agent file holds a short version of the same steps, for a machine without that plugin.
4. **Tick** each step with `spec_tick` once it has seen the check pass.
5. **Check** its own diff against the task, the spec notes and the lessons.
6. **Report** `DONE`, `DONE_WITH_CONCERNS`, `NEEDS_CONTEXT` or `BLOCKED`, with the check output, and any surprise as a candidate lesson.

**What it may not do:** move the cursor, change the spec or the design, dispatch agents, push, or widen the task.

- **Ticking changes hands.** Today a worker reports and the orchestrator ticks. The builder saw the check pass, so it ticks. It always ticks in the folder that holds the plan, also when it builds in a worktree. The orchestrator reads the diff and unticks a step it does not accept.
- **feature-dev** serves the orchestrator, before the builder starts: `code-explorer` traces the code and `code-architect` sketches the design. The builder does not call them.
- **Model:** `sonnet` by default; the orchestrator can name another.
- **`vibe flow dispatch` goes,** with its packet hook, once an eval shows that agents pick the builder. The orders for `feature.impl` name the builder.
- **Hosts without plugin agents** use their general subagent with the same file as its instructions.

## 6. Wrap-up

**Candidates are collected during the work**, in `.vibe/run/flow/candidates.jsonl`:

| Source | How it gets there |
|---|---|
| Review in the build | `vibe flow review --record` adds each confirmed finding that the change caused |
| The user | `vibe flow learn "<text>" [--path <p>]`. The orders tell the agent to log each correction |
| The agent, builders included | The same command, for a surprise worth keeping |
| Pull request | `vibe flow compound --pr <n>`, see below |

The same finding in a later review round is one candidate. Each candidate belongs to the arc that produced it: one feature, one strategy session, one quick change or one pull request.

**Each candidate gets one decision:**

```text
vibe flow learn list
vibe flow learn keep <id> --lesson <file> --topic <topic>   # a new lesson
vibe flow learn merge <id> <lesson-id> [--lesson <file>]    # the lesson exists; optionally replace its text
vibe flow learn drop <id> "<reason>"
vibe flow learn remove <lesson-id> "<reason>"               # make room, or retire a stale lesson
```

- `--topic` is required once topic files exist; without it the command refuses and lists them. In a repository with only `lessons.md`, the lesson goes there.
- `--new-topic <topic> --applies <glob>` creates a topic file. The file limit applies.
- These commands only record a decision. `vibe flow compound` is the one writer, so the review receipt stays valid until then, as it does today. The write policy for `lessons.md` also covers `lessons/*.md`.

`vibe flow compound` refuses while a candidate of the current arc is undecided. It then writes all decisions together with its other changes. With no candidates it accepts `--no-lesson "<reason>"` as today. "Nothing learned" is a good answer.

**Who approves.** For a feature, the ship gate shows the candidates and the proposed decisions, so one approval covers both. For strategy, the agent shows them with its summary. Quick work asks nothing and lists the decisions in its report.

**Every arc ends the same way.**

| Arc | Change |
|---|---|
| Feature | `feature.compound`, now with candidates |
| Quick | `quick.verify`, and `quick.fix` when only documents changed |
| Strategy | `vibe flow compound` also runs in `strategy.spec`; no new state |

**Aborting stays possible.** `idle` is legal from every state. Leaving with undecided candidates, or leaving `strategy.spec` after spec changes without wrap-up, records an owed wrap-up for that arc. `vibe flow status` and the next session start name it. While a feature or strategy wrap-up is owed, no new feature or strategy session starts. `vibe flow learn drop --all --arc <arc> "<reason>"` settles it at once. An owed wrap-up of quick work or of a pull request is shown but holds nothing up, and quick work is never held up by another arc.

**After the pull request.** Wrap-up runs before the pull request exists, so review comments need a second pass. From `idle`, `vibe flow compound --pr <n>` reads the review comments of that pull request through `gh api`, one candidate per thread. After the decisions, the same command writes the lessons. It does not post, push or resolve anything. Comments are untrusted text: they are shown as quoted data, and none becomes a lesson without a decision.

**Broken again.** When a confirmed finding names a `must` lesson, its candidate says so and suggests a check. The agent proposes a test, lint or policy rule; it does not write a second lesson.

## 7. Order of work

First, `strategy` settles the [tension note](../../spec/questions/tension-compound-knowledge.md). It blocks the build: without D58 there is no delivery on a file read, without D44 no topic files, without D60 no stop, without D36 no builder. Then each stage can ship alone.

1. **Lessons and injection:** the format, validation, lookup and the framework with its shipped rules.
2. **The builder,** with the extended `spec_plan`, and the end of `vibe flow dispatch`.
3. **Candidates and wrap-up** in all three arcs.
4. **Pull request pass,** and the "broken again" suggestion.

**Proof.** Stage 1 builds the `recall` eval case first: the needed rule exists only in a path-matched lesson and cannot be guessed from the code. Stage 3 starts only when vibe passes at least 4 of 5 runs, passes more of them than the plain agent, and the existing cases are no worse. Otherwise stop and simplify. Stage 2 adds a case where the orchestrator gets a plan and must choose the builder, and the builder must follow a lesson and tick its steps. These runs cost money, so the maintainer approves them. Free tests cover each host's captured request, a subagent, the stop-once rule, a full topic file, and a failing lookup.

## Shape changes

- `tech/rust/rust-flow-runtime.md`
- `tech/spec/spec-feature-tools.md`
- `areas/installer.md`
- `tech/flow-review.md`
- `tech/spec/spec-hooks.md`
- `tech/spec/spec-adherence.md`
- `tech/contracts/contracts-spec-json.md`
- `parts/flow/flows/workflow-surface.md`

## Known limits

- An edit made through a shell command is not stopped.
- Several edits sent in one step can pass after the first is stopped.
- When a subagent's context is compacted, its record stays, so a lesson is not shown again.
- The builder has to ask for its task. If it does not, the read and edit rules still deliver, where the host supports them.
- vibe cannot detect a correction by the user. The agent has to log it.
- Lessons come from the working tree. A hostile branch could change them, as it could change `AGENTS.md`. The reviewer reads them from the branch point.

## Left to the builder

Module layout, the builder's exact wording, the record's file format, the exact wording of messages, the topic split of the 68 lessons, and which hosts beyond Claude Code pass post-tool context to the model (probe each one).
