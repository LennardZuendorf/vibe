# Spec refactor: less spec, better lessons

Status: draft, not approved, and being reworked. The user rejected its order on 2026-12-31: first refine what the `spec` skill demands of a spec and add references and subagents to orient on, then reduce the files in this repository. Do not plan from the stages, table B or table C below. "My call" marks a proposal.

This file is the direction for five stages. Each stage gets its own feature name, design and plan. This file is removed after the last one: the wrap-up deletes every document that carries its feature's name, so no stage may be called `compound-knowledge`.

**What a yes covers now:** tables A and B, the rows of table C you agree to, and the sentence for D58. No stage is built before its own plan is approved.

## Context

- Serves: an agent gets the lessons that fit its work, and the spec stays small enough to use.
- Constrained by: [D44](../../spec/decisions/d44-layered-spec-layout.md) (layout, one lessons file), [D56](../../spec/decisions/d56-the-spec-is-context.md) (strategy writes rules), [D58](../../spec/decisions/d58-present-everywhere.md) (hooks add only repo facts), [D60](../../spec/decisions/d60-workflows-not-tools.md) (a skill load is no precondition for an edit, every slot has a fallback), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (skill changes ship against an eval baseline).
- Conflicts: [tension note](../../spec/questions/tension-compound-knowledge.md). It still describes the wider framework of the first draft.

## Today

Measured on `65da27a`, which contains `main` at `6d5466f`.

- `docs/spec/` has 124 Markdown files in 21 folders. 42 are single decisions.
- `lessons.md` has 71 entries, matched only by free tags that mix areas and flow states.
- `vibe-spec` has about 35,500 lines of source (inline tests included) and 24,900 lines of test files.
- Finished work left 11 documents in `docs/superpowers/`. `check-drift` warns about each.

## Goals

1. The spec has few files and few folders, and a tool in the `spec` skill cleans up what is there.
2. Lessons are typed entries that match an agent's paths, flow state and type. A new topic or field needs no change to consumers.
3. vibe pushes matching lessons into agents and subagents.
4. All workflows share one wrap-up: reflect, then compound.
5. The spec tool drops the features you do not use.

Non-goals: limits on size in KB; a database or embeddings; a memory store outside the repository; the debug command, which another session builds.
Anti-goals: one file per lesson; a cleanup that drops a rule without the user seeing it.

## Approaches

| | First cleanup | Files | For | Against |
|---|---|---|---|---|
| 1 | Decisions only | about 85 | Small diff | Most of the noise stays: `tech/`, `concepts/` and `parts/` hold 64 files |
| **2 (recommended)** | All folders, by table B | 39 in 4 folders | One round of link changes | A large diff. Two commits keep it readable: decisions, then the rest |

Option 2 goes further than the question asked. It also merges `areas/` and `platform/`, and it removes three notes.

Lessons: one file with match fields, **a few topic files (recommended: precise and bounded)**, or one file per lesson (too many files).

## Inventory

### A. Finished work in `docs/superpowers/`

| Work | Shipped? | Still open | Do |
|---|---|---|---|
| simplify-and-wrap-up | Yes, #296. 25 of 25 steps | Nothing | Remove the plan |
| skills-and-mcp (its design also covers the row above) | Yes, #296. 55 of 57 steps | The recorded review. No answer is recorded on the paid eval | Remove design and plan |
| eval-feedback | Tasks 1 to 8: yes, #304, although none of its 44 steps is ticked | `eval.yml`, its key and GitHub environment, the first paid run, model answers in evals. Three spec notes miss its facts | Write the facts, file one issue, remove design and plan |
| task-hold | Yes, #311. All 9 work steps | An eval case for `/vibe:task`. Codex and Droid may keep a stale plugin cache. The guest review never sees the brief | Add the three to #309, remove design and plan |
| workspace-cut | Yes, #313. All 19 work steps | No issue covers removing `old_workspaces.rs`, the hidden `vibe task` and `task_member_note` one release later, nor `vibe flow dispatch` | File one issue, remove design and plan |
| do-it-anywhere (M2) | **No.** `vibe go`, `vibe repo` and guest run state do not exist. Only its eval cases do | Issues #18, #270, #271, #272 and #273 name this file as their design | **Keep.** Cut its parts about task workspaces, which are gone |
| task-end-to-end and its strategy draft (not on the original list) | Replaced by D65, shipped as #307 | D62 still rejects a guided task-to-PR workflow. The milestones and evals do not mention D65 | Settle the three in strategy, then remove both and the tension note |

Facts to write first: shared checks and `--unsafe-local` in the evals note; reflect after the move to `idle` in the workflow surface; `checks.md` and `eval/` in the file layout. Also fix `installer-mcp.md`: it says that a rebuild at the same version does not refresh the Claude Code plugin, but #311 built that.

Lessons to save before removal:

| From | Lesson | How |
|---|---|---|
| workspace-cut | Prove an upgrade with the old release's real binary and real data, and run every instruction you print. That proof found two faults that the tests had missed | New |
| simplify-and-wrap-up | A step that nobody misses gets skipped. Put a receipt on the edge, not a sentence in the text | New |
| skills-and-mcp | Start each tool description with when to use it, and name the wrong field in an error. 29 tools shared one opening paragraph | New |
| task-hold, #310 | A command in a transcript is not a result. A check must read whether it succeeded | New. The code part is open in #309 |
| eval-feedback | Tick a step when its check passes. 44 open boxes hid eight finished tasks | Merge into "Finish compound before you call a branch ready" |

### B. The spec tree

"Merge" keeps the text under headings. Only repeated introductions and link lists go. The new names were checked: the validator wants every name to be unique.

| New file | From |
|---|---|
| `README`, `product`, `tech`, `design`, `plan`, `lessons` | The same six. `plan.md` still names M1 (0.9.x) as the focus although 0.10.0 is out: update it with you |
| `decisions/README` | The index. D41 joins its "Retired" table, because D65 replaced it |
| `decisions/product-decisions` | D39, D40, D51 to D54, D59, D60, D62, D64, D65 |
| `decisions/spec-decisions` | D8, D33 to D36, D42, D44 to D47, D49, D50, D55, D56 |
| `decisions/flow-decisions` | D12, D15, D16, D22, D27, D28 |
| `decisions/host-decisions` | D21, D24, D26, D48, D57, D58, D61 |
| `decisions/engineering-decisions` | D19, D20, D63 |
| `concepts/product-story` | story, target user, both principles notes, non-goals, risks |
| `concepts/architecture` | architecture overview, engine module boundaries, layers |
| `concepts/hosts` | adapter contract, carrier model |
| `concepts/autopilot` | `parts/cli/concepts/task-to-pr` |
| `concepts/` requirements, product-milestones, how-vibe-works | Unchanged |
| `tech/contracts` | the hub, four of its notes, cross-tool contracts, contracts-schemas |
| `tech/flow-payload` | payload, provider manifest, flow payload contract |
| `tech/cli-binary` | the CLI hub and part, config tool, degrade rules |
| `tech/cli-store` | Unchanged |
| `tech/cli-status` | status rows, folders vibe knows |
| `tech/rust-workspace` | the Rust hub, workspace, behaviour tests |
| `tech/release` | distribution, Homebrew tap |
| `tech/installer` | the four installer notes |
| `tech/flow-runtime` | the flow part and tool, flow contract, runtime, gates |
| `tech/workflow-surface` | Moved |
| `tech/flow-review` | review, review summary |
| `tech/spec-framework` | the spec hub and part, spec tool, ergonomics, framework contract, discovery, subagents |
| `tech/spec-checks` | adherence, strictness, hooks, setup, migrate |
| `tech/spec-tools` | feature tools, and the live rules of the feature backend contract |
| `tech/spec-storage`, `tech/spec-openspec` | storage; interchange and its safety. Each goes if its row in table C goes |
| `tech/` ci, evals, file-layout | ci and evals unchanged, file-layout moved |
| `questions/adherence-follow-ups` | Unchanged |

124 files become 39, or 37 after the removals in table C. The longest merged note has about 190 lines.

Five notes go. Two are the tension notes, once settled. Three are design records:

| Note | Why | What stays |
|---|---|---|
| `flow-headless-review` | It says itself that it was not built as written | D51 and D53 point to `flow-review` instead |
| `flow-trusted-verification` | Never built | Its text moves to issue #106, which it was written for |
| `milestone-spec-feature-contract` | Native OpenSpec was closed as not planned (#107) | Its live rules, in `spec-tools` |

### C. The `spec` skill and `vibe spec`

Line counts include tests. "No recorded use" means that nothing in this repository or its issues shows any. Your other repositories cannot be seen from here.

| Feature | Do | Why, and what you lose |
|---|---|---|
| `root`, `init`, `list-specs`, `lessons-for`, `validate`, `check-drift`, `feature status`, `read`, `task`, `check`, `close`, `plan`, `promote --done`, the validate hook | Keep | Skills, CI, the review, the builder and the wrap-up use them |
| `spec_plan`, `spec_tick` over MCP | Keep | `vibe install` registers these two |
| `migrate` | Keep | Moves an old `.spec/`. `tidy` reuses its link rewriting |
| `spec-health` agent, `/spec health` | Merge into `/spec tidy` | Both report on the tree |
| Four writing guides (821 lines) and their templates | Merge into one guide with one template per hub | You lose length only. An agent loads up to 332 lines for one hub today |
| The pre-commit check (`setup --git-hooks`) | Merge into `vibe install --local` | New code there. Hooks already installed keep working |
| `setup --opencode`, `--agents-md` | Remove | They write a second router block and the two spec agents. `vibe install` covers both hosts |
| The skill lock: a hook blocks a spec edit until the `spec` skill was loaded | Remove | D60 already says so, but today it still blocks. You lose a forced read. The policy on who may write what stays |
| Second folder layout for features (`features/<f>/`), with `interview`, `research`, `scan-merges`, `spec-promoter` and block promotion | Remove the layout, keep the fallback | Without superpowers, the skill writes the same two files in `docs/superpowers/`, as D65 says. Old folders stay readable for one release |
| `trace` (about 700 lines) | Remove | Lists plan units that no commit or test names. `feature check` loses that part |
| OpenSpec `export` and `import` (about 2,400 lines, a weekly CI job) | Remove | No recorded use. You lose the exchange with OpenSpec projects |
| Specs kept outside the repository: `global-first`, `branch`, `snapshot`, `reconcile`, `document` (about 9,200 lines) | Remove, last | Shipped and documented, but no recorded use. You lose specs that all clones share without a commit |
| The other 28 MCP tools and the `strategy` command | Remove, with the row above | `vibe install` never registers them. You lose nothing in a normal install |
| `spec/tests/pressure`, `spec/tests/evals`, `tests/evals` | Remove | They ask which skill was picked. D63 says that this proves nothing |

The outside storage is the only risky row. `project init`, `attach` and `list` stay without `--mode`, because the status screen reads that list. An old `global-first` entry must still load, or the whole list fails. One release ships a command that copies such a spec into `docs/spec/`. The removal waits until the release with the #313 upgrade help is out, because that help uses `vibe spec branch init`. The M2 design and #18 lose their sentence about the global spec space. Private memory per repository (D61, #46) is not built and is keyed by Git remote, so it does not need this code.

## Design

### 1. Structure and `tidy`

Rules:
- The note limit goes from 60 to 200 lines (my call). Hubs stay at 80. A long note is not split just for length.
- Decisions live in topic files. Each has the heading `## D58`, with its title on the next line, so the anchor `#d58` never changes. The index lists every number.
- Noise findings appear only in the `tidy` report. `validate` and `--strict` do not get stricter, and old layouts stay valid, so no user's repository starts to fail. Folders that the layout defines, such as `questions/`, are never findings.

Commands, with the guide `spec/tidy.md`:
- `vibe spec tidy` reports and writes nothing: files per folder, tiny notes, one- or two-note folders, superseded decisions, settled questions, finished work in `docs/superpowers/`, duplicate lessons, over 8 lesson files, dead globs.
- `vibe spec tidy merge <note>... --into <note>` moves the text under headings, rewrites links and code references, removes the sources and validates.
- `vibe spec tidy remove <note> --because <text>` removes a note and the links to it. It refuses a decision.
- Both preview unless given `--write`, refuse on a dirty tree, and need `strategy.spec` or `setup.apply` when they touch decisions or hubs (D56).
- The agent proposes one plan from the report, and the user approves it once. It runs on request. The wrap-up prints one line when there is noise.

**The review must learn anchors first.** `vibe flow review` puts each cited decision into the reviewer's brief. It drops the `#anchor`, reads the whole file, and skips a file it has already read (`crates/vibe-flow/src/review/brief.rs`). After a merge it must load only the cited section, once per file and anchor, and the whole file when there is no anchor. A test cites two decisions from one file. Open branches must update their links, because rules are read at the branch point.

### 2. Lessons and one matcher

`docs/spec/lessons.md` keeps lessons that apply everywhere. `docs/spec/lessons/<topic>.md` holds the rest, at most 8 files (starting topics: rust, git, ci, spec, review, install, tests). Separate files also mean fewer merge conflicts between branches, which #309 reports.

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

- `Rule` is required and is the only injected part (my call: at most 300 characters; one of the 71 is longer today). `Applies` overrides the file default. `When`, `Agents`, `Level` (`hint` default, `must`), `Source` and `Pinned-by` are optional.
- `Pattern`, `Tags` and `Date` stay, so `lessons-for` keeps its results. The `AGENTS.md` digest reads the topic files too. Tag-only entries stay valid, and a migration ships with the format.
- Unknown fields warn and are ignored. The entry id is the heading slug. There is no cap on the number of lessons.
- The topic files get the same write protection as `lessons.md`, which they lack today. `vibe flow compound` must be able to write them.

Matcher: `vibe spec for [<path>...] [--state] [--agent] [--topic] [--task <feature> <n>] [--json]`. Order: `must` before `hint`, closest glob, newest, id. At most 5 lessons and 3 spec-note links (notes match by their `applies:`), 1,500 characters. A `must` is never cut.

### 3. Injection (changes D58)

D58 says today: "Hooks add facts about the repository at session start, and one line while work is active. Nothing else is injected." Proposed:

> Hooks add facts about the repository at session start, one line while work is active, and at most five matching lessons: when a subagent starts, at the first edit of a matching path, and with the orders of a flow state. Nothing else is injected.

An agent sees each lesson once. No network, no process, fails open, 50 ms p95 (my call). Claude Code first; other hosts get the events that they support. `vibe inject preview` shows what would fire. The builder also gets its lessons with `spec_plan`.

Without this change, stages 2, 3 and 5 still work: an agent gets lessons with the state orders, as today, and when it asks with `vibe spec for`.

### 4. One wrap-up

Feature, strategy, quick and task end the same way. My call: strategy and task gain this step; a guest repository has none (D61).

1. `vibe reflect` checks the process. It moves before the write, because its failures are candidates. Today it runs after the move to `idle`.
2. Candidates are collected in `.vibe/run/flow/candidates.jsonl` from review findings, user corrections (`vibe flow learn "<text>"`), the agent and pull request comments (`vibe flow compound --pr <n>`).
3. Each is kept, merged or dropped (`vibe flow learn list|keep|merge|drop`). The matcher shows the closest existing lessons.
4. `vibe flow compound` is the only writer and refuses while a candidate is undecided. An aborted flow keeps its candidates for the next wrap-up.

## Stages

| # | Feature name | Holds | Shows that it works |
|---|---|---|---|
| 1 | `spec-tidy` | Table A, the anchor fix, `tidy`, table B | 39 files, `validate --strict` clean, no rule lost: every `D<n>` and every paragraph is found again |
| 2 | `lesson-match` | Format and matcher for about 10 lessons, one injection moment (subagent start) | The `recall` eval: at least 4 of 5, and better than a plain agent. **If not, stop here** |
| 3 | `lesson-rollout` | Migration of the other lessons, the other two moments | The same eval, no slower than 50 ms p95 |
| 4 | `spec-cut` | Table C, the outside storage last | The checks pass, and an old store or `features/` folder still opens |
| 5 | `one-wrap-up` | The shared wrap-up | A dropped, a merged and a kept candidate in each workflow |

D63 needs a recorded baseline before the first change of skill text. #304 made the old records unusable, so one paid run comes first, during stage 1. The last record cost about $5.

## Rule changes (strategy gate)

| Decision | Change | Stage |
|---|---|---|
| D44 | Note limit 200, decisions grouped by topic, `lessons/<topic>.md` | 1, 2 |
| D62, milestones, evals | Name the task that runs in your session (D65) | 1 |
| D58 | The sentence above | 2 |
| D34, D45, D50 | One layout for features, no OpenSpec exchange | 4 |
| D36, D47 | The spec agents and the skill lock go | 4 |
| D42, D49, D55 | No specs outside the repository, no OpenSpec backend, two MCP tools | 4 |
| Contracts | `trace`, `openspec` and `setup` leave Spec JSON v1. Only additions are allowed within a major version, so this needs v2 or a recorded exception | 4 |

## Shape changes

- none: every spec change here is a rule change or a cleanup, and goes through strategy.

## Changed since the last draft

- New: the inventory, the removals, the anchor fix, and a small first test of lessons before the migration.
- Left out until `recall` shows a gain: your own rules in `vibe.json`, injected note links and text, the session, prompt, read and review moments, and refusing an edit until a `must` lesson was shown. Without that refusal, D60 needs no note.
- The first cleanup now has a recommendation: option 2.

## Left to the builder

Module layout, output wording, the duplicate heuristic, the order inside stage 4, and the topic of each lesson in the migration (the user reviews it).
