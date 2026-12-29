# Flow is only the engine — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `vibe flow` serves any workflow from data, plans work without a spec root, and run files stay out of repositories without vibe.

**Architecture:** Six steps on two crates. `vibe-spec` learns to read plans without a spec root and from Git history. `vibe-flow` gets one place that decides where run files go, three answers for workflows, and a role and a driver per state. The two crates still never link each other.

**Tech Stack:** Rust 1.88, clap, serde_json, JSON data files, Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-29-flow-engine-design.md`

## Sub-sessions

| Branch | Base branch | Tasks | Must be there first | Checks before the push | The PR says |
|---|---|---|---|---|---|
| `claude/engine-1-plans` | `claude/task-end-to-end` | 1, 2 | both designs and both plans on the base | `task check`; `vibe flow review` | plans work without a spec root; closed plans stay readable; `lessons-for` reads your library; the new shallow-clone text |
| `claude/engine-2-run-files` | `claude/engine-1-plans` | 3, 4 | the pushed base | the same | which files moved for guests; nothing is migrated; what makes a review old |
| `claude/engine-3-roles` | `claude/engine-2-run-files` | 5, 6 | the pushed base | the same | the frozen answers are unchanged, with the count of cases; rebuild the binary |

### Rules for every sub-session

1. Read `AGENTS.md`, load the `vibe` skill, then `flow` and `spec`. Read the plan, its design and every file that a task names before the first edit.
2. **The plan is approved.** The brief quotes the maintainer's words. Only with such a quote move the cursor through its gates to `feature.impl`; without it, stop and ask the planning session.
3. **One builder at a time:** a fresh Sonnet subagent per task, test first. Give it the task text and the paths. It commits by file name, never `git add -A`.
4. After each task the session runs the task's checks itself and reads the diff. Then the session ticks the steps with `spec_tick`, or `vibe spec feature task`, and commits the ticks before the review, so the next session sees them. The builder does not tick yet; the skills change that later.
5. After the last task: `vibe flow simplify`, `task check`, then `git fetch origin` (in a shallow clone first `git fetch --unshallow`) and `vibe flow review --feature <feature> --base origin/<base branch>`. A finding that only says "a later task is missing" is dismissed with that reason. Every other one is fixed, or named in the PR.
6. Push the branch and open a **draft** PR against the base branch. Never merge a pull request, force-push, release or run a paid eval (`eval/run`).
7. Change nothing outside your tasks. In `docs/spec/` touch only the notes that your tasks name: the `**Planned (D..):**` line and `updated:`.
8. **A wrong plan is reported, not changed silently.** If a file, a signature or a rule in the plan does not match the code and the fix is not obvious, stop that task and tell the planning session what you found, with file and line.
9. At the end set the cursor to `idle`. Do not run `vibe flow compound` or `promote --done`: the plans stay until the last part.
10. Report: PR link, commits per task, literal check results, the review verdict, open findings, every place where you left the plan.

### Briefs, ready to paste

```text
Goal: plans work without a spec root, and closed plans stay readable (vibe repository).
Branch claude/engine-1-plans, cut from claude/task-end-to-end. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-29-flow-engine.md, Tasks 1 and 2 only. Feature name: flow-engine.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session", "Global Constraints", "Review Focus"; the design it links.
Matters most: hooks must not change for a repository with only docs/superpowers/; unknown history is never "no plan".
Matters most: other commands still answer no_spec_root, and no file of a repository is created by a read.
Stop when: a task cannot be built as written, a public JSON contract would have to break, or a test must be weakened.
Report: PR link, commits, literal check results, review verdict, open findings, deviations from the plan.
```

```text
Goal: vibe's run files leave guest repositories, and flow can say if a review still counts (vibe repository).
Branch claude/engine-2-run-files, cut from claude/engine-1-plans. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-29-flow-engine.md, Tasks 3 and 4 only. Feature name: flow-engine.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session", "Global Constraints", "Review Focus"; the design it links.
Matters most: one function decides where run files are; link and lock checks measure against that folder, not the repository.
Matters most: no review, dismissal or receipt gets lost; verdict rules stay in gate::derive and are not copied.
Stop when: a guard or lock check would have to be removed, or a stored review would have to be moved.
Report: PR link, commits, literal check results, review verdict, open findings, deviations from the plan.
```

```text
Goal: the engine asks for the role of a state, not its name; orders live with their workflow (vibe repository).
Branch claude/engine-3-roles, cut from claude/engine-2-run-files. Draft PR against that base.
Plan: docs/superpowers/plans/2026-12-29-flow-engine.md, Tasks 5 and 6 only. Feature name: flow-engine.
The maintainer approved this plan: "<words, filled in by the planning session>".
Read first: AGENTS.md; in the plan "Rules for every sub-session", "Global Constraints", "Review Focus"; the design it links.
Matters most: freeze today's answers in a commit of their own before any other change; they must stay byte-identical.
Matters most: .agents/flow links to flow/, so run your own build after the data changed: cargo install --path crates/vibe.
Stop when: a frozen answer changes and the plan does not name it, or a role cannot express what a name did.
Report: PR link, commits, literal check results, number of frozen cases, review verdict, open findings, deviations.
```

## Global Constraints

- **No new dependency, no new crate.** `vibe` links `vibe-core`, `vibe-spec` and `vibe-flow`; the last two never link each other (D20, D54).
- **Unknown is never zero, clean or "no plan".** A value that cannot be read says so.
- **No state is added, renamed or removed here.** `quick`, `strategy`, `setup` and `feature` behave as today.
- **Every refusal names a way out,** and a test runs it.
- Contracts under `contracts/` change by addition only.
- Tests set their own `VIBE_STORE` and `VIBE_STATE` and unset `CLAUDE_PROJECT_DIR`.
- Orders: at most 400 bytes each, 275 on average. The `AGENTS.md` template: at most 110 lines, its managed block at most 200 words.
- Text for agents and people is short, plain English. Commit subjects have at most 50 characters.

## Review Focus

1. After closing, Git drops the empty `docs/superpowers/` folder. A repository without specs then looks as if it never had a plan. (Task 2: `a_closed_plan_is_found_after_its_folder_is_gone`)
2. `vibe flow review` resolves its paths a second time and starts child processes. They must look in the same run folder. (Task 3: `the_same_commands_find_their_files_again`)
3. An overruled finding hides that a review stage never ran. (Task 4: `overruling_a_finding_does_not_hide_a_stage_that_never_ran`)
4. A repository with its own old machine file gets half of a new group: the states, but not the write rules. (Task 5: `a_missing_group_comes_whole`)
5. A repository with its own flow data links orders to skills it does not have, so every turn prints the generic line. (Task 6: `orders_come_from_the_binary_when_the_skill_is_missing`)

---

### Task 1: Plans without a spec root

**Files:**
- Modify: `crates/vibe-spec/src/root.rs` (after `discover_context`, line 168), `crates/vibe-spec/src/context.rs:645-695`, `crates/vibe-spec/src/cli.rs:1165` and `:1611` (for `Command::Promote` only), `crates/vibe-spec/src/promote.rs:450-480`, `crates/vibe-spec/src/api.rs` (`execute`)
- Test: `crates/vibe-spec/tests/superpowers.rs`, `crates/vibe-spec/tests/promote.rs:871`, `crates/vibe-spec/tests/mcp.rs`

**Interfaces — produces:**

```rust
// root.rs
/// `discover`, and on `Miss::NotFound` the absent `<git top>/docs/spec` when
/// `<git top>/docs/superpowers` is a real folder.
pub(crate) fn discover_documents(cwd: &Path, flag: Option<&Path>, env: Option<&OsStr>) -> Result<Root, Miss>;
// context.rs
impl SpecContext {
    /// `no_spec_root` when a repo-first spec root is not on disk.
    pub(crate) fn require_spec_root(&self) -> Result<(), SpecError>;
}
```

- `root::discover` and `is_spec_less` stay as they are. The hooks use them, and a repository with only `docs/superpowers/` must not get vibe's routing text.
- Without a spec root these work: `feature status`, `feature read`, `feature task`, `spec_plan`, `spec_tick`, `promote --done`. **Refuse by default:** the shared resolution in `SpecApi` calls `require_spec_root` for every request, and only `FeatureOp` status, read and task, `PlanSteps`, `Tick` and `promote --done` opt out. Plain `promote auth` still answers `no_spec_root`. A new request kind is then refused without anyone thinking of it.
- `promote --done` treats the absent root as unchanged, so it asks for `--no-facts`. It must not say "cannot compare".

- [ ] **Step 1: Write failing tests** in `tests/superpowers.rs`. The repository has a commit, `docs/superpowers/{specs,plans}` with feature `auth`, and no spec root:
  - `a_plan_without_a_spec_root_is_read_and_ticked`: `feature status auth` exits 0 and lists `Task 1`; the tick changes one byte; no `docs/spec` and no `.vibe` folder exists afterwards.
  - `spec_plan_and_spec_tick_work_without_a_spec_root` (in `tests/mcp.rs`).
  - `other_commands_still_say_no_spec_root`: `validate --json`, `lessons-for x --json` and `feature check auth` exit 3 with `no_spec_root`.
  - `no_write_creates_a_spec_root`: `document write`, `strategy write` and plain `promote auth` are refused, and the file list is the same before and after.
  - `a_repository_without_either_folder_still_says_no_spec_root`.
- [ ] **Step 2: Write failing tests** in `tests/promote.rs`: `done_works_without_a_spec_root` (without a reason it names `--no-facts`; with `--no-facts "no spec here"` both files are gone). Change `done_refuses_in_a_shallow_clone`; the new text for both argument sets is `promote: refused — this is a shallow clone, so the branch base is unknown; run: git fetch --unshallow; nothing deleted`. Then run the named command in the test and close.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-spec --test superpowers --test promote --test mcp`. Expected: the new tests fail with `no_spec_root` or the old text.
- [ ] **Step 4: Implement.** Use `discover_documents` at both discoveries in `context.rs` (the legacy one checks the first again) and for the `found` of `Promote`, there only with `--done`. Ask `git::shallow` before `git::branch_base` in `promote::done`.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-spec && cargo test --locked -p vibe --test spec_less_parity --test review_requirements --test hookengine`. Expected: pass.
- [ ] **Step 6: Commit** `feat(spec): read plans without a spec root`

### Task 2: Closed plans, the checkout first, lessons without a root

**Files:**
- Create: `crates/vibe-spec/src/closed.rs`, `crates/vibe-spec/src/feature_files.rs`, `crates/vibe-spec/src/lesson_merge.rs`
- Modify: `crates/vibe-spec/src/feature_ops.rs`, `query.rs:700-760`, `lessons.rs`, `context.rs`, `git.rs`, `lib.rs`, `mcp/schema.rs` (result fields), `crates/vibe-flow/src/cmd/compound.rs:509`, `contracts/spec-json.schema.json`, `docs/spec/tech/spec/spec-root-discovery.md`
- Test: `crates/vibe-spec/tests/closed_plans.rs` (new), `crates/vibe-spec/tests/{lessons,project_e2e}.rs`, `crates/vibe/tests/review_requirements.rs`

**Interfaces — produces** (exported from `lib.rs`, for the `vibe` crate):

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanState {
    /// Neither on disk nor closed on this branch.
    Absent,
    Open,
    /// `commit` is `None` while the removal is not committed yet.
    Closed { commit: Option<String> },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureDoc {
    /// `superpowers/plans/<file>`.
    pub path: String,
    /// The file on disk; `None` for a closed one.
    pub file: Option<PathBuf>,
    pub text: String,
    /// Not in the index, and Git ignores it.
    pub ignored: bool,
}
pub struct NextStep { pub task: String, pub step: usize, pub text: String }
pub struct FeatureFiles { pub state: PlanState, pub design: Option<FeatureDoc>, pub plan: Option<FeatureDoc>,
                          pub tasks: Vec<PlanTask>, pub next: Option<NextStep> }
/// Everything a workflow asks about one feature. An error means unknown, never absent.
pub fn feature_files(runtime: &Runtime, checkout: &Path, feature: &str) -> Result<FeatureFiles, SpecError>;
/// `promote <feature> --done` in the checkout. Returns the removed paths.
pub fn close_feature(runtime: &Runtime, checkout: &Path, feature: &str, no_facts: Option<&str>) -> Result<Vec<String>, SpecError>;
/// `<store>/spec/lessons.md`, the lessons that belong to no repository.
pub fn lessons_library(runtime: &Runtime) -> Result<PathBuf, SpecError>;
```

**Closed plans.** When `docs/superpowers/` of the checkout has no design and no plan of the feature:
1. If `HEAD` still holds them, the removal is not committed yet: read them from `HEAD`.
2. Else take the newest commit in `<branch base>..HEAD` that deleted them, and read its first parent.
3. In a shallow clone, or without a branch base, search the commits that are there. Nothing found is then `history_unavailable`: `it is unknown if <feature> was closed: <why>`, with `git fetch --unshallow` when that is why.

- `feature status` and `feature read` answer as for an open plan. JSON gets the optional field `closed: {"commit": "<sha>" | null}`; the text form gets the line `closed<TAB><commit or "not committed yet">`. `spec_plan` gets the same field. The list without a name shows no closed plans.
- A tick is refused with `feature_closed`: `<feature> was closed on this branch; a closed plan cannot be ticked`. A new plan with the same name on disk always wins.
- Closing removes the last file, so `docs/superpowers/` can be gone. A lookup **by name** must reach the history search in every Git checkout. Only when that finds nothing does it answer `no_spec_root` or `feature_not_found`, as today.

- `vibe flow compound` reads "not found" as "the documents are gone" (`compound.rs:509`). `Tool::status` therefore treats an answer with `closed` as `None`; its texts stay. Otherwise a second run would try to close again and fail.

**A project registered in the private store** (global-first): a lookup by name, a tick, a review's requirements and closing use the checkout when it has the feature, on disk or closed. Else they use the store, as today. The list shows the checkout's features first, then those only in the store. An explicit `--project` still means the store. New documents are never written to the store by this.

**The lessons library.** D42 says that `<store>/spec/lessons.md` merges into the answers of `lessons-for`. Today it does not: `lessons.rs` reads only the spec root, and `--json` refuses without one. The only merge is in `crates/vibe/src/workspace/lessons.rs`, for task workspaces, and Task 7 of the task plan deletes that folder. So this task takes over its rule and its merge tests, in `lesson_merge.rs`, on the blocks that `lessons.rs` already reads. Leave the old file as it is: Task 7 deletes it after this branch is merged in, and an edit here would only cause a conflict.
- With a spec root: its lessons, then those of the library. The repository's lesson wins over a library lesson with the same title or the same set of tags, as D42 and the old code have it. JSON marks a library lesson with the optional field `"global": true`.
- Without a spec root and with a library file: answer from the library, exit 0, in text and JSON. Without either: as today.
- A library that cannot be read is a warning beside a spec root, and an error without one.
- The rule as one function: `pub(crate) fn shadowed(library: &[u8], repo: &[Vec<u8>]) -> bool`, true when a repository block has the same title or the same non-empty tag set.
- This is only the read side. `vibe task finish` writes to the library later.

- [ ] **Step 1: Write failing tests** in `closed_plans.rs`: `a_closed_plan_is_read_from_history` (committed removal: same rows, `closed.commit` is the removing commit); `an_uncommitted_removal_counts_as_closed`; `a_closed_plan_is_found_after_its_folder_is_gone` (no spec root, fresh clone of the branch with full history); `a_closed_plan_cannot_be_ticked`; `a_reopened_plan_wins`; `a_plan_closed_on_main_is_not_ours`; `a_shallow_clone_says_unknown` (then run the named command, and it is found); `git_that_fails_is_unknown_not_absent`; `feature_files_names_the_next_step`; `an_ignored_document_is_marked` (through `.git/info/exclude`, in a linked worktree too); `close_feature_removes_both_files`.
- [ ] **Step 2: Write failing tests** in `project_e2e.rs`: `the_checkout_wins_over_the_store` (the same feature in both: status, tick and close touch only the checkout); `a_plan_only_in_the_store_still_works`; `an_explicit_project_means_the_store`. In `review_requirements.rs`: `a_late_review_gets_the_closed_design`. In `lessons.rs`: `the_library_answers_without_a_spec_root` (text and JSON); `the_repositorys_lesson_wins` (same title; same tags in another order); `unknown_tags_name_those_of_both_files`; `an_unreadable_library_is_said`.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-spec --test closed_plans --test project_e2e --test lessons; cargo test --locked -p vibe --test review_requirements`. Expected: compile errors, then failures.
- [ ] **Step 4: Implement.** All Git calls go through `git::context_runtime`, so no hook of the repository runs. For the checkout view of a registered project use one internal copy of the API that resolves repo-first below the selected checkout; do not scatter `mode` checks.
- [ ] **Step 5: Update** the contract and its fixtures with the two optional fields. Remove the `**Planned (D65):**` line in `spec-root-discovery.md`.
- [ ] **Step 6: Run** `cargo test --locked -p vibe-spec && cargo test --locked -p vibe --test contracts --test spec_mcp --test review_requirements --test cmd_compound && cargo test --locked -p vibe-flow && bash scripts/check.sh spec`. Expected: pass, `a_run_after_the_promotion_still_reaches_idle` included.
- [ ] **Step 7: Commit** in two parts: `feat(spec): read closed plans from history`, then `feat(spec): answer lessons from your library`

### Task 3: The run folder of a guest

**Files:**
- Modify: `crates/vibe-flow/src/{paths,runtime,cursor,inject,simplify,candidate,orders,status}.rs`, `cli.rs:223`, `cmd/review.rs:682`, `review/run.rs:230`, `review/brief.rs:170`, `hook.rs` (`tracked_state_check`); `crates/vibe/src/hookengine/mod.rs:329`, `hookengine/worktree.rs:25`, `board/facts.rs:131-290`, `board/screen.rs`, `cmd/doctor.rs:341`, `cmd/flow.rs` (`mover`, `idle`), `cmd/reflect.rs` (`root`, `latest`, `adopted`); `docs/spec/platform/file-layout.md`
- Test: `crates/vibe/tests/guest_run_files.rs` (new), `crates/vibe-flow/tests/review.rs`, `crates/vibe/tests/{hookengine,board_places}.rs`, unit tests in `paths.rs`

**Interfaces — produces:**

```rust
// paths.rs
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunHome {
    /// `<root>/.vibe/run`, or `<state>/checkouts/<hash>`.
    pub dir: PathBuf,
    pub guest: bool,
}
/// The one place that decides where the run files of a checkout are.
pub fn run_home(root: &Path, env: &dyn Env) -> Result<RunHome, String>;
/// The repository took vibe on: block, `.vibe/spec.json`, spec root or a machine of its own.
pub fn has_adopted(root: &Path) -> bool;
impl FlowPaths {
    /// `resolve`, the embedded data, then the run home. The shipped binary uses only this.
    pub fn shipped(root: Option<&Path>, vibe_dir: Option<&Path>, cwd: &Path, env: &dyn Env, embedded: Embedded) -> FlowPaths;
    /// `Err`: the state folder is unknown, with the reason.
    pub fn run_home(&self) -> Result<&RunHome, &str>;
}
```

- `<state>` is `VIBE_STATE`, else the state folder of `vibe_core::dirs::Env`. `<hash>` is `vibe_core::markers::hash_bytes` of the canonical checkout path.
- **Guest:** `has_adopted` is false and `.vibe/run/flow/state.json` does not exist. A left-over `.vibe/run/` alone does not count.
- **Which folder wins,** first match:
  1. `<state>/checkouts/<hash>/` holds files: that folder, also after the repository adopts vibe and beside a cursor in the repository. `vibe install --local` seeds an idle one there. Nothing is moved or copied.
  2. The repository has adopted vibe, or has a cursor: `<root>/.vibe/run`.
  3. Else the state folder.
- **No state folder** (`HOME` and `VIBE_STATE` unset): a guest's write is refused with the reason, and nothing is written to the repository. Hooks stay silent.
- **Everything moves together:** cursor, `runtime.lock`, ledger, warnings log, `inject/flow.json`, `last-inject`, evidence, simplify pass, reviews. The legacy cursor and evidence paths stay read fallbacks in the repository.
- An idle or absent cursor in a guest makes `flow_enabled()` and `repo_has_flow()` false, so hooks stay silent.
- `orders_text` prints the real folder in place of `.vibe/run/` whenever `run_home().dir` is not `<root>/.vibe/run`, so also after an adoption. The `quick` order tells an agent to write a receipt there, and the Stop gate reads `evidence_dir()`.
- `FlowPaths::resolve` alone never moves anything. The standalone binary and its tests keep their paths.

Traps, each checked in the code:
- `cmd/review.rs:682` resolves the paths again, without the embedded data. It must keep the caller's decision, also in the child of `review start`.
- `runtime::confined` and `run::store_through_link` measure against the project root. In a guest the anchor is `run_home().dir`; the link check stays as strict.
- `constrain_cursor_path` resolves its anchor (`cursor.rs:223`), which fails while the folder is missing. The first write creates `run_home().dir` before that check.
- `status::receipt_in` looks for the literal `.vibe/run/flow/evidence/`, and `judged` joins it to the root (`status.rs:21,175,222`). Both take the file name and look in `evidence_dir()`, else `flow status` and the status screen lose the verdict.
- **`vibe reflect` reads the ledger too.** `cmd/reflect.rs` (`latest`) and `cmd/flow.rs` (`mover`, `idle`) use `FlowPaths::resolve`, so a guest's work would not be found and no reflect would start. They use `FlowPaths::shipped`. `adopted()` calls a repository vibe's when it only has a `.vibe/` folder; it asks `has_adopted` instead and keeps `None` for what cannot be read.
- `inject::record_session` writes the session line only when `crosses_link(root, ledger)` is false (`inject.rs:154`). Its anchor is the run home too.
- `relay_log` walks `.vibe`, `run`, `flow` below the root and refuses links. Do the same walk below the run home.
- `simplify::untracked` and `tracked_state_check` pass a file to `tracked_engine_state`, which refuses one outside the project. Pass `None` for guest files; the check for tracked files in the repository stays.
- `worktree::of` looks for the cursor by a literal path. Ask `FlowPaths::shipped(Some(top), …)`.
- The status screen reads with an empty environment (`facts.rs:250`), so it would miss a guest's cursor: `pub fn read(place: &Place, env: &Env) -> Facts`.

- [ ] **Step 1: Write failing tests** in `guest_run_files.rs` with the built `vibe` (also linked as `vibe-spec`), the fake host `crates/vibe-flow/tests/support/fakehost` as `claude` and scratch stores:
  - `a_guest_stays_untouched`: `flow state set quick.triage`, `quick.fix`, `simplify done --check true`, `review`, `state set idle`. The full file list and `.git/info/exclude` are the same before and after.
  - `the_same_commands_find_their_files_again`: `flow status`, `review start` with `review fetch`, `review dismiss`, `pr-section`, a second `simplify`, `state set quick.verify` with its receipt, whose verdict `flow status` and the status screen show.
  - `an_adopted_repository_keeps_its_folder`, `a_cursor_in_the_repository_keeps_it_there`, `two_worktrees_do_not_share_run_files`.
  - `run_files_survive_adoption`: start as a guest, then add the vibe block, in a second case `docs/spec/`, in a third run `vibe install --local`. Cursor, review and dismissals still answer, and `flow orders quick.verify` names the folder that the Stop gate reads.
  - `a_link_in_the_state_folder_is_refused`.
  - `reflect_finds_a_guests_work`: a prompt adds its session line to the moved ledger, `state set idle` starts `vibe reflect`, its report covers that work, and the repository has no new file.
  - `without_a_state_folder_a_guest_write_is_refused` (`HOME`, `VIBE_STATE` and the XDG variables unset): the reason is printed, the repository has no new file, the prompt hook prints nothing. `the_first_write_creates_the_folder`.
- [ ] **Step 2: Write failing tests** `an_idle_guest_is_silent` and `an_active_guest_gets_its_orders` in `hookengine.rs`, and `a_guest_shows_its_cursor` in `board_places.rs`. In `vibe-flow/tests/review.rs`: `a_note_does_not_make_a_review_stale` (change an untracked `.vibe/run/task/x.json` while the fake reviewer runs, once ignored and once not; the verdict stays `passed`).
- [ ] **Step 3: Run** `cargo test --locked -p vibe --test guest_run_files --test hookengine --test board_places; cargo test --locked -p vibe-flow --test review`. Expected: fail.
- [ ] **Step 4: Implement.** `candidate::excluded` and `brief::engine_output` leave out untracked files under `.vibe/run/`, not only `.vibe/run/flow`. A tracked file there is still part of the change.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-flow && cargo test --locked -p vibe`. Expected: pass. A test that fails only because its fixture became a guest gets the vibe block in `AGENTS.md`; do not weaken its assertion.
- [ ] **Step 6: Shorten** the status line in `file-layout.md`: `tasks/agents/` and the task facts are still open. Say in `docs/cli.md` where a guest's run files are.
- [ ] **Step 7: Commit** `fix(flow): keep run files out of guest repos`

### Task 4: Three answers for a workflow

**Files:**
- Create: `crates/vibe-flow/src/review/standing.rs`, `crates/vibe-flow/src/wrap_up.rs`
- Modify: `crates/vibe-flow/src/candidate.rs`, `review/run.rs:434-530`, `review/summary.rs` (`prose` becomes `pub`), `simplify.rs`, `cmd/compound.rs:943-1140`, `lib.rs`
- Test: `crates/vibe-flow/tests/review_standing.rs` (new), `tests/simplify.rs`, `tests/compound.rs`

**Interfaces — produces:**

```rust
// review/standing.rs, re-exported from review
pub struct Open { pub id: String, pub severity: String, pub file: String, pub line: u64, pub summary: String }
pub struct Standing {
    pub run: String,
    pub feature: Option<String>,
    /// The verdict as if the findings in `overruled` were settled.
    pub verdict: gate::Verdict,
    pub reason: Option<String>,
    pub human_checks: Vec<String>,
    /// Findings that still block.
    pub open: Vec<Open>,
    pub findings: Vec<Open>,
    /// The code files are the ones the review saw, and it saw this project tree.
    pub current: bool,
}
pub fn standing(paths: &FlowPaths, run: &str, overruled: &[String]) -> Result<Standing, String>;
/// The newest finished run of `feature`.
pub fn latest_run(paths: &FlowPaths, feature: &str) -> Result<Option<String>, String>;
/// A run of `feature` on this code that has not finished.
pub fn running(paths: &FlowPaths, feature: &str) -> Result<Option<String>, String>;
/// The parsed `latest.json`, for `summary::read_parts`.
pub fn result_of(paths: &FlowPaths, run: &str) -> Result<serde_json::Value, String>;
pub struct Failed { pub count: usize, /** The first run that saw the newest failed code. */ pub newest: Option<String> }
pub fn failed_in_a_row(paths: &FlowPaths, feature: &str, overruled: &[String]) -> Result<Failed, String>;
// candidate.rs — the identity of the code files of the project tree
pub fn code_identity(paths: &FlowPaths) -> Result<String, String>;
// simplify.rs — Ok(None): no pass was recorded
pub fn is_current(paths: &FlowPaths) -> Result<Option<bool>, String>;
/// The check command of the last pass.
pub fn last_check(paths: &FlowPaths) -> Option<String>;
// wrap_up.rs — each gap with its line for people; Err: it could not be checked
pub enum Gap { Shape(String), Tension(String), Rules(String) }
pub fn gaps(paths: &FlowPaths, spec_root: Option<&Path>, design: &str, base: Option<&str>) -> Result<Vec<Gap>, String>;
/// `## Shape changes` says `none`. A design without the section declares nothing: false.
pub fn declares_none(design: &str) -> Result<bool, String>;
```

- A run writes two new private files beside `tree.json`. `code.json` (`v`, `code`) comes before any agent starts; `running` reads it. `standing.json` comes at the end, beside `latest.json`: `v`, `code`, `reviewed` and `live` (both candidate digests), `blocking_tiers`, `allow_skip_without_requirements`, `human_checks`. They are not part of `contracts/review.schema.json`.
- `code` covers all tracked and untracked, not ignored files for which `simplify::is_code` is true, without the harness's own files (`candidate::OWN`), as `tree_without` does.
- `current` is false unless the roots in `tree.json` include the project tree. A review with `--worktree ../other` never looked at this code. `simplify.rs:259` already guards its receipt the same way.
- `standing` builds `gate::Facts` from the stored files, marks overruled findings as acknowledged and calls `gate::derive`. It has no verdict rules of its own.
- A run without `standing.json`: `this review is from an older vibe; run it again`. A run that Git tracks is refused, as `pr::render` does.
- **Failed in a row:** walk the finished runs of the feature from the newest back. Stop at a run that is clear with `overruled` applied. Count runs with `gaps_found` that saw different `code`; the same code twice counts once. A run that could not finish, or needs a person, counts neither way.
- `is_current` compares code files only. A failed `simplify done` empties `tree` and keeps `files` (`simplify.rs:284`): an empty `tree` is `Some(false)`.
- `gaps` holds what `compound` checks today: a declared shape file that is unchanged, an open `questions/tension-*` note. New here: active rules that are not up to date. With `spec_root: None` it finds nothing. `base` is `compound --base`; `None` takes the default, as today. Move the shared code out of `compound.rs`, do not copy it; `compound` keeps its texts and does not refuse for old rules, because it renders them.

- [ ] **Step 1: Write failing tests** in `review_standing.rs`: `a_passed_review_stands`; `a_tick_or_a_note_does_not_make_it_old`; `a_code_change_makes_it_old`; `a_new_untracked_code_file_makes_it_old`; `the_harness_log_does_not` (`.agents/flow/warnings.log`, not ignored); `a_commit_of_the_same_code_does_not`; `a_base_merge_that_brings_code_makes_it_old`; `an_overruled_finding_clears_the_verdict`; `one_of_two_blocking_findings_still_blocks`; `overruling_a_finding_does_not_hide_a_stage_that_never_ran` (S-2 `could_not_run` plus one blocking finding gives `HumanNeeded`); `a_run_that_git_tracks_is_refused`; `a_run_from_an_older_vibe_says_so`; `an_unknown_run_is_an_error`; `the_latest_run_belongs_to_the_feature`; `a_running_review_is_seen` (and not for other code); `a_review_of_another_worktree_does_not_count`.
- [ ] **Step 2: Write failing tests** `failed_reviews_are_counted_in_a_row` as one table: fail, fail on new code is 2; the same code twice is 1; fail, pass, fail is 1; fail and overruled is 0; fail, `could_not_run`, fail is 2; and `newest` in each row.
- [ ] **Step 3: Write failing tests** `the_pass_survives_a_plan_tick`, `a_failed_check_ends_the_pass`, `no_pass_is_not_an_old_pass` in `simplify.rs`, and `gaps_and_compound_agree` (with and without `--base`) and `old_rules_are_a_gap` in `compound.rs`.
- [ ] **Step 4: Run** `cargo test --locked -p vibe-flow --test review_standing --test simplify --test compound`. Expected: compile errors.
- [ ] **Step 5: Implement.**
- [ ] **Step 6: Run** `cargo test --locked -p vibe-flow`. Expected: pass, and no golden of `latest.json` or `report.md` changed.
- [ ] **Step 7: Commit** `feat(flow): tell if a review still counts`

### Task 5: Roles, drivers, `@code` and missing groups

**Files:**
- Create: `crates/vibe-flow/src/roles.rs`, `crates/vibe-flow/src/drive.rs`, `crates/vibe-flow/tests/frozen_answers.rs`, `crates/vibe-flow/tests/fixtures/frozen-answers.json`, `crates/vibe-flow/tests/fixtures/machine-0.10/{state-machine.json,policy.json,SKILL.md}` (copies of today's `flow/` files)
- Modify: `flow/state-machine.json`, `crates/vibe-flow/src/{machine,policy,cursor,paths,requires,status,inject,hook}.rs`, `cmd/{state,compound,review,policy}.rs`, `docs/spec/concepts/engine-module-boundaries.md`, `docs/spec/tech/rust/rust-flow-gates.md`
- Test: also `crates/vibe-flow/tests/{gate,policy,state_machine}.rs`

**Interfaces — produces:**

```rust
// roles.rs — the only file that may name `feature.*` states: the table for old machine files
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { Plan, Build, Verify, Close }
// machine.rs
impl Machine {
    pub fn role(&self, state: &str) -> Option<Role>;
    pub fn driver(&self, state: &str) -> Option<&str>;
    /// The state's entry mentions `<feature>`, so it needs a feature name.
    pub fn needs_feature(&self, state: &str) -> bool;
    /// The receipt in `writes`, below the evidence folder; `None`: the state has no receipt.
    pub fn receipt(&self, state: &str, feature: Option<&str>) -> Option<String>;
    /// The first `next` state with the role `build`.
    pub fn back_to_build(&self, state: &str) -> Option<String>;
}
/// `task` in `task.building`.
pub fn family(state: &str) -> &str;
// drive.rs
pub struct Target<'a> { pub state: &'a str, pub feature: &'a str, pub driver: &'a str, /** Crosses gated edges. */ pub approved: bool }
#[derive(Debug, PartialEq, Eq)]
pub enum Driven { Same, Moved { from: String } }
pub fn drive(paths: &FlowPaths, to: &Target) -> Result<Driven, String>;
// policy.rs — the rules that apply to a state: the repository's, or the binary's for a group it lacks
pub fn load_for(paths: &FlowPaths, state: &str) -> Loaded;
// paths.rs — everything that reads the cursor through these paths sees this state instead
impl FlowPaths { #[must_use] pub fn with_cursor(self, state: &str, feature: Option<&str>) -> FlowPaths; }
```

**Roles in the data:** `feature.design`, `feature.plan`, `quick.triage`: `plan`. `feature.impl`, `quick.fix`: `build`. `feature.verify`, `quick.verify`: `verify`. `feature.compound`: `close`. The others have none. No state gets a `driver` yet.

**What replaces each name.** These are all the places in `vibe-flow` outside tests and comments. `crates/vibe/src/reflect/checks.rs` names states as well, because it reads transcripts and not the machine; it stays as it is here:

| Place | Now | Then |
|---|---|---|
| `hook.rs:654` tree needed | four names | role `build` or `verify` |
| `hook.rs:868` test nudge | `impl`, `fix` | role `build` |
| `hook.rs:917-925`, `requires.rs:138-157` receipt | two names, `quick.md` | role `verify` and `receipt()`; `needs_feature()` for the missing name |
| `hook.rs:972` cycle starts | five names | role `plan` or `build` |
| `hook.rs:1309` way back | two names | `back_to_build()` |
| `inject.rs:331` drift nudge | five names | silent when the role is `verify`, or when the write rules allow `src/x` in this state (that covers `setup.apply`) |
| `inject.rs:189` conduct text | `quick.fix` | the `except:` list in the front matter of `conduct.md`, which is there already; only its reader is missing |
| `machine.rs:285` approval word | three names | the word after `human approves ` in the gate text |
| `cmd/state.rs:158,265` | `feature`, `feature.verify` | `needs_feature()`, role `verify` |
| `status.rs:336-348` skipped wrap-up | `feature.compound` | role `close` |
| `cmd/compound.rs:124-137` | two names | role `close`; or role `verify` with no `close` state in its `next` |
| `cmd/review.rs:270-290` `--record` | two names | role `verify` with a receipt |

**Messages** name states too: `compound.rs:131,136`, `requires.rs:149`, `hook.rs:925`, `review.rs:276,289`, `status.rs:348`. They take the state from the cursor or the machine, and their bytes stay.

**Drivers.** `state set` on a driven state prints `refused: <state> follows from facts` and `next: <driver>`, exit 1, and changes nothing. `idle` stays legal. `drive` refuses a state whose driver is not the caller's. It takes the lock, looks for the shortest legal path from the current state (inside the target's group; from any other state it goes through `idle`), checks each gate on the path against `approved`, writes the cursor once and appends one ledger event `from` → `to`, through `append_transition`, so it carries the `session` that `vibe reflect` looks for. `content::transition` and the second line of a guard block name the driver instead of `vibe flow state set`. The prompt hook prints no level line for a driven state: its driver's workflow does.

**`@code`** is a pattern beside literals and globs. It matches a path inside the checkout for which `simplify::is_code` is true; an absolute path outside never matches. It is read in the glob pass, in file order. Unlike other rules, a `@code` rule without an arm for the state is skipped, and the next rule decides.

**Missing groups.** `Machine::load_paths` adds every group that the embedded machine has and the repository's lacks: its states, the gates and `requires` between them, and the entries of `idle.next` that lead there. `load_for` takes the write rules of such a state from the binary only. Without embedded data nothing is added. Old files without `role` get it from the table in `roles.rs`; the comment says for how long: one release.

- [ ] **Step 1: Freeze first.** Write `frozen_answers.rs` against today's code. It records for each of the 13 states and actor root, delegate and none: the guard's exit code and stderr for `src/a.rs`, `lib/a.rs`, `tests/a.rs`, `README.md`, `AGENTS.md`, `docs/spec/{tech,lessons}.md`, `docs/spec/decisions/d1.md`, `docs/superpowers/{specs,plans}/x.md`, `.planning/x`, `.vibe/run/flow/state.json`; the Stop gate for a clean tree, only `src` changed, `src` and `tests` changed, each without a receipt and with a passed one; the drift line of the prompt. Once with the repository's own data, once with embedded data. `VIBE_WRITE_FROZEN=1` writes the fixture.
- [ ] **Step 2: Run** `VIBE_WRITE_FROZEN=1 cargo test --locked -p vibe-flow --test frozen_answers`, then without the variable. Expected: pass. **Commit** `test(flow): freeze guard and stop answers`
- [ ] **Step 3: Write failing tests:** `every_shipped_state_has_the_role_of_the_table`; `no_rust_source_names_a_workflow_state` (every file in `src/` but `roles.rs`, without comments and test modules: no `feature.<phase>` and no `task.<phase>`); `the_approval_word_comes_from_the_gate`.
- [ ] **Step 4: Write failing tests** with a small machine and policy of their own (group `demo`, driver `vibe demo`): `a_driven_state_refuses_a_move_by_hand` (then `state set idle` works); `drive_checks_each_gate_on_the_way`; `drive_writes_one_event` (with the session); `drive_from_another_workflow_goes_through_idle`; `a_foreign_driver_is_refused`; `a_held_lock_is_named`; `code_outside_src_is_matched` (`lib/a.rb`, `Makefile`; not `docs/x.py`, not `README.md`; `SKILL.md` yes; not `/etc/x`); `a_code_rule_steps_aside_for_other_states`; `a_cursor_override_reaches_guard_stop_and_prompt`.
- [ ] **Step 5: Write failing tests** with `machine-0.10` as the repository's own data: `an_old_machine_still_runs_quick_and_strategy` (whole arcs with public commands); `a_missing_group_comes_whole` (remove `quick` from the copy: states, gate, `requires`, write rules and orders come from the binary, and its own `quick` texts are not mixed in); `a_group_that_is_there_is_never_touched`.
- [ ] **Step 6: Run** `cargo test --locked -p vibe-flow`. Expected: the new tests fail, `frozen_answers` passes.
- [ ] **Step 7: Implement** in this order, with `frozen_answers` green after each: roles and the table above, `with_cursor`, drivers and `drive`, `@code`, missing groups.
- [ ] **Step 8: Update the notes.** Remove the `**Planned**` line in `engine-module-boundaries.md`. In `rust-flow-gates.md` only the sentence about `/flow` stays.
- [ ] **Step 9: Run** `cargo test --locked -p vibe-flow && cargo test --locked -p vibe`. Expected: pass, and `git diff --stat crates/vibe-flow/tests/fixtures/frozen-answers.json` is empty since step 2.
- [ ] **Step 10: Commit** `feat(flow): ask for roles, not state names`

### Task 6: Orders move to their owners

**Files:**
- Modify: `flow/state-machine.json` (`skill` of the `quick.*`, `strategy.*` and `setup.*` states), `flow/SKILL.md`, `quick/SKILL.md`, `strategy/SKILL.md`, `config/SKILL.md`, `crates/vibe-flow/src/orders.rs:136-175`, `flow/README.md`, `docs/flow.md`, `docs/spec/tech/rust/rust-flow-runtime.md`, `docs/spec/parts/flow/flows/workflow-surface.md`, `docs/spec/parts/flow/areas/flow-tool.md`, `CHANGELOG.md`
- Test: `crates/vibe-flow/tests/state_machine.rs`, `tests/cli.rs`, `crates/vibe/tests/{payload,cmd_flow}.rs`, unit tests in `crates/vibe/src/repoinit.rs:612-665` and `crates/vibe-flow/src/orders.rs:428`

- The eight blocks `<!-- vibe:orders:quick.* -->`, `strategy.*` and `setup.*` move word for word. The `feature.*` blocks stay in `flow` (its `skill` value is `vibe`, which means flow's own `SKILL.md`).
- The `## setup` section of `flow/SKILL.md` moves to `config/SKILL.md` as `## Set up vibe in a repository`. `flow` keeps one line that points there. `config`'s description becomes: `Use when changing agent setup (vibe install or sync, MCP servers, skills, instructions), checking drift, or setting up vibe in a repository.` The `vibe` routing table follows for the setup words.
- **Where an order is read:** the repository's own skill file next to its flow data, then the embedded skill, then the generic line. Today the embedded skill is used only when the machine is embedded too, so a repository with its own flow data and no `quick` skill would lose its orders.
- An older repository machine that says `skill: vibe` for `quick.*` reads its own `SKILL.md`. If the block is not there, use the embedded skill of the owner.

- [ ] **Step 1: Change the tests first.** `state_machine.rs` reads each state's orders from its linked skill: `orders()`, `every_linked_skill_and_delegate_exists`, `every_state_has_orders_that_follow_the_machine`, `the_orders_name_simplify_and_compound` and `injected_text_stays_within_its_budget`. Add `no_order_stands_in_two_skills`. The unit tests in `repoinit.rs` (`never create a spec root unasked`, the `quick.triage` block) and `orders.rs` (`quick.fix`) read each text from its new owner and keep their assertions. The goldens in `fixtures/conductor/` must not change.
- [ ] **Step 2: Write failing tests** in `crates/vibe/tests/cmd_flow.rs`: `orders_come_from_the_binary_when_the_skill_is_missing` (repository with its own `flow` data and no other skill: `vibe flow orders quick.fix` prints the real block); `the_repositorys_own_orders_win`; `an_old_machine_file_still_has_orders` (`machine-0.10`).
- [ ] **Step 3: Run** `cargo test --locked -p vibe-flow; cargo test --locked -p vibe --lib --test cmd_flow`. Expected: fail.
- [ ] **Step 4: Implement** the move and the lookup order.
- [ ] **Step 5: Update the notes.** Remove the line in `rust-flow-runtime.md`. In `workflow-surface.md` only the `task.*` states stay planned. In `flow-tool.md` only the feature steps and their orders stay. `CHANGELOG.md`, *Unreleased*: plans without a spec root, closed plans, the lessons library, guests keep no run files, roles and drivers for workflow authors, where orders live.
- [ ] **Step 6: Run** `cargo test --locked -p vibe-flow && cargo test --locked -p vibe && bash scripts/check.sh spec && bash scripts/check.sh docs`. Expected: pass, `fixtures/conductor/` and `frozen-answers.json` unchanged.
- [ ] **Step 7: Build and try** the real thing in this repository: `cargo install --path crates/vibe`, then `vibe flow orders quick.fix`, `strategy.spec`, `setup.apply`. Expected: the same text as before the change.
- [ ] **Step 8: Commit** `refactor(flow): move orders to their workflow`

---

## After the last pull request

The design and this plan stay until the task feature is done, because it builds on both. The last sub-session of the [task plan](2026-12-28-task-end-to-end.md) closes both features. The status lines of D61, D65 and D66 belong to `strategy`; name them in the report.

## Open points

Holes in the design, with the choice this plan makes.

1. **Closed plans are read from the repository's Git history only.** A plan that was closed inside the private store stays `feature_not_found`, as today. New plans never go there.
2. **`setup.apply` has no role.** The drift nudge asks the write rules instead, so today's answers stay the same.
3. **One move, one ledger event.** `drive` can pass several edges at once, for example after a tick undid two phases. It checks each edge but records only start and end.
4. **`vibe uninstall` leaves the run folders of guests** in vibe's state folder, like it leaves `.vibe/run/` today.
5. **A review that needs a person or could not run** neither counts as a failed one nor ends the row.
6. **Library lessons are not tied to a repository.** A lesson from one guest repository shows up in every repository when the tag fits. D61 plans one place per repository for later.
7. **A guest that deletes and clones again at the same path** finds its old run files. Reviews are tied to the code, so an old one does not count for other code.
