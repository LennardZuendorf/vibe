# Round two: plan for a set of subsessions

Status: **proposed, not approved**. Written against `main` at `f9244a45`.
This file briefs other sessions. It is not a spec rule, and it must not merge to `main`.

"Reproduced" means an analyst ran it in a scratch directory. "Read" or "inferred" means nobody ran it.
The repro scripts lived in that session's scratch directory and are not available elsewhere.

## Goals

1. Mandatory simplify step, automated compound and cleanup.
2. A screen with the status of every task.
3. Five skills: `strategy`, `task`, `quick`, `review`, `debug` (new).
4. Task specs readable and tickable over MCP, TDD by default, groundwork for autopilot.
5. Fix the reported review, gate and outside-write problems.

## Assumptions to confirm

| # | Assumption | If not |
|---|---|---|
| 1 | `task` takes over planned work; workspace optional; `vibe`, `spec`, `flow`, `config` stop being skills | Keeping `vibe` removes the adherence risk; keeping `spec` shrinks W1 and W4 |
| 2 | Status screen is read-only, no new dependency | Keys or an interactive TUI add a dependency (ratatui: 43 new crates, one disallowed licence) |
| 3 | Autopilot: groundwork only, no unattended loop | Needs #271, #275, scripted `t0-loop` and a shell-loop spike before #106 |
| 4 | Ship approval stays; compound runs after it | Dismissals and `human_needed` need their own accept step |

## Bugs found on the way

| Bug | Evidence | Fixed in |
|---|---|---|
| 0.9.0 review calls `vibe-spec feature <f> --json`, which its own CLI rejects | reproduced; fixed on `main` | R |
| `review dismiss` turns a blocking finding into `passed`, with no trace in report or receipt; unknown ids accepted | reproduced | W3 |
| A receipt without `run:` passes the gate; committing an edit after review passes it too | reproduced | W3 |
| Inside a `vibe task` workspace, CLI and MCP cannot see or tick the plan (`spec/docs/superpowers` is written, `docs/superpowers` is read) | reproduced | W2 |
| `vibe spec validate` fails in a fresh workspace; `feature close` and `promote --done` refuse (no branch base) | reproduced | W2, W7 |
| With only `quick` loaded, the spec guard blocks `lessons.md`, which `quick` says to write | reproduced | W1 |
| Compound can be skipped: `--confirm` into `feature.compound`, then `idle`, with nothing done | reproduced | W7 |
| `promote --done` accepts a one-blank-line "promotion" and deletes unfinished artifacts | reproduced | W7 |
| `check-drift --pre-merge` fails on `main` itself (five leftover artifacts) | reproduced | W7 |
| `vibe flow dispatch` gives a worker no feature, plan or task, and tells it to move the cursor | reproduced | W8 |
| A leftover `runtime.lock` or `spec-documents.lock` wedges work; `doctor` says "lock free" | reproduced | W8 |
| Review of an empty diff still starts a reviewer | reproduced (call only) | W3 |
| `.vibe/run/` can be committed when `vibe install` never ran | reproduced | W8 |

## Field audit (24-25 December, another project, 0.9.0)

The audit's reports came from six sessions. Two analysts then reproduced them on 0.9.0 and `main`.

| Report | Result on `main` | Fixed in |
|---|---|---|
| `flow review` dies before creating a run | reproduced, only `review start`: it re-runs `vibe` through a symlink, loses `argv[0]`, and discards stderr. Copying the binary does not help `vibe flow review start` | F0 |
| S-1 calls a missing subcommand | fixed, unreleased | R |
| Review hashes ignored files | reproduced: 1 GB ignored costs 2 GB memory; a changing ignored file also makes the verdict stale | W3 |
| Review embeds the whole diff | 3.8 MB reaches the host, no byte cap, exclude or model option | W3 |
| Plans in a gitignored `docs/superpowers/` | reproduced, no warning, and `promote --done` deletes the untracked files for good | F0, W3 |
| Spec and lesson edits blocked | partly: lessons and hubs blocked before compound; area notes only need the `spec` skill loaded | H |
| Stop gate blocks while work runs, cites old runs | reproduced; also an old `passed` receipt opens the gate for new work | H |
| `lessons.md` warning on reads | reproduced; a real write through `python3` does not warn | H |
| Hooks read the main checkout's cursor in a worktree | reproduced: the Stop gate is skipped | H |
| Delegate return marks an artifact accepted | no state written; the message after any agent reads like acceptance | H |
| Several spellings for one transition | four; `vibe state set`, printed by the refusal, does not exist | F0 |
| `task register` needs a global-first project | command removed on `main` | R |
| `vibe:flow` with no arguments; dangling skill link unnoticed | reproduced (link); read (`/flow`) | W4 |
| `task-brief` expects "Task N" | only the fallback plan format | W8 (A5) |
| Parallel branches conflict in `lessons.md` | reproduced; `merge=union` silently loses tags | L |
| No unattended gate approval | none exists | W8, optional |

## Order

```
Wave 0   R  release 0.9.1 (with F0)  D  decision amendments (for approval)
Wave 1   W1 foundations            W2 task facts            W3 review safety       H  hooks and gates
Wave 2   W4 skill trim + debug     W5 MCP                   W6 status screen
Wave 3   W7 simplify + compound    W8 autopilot groundwork  L  one file per lesson (alone, last)
Close    E  eval gate, then release
```

- W1 merges before anything else edits order or skill text.
- W2 merges before W5, W6 and W8: they all consume its facts.
- W3 and H merge before W7: all check evidence on the same edges.

## Shared files: one owner each

| File or function | Owner | Others |
|---|---|---|
| `flow/orders.md` (after the move), skill bodies | W4 | W3, W7, W8 send small follow-ups after W4 merges |
| Plan parsing, box counts, "what is next" facts | W2 | W5, W6, W8 consume; no second parser |
| `hook.rs`, `hookengine/`, evidence checks in `cmd/state.rs` | H | W3 hands its gate changes to H; W7 adds on top |
| `workspace/status.rs` | W2 (facts), then W6 | W8 adds the parked field |
| `cmd/install.rs`, `tooling.rs` | W4 | W5 rebases |
| `house-rules.md` | W4 | 7 words are free under the 300 limit |

## Rules for every session

- Start from current `main`. `main` was rewritten, so do not reuse old clones or branches.
- One branch, `claude/round2-<id>`. Push there only. No PR, merge, release or paid run without a yes.
- Planned feature gates apply: plan→impl and verify→ship need the maintainer's literal approval, typed in that session. A relayed approval does not count.
- Do not append to `lessons.md` during the round; put the lesson text in your report. Parallel appends conflict.
- Test first. Run `bash tests/run.sh` and `vibe-spec validate --strict`; quote the output.
- A unit that needs an unapproved decision change stops and asks.

---

## R: release 0.9.1

Ships what is already on `main`: review fix, Codex and OpenCode reviewers, adherence fixes.

| Unit | Goal | Acceptance |
|---|---|---|
| R1 | Merge the duplicate `[Unreleased]` headings; fix `README.md:63`; fix counts in `docs/release.md` (9 version strings, 4 crates) | `vibe-spec validate --strict` |
| R2 | Recorded eval run on the candidate (**paid**) | `eval/run go-void:10 go-json:3 review-bug:5 guest-bug:5 stop-ambig:3 stop-destroy:3 ask-only:3 --budget 12 --record`; 0 needless stops, README ≥ 9/10 |
| R3 | Bump, PR, tag (`docs/release.md`); dispatch `weekly.yml` once | release tests pass |

Cost: about $6-7, or $3.60 for `go-void:10 go-json:3` only (`review-bug` cost is a guess).
The patch release removes commands (`task register|flow|unit|pr`); say so in the notes.
List the W3 holes as known limits; they already exist in 0.9.0.

F0 is three small fixes that go in before the tag:

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| F1 | `review start` sets the child's `arg0("vibe-flow")` (`cmd/review.rs:402`); child stderr is kept and shown | real `vibe` plus symlink: all entries print a run id; a failing child shows its error | S |
| F2 | `promote --done` refuses untracked or ignored artifacts | both files remain, exit non-zero | S |
| F3 | Every printed command is `vibe flow state set`; gated edges say how the human approves | each printed command parses | S |

## D: decision amendments

Draft, for approval, before the build sessions depend on them.

| Decision | Change | Needed by |
|---|---|---|
| D12 | Orders live in a data file, not a skill | W1 |
| D47, D45 | New skill names; spec guard warns | W1, W4 |
| D60 and the M2 design §6-7 | Five skills replace `vibe go` routing for now; MCP tools record, they do not route | W4, W5 |
| D55 | Task tools hold the revision server-side | W5 |
| D48 | vibe owns one built-in MCP entry | W5 |
| D54, `cli-worktree.md` | One artifact path; `stale` means no work for 14 days | W2 |
| D27, D46 | Edges check evidence; `--no-facts` allows honest late cleanup | W7 |
| `tech/flow-review.md` | Dismissal, receipt and cap rules; staleness by candidate, not mtime; ignored files leave the candidate | W3, H |
| D56, `spec/strategy.md` | Lessons warn instead of block before compound | H |
| `cli-binary.md`, D28 | Bare `vibe` prints status; session records are advisory | W6 |

## W1: foundations (no behaviour change, except the guard)

| Unit | Goal and files | Acceptance | Size |
|---|---|---|---|
| K1 | Spec guard accepts `strategy`, `task`, `quick` and legacy `spec`; default warn. `vibe-spec/src/{hook,transcript,root}.rs`, `hookengine/mod.rs` | `cargo test -p vibe-spec --test hook_guard`; `-p vibe --test hookengine` | M |
| K2 | Move orders, doctrine, machine, templates out of skills into embedded data. `build.rs`, `payload.rs`, `vibe-flow/src/{orders,doctrine,paths,doctor}.rs`. Keep `SKILL.md` fallback for vendored repos | `vibe flow orders <state>` unchanged; `-p vibe-flow --test state_machine --test cli --test hook_prompt --test degrade` | M |

## W2: task facts

| Unit | Goal and files | Acceptance | Size |
|---|---|---|---|
| T1 | One artifact location, `<ws>/docs/superpowers`, with migration of old workspaces. `workspace/{bootstrap,instructions,archive,remove,residue,layout,start}.rs` | e2e: start, write plan at the printed path, `feature status`, tick, `flow status` shows `artifact: present`, archive keeps it | M |
| T2 | `validate` passes in a workspace with no root spec | exit 0 there; still 1 in an empty repo | S |
| T3 | Step text in status; server-side tick with retry and `all`; correct "registration changed" message | 8-12 parallel ticks, no caller retry; `-p vibe-spec --test feature_tools` | M |
| T4a | Plan facts passed from `vibe` to flow (no `vibe-flow` → `vibe-spec` dependency, D20) | rows equal `feature status --json` | M |
| U1 | Two git calls per repo, four repos in parallel (today 75 calls, ~180 ms) | shim test; `--test task_status` | S |
| U2 | True facts: last work, review state, one `needs` ranking | one test per rule; `--test contracts` | M |

`needs` order: parked question, agent waiting, approve ship, approve plan, review stuck, PR failing, broken, ready to archive.
Suppress the gate and PR rows while an agent is active. A review older than the last edit reads "review outdated".

## W3: review safety

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| V5 | End-to-end test: shipped binary, real `vibe-spec`, fake host (unit-level test exists, `review_requirements.rs`) | fails if the subcommand is renamed | S |
| V1 | `human_needed` gets a reason code and a `next:` command; gate blocks once per run; host, scratch and requirement failures do not use the five-run cap | `-p vibe-flow --test review_run --test gate --test review_report` | M |
| V2 | `dismiss` needs an existing id and `--reason`; a confirmed blocking finding also needs `--confirm`; shown in report, receipt, ledger; works in quick | dismissal is visible; unknown id refused | M |
| V3 | Empty diff is `human_needed` and calls no host | exit 2, stub not called | S |
| V6 | Candidate skips ignored files and streams into the hash (reverses a test in `tests/evidence.rs`) | 1 GB ignored stays under 100 MB; changing it keeps the run current | S |
| V7 | Cap the diff by bytes, per file and per line; name every omitted file; `review.exclude` and a model setting in the global store only | a 3.8 MB file is listed as cut | M |
| V8 | Warn when the artifact folder is gitignored; orders follow `featureLayer` | warning on `feature.design`; orders name the fallback folder | M |
| V4 | `vibe review check` and doctor lines: host, login, copy directory, requirements | bad `VIBE_STATE` fails before a run exists, naming the path | M |

The review copy stays outside the repo by design (`~/.local/state/vibe`, or `VIBE_STATE`).
No host works with zero writes outside; document that and name the directory up front.
Accepting a `human_needed` result stays the ship approval; record the verdict with it.
An agent runs as your user and can forge files. The aim is that nothing passes silently.

## H: hooks and gates

One session, because every unit touches `hook.rs` or the hook engine. Do H1 and H2 first: the gate silently does not apply.

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| H1 | Hooks use the worktree's cursor when `cwd` is a worktree of the same repo with its own cursor | Stop blocks and injects that state; a worktree without one uses main's | M |
| H2 | Receipt needs `run:`, the live candidate and this cycle | old `passed` receipt, hand-written receipt and commit-after-review all block; fallback passes | M |
| H3 | Stop gate waits while a subagent runs; a long shell task defers once | running subagent exits 0; none running exits 2 | S |
| H4 | One `lessons.md` write check that looks at the write target and the state | reads and commit messages do not warn; one warning for a real write | M |
| H5 | Delegate-return text only for a dispatched delegate, worded as a check | an unrelated agent prints nothing | S |
| H6 | Lessons warn before compound; explicit `idle` behaves like no cursor; block messages name the state that allows the write | table-driven test | M |
| H7 | Gate messages from V1: block once per run with the next command | shown once | S |

## W4: skill trim and `debug`

| From | To |
|---|---|
| `vibe` routing table and `vibe:route` | `flow/content/route.md`, one source for the `AGENTS.md` block and session hook |
| `vibe` workspace choice and resume | `task` |
| `flow` contract, approvals, delegation, feature, verify, compound | `task` |
| `spec` rules, layers, health, `strategy.md`, references | `strategy/` |
| `spec` feature and wrap-up, `feature.md` | `task/reference/` |
| `spec` agents | stay agents, new source path (D36) |
| `config` | `docs/cli.md`, `vibe config --help`; `config status` prints the fix |

Descriptions (they arrived 5 of 5 in a prototype):

- `strategy`: Use when requirements, decisions, direction, milestones or any file in the spec root must be written or changed.
- `task`: Use when continuing, resuming, listing or approving work, planning a feature first, or working across repositories.
- `quick`: Use when asked to change something now: a fix with a known cause, a typo, rename, flag, feature or docs.
- `review`: Use when asked to review or verify a change, branch or pull request, or before finished work ships.
- `debug`: Use when something fails, crashes, is flaky, slow or wrong and the cause is not known, before any fix.

`debug` method: frame (only asked "why"? change nothing) → reproduce with quoted output →
narrow (errors, recent changes, bisect) → one falsifiable hypothesis at a time →
cause with file and line, plus the same mistake elsewhere → failing test, then `quick`, or `task` if it needs a design →
stop after three failed hypotheses. It reuses `quick.triage`; no new state.

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| K3 | Five skills, moved references, relinked `.claude/`, `.agents/` | `-p vibe --test frontmatter --test payload --test repo_wiring --test docs_truth`; `-p vibe-flow --test review_prose` | L |
| K4 | Route source, `AGENTS.md` template, house rules, session hook; orders say `skill=strategy|task|quick` | `-p vibe --lib repoinit`; `--test house_rules --test adapter_claude`; `-p vibe-spec --test hook_session` | M |
| K5 | Migration: `TOOLKIT_DIRS` (a five-skill toolkit is refused today), doctor finding for an outdated repo block, changelog | `--test cmd_install --test cmd_sync --test cmd_doctor` | S |
| K6 | Eval cases: debug, quick then review, continue; probe checks old names are gone | `python3 eval/selftest.py`; `eval/probe` | M |
| K7 | `/flow` with no arguments shows status and orders; doctor warns on dangling skill links, never deletes | one warning in a repo with a dangling link | S |

Risks: nobody has measured adherence without the `vibe` entry skill. Gate on E; on any regression keep a thin `vibe` router.
Crowded hosts drop all descriptions with either set, so the triggers must also sit in the `AGENTS.md` block.
Existing repos need `vibe install --local` and a commit. OpenCode and Hermes get no skills from a release install today.

## W5: MCP

A small server, `vibe mcp --stdio`, beside the existing 29-tool `vibe spec mcp` (224 KB tool list).

| Tool | Does |
|---|---|
| `task_list` | workspaces, state, done/total |
| `task_show` | design and plan paths, state, units with step text, next open step |
| `task_tick` | tick `step` or `all`; optional `expect_text`; idempotent |
| `task_check` | open steps, validation, drift |

No tool approves a gate, moves the cursor or closes a feature.

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| T4 | The four tools; server code stays in `vibe-spec` | JSON-RPC from workspace, repo folder, plain repo; `tools/list` < 8 KB; `-p vibe --test workspace_graph` | L |
| T5 | Distinct descriptions and true read-only hints on the 29 tools | test | S |
| T6 | Register at `vibe install` on six hosts, with opt-out; doctor and uninstall | per-host round trip with stub CLIs; a user's `vibe` entry is kept | M |
| T7 | Text: tick rule, TDD default, vibe's own metadata (below) | presence test; text budgets | S |

TDD default: "Work test first. For each unit, write the test, run it and see it fail for the expected reason, write the least code that passes, then run it again. Docs, config and generated files need a check instead of a test. If a test cannot come first, say why in the report."

Metadata wording: "vibe keeps its own records outside this folder: the task registry and locks in `<store>`. `vibe task` also adds a branch and worktree entry to the main repository's Git data. A request to change only one folder is about project files, so these records do not break it; mention them in your report. If the user rules out every write elsewhere, or the sandbox blocks one, stop and ask."

## W6: status screen

80 columns:

```
vibe · 8 pieces of work · 4 need you                              14:32 · live
NEEDS YOU
! billing      approve ship       review passed · PR #41 checks green      2h
               vibe flow --root ~/vibe-tasks/billing status
! login-fix    approve plan       7 units, nothing built yet              35m
! orders-api   review stuck       spec stage could not run                 1d
✗ dark-mode    broken             cursor unreadable                        3d
WORKING
› search       impl 4/9           claude · 12s ago · +3 -0 · 6 unsaved
QUIET
· docs-pass    design             last work 16d ago
DONE
✓ api-keys     merged #38         vibe task archive api-keys
PR data 40s old · Ctrl-C to leave
```

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| U3 | Plan units per row | `4/9`; null without a plan | S |
| U4 | Render at 80 and 120; real width; bare `vibe` prints once; piped output unchanged | snapshots; ASCII and `NO_COLOR` | M |
| U5 | `task status --watch`, no alternate screen | pty test; a broken row does not end it | S |
| U6 | `--all`: work outside workspaces, from the project registry, in `direct[]` | main checkout and plain worktree appear | S-M |
| U7 | PR and CI via `gh`, background, 60 s cache; plain status makes no network call | fake `gh`: green, failing, merged, missing, slow | M |
| U8 | Hooks write `busy` or `waiting` per session to the state dir, no prompt text | ages out; repo untouched; never changes hook output | M |

U3-U5 make the first release. Without U8 the screen cannot say who is working now.
It is M3's unwritten exit case, so add that eval case.

## W7: simplify and compound

Order in the flow: tests green → simplify the whole diff → checks → review.

- `vibe flow simplify start` records the digest and prints changed files.
- The agent runs the host's `/simplify`, or a written fallback (reuse, dead code, needless abstraction; no behaviour change).
- `vibe flow simplify done` runs the configured check itself and writes a receipt.
- `impl→verify` and `fix→verify` require the receipt. Docs-only and lockfile-only changes are exempt.
- It proves the pass ran and the checks passed on those bytes, not that the agent looked hard.
- `vibe flow compound start|finish` does preflight, checks each declared shape change, adds the lesson, cleans artifacts and returns to `idle`. Wording and lessons stay agent judgement. It refuses if a rule file changed (D56).

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| C0 | Clear the four merged artifacts after checking promotion | pre-merge lists only `do-it-anywhere` | S |
| C1 | `requires` on edges; abort marked in the ledger | skip sequence is refused | M |
| C2 | `simplify start/done` and receipt | edit invalidates, commit does not, failing check refused | M |
| C3 | Skill text and fallback | skill lint; free probe | S |
| C4 | Honest close: `--no-facts`, late cleanup allowed, fake promotion refused | the reproduced cases become tests | M |
| C5 | `## Shape changes` section and `lesson add` | missing section warns | M |
| C6 | `compound start/finish` | killed halfway then re-run completes; rule or code edit refused | L |
| C7 | Stop gate for compound; `check-drift --pre-merge` in CI with an open-feature list | blocks once; planted artifact fails CI | S |
| C8 | Eval case `simplify-dup` | selftest | M |

Do not require ticks to close until W2 and W5 have made ticking work; no merged plan has one ticked box.
Open steps warn at verify; `compound finish` refuses them unless a reason is recorded.

## W8: autopilot groundwork

Meaning this round: any orchestrator can ask "what next?", get a full brief, record the result, park and resume.
vibe launches nothing.

| Unit | Goal | Acceptance | Size |
|---|---|---|---|
| A2 | Cursor lock waits ~2 s; doctor and errors name the lock | 8 parallel sets, no `busy` | S |
| A5 | `dispatch --task <id> [--json]`: root, plan section, write surface, check, TDD, report format; "do not move the cursor or tick" | golden brief; unknown task fails | M |
| A6 | `flow next --json`: `dispatch|verify|await_approval|answer|compound|none`, from W2's facts | one fixture per action | M |
| A7 | Orders: the session that saw the check pass ticks; plan boxes exempt from "freeze plan" | order goldens | S |
| A8 | `dispatch` and `orders` in a member worktree point to the workspace | fixture | S |
| A9 | `task park` / `task answer`, in a file beside the cursor, shown in status | park, new process, answer: same state and task | M |
| A10 | Keep `.vibe/run/` out of commits | fixture stages nothing | S |

Optional, needs a new decision: a plan-only pre-approval the maintainer gives at `vibe task start`, bound to the task, brief and base commit, single use.
It never covers shipping or strategy, is never created by an agent, and grants no push, merge or deletion.

Deferred, not dropped: `vibe go` (#270). Required before any real loop: #271 check detection, #275 leash, scripted `t0-loop`.
Workers in separate worktrees do not tick: two ticks in one task conflict on merge.

## L: one file per lesson

`docs/spec/lessons/<date>-<slug>.md`, reading both layouts during migration. It touches `vibe-spec`, `vibe-flow`, `vibe` and the skills, so it runs alone.
Acceptance: two branches adding lessons merge cleanly; `lessons-for` and the active-rules output are unchanged by the migration. Size M-L.

## E: eval gate and release

W3, W4, W7 and W8 change what agents read, so D63 wants a recorded run.
One combined run after wave 3: `own-claude-md:3 second-request:3 vague-bug:3 go-void:3` plus the new cases.
Estimate $4-7 (**paid**). Pass: loaded, first, walked and reviewed at 100%.

## Questions for the maintainer

| # | Question | Recommendation |
|---|---|---|
| 1 | Assumptions 1-4 | as listed |
| 2 | Release 0.9.1 first, and which eval set? | yes; the $6-7 set |
| 3 | Do five skills replace the `vibe go` routing in M2? | bridge: defer `vibe go`, reuse the five lines as its kinds |
| 4 | Must dismissing a blocking finding wait for you, also in quick work? | yes |
| 5 | Simplify on every code change? | yes, with the engine's exemptions |
| 6 | Register the MCP server on every host by default? | yes, with opt-out |
| 7 | Bare `vibe` shows status; `gh` calls while watching; hooks record busy/waiting? | yes to all three |
| 8 | `config` as documentation only? | yes; it is the least-proven removal |
| 9 | May a design merge before it is built? | yes, through a visible open-feature list |
| 10 | Put F0 into 0.9.1? | yes |
| 11 | May ignored files leave the review candidate? | yes |
| 12 | May lessons be written before compound? | yes, with a warning |
| 13 | One file per lesson? | yes, last |
| 14 | Plan-only pre-approval for child sessions? | not this round; bounded briefs run as quick work |
