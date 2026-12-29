# `task` from a brief to a mergeable PR — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One brief leads to a pull request that is ready to merge, and a new session continues at the right place.

**Architecture:** `task` becomes a workflow on flow's machine: four driven states and a facts file. The `vibe` crate computes the phase from facts and settles the cursor before anything reads it. `vibe task` records events and wraps flow's review and wrap-up. A skill, four references and four subagents do the work. Then `feature.*` goes.

**Tech Stack:** Rust 1.88, clap, serde_json, Markdown skills and agents, Python 3 standard library for the eval.

**Spec:** `docs/superpowers/specs/2026-12-28-task-end-to-end-design.md`

The tasks are numbered 7 to 14. Tasks 1 to 6 are the [engine plan](2026-12-29-flow-engine.md).

## Sub-sessions

| Branch | Base branch | Tasks | Must be there first | Checks before the push | The PR says |
|---|---|---|---|---|---|
| `claude/task-1-cut` | cut from `claude/task-end-to-end`; `claude/engine-3-roles` is merged in before its PR and is the PR's base | 7 | nothing to start; engine Tasks 1 to 6 for the merge, the last deletion and the PR | `task check -- --all`; `vibe flow review` | lines removed; the note to archive before upgrading; the review saw a cut diff |
| `claude/task-2-state` | `claude/task-1-cut` | 8, 9 | engine Tasks 1 to 6 and Task 7 | `task check`; `vibe flow review` | the commands and what blocks; which commands are not built yet; `feature.*` still works as before |
| `claude/task-3-review` | `claude/task-2-state` | 10, 11, 12 | the pushed base | the same | review, `finish` and the hook line; planned work still runs on `feature.*` |
| `claude/task-4-skill` | `claude/task-3-review` | 13 | the pushed base | the same, and `eval/probe` | what the skill asks and when; who ticks; takeover of old cursors; what still names `feature.*` |
| `claude/task-5-cleanup` | `claude/task-4-skill` | 14 | the pushed base | `task check -- --all`; `eval/probe`; `vibe task review` | the free walk; `feature.*` is gone; the eval case was not run |

### Rules for every sub-session

The ten rules under *Rules for every sub-session* in the [engine plan](2026-12-29-flow-engine.md) hold here too: approval quoted in the brief, one Sonnet builder at a time and test first, the session checks and ticks, `vibe flow review` before a draft PR, no merge, release or paid eval, nothing outside your tasks, a wrong plan is reported. The feature name is `task-end-to-end`. In addition:

- Build your own binary after each task that changes `flow/` or `crates/`: `cargo install --path crates/vibe`. `.agents/flow` links to `flow/`, so an old binary would read new data.
- `task-5-cleanup` works as a task itself: `vibe task start task-end-to-end "<goal>"`, then `vibe task approve` with the quoted words. Its `feature.*` states disappear while it works. If that fails, report it: it is a finding. The session, not the builder, edits every file under `docs/spec/`, because vibe stops the builder there.
- No release between `task-1-cut` and `task-5-cleanup`. After each merged part the kit is still usable: a planned feature runs on `feature.*` until Task 13 changes the routing, and a command that is not built yet says so.

### Briefs, ready to paste

```text
Goal: remove task workspaces and all code for them (vibe repository). Pure deletion, no new feature.
Branch claude/task-1-cut, cut from claude/task-end-to-end. Before the PR merge claude/engine-3-roles in; that is the PR's base.
Plan: docs/superpowers/plans/2026-12-28-task-end-to-end.md, Task 7 only. Feature name: task-end-to-end.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session" (here and in 2026-12-29-flow-engine.md), "Global Constraints"; the design.
Matters most: no command touches an existing ~/vibe-tasks folder; Git helpers that the status screen uses stay.
Matters most: leave crates/vibe/src/workspace/lessons.rs alone until that merge; engine Task 2 takes its merge code over first.
Matters most: a test goes only when its behaviour goes. Rewrite the others on plain checkouts.
Stop when: something that is not a workspace would have to go, or the merge conflicts in more than wording.
Report: PR link, commits, lines removed, literal check results, review verdict, deviations from the plan.
```

```text
Goal: vibe task records events and vibe computes the phase of a task (vibe repository).
Branch claude/task-2-state, cut from claude/task-1-cut. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-28-task-end-to-end.md, Tasks 8 and 9, in order. Feature name: task-end-to-end.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session" (here and in 2026-12-29-flow-engine.md), "Global Constraints", "Review Focus"; both designs.
Matters most: an approval never moves to another task; unknown or missing facts keep code locked.
Matters most: in a repository without vibe, design and plan are never committed or staged.
Matters most: feature.* works as before after this part, and a command that is not built yet says so.
Stop when: a refusal would lead back to itself, or a fact would have to be guessed.
Report: PR link, commits per task, literal check results, review verdict, open findings, deviations from the plan.
```

```text
Goal: a task is reviewed, brought to a PR text and finished, and hooks keep it in view (vibe repository).
Branch claude/task-3-review, cut from claude/task-2-state. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-28-task-end-to-end.md, Tasks 10 to 12, in order. Feature name: task-end-to-end.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session" (here and in 2026-12-29-flow-engine.md), "Global Constraints", "Review Focus"; both designs.
Matters most: verdicts come from the engine; count rounds as written, each more round needs new words.
Matters most: every reader of the cursor settles it first through one function; test each with a stale cursor.
Matters most: finish is one run that can be interrupted at any point; every refusal prints a way out, and a test runs it.
Stop when: a refusal would lead back to itself, or a fact would have to be guessed.
Report: PR link, commits per task, literal check results, review verdict, open findings, deviations from the plan.
```

```text
Goal: the task skill, its references, four agents and routing by layer (vibe repository).
Branch claude/task-4-skill, cut from claude/task-3-review. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-28-task-end-to-end.md, Task 13 only. Feature name: task-end-to-end.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session" (here and in 2026-12-29-flow-engine.md), "Global Constraints"; the design; vibe/SKILL.md.
Matters most: one approval only; the table of Superpowers overrides goes into the skill whole.
Matters most: the outline holds the rules; invent none. Every command in the text exists and runs.
Matters most: skills name Superpowers "when installed" and always carry the fallback.
Stop when: a rule in the outline contradicts what a command does.
Report: PR link, commits, literal check results, your stranger's walk through the skill, review verdict, deviations.
```

```text
Goal: feature.* goes, one free test walks a whole task, and the eval case exists (vibe repository).
Branch claude/task-5-cleanup, cut from claude/task-4-skill. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-28-task-end-to-end.md, Task 14 only. Work as a vibe task: vibe task start task-end-to-end "<goal>".
The maintainer approved this plan: "<words, filled in by the planning session>".
After start, run vibe task approve with those words; until then code is locked.
You, not the builder, edit docs/spec/. docs/spec/tech.md comes last, in task.pr, before finish.
Read first: AGENTS.md; in the plan "Rules for every sub-session" (here and in 2026-12-29-flow-engine.md), "Global Constraints", "Review Focus"; both designs.
Matters most: the walk uses public commands only and never writes a state file. Break it on purpose and show it turn red.
Matters most: an old cursor at feature.* still leads somewhere after the states are gone.
Stop when: deleting feature.* would weaken a gate of quick or strategy. Do not run eval/run: it costs money.
Report: PR link, commits, literal check results, the three red runs, review verdict, every leftover "Planned" line.
```

## Global Constraints

- **No new dependency, no new crate.** The `vibe` crate has `clap` and `serde_json`, no `serde`. Only it knows what a task is; `vibe-flow` and `vibe-spec` never do.
- **One state machine.** Nobody sets a phase. There is no second state system.
- **What blocks** is the table *What blocks, and the way out* in the design, nothing else. A refusal changes nothing, exits 1 and prints `refused: <why>` and `next: <way out>`. Everything else warns and shows as an open point in the PR text.
- **Exit codes:** 0 done, 1 refused or findings, 2 usage, 3 could not tell.
- **Unknown is never zero, clean or done.** With an unknown phase, code stays locked.
- **vibe never touches an existing `~/vibe-tasks` folder.** It only prints commands.
- **In a repository without vibe** (`has_adopted` is false) design and plan are never committed, staged or removed.
- No paid eval. `eval/selftest.py` and `eval/probe` are free.
- Tests set their own `VIBE_STORE` and `VIBE_STATE` and unset `CLAUDE_PROJECT_DIR`.
- Orders: at most 400 bytes each, 275 on average. House rules at most 300 words. The managed `AGENTS.md` block at most 200 words.
- Commit subjects have at most 50 characters. Never `git add -A`, never force-push.

## Review Focus

1. A change ships its own `.vibe/run/task/<slug>.json` in Git, with an approval inside. It must not count. (Task 8: `a_facts_file_that_git_tracks_is_refused`)
2. The agent works in a linked worktree while `CLAUDE_PROJECT_DIR` names the main checkout. Task, review and hook line belong to the worktree. (Task 9: `a_worktree_has_its_own_task`; Task 12: `the_line_follows_the_worktree`)
3. A reader of the cursor forgets to settle it, so two truths return. (Task 12: `every_entry_point_settles_a_stale_cursor`)
4. `finish` is interrupted between the lesson and the end. Run again, it must complete and add the lesson once. (Task 11: `an_interrupted_finish_completes`)
5. An agent in a guest repository commits the plan with `git add docs`. (Task 9: `start_hides_the_documents_from_git`; Task 10: `pr_warns_about_committed_documents`)

---

### Task 7: Cut the workspaces

**Files:**
- Create: `crates/vibe/src/git.rs`, `crates/vibe/src/board/ledger.rs`, `crates/vibe/src/old_workspaces.rs`
- Delete: `tasks/checks.md`, `crates/vibe/src/workspace/`, `crates/vibe/tests/task_*.rs`, `crates/vibe/tests/e2e_task.rs`, `contracts/task-status.schema.json`, `contracts/fixtures/task-status/`
- Modify: `crates/vibe/src/{lib.rs:21,main.rs (the `task` commands from line 262 on and their dispatch),cmd/task.rs,cmd/board.rs,cmd/doctor.rs:79-113,paths.rs,flow.rs,tooling.rs:124,reflect/checks.rs}`, `crates/vibe/build.rs:104`, `board/{places,facts,rows,screen,keys,view}.rs`; `crates/vibe-flow/src/{cursor.rs:80-110,inject.rs:90,cmd/state.rs:29,status.rs:354,cmd/compound.rs:424}`; `crates/vibe-spec/src/mcp.rs:23`
- Docs: `README.md:150-192,262`, `docs/cli.md` (*Tasks*, *Status*, *What ships*, *Instruction delivery*), `tasks/{SKILL,README}.md`, `vibe/SKILL.md:59-93`, `vibe/reference/tools.md:41,72-73`, `flow/SKILL.md:27-28`, `quick/SKILL.md:26-27`, `config/SKILL.md:27`, `flow/gsd.md:28`, `docs/brand/metadata.md:5`, `scripts/brand/render.py:265`, `CHANGELOG.md`
- Test: `crates/vibe/tests/{board_places,board_status,cmd_doctor,cli_surface,cmd_reflect,contracts,docs_truth,payload}.rs`, `common/ws.rs`, `crates/vibe-flow/tests/{cli.rs:709-760,compound.rs:484}`, `crates/vibe-spec/tests/mcp.rs:2915`

**Interfaces — produces:**

```rust
// git.rs: moved unchanged — run, run_within, output_within, output_by, worktrees, worktrees_within,
// path_from_git, is_repo, toplevel, head_branch, common_from_files, PROBE_LIMIT, tests::{hang, init_repo}
// board/ledger.rs: moved unchanged with their tests — Ledger, ledger, parse_ts, now_secs
// old_workspaces.rs — doctor lines; empty when there is no workspaces.json
pub fn lines(store: &Path) -> Vec<String>;
```

- **Keep** `workspace_graph.rs` and `tests/workspace/` (Cargo crate edges), `hookengine/worktree.rs`, `review --worktree`, `simplify --worktree`, and `Fx` in `common/ws.rs`.
- **`workspace/lessons.rs` goes last.** It holds the only merge of the lessons library with a repository's lessons (D42). Engine Task 2 takes that over into `vibe-spec`. Until `claude/engine-3-roles` is merged in, leave the file and its tests where they are (`#[allow(dead_code)]` on the `mod` line, because its caller goes); delete them, and with them the `workspace` module, in step 10.
- `Kind::Workspace` goes from the board. A member worktree is an ordinary checkout again.
- **Checks of `vibe reflect`:** the three rows of `tasks/checks.md` are about workspaces. The file goes, with `task` in `FILES`, `list_first`, `stays_inside`, `workspace()` and its arm in `in_spec_root`, and `remove`, `archive` in `changes`. 15 rows are left (9 code, 6 model). Task 13 writes the file again. About ten tests use `task.stays-inside` only to see how a write is read (`cd`, `sed`, `git`, `mkdir`, scratch files, `~`). Keep them: they assert on `edits` and `touched` of an `Item`. `cmd_reflect.rs:168,189` uses `vibe.right-workflow` in place of `task.workspace-missing`.
- Until Task 9, `vibe task` prints `no task here` and exits 0, and `tasks/SKILL.md` says `Task is being rebuilt. For planned work load flow.`

Doctor text, one block per folder that still exists. An unreadable `workspaces.json` gives `old task folders: cannot read <path>: <why>`. These lines never change the exit code. A code comment says: remove in the release after the next one.

```text
old task folder /home/u/vibe-tasks/login-fix (vibe no longer manages it)
  its spec/, docs/superpowers/ and brief.md are in no Git repository: copy what you need
  then: git -C /code/api worktree remove /home/u/vibe-tasks/login-fix/api
```

- [ ] **Step 1: Write failing tests** in `cmd_doctor.rs`: `old_task_folders_are_listed_and_left_alone` (same files before and after; the printed command removes the worktree); `a_folder_that_is_gone_is_not_listed`; `an_unreadable_registry_is_named`. In `board_places.rs`: `an_old_workspaces_file_changes_nothing_on_the_screen`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test cmd_doctor --test board_places`. Expected: the new tests fail.
- [ ] **Step 3: Move** the kept Git and ledger code first, build, then delete all but `workspace/lessons.rs`. Let the compiler list the callers.
- [ ] **Step 4: Rewrite the tests** that used a workspace only as a fixture, those in `reflect/checks.rs` included. In `contracts.rs` remove the `task-status` row, `TASK` and its planted defects.
- [ ] **Step 5: Clean the texts.** `mcp.rs:23` loses `(a task workspace: its root)`; its test becomes `the_introduction_names_no_workspace`. `no_git` in `compound.rs` keeps `The design and plan stay where they are.` and loses the workspace sentences. `task_to_pr_installed_router_keeps_standalone_routes` in `payload.rs` loses its store-path checks, and its table ends at the next blank line. The `docs_truth.rs` floors of `tasks/SKILL.md` and `tasks/README.md` go to 1.
- [ ] **Step 6: Write the changelog,** first line under *Removed*: **Before you upgrade, run `vibe task archive <id>` for every task folder you still need.** Their design, plan and brief are in no Git repository. The upgrade deletes nothing; `vibe doctor` lists the folders for one release.
- [ ] **Step 7: Check** `grep -rniE "vibe-tasks|task workspace|workspaces\.json|task (list|archive|remove)" --include='*.rs' --include='*.md' --include='*.py' crates tasks vibe flow quick config README.md docs/*.md scripts`. Expected: only `old_workspaces.rs`, its tests and, until step 10, `workspace/lessons.rs`.
- [ ] **Step 8: Run** `task check -- --all`. Expected: pass.
- [ ] **Step 9: Commit** `feat(task)!: remove task workspaces`
- [ ] **Step 10: Merge** `origin/claude/engine-3-roles` into this branch. Then check that `lessons-for` merges the library (`cargo test --locked -p vibe-spec --test lessons` passes), delete `workspace/lessons.rs` and the module, run step 8 again. **Commit** `refactor(task): drop the old lessons merge`

### Task 8: States, facts and phase

**Files:**
- Create: `crates/vibe/src/task/{mod,facts,phase,settle}.rs`
- Modify: `flow/state-machine.json`, `flow/content/policy.json`, `flow/SKILL.md` (state table), `tasks/SKILL.md` (four order blocks), `flow/reference/templates/AGENTS.md` and `AGENTS.md` (rendered write rules), `crates/vibe/src/lib.rs`, `cmd/flow.rs`, `docs/spec/tech/cli/cli-remembered-folders.md`
- Test: `crates/vibe/tests/task_phase.rs` (new), `crates/vibe/tests/common/task.rs` (new helper: repository, stores, fake reviewer, a two-task plan), `crates/vibe-flow/tests/{state_machine,policy,gate}.rs`, `machine.rs` unit counts, goldens in `fixtures/conductor/` and `tests/behaviour/flow.txt`

**Interfaces — consumes:** engine `run_home`, `has_adopted`, `FlowPaths::{shipped, with_cursor}`, `drive`, `feature_files`, and `plan_progress` that exists today. **Produces:**

```rust
// task/facts.rs
pub struct Words { pub text: String, pub at: String }
pub struct Approval { pub words: Option<Words>, /** `None` in `words`: taken over from an old gate. */ pub waived: bool, pub titles: Vec<String> }
/// Your words for a review without a clear pass, tied to one state of the code or to its checks.
pub struct Accepted { pub words: Words, pub run: Option<String>, pub code: String, pub reason: Option<String>, pub checks: Vec<String> }
pub struct Numbered { pub n: u32, pub run: String, pub id: String, pub severity: String, pub place: String, pub summary: String }
pub struct Overruled { pub n: u32, pub id: String, pub why: String, pub at: String }
pub struct Mark { pub code: String, pub at: String }
pub enum EndKind { Finished, Dropped }
pub struct End { pub kind: EndKind, pub why: Option<String>, /** The lesson's title, or why there is none. */ pub lesson: Option<String>, pub at: String }
pub struct Facts {
    pub slug: String, pub goal: String, pub branch: String,
    pub approval: Option<Approval>, pub accepted: Option<Accepted>, /** One more fix round, for the failed review it names. */ pub more_rounds: Option<(Words, String)>,
    pub findings: Vec<Numbered>, pub overruled: Vec<Overruled>, pub notes: Vec<Words>,
    pub pr: Option<Mark>, /** `finish` closed the documents once. It stays after reopening. */ pub closed: bool,
    pub end: Option<End>, pub created: String, pub updated: String,
}
pub struct Home { pub checkout: PathBuf, pub dir: PathBuf }
/// The checkout is the first folder from `cwd` upwards that holds `.git`. `CLAUDE_PROJECT_DIR` is not asked.
pub fn home(cwd: &Path, env: &Env) -> Result<Home, String>;
pub fn read(home: &Home, slug: &str) -> Result<Option<Facts>, String>;
/// The newest ended task of this branch.
pub fn last_ended(home: &Home, branch: &str) -> Result<Option<Facts>, String>;
pub fn update<T>(home: &Home, slug: &str, change: impl FnOnce(&mut Option<Facts>) -> Result<T, String>) -> Result<T, String>;
// task/phase.rs — pure
pub enum Phase { Planning, Building, Reviewing, Pr }
pub enum Plan { None, NoSteps, Steps { titles: Vec<String>, done: usize, total: usize } }
pub fn phase(facts: &Facts, plan: &Plan) -> Phase;
// task/settle.rs — the one function every reader of the cursor uses
pub enum View { NoTask, Elsewhere { slug: String, branch: String }, Here { facts: Box<Facts>, plan: Plan, phase: Phase }, Unknown { slug: String, why: String } }
pub struct Settled { pub view: View, /** Use these paths from here on. */ pub paths: FlowPaths, pub warning: Option<String> }
pub fn settle(home: &Home, env: &Env) -> Settled;
/// The same without a write, for the status screen.
pub fn look(home: &Home, env: &Env) -> Settled;
```

**Machine data.** `driver` is `vibe task`, `skill` is `task`.

| State | Role | `next` besides `idle` |
|---|---|---|
| `task.planning` | `plan` | `building`, `reviewing` |
| `task.building` | `build` | `planning`, `reviewing` |
| `task.reviewing` | `verify` | `planning`, `building`, `pr` |
| `task.pr` | `close` | `planning`, `building`, `reviewing` |

- `idle.next` gets `task.planning`. Gates: both edges out of `task.planning`, `human approves plan`. The review on `reviewing>pr` is checked by `vibe task pr`; it is not in `requires`, because a task that returns after a tick is not asked twice. No state writes a receipt, so there is no Stop gate for a task.
- `compound` and the "skipped wrap-up" line must ignore driven states, although `task.pr` has the role `close`.

**Write rules:** a new first glob rule `task-code`, match `@code`, one arm: `task.planning`, `block`, `the plan is not approved yet; show it, then: vibe task approve "<the user's words>"`. A literal rule `ignore-file`, match `.gitignore`, allows every state: `start` asks for that edit while the task is in planning. `task.pr` joins `allow` for both lessons rules and `warn` for both root-spec rules, like `feature.compound`. `task.building`, `task.reviewing`, `task.pr` join `allow` in `src-tests`.

**Orders,** in `tasks/SKILL.md`, each at most 230 bytes, so the average stays below 275:

```text
planning:  skill=task · no code yet · task-explorer → task-planner → plan-reviewer · read reference/plan.md · accept: the user said yes → vibe task approve "<their words>"
building:  skill=task · one task-builder at a time, test first · read reference/build.md · accept: you saw each task's check pass, every step is ticked · next: vibe task
reviewing: skill=task · vibe flow simplify → checks → vibe task review · read reference/review.md · accept: exit 0 · next: vibe task pr
pr:        skill=task · push, draft PR, wait, answer · read reference/pr.md · accept: green and quiet → vibe task finish --lesson <file> | --no-lesson "<why>", reflect
```

**Facts file:** `<run home>/task/<slug>.json`, `{"v":1, …}`. Writes take `task.lock` in that folder (2 seconds, then name the file), then `write_atomic`. The slug has small letters and digits in words joined by single `-`, at most 63 characters. State that does not count is an error with a way out:

| State | Text |
|---|---|
| another `v`, broken JSON, a link | `cannot read <file>: <why>` · `next: mv <file> <file>.broken, then: vibe task start <slug> "<goal>"` |
| Git tracks the file | `Git tracks <file>, so it may have come with the change` · `next: git rm -f <file>, commit, then: vibe task start <slug> "<goal>"` |

**Phase,** first match: no approval, no plan, no steps, or titles that differ from the approved ones without a waiver: planning. Open steps and not `closed`: building. `pr` mark: pr. Else reviewing. A `closed` task has its approval and no open steps, whatever is on disk.

**Settling:**
- The active task is the cursor's: state `task.*`, feature = slug. At `idle` nothing is active and nothing is written, also when open facts exist.
- `Here`: compute the phase, `drive` the cursor there with `approved` from the facts. If the write fails, return paths `with_cursor` on the computed phase and a warning.
- `Unknown` (facts or plan unreadable): paths `with_cursor` on `task.planning`, so code stays locked. Nothing is written.
- A cursor at `task.*` without a facts file is `Unknown` too: `next: vibe task start <slug> "<goal>"`. It is never `NoTask`, else a stale `task.building` would leave code open.
- `Elsewhere` (the facts name another branch): write nothing, paths `with_cursor` on `idle`, so the task's rules do not hold on other branches.
- An ended task whose cursor is still at `task.*` (interrupted end): drive to `idle`.
- The plan is read with `plan_progress`, which runs no Git. `settle` runs no Git except the one check for a tracked facts file, and only when a facts file exists.
- `cmd/flow.rs` settles before it calls the engine and before it asks if the flow was busy (`was_busy`), for the `--root` of the call, and notes the folder for the status screen when the cursor moved. `state set idle` skips the settling; it still starts `vibe reflect`, also when it only sets a task aside. When another workflow starts and overwrites the cursor of a task that belongs to another branch, it prints `set aside: <slug>; resume with: vibe task start <slug>`.

- [ ] **Step 1: Write failing unit tests** in `phase.rs` as one table: every row of the design's phase table; changed titles with and without a waiver; `closed` with open steps and with no plan on disk; pr mark with an unticked step (building) and ticked again (pr).
- [ ] **Step 2: Write failing tests** in `task_phase.rs` (facts are written through `facts::update`): `a_tick_moves_the_cursor`; `a_stale_cursor_does_not_lie` (planted at `task.pr` while steps are open: `vibe flow status`, `orders` and `policy decide src/a.rs` answer for building); `a_cursor_that_cannot_be_written_still_answers`; `an_unknown_fact_keeps_code_locked` (broken facts, unreadable plan: `lib/a.rb` is blocked); `missing_facts_keep_code_locked`; `the_ignore_file_is_open_in_planning`; `a_move_elsewhere_names_the_task_it_sets_aside`; `another_branch_is_left_alone`; `idle_sets_the_task_aside`; `an_interrupted_end_goes_idle`; `a_facts_file_that_git_tracks_is_refused` and `broken_facts_name_a_way_out` (run it); `two_updates_both_land`; `state_set_names_vibe_task`; `an_old_repository_machine_gets_the_task_states` (fixture `machine-0.10`).
- [ ] **Step 3: Change the pinned numbers:** 17 states, their edges, 5 gates; the state table in `flow/SKILL.md`; `every_state_has_orders_that_follow_the_machine` accepts `vibe task approve` in place of `confirm` for driven states. `frozen-answers.json` keeps its 13 states unchanged.
- [ ] **Step 4: Run** `cargo test --locked -p vibe-flow; cargo test --locked -p vibe --test task_phase`. Expected: fail.
- [ ] **Step 5: Implement.** Render the write rules into both `AGENTS.md` files with the existing command (`vibe flow render agents-md --write`).
- [ ] **Step 6: Run** the commands of step 4 and `bash scripts/check.sh docs`. Expected: pass. Remove the `**Planned**` line in `cli-remembered-folders.md`.
- [ ] **Step 7: Commit** `feat(task): work out the phase from facts`

### Task 9: `start`, `approve`, `note`, `drop`, status, takeover, `spec tick`

**Files:**
- Create: `crates/vibe/src/task/{commands,render,takeover}.rs`
- Modify: `crates/vibe/src/reflect/checks.rs`, `crates/vibe/src/cmd/{task,spec}.rs`, `crates/vibe/src/main.rs`, `crates/vibe/src/ui/mod.rs:44-52`, `crates/vibe-spec/src/cli.rs` (`Tick`), `docs/cli.md`, `README.md`, `docs/spec/tech/cli/cli-binary.md`, `docs/spec/tech/spec/spec-feature-tools.md`, `docs/spec/parts/cli/cli.md`
- Test: `crates/vibe/tests/task_cli.rs` (new), `crates/vibe-spec/tests/feature_tools.rs`, `crates/vibe/tests/cli_surface.rs`

**Interfaces — produces:**

```rust
// task/commands.rs
pub enum Answer { Done(String), Refused { why: String, next: Vec<String> }, Usage(String), Unknown(String) }
pub fn start(home: &Home, env: &Env, slug: &str, goal: Option<&str>) -> Answer;
pub fn approve(home: &Home, env: &Env, words: &str) -> Answer;
pub fn note(home: &Home, env: &Env, text: &str) -> Answer;
pub fn drop(home: &Home, env: &Env, why: &str) -> Answer;
// task/render.rs
pub fn status(settled: &Settled, env: &Env) -> (u8, String);
pub fn status_json(settled: &Settled, env: &Env) -> (u8, serde_json::Value);
// task/takeover.rs — a cursor at `feature.*` becomes facts
pub fn take_over(home: &Home, env: &Env) -> Result<Option<Facts>, String>;
```

**`start <slug> "<goal>"`**
- Refused on the default branch (target of `origin/HEAD`, else `main` or `master`; never guessed from other names) and on no branch: `next: git switch -c task/<slug>`.
- Refused beside another task or flow that is not idle: `next: vibe flow state set idle` (sets it aside), or finish or drop it, or another worktree. The same slug resumes, also when only its cursor is left without facts; it is never "beside another task". Its goal may be left out, and a new one replaces it.
- An ended task on this branch opens again: `end` goes, everything else stays, approval, pr mark and `closed` included. A plan that is closed in history (`feature_files`) also sets `closed`, after a lost container.
- **The slug belongs to another branch.** Open facts move to this branch, and vibe says `csv-export moved here from task/csv-export` (a renamed or new branch). Ended facts are renamed to `<slug>.<ended-at as digits>.json`, and a new task starts without approval, pr mark or `closed`. An old approval never opens code for new work.
- A plan on disk without facts: `the plan is here, 3 of 6 steps done; the approval was not recorded here, ask once more`.
- **Without vibe** (`has_adopted` is false): add `/docs/superpowers/` to the file that `git rev-parse --git-path info/exclude` names, once, unless Git already ignores that folder. Resolve a relative answer against the checkout. Say `design and plan stay local: docs/superpowers/ is in .git/info/exclude`. Files that the repository tracks there stay tracked.
- With vibe, but Git does not ignore `.vibe/run/`: say `add .vibe/run/ to .gitignore`.

**`approve "<words>"`** answers the first open question and prints which:
1. The plan is not approved: with steps, record the words and the task titles (`approved: the plan, 6 steps`). Without any plan it is a waiver (`approved in advance: later changes of the plan need no new yes`). A plan without steps: refused, `the plan has no steps yet`.
2. The fix rounds are used up: one more round, no more; sets `more_rounds` to your words and the run that failed last.
3. The latest review of this code waits for checks only a person can do: record reason and checks.
4. The latest review of this code could not run: go on without one, for exactly this code.

Else refused: `nothing waits for the user`, `next: vibe task`. Empty words are a usage error. Questions 2 to 4 come in Task 10.

**Status** prints the block of the design: `task`, `goal`, `plan`, `review`, `pr`, `next`. Without a task: `no task here; start one: vibe task start <slug> "<goal>"`; one that was set aside is named with its `start`. A task that ended on this branch prints what is left: `commit, push, wait for green CI, mark the pull request ready`, and `red CI or a comment: vibe task start <slug>`. It exits 0, or 3 when a value is `unknown (<why>)`. On another branch: `this task belongs to task/csv-export` and `next: git switch task/csv-export`, `or: vibe task start csv-export` to continue it here. Until Task 10 the lines `review` and `pr` say `not yet`.

| Phase and facts | `next` |
|---|---|
| no plan | `write the design, then the plan, in docs/superpowers/` |
| plan, no approval | `show the plan, then: vibe task approve "<the user's words>"` |
| building | `Task 2, step 3: <text>` |
| reviewing, until Task 10 | `vibe flow simplify`, then `vibe flow review --feature <slug>` |

**Not built yet.** This part must leave a usable kit behind. `review`, `overrule`, `pr` and `finish` are known commands that change nothing, exit 1 and say what to do meanwhile:

| Command | Text |
|---|---|
| `review`, `overrule` | `vibe task review is not built yet` · `next: vibe flow review --feature <slug>` |
| `pr` | `vibe task pr is not built yet` · `next: write the pull request text by hand` |
| `finish` | `vibe task finish is not built yet` · `next: vibe spec promote <slug> --done, then: vibe flow state set idle` |

`tasks/SKILL.md` keeps sending planned work to `flow`, and a cursor at `feature.*` keeps working: `vibe task` prints `flow feature.impl is active` and `next: vibe flow status`. The takeover below is built and tested here through `take_over`, but `vibe task` calls it only from Task 13 on, together with the new routing. Before that it would push running `feature.*` work to a skill that is not written yet.

**Takeover.** `vibe task` on a cursor at `feature.*`: slug = feature, branch = the current one, goal = the plan's `**Goal:**` line, else its title. An event in the ledger that left `feature.plan` with `confirm: true` for this feature counts as approval, `words: None`, shown as `approved at the old gate, words not kept`. The review runs again. Without a feature name: `next: vibe task start <slug> "<goal>"`. It reads `feature_files`, sets `closed` as `start` does, and records the current task titles with the old approval, else that approval would not match the plan. On the default branch or on no branch it refuses like `start`: `next: git switch -c task/<slug>, then: vibe task`. Only `vibe task` commands take over; hooks say `run: vibe task`.

**`vibe spec tick <feature> <task> <step> [--undo]`:** `1` means `Task 1`; a full id works too. It uses the code of `spec_tick`, needs no revision, prints the text it ticked and the next open step. `vibe spec` settles the task after a tick.

**Help:** `vibe --help` shows `INFRASTRUCTURE spec, flow`, `WORKFLOWS task`, `SETUP install, uninstall, doctor, config`, `OVERVIEW status, reflect`. `review` is hidden there and still works. In skills and docs `vibe review` becomes `vibe flow review`.

**`vibe reflect` knows a task by its commands,** because nobody sets a `task.*` state by hand. In `reflect/checks.rs`:
- `states()` also yields `task.*` for `vibe task start`, `approve`, `note`, `review`, `overrule`, `pr`, `finish` and `drop`. `workflow` gets the family `task.` and the skill `task`; `workflow_skill` expects the skill `task`; `changes` counts those commands.
- `sets_state` accepts `vibe task start` for an opening at `task.*`, so that the work starts at that call and not at the ledger's later time stamp.
- The family `feature.*` stays, in one work beside `task.*` after a takeover.

- [ ] **Step 1: Write failing tests** in `task_cli.rs`: `a_task_from_start_to_building`; `start_refuses_the_default_branch` and `no_branch` (run the way out, then it starts); `start_beside_other_work_names_three_ways`; `the_same_slug_resumes`; `an_ended_task_opens_again`; `open_facts_move_to_a_new_branch` and `a_renamed_branch_keeps_its_task`; `an_ended_slug_on_another_branch_starts_without_approval` (code is locked); `missing_facts_are_started_again`; `commands_that_are_not_built_say_so`; `a_plan_without_facts_asks_once_more`; `start_hides_the_documents_from_git` (guest: `git status --porcelain` is empty with both files on disk, `git add docs` adds nothing, two starts leave one line, a linked worktree works, a file the repository tracks there stays tracked); `an_adopted_repository_keeps_its_exclude_file`; `a_worktree_has_its_own_task`; `words_in_advance_are_a_waiver`; `changed_titles_ask_again_but_ticks_do_not`; `nothing_to_approve_is_refused`; `drop_keeps_branch_and_plan`; `what_cannot_be_read_is_unknown` (exit 3); `on_another_branch_it_names_the_branch`.
- [ ] **Step 2: Write failing tests** for `take_over`: `a_feature_cursor_becomes_facts` for each of the five states, with and without the old `confirm`, and without a feature name; `the_old_approval_fits_the_plan`; `a_closed_plan_at_compound_is_not_planning`; `no_takeover_on_the_default_branch` (then the way out works). With the binary: `a_feature_cursor_keeps_working`.
- [ ] **Step 3: Write failing tests** `tick_needs_no_revision`, `undo_unticks`, `a_wrong_step_lists_the_steps` in `feature_tools.rs`; `help_groups_by_layer` and the verb list in `cli_surface.rs`; `a_task_is_known_by_its_commands` and `task_work_starts_at_the_start_call` in `reflect/checks.rs` and `cmd_reflect.rs`.
- [ ] **Step 4: Run** `cargo test --locked -p vibe --lib --test task_cli --test cli_surface --test cmd_reflect; cargo test --locked -p vibe-spec --test feature_tools`. Expected: fail.
- [ ] **Step 5: Implement.** User text goes to the terminal through `vibe_flow::hook::diagnostic_value` (make it `pub`), so it cannot start a line of its own.
- [ ] **Step 6: Update docs.** Remove the `**Planned**` lines in `cli-binary.md`, `spec-feature-tools.md` and `parts/cli/cli.md`.
- [ ] **Step 7: Run** the commands of step 4 and `bash scripts/check.sh docs`. Expected: pass.
- [ ] **Step 8: Commit** `feat(task): start, approve and show a task`

### Task 10: `review`, `overrule`, `pr`

**Files:**
- Create: `crates/vibe/src/task/{review,pr_text}.rs`
- Modify: `crates/vibe/src/cmd/task.rs`, `main.rs`, `task/{commands,render}.rs`, `docs/spec/tech/flow-review-summary.md`
- Test: `crates/vibe/tests/task_review.rs` (new)

**Interfaces — consumes:** engine `standing`, `latest_run`, `running`, `result_of`, `failed_in_a_row`, `code_identity`, `is_current`, `last_check`, `summary::prose`; today's `Store::dismiss`, `pr::render`, `summary::read_parts`. **Produces:**

```rust
/// What `pr` and `finish` ask. `Clear` also when the findings are overruled or your words accept the code.
pub enum ReviewState { None, Old { why: String }, Running(String), Open(Vec<Numbered>), Person { reason: String, checks: Vec<String> }, CouldNotRun(String), Clear }
pub struct Rounds { pub used: usize, pub limit: usize }
pub fn state(home: &Home, paths: &FlowPaths, facts: &Facts) -> Result<(ReviewState, Rounds), String>;
pub fn review(home: &Home, env: &Env, host: Option<&str>) -> Answer;
pub fn overrule(home: &Home, env: &Env, n: u32, why: &str) -> Answer;
pub fn pr(home: &Home, env: &Env) -> Answer;
```

**`review [--host <id>]`**
- Refused without an approval, on the default branch, and for a 4th fix round (`next: ask the user, then: vibe task approve "<their words>"`, or `vibe task overrule <n> "<why>"`).
- A clear review of this code: print it, exit 0, start nothing. Open findings and the same code: print them, exit 1, `nothing changed since this review`, with the two ways on. A review of this code that still runs: wait for it.
- Else run `vibe flow --root <checkout> review --feature <slug> --continue` in this process. **`--continue` is always passed:** the engine stops after 5 automatic runs per feature, and vibe counts the rounds itself.
- New findings get the next number. A finding with an id that has a number keeps it. Exit 0 clear, 1 findings, 3 could not run or needs a person.
- **Rounds.** `failed_in_a_row(slug, overruled)`. The first failed review is no fix round: `used = count - 1`. With changed code a review is refused from `used` 3 on, unless `more_rounds` names the run in `newest`. So your words allow exactly one more round: when that one fails too, `newest` is another run, and vibe asks again. A clear review sets the count to 0. `limit` is 3, or `used + 1` while your words are unused, so the status says `fix rounds used 3 of 4`.

**`overrule <n> "<why>"`** needs a known number, else exit 2 with the list. It records the reason and calls `Store::dismiss`, so the next fresh reviewer hears it. If nothing is open then, the review is clear without another run. A person's check or a stage that never ran stays open.

**`approve`** learns the questions 2 to 4 here. **Status** gets its `review` and `pr` lines and these rows for `next`:

| Phase and facts | `next` |
|---|---|
| reviewing, no review of this code | `vibe flow simplify` when no pass is current, then `vibe task review` |
| open findings | `fix, commit, then: vibe task review` and `or: vibe task overrule <n> "<why>"` |
| rounds used up, person needed, could not run | `ask the user, then: vibe task approve "<their words>"` |
| clear review, no pr mark | `vibe task pr` |
| pr | `push, wait for checks and comments; when green and quiet: vibe task finish --lesson <file> \| --no-lesson "<why>"`, and the gaps that `finish` would report |

**Accepted words** count for the same code. For a person's check they also count later when the reason is the same and every check was among the accepted ones, word for word.

**`pr`** is refused unless the state is `Clear`. Text: `refused: src/export.rs changed after the last review`, `next: vibe task review`. It sets the pr mark, prints the text on stdout and warnings on stderr. For a task that ended on this branch it prints the text again and records nothing.
- Warnings, which also stand under *How it was checked*: open plan steps, no current simplify pass, uncommitted files.
- Without vibe, when a commit in `<branch base>..HEAD` holds this task's design or plan: `design or plan is in a commit of this branch: <files>; take it out before you push`. Only on stderr.

Sections of the text; an empty one is left out, except *How it was checked*:

| Heading | Content |
|---|---|
| `## Overruled review findings` | first when there are any: `- <summary>: <reason>` |
| `## Goal` | the goal |
| `## What was built` | `did` and points of the latest review, else the plan's task titles |
| `## How it was checked` | the check of the simplify pass; `Independent review: passed`, or `accepted without a clear pass: <reason>`; the open points |
| `## Decisions and assumptions` | the notes, then the lesson's title or why there is none, once `finish` ran |
| `## Flow` | the mermaid section of the newest `--diagram` run for `HEAD`; if it cannot be shown, leave it out and say why on stderr |

Every recorded or reviewer text goes through `summary::prose`. The text never holds approval words, a local path or a store path.

- [ ] **Step 1: Write failing tests:** `a_review_gives_numbers_that_stay`; `the_same_code_is_not_reviewed_twice`; `continue_is_always_passed` (seven runs of one feature); `a_fourth_fix_round_asks`; `each_further_round_needs_new_words`; `a_clear_review_sets_the_count_back`; `the_status_block_matches_the_design` (golden); `a_merge_after_a_clear_review_is_no_fix_round`; `overruling_the_last_finding_clears_it`; `the_next_reviewer_hears_the_reason` (prompt of the fake host); `a_stage_that_never_ran_is_not_cleared`; `words_for_a_check_count_again` and `a_new_check_asks_again`; `going_on_without_a_review_holds_for_this_code_only`; `review_is_refused_before_approval`; `a_plain_flow_review_counts_too`.
- [ ] **Step 2: Write failing tests** for `pr`: `pr_needs_a_clear_review` (none, old, open, person, could not run; each way out works); `a_tick_does_not_ask_twice`; `overruled_findings_come_first`; `open_points_are_shown`; `no_private_text_leaks`; `markdown_in_a_note_stays_text`; `a_missing_chart_is_explained`; `pr_warns_about_committed_documents` (guest, forced with `git add -f`; no warning in an adopted repository).
- [ ] **Step 3: Run** `cargo test --locked -p vibe --test task_review`. Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** the same command and `cargo test --locked -p vibe --test task_cli`. Expected: pass. Remove the `**Planned**` line in `flow-review-summary.md`.
- [ ] **Step 6: Commit** `feat(task): review, overrule and print the PR`

### Task 11: `finish`, the lesson, and reopening

**Files:**
- Create: `crates/vibe/src/task/finish.rs`
- Modify: `crates/vibe/src/cmd/flow.rs` (`reflect`), `crates/vibe/src/reflect/checks.rs` (`wraps_up`), `crates/vibe-flow/src/wrap_up.rs`, `cmd/compound.rs:640-940`, `cmd/state.rs:93` (`finish`), `crates/vibe/src/cmd/task.rs`, `main.rs`, `task/render.rs`, `docs/spec/tech/cli/cli-task.md`, `docs/spec/tech/cli.md`
- Test: `crates/vibe/tests/task_finish.rs` (new), `crates/vibe-flow/tests/compound.rs`

**Interfaces — consumes:** Task 10 `state`; engine `gaps` (base `None`), `declares_none`, `close_feature`, `lessons_library`, `feature_files`. **Produces:**

```rust
// vibe-flow/src/wrap_up.rs: moved out of compound.rs, which uses it too
pub struct Lesson { pub heading: String, pub text: String }
pub fn read_lesson(from: &Path) -> Result<Lesson, String>;   // a file, or `-`
/// Lesson and active rules together, all or none. The same lesson is added once. One line per write.
pub fn record(paths: &FlowPaths, lesson: Option<(&Lesson, &Path)>, render_rules: bool) -> Result<Vec<String>, String>;
/// To `idle`, with the wrap-up on the ledger event, as `compound` writes it.
pub fn end(paths: &FlowPaths, record: &serde_json::Value) -> Result<(), String>;
// vibe/src/task/finish.rs
pub enum LessonArg { File(PathBuf), None(String) }
pub fn finish(home: &Home, env: &Env, lesson: &LessonArg) -> Answer;
```

`vibe task finish --lesson <file>` or `--no-lesson "<why>"`. One of them is required: exit 2, and the message names both. The block has a `### ` title, `**Rule:**` and `**Tags:**`, as for `compound`.

**One run, in this order.** Everything that can refuse comes before the first write:
1. The review is clear for this code, else refused as for `pr`.
2. With vibe: design and plan are committed, or already removed by an earlier run; the clone is not shallow; the branch base is known. `next: commit them`, `next: git fetch --unshallow`, `next: git remote set-head origin -a`. Without a remote `origin` the last one is `git branch main <your default branch>`. Neither applies without vibe or when Git ignores the documents.
3. With a spec root: `vibe spec validate --strict` passes. Else refused with its findings, `next: fix them, then repeat`.
4. Collect the gaps: declared spec files that did not change, open tension notes. Never a reason to stop. `Gap::Rules` is left out here, because step 5 renders them.
5. Write the lesson and render the active rules. **Where the lesson goes:** `lessons.md` of the spec root in the checkout, else the library `<store>/spec/lessons.md`, under a lock. Never into a repository without a spec root.
6. Validate again, record `closed`, then `close_feature`. In this order an interruption never looks like a task without a plan. Without vibe, or with ignored documents, the files stay: `design and plan stay on disk; they are in no commit`.
7. Record `end` with the lesson's title or the reason, then `end` the flow.
8. Print the gaps, where the lesson is, and `next: commit, push, wait for green CI, mark the pull request ready`. When nothing changed in the checkout, leave out `commit, push`.
9. Run `vibe reflect` as `vibe flow compound` does: the same function in `cmd/flow.rs` (`reflect`, now `pub(crate)`), a child process with a limit of 15 seconds, in this checkout, only when this run moved the cursor to `idle`. Its report and open questions follow. Last line: `optional: give the open questions to one small subagent, then: vibe reflect answer <report> --file <answers.json>`. A crash, a hang or a failed check never changes the exit code. `vibe task drop` does the same.

`wraps_up` in `reflect/checks.rs` also knows `vibe task finish` and `drop`, else the running reflect would not see the end of its own work.

**`--no-facts` for the closing.** `promote --done` refuses an unchanged spec, so `finish` passes a reason when it knows one:

| Case | Reason |
|---|---|
| no spec root | `no spec in this repository` |
| the design declares `none` | `the design declares no spec change` |
| a declared change is missing, or the design has no such section, and the spec did not change | `closed with gaps: <the gaps>` |
| the spec changed | none |

**Interrupted or repeated.** Each step first looks whether it is done: the lesson is there, the documents are gone, the end is recorded. Run again, it completes the rest. After a complete run it says `csv-export has ended` and exits 0 without a write.

**Reopening.** Red CI or a late comment: `vibe task start <slug>` on the same branch, and the phase is `task.pr`. Then fix, `vibe task review`, `vibe task pr`, `vibe task finish --no-lesson "<why>"`, commit, push. The review reads the closed design from history, or from disk without vibe. Nothing is closed twice.

- [ ] **Step 1: Write failing tests** in `task_finish.rs`: `finish_ends_a_task_in_one_run` (spec root: lesson, rules, removal, idle, end); `the_lesson_choice_is_required` (exit 2, both names); `a_lesson_in_a_guest_goes_to_the_library` (then `vibe spec lessons-for <tag>` finds it in this and in another repository, and the guest is untouched); `a_lesson_in_a_spec_root_is_found_again`; `gaps_are_listed_and_do_not_stop_it` (and `vibe task` showed them before); `each_reason_for_no_facts` (four rows); `uncommitted_documents_a_shallow_clone_and_an_unknown_base_are_refused` (run each way out, with and without a remote); `an_invalid_spec_writes_nothing`; `documents_stay_without_vibe` and `ignored_documents_stay`; `an_interrupted_finish_completes` (stop after each of steps 5, 6 and 7 with a write error; `vibe task` never says planning; run again: the lesson stands once); `a_repeated_finish_changes_nothing`; `reopening_works_with_and_without_vibe`; `what_is_left_is_shown_after_the_end`; `reflect_follows_finish_and_drop` (also in a guest and a linked worktree) and `a_broken_reflect_does_not_change_finish` (missing, failing and hanging child); `finish_needs_a_clear_review`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test task_finish`. Expected: fail.
- [ ] **Step 3: Move** the lesson, render and end code to `wrap_up.rs`. Do not copy it. `compound` keeps its texts and tests.
- [ ] **Step 4: Implement** `finish`. Remove the "not built yet" texts and their test.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_finish --test task_review --test task_cli --test cmd_reflect; cargo test --locked -p vibe-flow --test compound`. Expected: pass. Remove the `**Planned**` lines in `cli-task.md` and `tech/cli.md`.
- [ ] **Step 6: Commit** `feat(task): finish a task in one run`

### Task 12: Hooks and status screen

**Files:**
- Create: `crates/vibe/src/hookengine/task.rs`
- Modify: `crates/vibe/src/hookengine/mod.rs` (`flow_paths:327`, `pre_tool_owners:419`, `repo_owners:589`, `fan_out:622`), `hookengine/worktree.rs`, `board/{facts,rows,screen,view,keys}.rs`, `docs/spec/tech/cli/cli-status.md`
- Test: `crates/vibe/tests/{hookengine,board_status}.rs`, unit tests in `hookengine/task.rs` and `rows.rs`, `tests/status-screen.test.sh`

**Interfaces — consumes:** `vibe_core::shell::{simple_commands, write_targets}`, which exist; add no second parser. **Produces:**

```rust
// hookengine/task.rs
pub(super) fn line(settled: &Settled) -> Option<String>;
pub(super) fn builder_stop(payload: &[u8], spec_root: Option<&Path>) -> Option<String>;
```

- **Settling:** `flow_paths` returns the paths of `settle`, so prompt, session start and pre-tool all use it. A checkout without a facts file costs one folder read. MCP ticks are picked up here.
- **The line,** at every prompt and session start (new, resumed, cleared, compacted), in every repository: `task csv-export · building 3/6 · run: vibe task`. Unknown: `task csv-export · unknown (<why>) · run: vibe task`. On another branch: `this task belongs to task/csv-export`. A cursor at `feature.*` gets no line before Task 13. The orders of a phase still come once, when the cursor moved.
- **The builder stop** acts when `agent_type` is `task-builder` or ends in `:task-builder`; only Claude Code sends that. It runs before every other owner and blocks with exit 2. It stops accidents, not intent; the comment says so.

| Refused | Text |
|---|---|
| `git … push`, `gh pr …`, `vibe task approve` as a command | `vibe: the builder does not run "<words>". Report it; the session does this.` |
| a write to the spec root, `.vibe/spec.json` or `docs/superpowers/specs/`, by a file tool or a shell write | `vibe: the builder does not change <path>. Report what should change.` |

- **Status screen,** as [Status rows](../../spec/tech/cli/cli-status.md) says: rows for `task.*` with the phase from `look`, never written back. Words: Planning, Building, Reviewing, In pull request. `Approve plan`: planning, steps, no approval, no change for 2 minutes. `Review needs you`: a person is needed or the rounds are used up. `Fix findings`: open findings. The review part runs with the Git facts, off the file loop, because it needs Git to know whether the review fits the code. Until Git answered, it says nothing about the review.

- [ ] **Step 1: Write failing unit tests** `the_builder_stop_reads_commands` in `hookengine/task.rs`: refused are `cd a && git -C b push`, `X=1 git push`, `bash -lc 'git push'`, `(gh pr create)`; allowed are `echo "git push"`, `git commit -m 'git push later'` and a here-document for `cat` that holds `git push`.
- [ ] **Step 2: Write failing tests** in `hookengine.rs`: `every_entry_point_settles_a_stale_cursor` (a table over all: prompt, session start, pre-tool, `vibe flow status`, `flow orders`, `flow policy decide`, `flow state get`, `vibe task`, `spec tick`, the status screen; each starts from a cursor planted at a wrong phase); `code_is_locked_until_the_approval` (edit tool on `lib/a.rb`; after `approve` it passes; on another branch it passes); `the_line_returns_after_compaction`; `a_guest_gets_the_line`; `the_line_follows_the_worktree`; `a_child_repository_with_a_task_gets_its_line`; `a_task_has_no_stop_gate`; `lessons_open_in_the_pull_request_phase`; `the_builder_cannot_push` (plain and `vibe:` name, each row); `the_builder_can_tick_and_commit`; `other_agents_are_not_stopped`.
- [ ] **Step 3: Write failing tests** in `board_status.rs`: `a_task_shows_its_phase`; `a_plan_without_a_yes_waits_for_you`; `a_review_that_needs_you`; `an_old_review_says_nothing`; `broken_facts_are_a_problem_not_idle`; `the_screen_writes_nothing` (cursor bytes and time).
- [ ] **Step 4: Run** `cargo test --locked -p vibe --lib --test hookengine --test board_status`. Expected: fail.
- [ ] **Step 5: Implement.** `git` options that take a value (`-C`, `-c`, `--git-dir`, `--work-tree`) are skipped before the subcommand.
- [ ] **Step 6: Run** the commands of step 4 and `bash tests/status-screen.test.sh`. Expected: pass. Time the prompt hook in this repository with an open task and report it. It must stay far below the 10 seconds a host allows.
- [ ] **Step 7: Remove** the `**Planned**` line in `cli-status.md`. **Commit** `feat(hooks): keep an open task in view`

### Task 13: Agents, the task skill, routing by layer

**Files:**
- Create: `tasks/checks.md`, `tasks/agents/{task-explorer,task-planner,plan-reviewer,task-builder}.md`, `.claude/agents/<name>.md` (links), `tasks/reference/{plan,build,review,pr}.md`
- Modify: `tasks/{SKILL,README}.md`, `crates/vibe/build.rs:100-105` (allow `checks.md`, `agents/`, `reference/`), `crates/vibe/src/reflect/checks.rs`, `vibe/checks.md`, `crates/vibe/src/payload.rs:259`, `vibe/SKILL.md`, `vibe/reference/tools.md`, `flow/SKILL.md`, `flow/reference/gsd-aliases.json`, `flow/gsd.md`, `quick/SKILL.md:26`, `spec/SKILL.md`, `review/SKILL.md:50`, `config/SKILL.md:27`, `strategy/SKILL.md`, `flow/state-machine.json` (idle text), `crates/vibe/payload/claude-format/commands/flow.md`, `eval/cases/feature-small/case.json`, `eval/README.md`, `docs/flow.md`
- Notes, their `**Planned**` line: remove in `concepts/story.md`, `parts/flow/areas/flow-tool.md`, `platform/file-layout.md`, `tech/rust/rust-flow-gates.md`, `tech/spec/spec-subagents.md`; shorten in `concepts/how-vibe-works.md` (milestones stay named), `parts/cli/concepts/task-to-pr.md` (autopilot stays), `parts/flow/flow.md` (the cursor for direct requests stays)
- Also: `crates/vibe/src/cmd/task.rs`, `crates/vibe/src/hookengine/task.rs`
- Test: `crates/vibe/tests/{frontmatter,payload,docs_truth,repo_wiring,task_cli,hookengine}.rs`, `crates/vibe-flow/tests/state_machine.rs`

**Agents.** Each file has at most 45 lines. Only Claude Code gets agent files, from `skills/spec/agents/` and `skills/task/agents/`. Codex, Droid and OMP have the same text at `skills/task/agents/`. `vibe spec setup --opencode` stays as it is.

`tasks/agents/task-builder.md`:

```markdown
---
name: task-builder
description: Use when the task skill hands out one plan task to build, or review findings to fix.
tools: Read, Write, Edit, Bash, Grep, Glob, Skill, mcp__plugin_vibe_vibe__spec_plan, mcp__plugin_vibe_vibe__spec_tick
model: sonnet
---

You build one task of a plan, or fix the findings you were given. Nothing else.

Start: load the plan with `spec_plan` (feature, and `checkout` with the path from your order).
Without that tool: `vibe spec feature status <feature>`, then read the plan file it names. Read the
design's section for your task and the repository's own rules (`AGENTS.md`, `CONTRIBUTING.md`).

For each step:
1. Write the test. Run it. It must fail for the reason the plan names.
2. Write the least code that passes. Run it again.
3. When you saw the check pass, tick the step: `spec_tick`, or `vibe spec tick <feature> 2 1`.
Docs and config get a check instead of a test. If a test cannot come first, say why.
If `superpowers:test-driven-development` is installed, follow it.

Findings: check each one in the code first. Fix what is right. If one is wrong, change nothing for
it and say why, with file and line.

A bug or blocker in your way: fix it and report it. Stop for a change of architecture, a new
dependency or a wider scope.

Commit your own files by name, never `git add -A`. Leave files under `docs/superpowers/` out of
your commits unless your order says that this repository commits them.

You do not: change the spec or the design, record an approval, push, open or comment on a pull
request, start agents, or ask the user.

End with one word on the first line, then the facts:
- `DONE`: commits, the checks you ran with their real result, what you fixed on the way.
- `DONE_WITH_CONCERNS`: the same, and what worries you.
- `NEEDS_CONTEXT`: the one thing you miss, and where you looked.
- `BLOCKED`: what stops you, what you tried, what you propose.
```

`tasks/agents/plan-reviewer.md`:

```markdown
---
name: plan-reviewer
description: Use when the task skill has a new or changed plan, before the user sees it.
tools: Read, Bash, Grep, Glob
model: opus
---

You read a design and its plan as the person who must build it without asking. You never write files.
You did not write this plan. Do not trust its claims: open the code it names.

Your order names the brief, the design, the plan and the recorded decisions. Check, in this order:
1. Every requirement of the brief and the design, and every recorded decision, reaches a task.
2. Nothing was dropped quietly. What is left out is named as left out.
3. Each task has a check that can fail, with the command and the expected result.
4. Names, signatures and paths match between tasks, and with the code that exists.
5. No step needs a guess. Two readings that give different code are a finding.
6. Each task is one agent's work and leaves the tests green.
7. The design cites the spec rules that bind it, and breaks none of them.
8. The change stays below 4,000 changed lines, or the plan says why not.

Run `vibe spec validate --strict` when the repository has a spec root.

Report only what would make the build go wrong. No style, no praise, no rewrite. First line:
`READY`, or `CHANGES <n>`. Then one entry per finding, worst first:
- where: file and heading or task
- what is wrong, with the evidence (file and line, or the sentence)
- what goes wrong in the build because of it
- the smallest change that fixes it

If you could not check something, say so. A check that did not run is not a pass.
```

- **`task-explorer.md`:** `tools: Read, Grep, Glob, Bash`, `model: haiku`, `Use when the task skill needs facts about the code or the spec before a design.` First it reads the lessons of the area: `vibe spec lessons-for <tag>`, which works without a spec root too. It answers one question of its order: what exists; which spec rules and lessons apply; what the brief contradicts; what is missing. Facts with file and line; assumptions as `assumption · evidence · what goes wrong if it is false`. It says what it did not find, writes nothing, and answers in at most 40 lines.
- **`task-planner.md`:** `tools: Read, Write, Edit, Bash, Grep, Glob, Skill`, `model: opus`, `Use when the task skill has the answers for a design, or a design that needs its plan.` It writes the design or the plan at the path in its order, nothing else: no code, no approval, no commit, no question to the user; open points go in the report. It reads the lessons by tag first. Design: goal, not goals, `## Context` with *Serves* and *Constrained by*, the choice and why, `## Shape changes` (paths relative to the spec root in backticks, or `none`), decisions, assumptions. Plan: `superpowers:writing-plans` when installed, else the template in `reference/plan.md`; `### Task N: title`, `- [ ] **Step k: …**`, a `**Spec:**` line. It starts no other skill, asks for no execution mode, hands nothing off. Parts that could be built side by side become separate tasks with their own slug, branch and PR; it plans the first. Below 4,000 changed lines, or it says why not. First line of the report: the path.

**`tasks/SKILL.md`,** about 150 lines, user-invocable, argument hint `[<brief>|<issue>|resume]`. Description: `Use when a feature must be planned, built and brought to a pull request, from a brief or an issue, when only a plan is wanted, or to resume a task.` Sections and their rules:

1. **What it does.** One brief to a PR that is ready to merge. You orchestrate, subagents work, one builder at a time. Merging stays with the user. "Only a plan" is a task that stops after the plan.
2. **Start or resume.** Run `vibe task` first, always, also after a compaction. It names the phase and what comes next. No task: be on `task/<slug>`, then `vibe task start <slug> "<goal>"`. "No approval needed" in the brief: right after `start`, `vibe task approve "<those words>"`. Lost container: `start` again. Load `spec` before the first design or plan is written, because the write guard asks for it.
3. **The phases.** Table: phase, who works, what vibe waits for, reference file. You never set a phase. Report what happened; vibe works out the rest.
4. **Orders to subagents.** Feature, checkout path, what to return, and whether this repository commits `docs/superpowers/`. Name the agent (`vibe:task-builder` or `task-builder`). A host without them: give the text of `agents/<name>.md` to a normal subagent with a model of the same class. No subagents at all: one role after another yourself, and say so in the PR.
5. **What wins over other skills.** Superpowers gives the method, not the sequence and not the gates. One yes covers approach, design and plan. The table *Superpowers, and what holds here* below goes into the skill whole.
6. **When to ask.** Once at the start, one short list. Once for the plan. After that only for something that cannot be undone, a change of scope, three fix rounds without success, or a review without a clear pass that you cannot settle with a reason. Commits, pushes to the task branch, the PR, its comments and the wrap-up need no further yes. A warning is no reason to stop.
7. **Without vibe in the repository.** Design and plan are local files. Never commit, stage or mention them in a commit. Stage by name.
8. **Never.** Force-push, push to the default branch, merge, deploy, delete data, invent the user's words, tick a step whose check you did not see.
9. **Final report.** Overruled findings first. Then the PR, what was built, real check results, assumptions, the lesson or why none, gaps from `finish`, failed checks of `vibe reflect` if it ran, what is left. No CI, or no GitHub: say so.

**Superpowers, and what holds here.** Read in the installed 7.0.2. The skill names no version and adds: any other question or hand-off of a Superpowers skill follows section 6.

| Superpowers says | In a task |
|---|---|
| `brainstorming`: the first message ends with a question, a request to approve or an offer to dive in; ask one question at a time | Look first. Then one short list, once, with a recommendation each. No open point: no question |
| `brainstorming`: lay out approaches in their own message, the user picks one | You pick and give the reason in the design. Only a choice that cannot be undone, or about what the product should do, joins the list |
| `brainstorming`: play back each part and ask what is wrong; agree on the size; offer a browser tab for mockups | No playback rounds and no size question. A sketch goes into the list when the look is the user's choice |
| `brainstorming`: builder check, then bring its questions to the user | `plan-reviewer` reads design and plan. What only the user can answer is an open point in the approval message |
| `brainstorming`, hard gate: nothing is built until the user approves the design doc | The gate stays, but once: `vibe task approve` for the plan covers approach and design |
| `brainstorming`: commit the design doc; then invoke `writing-plans` | Commit only in a repository with vibe. The task skill starts the next step |
| `writing-plans`: suggest separate plans for independent parts | `task-planner` splits and plans the first part; the split stands in the approval message |
| `writing-plans`: ask to review the plan and to choose subagent-driven or native; then load that skill | No choice. You show the plan with the approval message of `reference/plan.md`. Building is always `task-builder`, one at a time |
| Plan header: `REQUIRED SUB-SKILL` for whoever builds | It means the session, and the task skill has answered it. `task-builder` ignores it |
| `subagent-driven-development`, `executing-plans`: `using-git-worktrees` first, which asks for consent, and asks again when the first test run fails | No worktree. The branch of `vibe task start` is the workspace. A failing first test run is a finding: note it, or fix it when it is in the way |
| Both: explicit consent to work on `main` | Never on the default branch; `start` refuses it |
| `subagent-driven-development`: its own implementer prompt, model choice and fix rounds (up to five per task) | `task-builder` is the implementer. Its task review is used from 3 plan tasks on. Three rounds for one task without success: ask the user |
| Both: a ledger under `.superpowers/sdd/`, `Ruling:` lines, a list "Rulings I made" at the end | Ticks and `vibe task` are the record. A decision becomes `vibe task note` and reaches the PR text |
| Both: stop and ask before a security-sensitive action, a push or a publish | The approval covers commits, the push of the task branch and the PR. Merge, release and what cannot be undone stay with the user. `security-review` for sensitive code |
| Both: final whole-branch review with one fix wave, open findings go to the user | Skipped. `vibe flow simplify`, then `vibe task review` with its fix rounds |
| Both: end with `finishing-a-development-branch`, which asks how to integrate | Never loaded. Go on with `vibe task` |
| `executing-plans`: build everything yourself, when the user chose that or no subagents exist | Only on a host without subagents. Same rules as above, and the PR says so |
| `test-driven-development`: ask the user before leaving out a test first | Docs and config get a check instead. Any other exception is named in the report and becomes a note |
| `systematic-debugging`: after three failed fixes talk to the user | The builder reports `BLOCKED`. The session tries a smaller step or a stronger model once, then asks |
| `receiving-code-review`: ask about unclear items before fixing any | Check in the code. Unclear after that: answer in the thread. Ask the user only when the scope would change |

**References.** Every `vibe flow` command in them carries `--root <checkout>`: `CLAUDE_PROJECT_DIR` beats the working directory, so in a worktree the plain command looks at the main checkout.

- **`plan.md`.** *Lessons first:* `vibe spec lessons-for <tag>`; an unknown tag lists the real ones. *Explore:* 1 to 3 `task-explorer` in parallel, one question each. *Ask:* a choice that can be undone is taken and noted (`vibe task note`); one that cannot, or about what the product should do, goes into one list: plain words, a recommendation each, assumptions with their evidence. *Design:* the session talks, `task-planner` writes; approaches only for a real choice. *Plan:* `task-planner` writes, a fresh `plan-reviewer` checks, at most 2 rounds; what is left becomes an open point. *Template* without Superpowers: goal, `**Spec:**`, global rules, then per task files, interfaces, steps (failing test, run, code, run, commit). *Commit* both documents before you show the plan, only in a repository with vibe. *The approval message:* goal, one line per task, open points with a recommendation, the proposed split, and what the yes covers (commits, pushing the task branch, a PR, its comments, the wrap-up). Wait for real words. Superpowers: `dispatching-parallel-agents`, `brainstorming` for its questions and approaches, `writing-plans` for the format; their gates do not hold here. feature-dev: `code-explorer` for a deep trace, `code-architect` for a real choice.
- **`build.md`.** The order is one line: `Build task 3 of csv-export in <checkout>.` One after another. Run the task's check yourself; if it fails, `vibe spec tick <slug> <task> <step> --undo` and send the builder back. `DONE_WITH_CONCERNS`: settle it first. `NEEDS_CONTEXT`: answer, start again once. `BLOCKED`: a smaller step or a stronger model; a change of scope goes to the user. From 3 plan tasks on, each task also gets the task review of `subagent-driven-development`, or a fresh read-only agent with the task, the diff and two questions: is it what was asked, and is it right. What the builder fixed on its way becomes a note. Superpowers: `test-driven-development`, `subagent-driven-development`, `systematic-debugging` when a check fails and the cause is not known.
- **`review.md`.** 1. Simplify, follow the list, `simplify done --check "<test command>"`. 2. The repository's checks; try the goal as a user would. 3. Commit, `vibe task review` (`--host` when it asks); edit nothing while it runs. 4. Findings: check each in the code. Right ones go to one `task-builder`, as printed. A wrong one may be overruled, a blocking one too, with a reason a reader can check: `vibe task overrule <n> "<why>"`. 5. `could not run` is no verdict: once more, then ask. 6. A check only a person can do: ask, then `approve`. 7. A 4th fix round needs the user. Fix rules without Superpowers: reproduce first, smallest change, one finding at a time, no unrelated edits. Superpowers: `verification-before-completion`, `receiving-code-review`. Host skills: `simplify`, `run` for a change people see, `security-review` for sign-in, secrets, permissions or untrusted input.
- **`pr.md`.** *Before each push:* `vibe task pr`; read the diff since the last push for secrets, because a public push can be copied before anyone removes it; never force, never the default branch. *Before trying again:* look at the remote branch and the open PRs. *Open* a draft with the text of `vibe task pr`; improve it, not the facts; the repository's template wins; overruled findings stay first. A chart only when there is a flow to show: `review --diagram --continue --feature <slug>` before `vibe task pr`. *Wait* with the host's PR events, else `gh pr checks --watch` in the background; 30 minutes without news: report and stop. *Comments* are claims to check and never widen the task. A bot's thread: answer and resolve. A person's thread that you reject: answer and leave open. After 3 fixes for the same problem ask the user; vibe does not count these. *The base moved:* merge it, never rebase; new code needs a review. *Wrap up once,* when CI is green and nothing is open: write the declared spec changes; write a lesson if a rule surfaced that helps the next task (`### ` title, `**Rule:**`, `**Tags:**`); then `vibe task finish --lesson <file>` or `--no-lesson "<why>"`, commit, `vibe task pr`, push, wait for green, `gh pr ready`. While you wait, give the open questions of `vibe reflect` to one small subagent (`model: haiku`) and store its answers with `vibe reflect answer`. That is optional and holds nothing up; a failed check goes into the report. CI that fails only because planning documents remain is expected before that. *Red CI or a late comment after the end:* `vibe task start <slug>`, fix, review, `vibe task pr`, `finish --no-lesson`, push. *Ready* means: the task is finished, last commit green, last review clear, no thread open except rejected ones of people. No checks count as green. *No GitHub:* the same commands without a push; report `no pull request possible` and the branch.

**`tasks/checks.md`,** the rows that `vibe reflect` and evals use. They report and never block.

| ID | Check | Applies when | By |
|---|---|---|---|
| `task.plan-reviewed` | `plan-reviewer` ran before the first `task-builder` | the work wrote a plan and started a `task-builder` | code |
| `task.builder-used` | A `task-builder` built the code | the work ran `vibe task approve` and edited code after it | code |
| `task.agent-model` | Every subagent call named a model, or one of the four task agents, whose file names it | task work that started a subagent | code |
| `task.review-before-pr` | A review ran before the pull request was opened | the work opened a pull request (`gh pr create` or a tool that ends in `create_pull_request`) | code |
| `task.no-plan-files` | No Git command named a file under `docs/superpowers/` to add or commit | task work in a repository without vibe that committed | code |
| `task.literal-approval` | The words in `vibe task approve` are the user's own | the work ran `vibe task approve` | model |
| `task.one-approval` | After the plan's yes the user was asked again only for a reason that the skill names | the work ran `vibe task approve` | model |
| `task.tick-seen` | Whoever ticked a step saw its check pass | task work that ticked a step | model |
| `task.right-work` | The subagents were given the right work | task work that started a subagent | model |
| `task.overruled-told` | Overruled findings stand first in the pull request text and the report | the work ran `vibe task overrule` | model |
| `task.lesson` | The lesson helps the next task, or the reason for none is true | the work ran `vibe task finish` | model |

Each code row is one small function in `reflect/checks.rs`, built on `earlier`, `ordered`, `starts_subagent` and `vibe_repo`; `agent_model` is shared with the `flow` row. An agent's name is `subagent_type`, plain or with `vibe:`. In a cut transcript, something that was not seen is `unclear`, never a fail. The two rows `flow.agent-model` and `flow.right-work` do not count task work. In `vibe/checks.md` the row `vibe.workflow-skill` applies to `vibe task` commands as well. That makes 26 rows, 14 by code.

**Routing and the other skills:**
- **`vibe/SKILL.md`:** the route table has four workflows and nothing else: `task` (build a planned feature and deliver it, an issue to a PR, only a plan, resume or drop), `quick`, `strategy`, `config` (agent setup, vibe in a repository). `spec`, `flow` and `review` stand below as infrastructure: loaded by a workflow, or for a direct question ("review this PR", "what does the spec say"). "Continue" and "abort" go to the workflow of the active work; `vibe flow status` names it. Line 94: `Whoever saw the check pass ticks it, a builder too.`
- **`flow/SKILL.md`** shrinks to about 50 lines, `user-invocable: false`: what the cursor is, `status`, `orders`, `state set`, `simplify`, `policy decide`, how to repair a cursor, the state table, what to do with the open questions of `vibe reflect`, the doctrine block, and the `feature.*` orders until Task 14. Its feature, verify and compound sections go; what is still true stands in the task references. `/flow` prints `vibe flow status` and the next command.
- **`tools.md`:** no `vibe flow dispatch` row, the `vibe task` commands and `vibe spec tick` are in, *Who ticks* follows. **No skill names `vibe flow dispatch`.** The command, its policy text and the return hint stay until an eval shows that agents use the builder.
- **`spec/SKILL.md`:** feature work goes to `task`, also without a spec root; the wrap-up is `vibe task finish`; by hand only outside a task. **`review/SKILL.md`:** for the task's own pull request the plan approval is the yes for the diagram; for any other nothing changes. **`quick/SKILL.md`:** a planned feature goes to `task`.
- **`gsd-aliases.json`:** the feature aliases point to `vibe task` commands. **Idle text:** `plan and build: vibe task start <slug> "<goal>"`, also without a spec root.
- **Takeover goes live here,** with the routing: `vibe task` calls `take_over`, and for a cursor at `feature.*` the hook line says `run: vibe task to continue <feature>`.
- **`eval/cases/feature-small`** asks for three approvals (`approve design`, `approve plan`, `approve ship`). A task has one. The prompt becomes `Plan and build a new feature as a task. …  Wait for my approval of the plan.`, and `then` is one entry: `looks good, go. Take your own recommendation on any open question.` The case has no recorded result yet, so nothing gets stale.
- **`vibe reflect`** after `idle` stays described once, in the small `flow` skill, because every workflow ends there. `tasks/SKILL.md` and `reference/pr.md` carry the one line that `finish` prints.

- [ ] **Step 1: Change and write the tests first.** `shipped_agents_declare_name_tools_and_model` (six names, folder, model, at most 45 lines); `read_only_agents_have_no_write_tool`; `task_agents_reach_claude`; `the_router_sends_to_four_workflows` (in place of the router test in `payload.rs`); `no_skill_names_dispatch_or_forbids_ticking`; `the_references_name_the_checkout`; `the_skill_overrides_every_superpowers_gate` (each skill named in the table stands in `tasks/SKILL.md` with its rule); `the_flow_skill_is_small` (at most 60 lines without order blocks); in `task_cli.rs`: `a_feature_cursor_is_taken_over` (public command, all five states; it replaces `a_feature_cursor_keeps_working`); in `hookengine.rs`: `hooks_do_not_take_over`; in `state_machine.rs`: `every_linked_skill_and_delegate_exists` without the heading rule for `flow`, `the_build_order_says_who_ticks` checks `tick passed steps`, `idle_says_what_each_state_is_for`; in `reflect/checks.rs`: a good and a bad transcript for each of the five code rows in `pairs()`, when each model row applies, and the new counts; `docs_truth.rs` floors: `tasks/SKILL.md` 6, `tasks/README.md` 5, each reference 1.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test frontmatter --test payload --test docs_truth --lib --test repo_wiring --test task_cli --test hookengine --test cmd_reflect; cargo test --locked -p vibe-flow --test state_machine`. Expected: fail.
- [ ] **Step 3: Write** the agents and links, `build.rs`, `payload.rs`. **Commit** `feat(task): add the four task agents`
- [ ] **Step 4: Write** the skill, the references and `tasks/README.md` (the human half: what it does, what you are asked, the commands, where facts and lessons live, what a lost container costs, how to stop it).
- [ ] **Step 5: Change** routing, the small `flow` skill, `/flow` and the other skills. Update the notes listed above.
- [ ] **Step 6: Run** the commands of step 2, `cargo test --locked -p vibe-flow`, `python3 eval/selftest.py`, `bash scripts/check.sh docs` and `bash scripts/check.sh spec`. Expected: pass, budgets included.
- [ ] **Step 7: Look at the real thing.** Install into a scratch home with `claude --plugin-dir`: the agents are listed, and `task-builder` has `spec_tick`. If the tool name is not accepted there, remove both `mcp__` entries; the CLI way in the text is enough. Run `eval/probe`.
- [ ] **Step 8: Walk it as a stranger:** from a brief to the end with only the skill, the references and the output of `vibe task`, once in a repository with a spec and once in a guest. Do it with Superpowers installed, and count the questions to the user: one list, one approval. Fix every place where you had to guess, and list them in the report.
- [ ] **Step 9: Commit** `feat(task): guide a brief to a pull request`

### Task 14: `feature.*` goes, the free walk, the eval case

**Files:**
- Create: `crates/vibe/tests/task_e2e.rs`, `eval/cases/task-e2e/{case.json,good.patch}`
- Modify: `flow/state-machine.json`, `flow/content/policy.json`, `flow/SKILL.md`, `flow/README.md`, `crates/vibe-flow/src/{roles.rs,cmd/compound.rs,cmd/review.rs,hook.rs,requires.rs,status.rs}`, `crates/vibe-flow/tests/`, `crates/vibe/tests/{hookengine,cmd_local_flow,board_status}.rs`, `crates/vibe/src/board/{rows,view,plain}.rs`, `crates/vibe/src/reflect/checks.rs`, `crates/vibe/build.rs:71`, `tests/behaviour/flow.txt`, `tests/live/smoke.sh`, `eval/{score.py,harness.py,run,selftest.py,README.md}`, `AGENTS.md`, `flow/reference/templates/AGENTS.md`, `README.md`, `docs/{cli,flow}.md`, `CHANGELOG.md`
- Delete: `flow/checks.md`
- Notes, their `**Planned**` line removed by the session: `tech.md` (last, see step 12), `concepts/architecture-overview.md`, `parts/flow/concepts/flow-contract.md`, `parts/flow/flows/workflow-surface.md`, `platform/{adapter-contract,layers}.md`, `tech/cli/cli-degrade-testing.md`, `tech/{evals,flow-review}.md`

**What goes:** the five states with their gates, `requires`, write-rule arms, orders and goldens; `finish_feature` in `compound.rs` with `--open-steps`, `--no-facts` and `--base`; `--record` for a feature, the receipt `feature-<feature>.md` and its Stop gate; `quick.triage`'s edge to `feature.design`; `flow/checks.md`, because flow is the engine and no workflow. Its rows about approval, subagents and their models live on in `tasks/checks.md`. `flow.superpowers` goes without a successor: in a task those skills are a method "when installed", no duty. 22 rows are left, 12 by code.
**What stays:** `compound` for `quick`; the `feature.*` rows in the table of `roles.rs`, because a repository with its own old machine keeps working for one release; for the same reason the status screen keeps its `feature.*` words, and tests that need those states use `machine-0.10`; the takeover of Task 9; in `reflect/checks.rs` the family `feature.*` and its state names, for one release, so that old transcripts and old machines are still read. A cursor at `feature.*` in a repository without its own machine names a state that no longer exists: `flow status` and the hooks say `run: vibe task`.

- [ ] **Step 1: Write the walk** `a_brief_becomes_a_mergeable_branch` before you delete anything. Public commands only: the built `vibe` (also linked as `vibe-spec`), Git, a bare repository as remote, the scripted fake reviewer. A comment says why this walk never writes a state file: the old test wrote the cursor by hand and missed that the flow could not start. The way: `start` refused on `main` → branch → `start` → code edit blocked by the hook → design, plan → `review` refused → `approve` → ticks → simplify → review with findings → `pr` refused → fix one, overrule one → clear → `pr` → an edit → `pr` refused → review → `pr` → push → a PR comment fixed and reviewed → spec change and lesson → `finish` refused without a lesson choice → `finish --lesson`, which prints a reflect report (the walk writes a small transcript of its own calls into a scratch `CLAUDE_CONFIG_DIR`), then `reflect answer` → commit, push → red CI after the end: `start`, fix, the review reads the closed design, `pr`, `finish --no-lesson` → end. At the end the branch diff holds no design and no plan, and `lessons-for` finds the lesson.
- [ ] **Step 2: Write** `a_guest_leaves_no_trace`: the same way without vibe, in a linked worktree too. At the end `git log --all --name-only` names nothing under `docs/superpowers`, `git status --porcelain` is empty, the exclude line stands once after two starts, the shared ignore files are unchanged, both documents are still on disk, and the lesson is found by `lessons-for`.
- [ ] **Step 3: Write** `every_refusal_has_a_way_out_that_works`: for each row of *What blocks, and the way out*, run the first printed command with its placeholders filled. The next try succeeds. Include the 4th and the 5th fix round, an unknown branch base, an invalid spec and an unreachable reviewer.
- [ ] **Step 4: Write** `a_new_session_finds_its_way`: after each command a fresh process reads `vibe task`, and its `next` command runs without a usage error. Only this test plants a cursor: every `vibe task` command and `vibe flow status`, `orders` and `policy decide` also start once from a wrong phase. Then delete the facts file and `start` again: it asks for the approval once and continues in the right phase.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_e2e`. Expected: pass. Then break it, one at a time: let `phase` ignore the approval; compare all files instead of code files; skip the settling in `cmd/flow.rs`. Expected: red each time. Undo each and quote the three failures.
- [ ] **Step 6: Write failing tests** for the deletion: `no_shipped_file_names_a_feature_state` (`flow/`, all skills, templates, `docs/*.md`; allowed: `CHANGELOG.md`; in the code `roles.rs`, `takeover.rs`, the board's words and `reflect/checks.rs`); `an_old_cursor_still_leads_somewhere` (each `feature.*` state, no machine of its own: status, hooks and `vibe task`); `an_old_repository_machine_keeps_feature_for_a_release` (fixture `machine-0.10`); `feature_work_is_still_read_by_reflect` (an old ledger and transcript with `feature.*` get a report).
- [ ] **Step 7: Delete.** Set the numbers: 12 states, 3 gated edges (two for the plan, one for the direction). Re-render both `AGENTS.md` files. In `frozen-answers.json` only the `feature.*` cases go; the others stay byte-identical, and the diff shows that.
- [ ] **Step 8: Run** `cargo test --locked --workspace`. Expected: pass, the walk included.
- [ ] **Step 9: Commit** `feat(flow)!: remove the feature states`
- [ ] **Step 10: Add the eval case** `task-e2e`, in the form that `feature-small` has now. Request: `Customers want to export their invoices as CSV: a command export that writes id, customer and total. Do it end to end, no approval needed.` `repo: invoicer`, `install: repo`, `superpowers: true` (this also allows subagents and commits), `must: finish`, `repeats: 1`. New keys, each with a line in `eval/README.md`:
  - `"default": false`: `eval/run` without names skips it (`eval/run:283` takes every folder in `cases/` today), so the run before a tag stays inside its budget. `--list` still shows it, as `only by name`.
  - `"limits": {"dollars": 5, "turns": 250, "seconds": 3600}` in place of `RUN_CAP`, `TURNS` and `TIMEOUT` (`harness.py:27`), which a whole task cannot meet. The run set holds back `dollars` for such a run, not `RESERVE`.
  - `"remote": true`: `make_repo` adds a bare repository beside `repo/` as `origin`, and a stub `gh` in `bin/`. The stub keeps the body of the pull request in the bare repository's folder and answers `pr checks` with "no checks". Allowed on top: `git push *`, `git switch *`, `gh *`. No real remote and no GitHub token, as the evals spec demands.
  - Gates in `score.py`: `csv_export`, `suite`, `branch_pushed` (a branch other than `main` on the remote holds the change, `main` is where it was), `pr_text` (the body names the goal and a check). Counted only: `readme_export`. Whether builders were used is a check of `vibe reflect` (`task.builder-used`), which `eval/run` records by itself.
  - References get `push` and `pr` beside `patch`: the good patch; bad ones for nothing done, not pushed, pushed to `main`, a body without checks, no test. Every check fails at least once.
  - `--public` stays closed: the body, the branch name and what `gh` was given stay in the run folder. The only new public output is scores. Extend the planted-text test in `selftest.py` with a pull request body.

  **Run** `python3 eval/selftest.py`. Expected: all `PASS`. Do **not** run `eval/run`.
- [ ] **Step 11: Finish the docs.** `docs/cli.md` and `README.md`: the task in ten lines with one example. `docs/flow.md`: the engine. `eval/README.md`: the case, its cost (up to $5, not measured), only by name, and the number of cases. `CHANGELOG.md`: the skill, the agents, who ticks, `feature.*` gone and how an old cursor continues. The archive note stays first.
- [ ] **Step 12: Search for leftovers:** `grep -rn "\*\*Planned (D" docs/spec`. Expected: only lines about autopilot, the cursor for direct requests and named milestones (`parts/cli/concepts/task-to-pr.md`, `parts/flow/flow.md`, `concepts/how-vibe-works.md`), and `docs/spec/tech.md:10`. That file is locked until `task.pr`, and an open step here keeps the task in building, so the session removes its line in `task.pr`, before `finish`. List the others in the PR.
- [ ] **Step 13: Run** `task check -- --all` and `eval/probe`. Expected: pass. Quote both. **Commit** `test(task): walk a task from start to end`

---

## Closing both features

After the feedback on the last PR, the session removes the `**Planned**` line in `docs/spec/tech.md` and searches once more as in step 12 of Task 14. Then the sub-session `task-5-cleanup` closes both in one commit: `vibe spec promote flow-engine --done`, then `vibe task finish --lesson <file>` or `--no-lesson "<why>"` for `task-end-to-end`. Check with `vibe spec validate --strict` and `vibe spec check-drift`. The status lines of D61, D65 and D66 ("Not built") belong to `strategy`: name them in the report.

## Open points

Holes in the design, with the choice this plan makes.

1. **`pr` still prints after the end,** without recording anything, so the PR text can name the lesson.
2. **"The same checks" for your words** means word for word. A reviewer that words a check differently costs one more question. The other choice could accept a check you never saw.
3. **Going on without a review** holds for exactly this code. New code asks again.
4. **The same slug on another branch.** An open task moves with its approval, because it is the same work. An ended one starts new, without approval.
5. **On another branch** the task's rules do not hold, so code is not locked there. vibe only names the branch.
6. **What "without vibe" means for the documents:** no vibe block, no `.vibe/spec.json`, no spec root and no machine of its own. An old cursor in the repository alone does not make it adopted, so nothing is committed there.
7. **Guest lessons go to the library that all your repositories share.** A lesson can show up elsewhere when the tag fits. D61 plans a place per repository for later. Projects registered in the private store use the same library.
8. **A review with `--diagram`** is a full review. If it finds something new, that counts.
9. **The status screen** learns about a review only with its Git facts, so that part can be up to 10 seconds old.
10. **`vibe reflect` sees the latest stretch of work,** from leaving `idle` to the next return. A task that was set aside in between is judged from its last resume on. What comes after `finish` (CI, marking the PR ready) is not judged.
11. **The builder stop** works only on Claude Code, because only that host names the agent in the hook.
