# `task` from a brief to a mergeable PR — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One brief leads to a pull request that is ready to merge, and a new session continues at the right step.

**Architecture:** `vibe task` becomes a small recorder with its own state file: five commands, three blocking checks. It reads plans through `vibe-spec` and reviews through `vibe-flow`; neither of them learns about tasks. The `task` skill, its references and four subagents do the work. The workspace code goes.

**Tech Stack:** Rust 1.88, clap, serde_json, Markdown skills and agents, Python 3 standard library for the eval.

**Spec:** `docs/superpowers/specs/2026-12-28-task-end-to-end-design.md`

## Global Constraints

- **No new dependency.** The `vibe` crate has `clap` and `serde_json`, no `serde`. State is read and written through `serde_json::Value`.
- **Crate edges as D20 and D54:** `vibe` links `vibe-core`, `vibe-spec` and `vibe-flow`; the last two never link each other. No new crate.
- **Only three checks block:** `build`, `pr` and `fix`. Each refusal exits 1, changes nothing and prints a way out. Each way out has a test. Every other finding warns, and the move still happens.
- **Unknown is never zero or clean.** A value that cannot be read prints `unknown`. Broken state is an error, never "no task".
- **vibe never deletes, moves or edits an existing `~/vibe-tasks` folder.** It only prints commands.
- **No paid eval** in this plan. `eval/selftest.py` and `eval/probe` are free.
- **Tests set their own `VIBE_STORE` and `VIBE_STATE`,** and unset `CLAUDE_PROJECT_DIR`. Never the real home folder.
- **One builder at a time.** The tasks run in order.
- **Budgets:** orders at most 400 bytes each and 275 on average (the average is nearly used up, so no order may grow); the `AGENTS.md` block at most 200 words; house rules at most 300 words.
- **`docs/spec/` is frozen** until the wrap-up of this feature. Then only the files under the design's *Shape changes* change (see [Wrap-up](#wrap-up)).
- Text for agents and people is short, plain English. It says when to use a thing first.
- Never `git add -A`. Stage by name. Never force-push.

## Order

| Part | Branch, one PR each | Tasks | Can start |
|---|---|---|---|
| 1 Engine | `claude/task-engine` | 1 to 4 | now, from the branch that holds this plan |
| 2 CLI | `claude/task-cli` | 5 to 10 | Task 5 now; Task 6 needs 2 and 3; Task 7 needs 4. Merge after Part 1 |
| 3 Agents and skill | `claude/task-skill` | 11 to 13 | after Part 2 |

- Tasks 1 and 2 (`vibe-spec`) and Tasks 3 and 4 (`vibe-flow`) do not touch each other.
- Every part leaves `main` working. After Part 1 nothing looks different. After Part 2 the new commands work with a one-page skill. Part 3 brings the workflow.
- Do not release between Part 2 and Part 3.
- Before each push: `task check`. Quote the result in the PR.

## Review Focus

1. A change ships its own `.vibe/run/task/<slug>.json` in Git, with an approval inside. It must not count. (Task 6: `a_state_file_that_git_tracks_is_refused`)
2. The agent works in a linked worktree, and the host still names the main checkout in `CLAUDE_PROJECT_DIR`. The task, the printed commands and the hook line belong to the worktree. (Task 6: `a_worktree_has_its_own_task`; Task 9: `the_line_follows_the_worktree`)
3. The user is on `main`, the plan is in the private store, and then `git switch -c` runs. The plan must still be found. (Task 7: `the_plan_follows_a_new_branch`)
4. An overruled finding hides that a review stage never ran. The review must not count as passed. (Task 4: `overruling_a_finding_does_not_hide_a_stage_that_never_ran`)
5. An agent leaves out `--why`, or a value cannot be read. The move happens, and the gap shows in the PR text. (Task 7: `a_warning_without_a_reason_is_recorded`; Task 8: `an_open_gap_is_shown`)

## New files

| File | One job |
|---|---|
| `crates/vibe-spec/src/plan_home.rs` | where a feature's design and plan live, and getting that place ready |
| `crates/vibe-flow/src/review/standing.rs` | does a finished review still count for this code |
| `crates/vibe-flow/src/wrap_up.rs` | what a wrap-up still misses, shared with `compound` |
| `crates/vibe/src/git.rs`, `crates/vibe/src/old_workspaces.rs` | Git calls that were in `workspace/`; the doctor lines |
| `crates/vibe/src/task/{mod,state,step,render,pr_body}.rs` | the task: model, file, moves, text, PR text |
| `crates/vibe/src/cmd/task.rs` | arguments and exit codes |
| `crates/vibe/src/hookengine/task.rs` | the reminder line, the idle rules, the builder stop |
| `tasks/agents/*.md`, `tasks/reference/*.md` | four agents, four references |

---

# Part 1: engine work that stands alone

### Task 1: Plans in a repository that has only `docs/superpowers/`

**Files:**
- Modify: `crates/vibe-spec/src/root.rs` (after `discover_context`, line 168), `crates/vibe-spec/src/context.rs:656-695`, `crates/vibe-spec/src/cli.rs:1165` and `:1611` (for `Command::Promote` only), `crates/vibe-spec/src/promote.rs:450-480`, `crates/vibe-spec/src/api.rs` (`execute`)
- Test: `crates/vibe-spec/tests/superpowers.rs`, `crates/vibe-spec/tests/promote.rs:871`, `crates/vibe-spec/tests/mcp.rs`

**Interfaces — produces:**

```rust
// root.rs
/// `discover`, and on `Miss::NotFound` the absent `<git top>/docs/spec` when
/// `<git top>/docs/superpowers` is a real folder.
pub(crate) fn discover_documents(cwd: &Path, flag: Option<&Path>, env: Option<&OsStr>) -> Result<Root, Miss>;
// context.rs
impl SpecContext { /// `no_spec_root` when a repo-first spec root is not on disk.
    pub(crate) fn require_spec_root(&self) -> Result<(), SpecError>; }
```

- `root::discover` and `is_spec_less` stay as they are. The hooks use them, and a repository with only `docs/superpowers/` must not suddenly get vibe's routing text.
- Without a spec root these work: `feature status`, `feature read`, `feature task`, `spec_plan`, `spec_tick`, `promote --done`.
- Everything else calls `require_spec_root` and answers `no_spec_root` as today.
- `promote --done` treats the absent root as unchanged, so it asks for `--no-facts`. It must not say "cannot compare".

- [ ] **Step 1: Write failing tests** in `tests/superpowers.rs`. The repository has a commit, `docs/superpowers/{specs,plans}` with feature `auth`, and no spec root:
  - `a_plan_without_a_spec_root_is_read_and_ticked`: `feature status auth` exits 0 and lists `Task 1`; the tick changes one byte; no `docs/spec` and no `.vibe` folder exists afterwards.
  - `spec_plan_and_spec_tick_work_without_a_spec_root` (in `tests/mcp.rs`).
  - `other_commands_still_say_no_spec_root`: `validate --json`, `lessons-for x --json` and `feature check auth` exit 3 with `no_spec_root`.
  - `a_repository_without_either_folder_still_says_no_spec_root`.
- [ ] **Step 2: Write failing tests** in `tests/promote.rs`:
  - `done_works_without_a_spec_root`: without a reason it refuses and names `--no-facts`; with `--no-facts "no spec here"` both files are gone.
  - Change `done_refuses_in_a_shallow_clone`. The new text for both argument sets: `promote: refused — this is a shallow clone, so the branch base is unknown; run: git fetch --unshallow; nothing deleted`.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-spec --test superpowers --test promote --test mcp`. Expected: the new tests fail with `no_spec_root` or the old text.
- [ ] **Step 4: Implement.** Use `discover_documents` at both discoveries in `context.rs` (the second one checks the first again) and for the `found` of `Promote`. Ask `git::shallow` before `git::branch_base` in `promote::done`.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-spec && cargo test --locked -p vibe --test spec_less_parity --test review_requirements --test hookengine`. Expected: pass.
- [ ] **Step 6: Commit** `feat(spec): read plans without a spec root`

### Task 2: A plan home in every repository

**Files:**
- Create: `crates/vibe-spec/src/plan_home.rs`
- Modify: `crates/vibe-spec/src/lib.rs`, `crates/vibe-spec/src/feature_ops.rs` (`feature_task`, the tick), `crates/vibe-spec/src/storage.rs:323-333` (`init_project`)
- Test: `crates/vibe-spec/tests/plan_home.rs` (new), `crates/vibe-spec/tests/feature_tools.rs`, `crates/vibe-spec/tests/projects.rs`

**Interfaces — produces** (exported from `lib.rs`):

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanPlace { SpecRoot, SuperpowersFolder, PrivateStore }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanHome {
    pub place: PlanPlace,
    /// Absolute folder that holds `specs/` and `plans/`.
    pub artifacts: PathBuf,
    /// Absolute spec root; `None` when there is none on disk.
    pub spec_root: Option<PathBuf>,
}
/// Which place fits. Reads only.
pub fn plan_place(runtime: &Runtime, checkout: &Path) -> Result<PlanPlace, SpecError>;
/// The place, ready to write. `from` is the branch the work was on before, if any.
pub fn prepare_plan_home(runtime: &Runtime, checkout: &Path, from: Option<&str>) -> Result<PlanHome, SpecError>;

pub struct FeatureFiles { pub design: Option<PathBuf>, pub plan: Option<PathBuf>, pub tasks: Vec<PlanTask>, pub next: Option<NextStep> }
pub struct NextStep { pub task: String, pub step: usize, pub text: String }
/// `Ok` with both paths `None`: no such feature. Works for every place.
pub fn feature_files(runtime: &Runtime, checkout: &Path, feature: &str) -> Result<FeatureFiles, SpecError>;

pub struct StoreCommit { pub history: PathBuf, pub revision: String }
/// Records raw edits in the store's history. `None` outside the private store.
pub fn save_plan_home(runtime: &Runtime, checkout: &Path) -> Result<Option<StoreCommit>, SpecError>;
/// The command that closes the feature, with a fresh `--expect` for the store. The caller decides `no_facts`.
pub fn close_command(runtime: &Runtime, checkout: &Path, feature: &str, no_facts: Option<&str>) -> Result<String, SpecError>;
```

Rules:

| Repository | Place |
|---|---|
| registered global-first | `PrivateStore`, also when `docs/superpowers/` or a spec root appears later: the store's own rule (`context.rs:544`) |
| spec root found, or registered repo-first | `SpecRoot` (without a root on disk: `<top>/docs/superpowers`) |
| no spec root, `docs/superpowers/` is a folder | `SuperpowersFolder` |
| anything else | `PrivateStore` |

- `prepare_plan_home` for `PrivateStore` runs the existing `ProjectInit` (global-first) or, for a known project, `BranchInit`. It makes `specs/` and `plans/`. It writes nothing in the repository.
- **Save the base before `BranchInit`.** `BranchInit` copies the last recorded revision of the base (`branch.rs:81`), not the files on disk. Take a snapshot of the base first, with the project and the base branch as selector and no checkout. Otherwise a plan written on `main` is missing after `git switch -c`.
- Base for `BranchInit`: `from` when the store has it, else the default branch, else the oldest branch of the project.
- Detached `HEAD`: error `named_branch_required` with the text `this checkout is on no branch; run: git switch -c <name>`.
- A tick in the private store saves raw edits first. When `feature_task` or the tick gets `dirty_tree`, it takes a snapshot with a fresh token and tries once more. `snapshot` itself stays a command.

- [ ] **Step 1: Write failing tests** in `tests/plan_home.rs`: `the_place_follows_the_repository` (every row above, the first one also with a spec root added later); `a_guest_repository_stays_untouched` (compare the full file list and `.git/info/exclude` before and after); `preparing_twice_changes_nothing`; `a_new_branch_gets_the_plan_of_the_old_one` (write the plan on `main` by hand, do NOT snapshot, `git switch -c task/x`, prepare with `from = main`: `feature_files` finds the same bytes); `a_worktree_of_a_known_project_is_attached`; `no_branch_says_how_to_make_one`; `the_close_command_works_as_printed` (run it with `sh -c`, both files are gone; in the store with a `no_facts` reason, because its seeded spec did not change); `a_saved_plan_can_be_read_from_its_commit` (`git --git-dir <history> show <revision>:superpowers/plans/<file>`).
- [ ] **Step 2: Write the failing test** `a_fresh_store_plan_can_be_ticked_at_once` in `tests/feature_tools.rs`: write the plan file by hand, no snapshot, tick through `spec_tick` and through `feature task`. Today both say `dirty_tree`.
- [ ] **Step 3: Write failing tests** in `tests/projects.rs`:
  - `an_empty_private_project_can_move_into_the_repository`: `project init --mode repo-first` on a global-first project succeeds. The registry says repo-first, `docs/spec/` is seeded, and the store's history folder still exists. Give the store files an `updated:` date in the past: an untouched seed stays empty on the next day.
  - `a_private_project_with_notes_does_not_move` and `a_private_project_with_a_plan_does_not_move`: refused with `mode_migration_required`. The message names the branch and the absolute path: `the private store still holds <absolute path>/spec/lessons.md for branch main; move it by hand first`.
- [ ] **Step 4: Run** `cargo test --locked -p vibe-spec --test plan_home --test feature_tools --test projects`. Expected: compile errors, then failures.
- [ ] **Step 5: Implement.** "Empty" means for every branch of the project: `superpowers/` has no file, and `spec/` holds exactly the seed files. `init::seed` writes today's date (`init.rs:322`), so fill each template with the `updated:` value of the file you compare, not with today. Read each branch from its working folder, not only from history. Check under the project lock. The move changes `mode` only; nothing in the store is deleted.
- [ ] **Step 6: Run** `cargo test --locked -p vibe-spec`. Expected: pass. `mode_migration_and_ambiguous_remote_aliases_fail_closed` (`tests/projects.rs:235`) moves an empty project and expects a refusal: add a note to its store first, then the refusal stays right. `tests/storage.rs:69` is another case and stays.
- [ ] **Step 7: Commit** `feat(spec): prepare a plan home anywhere`

### Task 3: Reviews leave no trace in a repository without vibe

**Files:**
- Modify: `crates/vibe-flow/src/paths.rs`, `crates/vibe-flow/src/cli.rs:223`, `crates/vibe-flow/src/cmd/review.rs:682`, `crates/vibe-flow/src/runtime.rs:11`, `crates/vibe-flow/src/simplify.rs:234`, `crates/vibe-flow/src/review/run.rs:230`, `crates/vibe-flow/src/candidate.rs:159`, `crates/vibe-flow/src/review/brief.rs:170`; every `with_embedded` call in `crates/vibe/src` (`hookengine/mod.rs:329`, `cmd/doctor.rs:341`; `board/facts.rs:251` reads only the cursor and stays)
- Test: `crates/vibe/tests/guest_run_files.rs` (new), `crates/vibe-flow/tests/review.rs`, unit tests in `paths.rs`

**Interfaces — produces:**

```rust
// paths.rs
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunHome { /// `<root>/.vibe/run`, or `<state>/checkouts/<hash>`.
    pub dir: PathBuf, pub guest: bool }
/// Both places of a checkout, wherever its files are now: in the repository, in the state folder.
pub fn run_places(root: &Path, env: &dyn Env) -> Result<[PathBuf; 2], String>;
/// The one place that decides where run files of a checkout go.
pub fn run_home(root: &Path, env: &dyn Env) -> Result<RunHome, String>;
impl FlowPaths {
    /// `resolve`, then the embedded data, then the run home. The shipped binary uses only this.
    pub fn shipped(root: Option<&Path>, vibe_dir: Option<&Path>, cwd: &Path, env: &dyn Env, embedded: Embedded) -> FlowPaths;
    pub fn run_home(&self) -> &RunHome;
}
```

- `<state>` is `VIBE_STATE`, else the state folder of `vibe_core::dirs::Env`. `<hash>` is `vibe_core::markers::hash_bytes` of the canonical checkout path.
- **Guest** means none of these: the line `<!-- vibe:instructions:start -->` in `AGENTS.md`, `.vibe/spec.json`, a spec root (`orders::spec_root`), a state machine of its own, a cursor file. A left-over `.vibe/run/` alone does not count.
- **Adoption does not lose a review.** A checkout whose `<state>/checkouts/<hash>/flow/` exists stays a guest here, also when a cursor, the vibe block or `docs/spec/` appears later. Its review runs, dismissals and simplify receipt stay valid and stay where they are; nothing is moved or copied. A checkout that was adopted before its first review uses `.vibe/run/flow/`.
- In a guest only `simplify_path()` and `reviews_dir()` move, to `<dir>/flow/`. The cursor, ledger and evidence stay where they are; D61 plans those for later.
- `FlowPaths::resolve` alone never moves anything, so the standalone tests keep their paths.

Traps, each checked in the code:
- `cmd/review.rs:682` resolves the paths a second time, without the embedded data. It must keep the caller's decision.
- `runtime::confined` and `run::store_through_link` measure against the project root. For guest files the anchor is `run_home().dir`.
- `simplify::untracked` passes the receipt to `tracked_engine_state`, which refuses a file outside the project. Pass `None` for guest files.

- [ ] **Step 1: Write failing tests** in `guest_run_files.rs`, with the built `vibe` linked as `vibe-spec`, the fake host `crates/vibe-flow/tests/support/fakehost` as `claude`, and scratch `VIBE_STATE` and `VIBE_STORE`:
  - `a_guest_review_writes_nothing_into_the_repository`: `vibe flow simplify done --check true`, then `vibe flow review`. `git status --porcelain --ignored` is empty and `<repo>/.vibe` does not exist.
  - `the_same_commands_find_their_files_again`: `review fetch <run>`, `review dismiss`, `pr-section` and a second `simplify` read the moved files.
  - `an_adopted_repository_keeps_them` and `a_repository_with_a_cursor_keeps_them`.
  - `two_worktrees_do_not_share_run_files`.
  - `a_review_survives_adoption`: review in a guest, then add a cursor, in a second case `docs/spec/`: `review fetch <run>` and the dismissed ids still answer.
- [ ] **Step 2: Write the failing test** `a_task_note_does_not_make_a_review_stale` in `vibe-flow/tests/review.rs`: `.vibe/run/task/x.json` is untracked. Change it while the fake reviewer runs (`touch.<key>`). The verdict stays `passed`. Do it once with the path ignored and once not ignored.
- [ ] **Step 3: Run** `cargo test --locked -p vibe --test guest_run_files; cargo test --locked -p vibe-flow --test review`. Expected: both fail.
- [ ] **Step 4: Implement.** Add `.vibe/run/task` to `candidate::excluded` and `brief::engine_output`. Update their doc comments.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-flow && cargo test --locked -p vibe`. Expected: pass. A test that fails only because its fixture became a guest gets the marker line in `AGENTS.md`; do not weaken its assertion.
- [ ] **Step 6: Commit** `fix(flow): keep run files out of guest repos`

### Task 4: Does a review still count, and what does a wrap-up miss

**Files:**
- Create: `crates/vibe-flow/src/review/standing.rs`, `crates/vibe-flow/src/wrap_up.rs`
- Modify: `crates/vibe-flow/src/candidate.rs`, `crates/vibe-flow/src/review/run.rs:434-530`, `crates/vibe-flow/src/review/summary.rs` (`prose`), `crates/vibe-flow/src/simplify.rs`, `crates/vibe-flow/src/cmd/compound.rs:943-1140`, `crates/vibe-flow/src/lib.rs`
- Test: `crates/vibe-flow/tests/review_standing.rs` (new), `crates/vibe-flow/tests/simplify.rs`, `crates/vibe-flow/tests/compound.rs`

**Interfaces — produces:**

```rust
// review/standing.rs, re-exported from review
pub struct Open { pub id: String, pub summary: String }
pub struct Standing {
    pub run: String,
    pub feature: Option<String>,
    /// The verdict as if the findings in `overruled` were settled.
    pub verdict: gate::Verdict,
    pub reason: Option<String>,
    pub human_checks: Vec<String>,
    /// Findings that still block.
    pub open: Vec<Open>,
    /// Every finding of the run, for checking an id.
    pub findings: Vec<Open>,
    /// The code files are the ones the review saw.
    pub current: bool,
}
pub fn standing(paths: &FlowPaths, run: &str, overruled: &[String]) -> Result<Standing, String>;
/// The newest finished run of `feature`; `Ok(None)` when there is none.
pub fn latest_run(paths: &FlowPaths, feature: &str) -> Result<Option<String>, String>;
/// The parsed `latest.json` of a finished run, for `summary::read_parts`.
pub fn result_of(paths: &FlowPaths, run: &str) -> Result<serde_json::Value, String>;
// simplify.rs — Ok(None): no pass was recorded
pub fn is_current(paths: &FlowPaths) -> Result<Option<bool>, String>;
// wrap_up.rs — one line per gap; Err: it could not be checked
pub fn gaps(paths: &FlowPaths, spec_root: Option<&Path>, design: &str) -> Result<Vec<String>, String>;
/// `## Shape changes` says `none`. A design without the section declares nothing: false.
pub fn declares_none(design: &str) -> Result<bool, String>;
// summary.rs
pub fn prose(text: &str) -> String;
```

- A run writes a new private file `standing.json` next to `latest.json`: `v`, `code` (identity of the code files when the run began), `reviewed` and `live` (both candidate digests), `blocking_tiers`, `allow_skip_without_requirements`, `human_checks`. It is not part of `contracts/review.schema.json`.
- `code` is the identity of all tracked and untracked, not ignored files for which `simplify::is_code` is true, without the harness's own files (`candidate::OWN`), as `tree_without` does. So a tick or a note does not count, a code change does. A merge of the base branch counts when it brings code.
- `standing` builds `gate::Facts` from the stored files, marks each overruled finding as acknowledged and calls `gate::derive`. It does not write verdict rules of its own.
- A run without `standing.json` is an error: `this review is from an older vibe; run it again`.
- A run that Git tracks is refused, as `pr::render` does.
- `is_current` compares code files only, so ticks after the pass do not void it. A failed `simplify done` empties `tree` and keeps `files` (`simplify.rs:284`): an empty `tree` is `Some(false)`, whatever the files say.
- `gaps` holds the checks that `compound` has today: a declared shape file that is unchanged, an open `questions/tension-*` note. New: active rules that are not up to date. `compound` keeps its behaviour and its texts; move the shared code, do not copy it.

- [ ] **Step 1: Write failing tests** in `review_standing.rs`: `a_passed_review_stands`; `a_tick_or_a_note_does_not_make_it_old` (edit a `.md` file); `a_code_change_makes_it_old`; `a_new_untracked_code_file_makes_it_old`; `the_harness_log_does_not` (`.agents/flow/warnings.log`, not ignored); `a_commit_of_the_same_code_does_not`; `a_base_merge_that_brings_code_makes_it_old`; `an_overruled_finding_clears_the_verdict`; `one_of_two_blocking_findings_still_blocks` (`open` holds the other); `overruling_a_finding_does_not_hide_a_stage_that_never_ran` (S-2 `could_not_run` plus one blocking finding: overruled gives `HumanNeeded`); `a_run_that_git_tracks_is_refused`; `a_run_from_an_older_vibe_says_so`; `an_unknown_run_is_an_error`; `the_latest_run_belongs_to_the_feature`.
- [ ] **Step 2: Write failing tests** `the_pass_survives_a_plan_tick`, `a_failed_check_ends_the_pass` and `no_pass_is_not_an_old_pass` in `simplify.rs`, and `gaps_and_compound_agree` in `compound.rs` (the same three trees give the same lines).
- [ ] **Step 3: Run** `cargo test --locked -p vibe-flow --test review_standing --test simplify --test compound`. Expected: compile errors.
- [ ] **Step 4: Implement.** Take `code` where `record_tree` runs, before any agent starts.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-flow`. Expected: pass, and no golden of `latest.json` or `report.md` changed.
- [ ] **Step 6: Commit** `feat(flow): tell if a review still counts`

---

# Part 2: the new `vibe task`

### Task 5: Cut the workspaces

**Files:**
- Create: `crates/vibe/src/git.rs`, `crates/vibe/src/board/ledger.rs`, `crates/vibe/src/old_workspaces.rs`
- Delete: `crates/vibe/src/workspace/`, `crates/vibe/tests/task_*.rs`, `crates/vibe/tests/e2e_task.rs`, `contracts/task-status.schema.json`, `contracts/fixtures/task-status/`
- Modify: `crates/vibe/src/lib.rs:21`, `main.rs:111-280`, `cmd/task.rs`, `cmd/board.rs`, `cmd/doctor.rs:79-113`, `board/{places,facts,rows,screen,keys,view}.rs`, `paths.rs` (`store_archive`), `flow.rs` (`run_flow`), `tooling.rs:124`; `crates/vibe-flow/src/{cursor.rs:80-110,inject.rs:89,cmd/state.rs:29,status.rs:354,cmd/compound.rs:424}`; `crates/vibe-spec/src/mcp.rs:23`
- Docs: `README.md:150-192,262`, `docs/cli.md:64-128`, `tasks/SKILL.md`, `tasks/README.md`, `vibe/SKILL.md:59-93`, `vibe/reference/tools.md:41,72-73`, `flow/SKILL.md:27-28`, `quick/SKILL.md:26-27`, `config/SKILL.md:27`, `flow/gsd.md:28`, `docs/brand/metadata.md:5`, `scripts/brand/render.py:265`
- Test: `crates/vibe/tests/{board_places,board_status,cmd_doctor,cli_surface,contracts,docs_truth,payload}.rs`, `common/ws.rs`, `crates/vibe-flow/tests/{cli.rs:709-760,compound.rs:484}`, `crates/vibe-spec/tests/mcp.rs:2915`

**Interfaces — produces:**

```rust
// git.rs: moved unchanged — run, run_within, output_within, output_by, worktrees, worktrees_within,
// path_from_git, is_repo, toplevel, head_branch, common_from_files, PROBE_LIMIT, tests::{hang, init_repo}
// board/ledger.rs: moved unchanged — Ledger, ledger, parse_ts, now_secs
// old_workspaces.rs — doctor lines; empty when there is no workspaces.json
pub fn lines(store: &Path) -> Vec<String>;
```

- **Keep** `workspace_graph.rs` and `tests/workspace/`: they check Cargo crate edges. Keep `hookengine/worktree.rs`, `review --worktree` and `simplify --worktree`: they do not depend on task folders. Keep `Fx` in `common/ws.rs`.
- **Board:** `Kind::Workspace` goes. A member worktree is an ordinary checkout again.
- **Between this task and Task 6** `vibe task` prints `no task here` and exits 0. `tasks/SKILL.md` keeps its name and says: `Task state is being rebuilt. For planned work load flow.` This never reaches `main` alone.

Doctor text, one block per folder that still exists:

```text
old task folder /home/u/vibe-tasks/login-fix (vibe no longer manages it)
  its spec/, docs/superpowers/ and brief.md are in no Git repository: copy what you need
  then: git -C /code/api worktree remove /home/u/vibe-tasks/login-fix/api
```

A `workspaces.json` that cannot be read gives `old task folders: cannot read <path>: <why>`. These lines never change the exit code. The three old `workspace lock` lines go. The code comment says: remove in the release after the next one.

- [ ] **Step 1: Write failing tests** in `cmd_doctor.rs`: `old_task_folders_are_listed_and_left_alone` (compare the folder's files before and after; the printed command removes the worktree); `a_folder_that_is_gone_is_not_listed`; `an_unreadable_registry_is_named`. Write `an_old_workspaces_file_changes_nothing_on_the_screen` in `board_places.rs`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test cmd_doctor --test board_places`. Expected: the new tests fail.
- [ ] **Step 3: Move** the kept Git and ledger code first, build, then delete. Let the compiler list the callers.
- [ ] **Step 4: Rewrite the tests** that need a workspace: grouping, idle rows and worktrees get plain checkouts instead. Delete a test only when its behaviour is gone. In `contracts.rs` remove the `task-status` table row, `TASK` and its planted defects.
- [ ] **Step 5: Clean the texts.** `mcp.rs:23` loses `(a task workspace: its root)`; turn its test into `the_introduction_names_no_workspace`. `compound.rs` `no_git` keeps `The design and plan stay where they are.` and loses the workspace sentences after it. In `payload.rs`, `task_to_pr_installed_router_keeps_standalone_routes` loses its store-path checks (line 436), and its table ends at the next blank line instead of *Choose the workspace before design*. Lower the `docs_truth.rs` floors of `tasks/SKILL.md` and `tasks/README.md` to 1; Task 12 raises them.
- [ ] **Step 6: Check** `grep -rniE "vibe-tasks|task workspace|workspaces\.json|task (list|archive|remove)" --include='*.rs' --include='*.md' --include='*.py' crates tasks vibe flow quick config README.md docs/*.md scripts`. Expected: only `old_workspaces.rs`, its tests, and the release note.
- [ ] **Step 7: Run** `task check -- --all`. Expected: pass. Report how many lines went.
- [ ] **Step 8: Commit** `feat(task)!: remove task workspaces`

### Task 6: Task state: `start`, `show`, `note`

**Files:**
- Create: `crates/vibe/src/task/mod.rs`, `task/state.rs`, `task/render.rs`
- Modify: `crates/vibe/src/cmd/task.rs`, `crates/vibe/src/main.rs`, `crates/vibe/src/lib.rs`
- Test: `crates/vibe/tests/task_cli.rs` (new), `crates/vibe/tests/common/task.rs` (new: a repository, stores, fake reviewer, a two-task plan), `crates/vibe/tests/cli_surface.rs:163-205`

**Interfaces — consumes:** Task 2 (all), Task 3 (`run_home`, `run_places`, `FlowPaths::shipped`), Task 4 (`standing`, `latest_run`). **Produces:**

```rust
// task/mod.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Explore, Design, Plan, Build, Review, Fix, Pr, WrapUp, Done, Dropped }
impl Step { pub fn as_str(self) -> &'static str; pub fn parse(s: &str) -> Option<Step>; pub fn is_open(self) -> bool; }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Review, Pr }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind { Decision, Assumption, Check }

pub struct Words { pub text: String, pub at: String }
pub struct Approval { pub words: Words, /** Given at `start`, in the brief. */ pub waived: bool }
pub struct Accepted { pub words: Words, pub reason: Option<String>, pub human_checks: Vec<String> }
pub struct Reviewed { pub run: String, pub head: String }
pub struct Overruled { pub run: String, pub finding: String, pub summary: String, pub why: String }
pub struct Note { pub kind: NoteKind, pub text: String, pub at: String }
pub struct Move { pub from: Step, pub to: Step, pub at: String, pub why: Option<String>, pub warnings: Vec<String>, pub words: Option<Words> }
/// Where the design and plan can be read again after the wrap-up.
pub enum KeptIn { Repo { commit: String }, Store { history: PathBuf, revision: String } }
pub struct Kept { pub from: KeptIn, pub design: Option<String>, pub plan: Option<String> }
pub struct Task {
    pub slug: String, pub goal: String, pub step: Step, pub branch: String,
    pub approval: Option<Approval>, pub accepted: Option<Accepted>, pub review: Option<Reviewed>,
    pub overruled: Vec<Overruled>, pub pr: Option<String>, pub notes: Vec<Note>, pub moves: Vec<Move>,
    pub kept: Option<Kept>, /** The plan's task titles, for the PR text after the wrap-up. */ pub built: Vec<String>,
    pub created: String, pub updated: String,
}
impl Task { /// Counted from `moves`, never stored.
    pub fn rounds(&self, source: Source) -> usize; }

// task/state.rs
/// `dir` holds the open task, else it is where a new one goes. `places` are both folders.
pub struct TaskHome { pub checkout: PathBuf, pub dir: PathBuf, pub places: [PathBuf; 2] }
/// The checkout is the first folder from `cwd` upwards that holds `.git`. Runs no Git, and does
/// not ask `CLAUDE_PROJECT_DIR`.
pub fn home(cwd: &Path, env: &Env) -> Result<TaskHome, String>;
/// The open task. Files only, no Git: for the hook and the status screen.
pub fn peek(home: &TaskHome) -> Result<Option<Task>, String>;
/// `peek`, and refuses a file that Git tracks.
pub fn open(home: &TaskHome) -> Result<Option<Task>, String>;
/// The newest finished task of this branch, for a late fix.
pub fn last_done(home: &TaskHome, branch: &str) -> Result<Option<Task>, String>;
/// Lock, read again, change, write.
pub fn update<T>(home: &TaskHome, slug: &str, change: impl FnOnce(&mut Task) -> Result<T, String>) -> Result<T, String>;
```

- The file is `<run home>/task/<slug>.json`, schema `{"v":1, …}` with the field names above. Only `*.json` files count.
- **Both places are read every time.** A guest that gets a cursor, the vibe block or `docs/spec/` must not lose its task. `home` looks in both folders of `run_places`. The one with an open task wins and stays in use until that task ends; without one, `run_home` decides. `last_done` looks in both too.
- State that does not count is an error with a way out:

| State | Text |
|---|---|
| another `v`, broken JSON, a link | `cannot read <file>: <why>; put it aside: mv <file> <file>.broken, then: vibe task start <slug> --goal "<goal>"` |
| Git tracks the file | `Git tracks <file>, so it may have come with the change; git rm -f <file>, commit, then: vibe task start <slug> --goal "<goal>"` |
| two open tasks | `two open tasks: <file> and <file>; put the wrong one aside: mv <file> <file>.old` |

  `git rm -f`, because a plain `git rm` refuses a changed file and `--cached` would leave the file in force.
- Writes use `vibe_core::lock::Lock` on `task.lock` in that folder, then `write_atomic`. Try for 2 seconds, then name the lock file. Locks never expire.
- Slug: small letters and digits in words joined by single `-`, at most 63 characters.
- Outside Git, `home` fails: `vibe task: this folder is in no Git repository`. On a detached `HEAD`, `start` and `step` fail: `vibe task: this checkout is on no branch; run: git switch -c task/<slug>`.
- Exit codes: 0 done or shown, 1 refused, 2 wrong usage.

`start`, in this order:
1. An open task or a flow cursor that is not `idle`: print it, change nothing, exit 0. First line: `this checkout already has a task; to replace it: vibe task step dropped --why "<reason>"` or `this checkout has an active flow (<state>); finish it, or: vibe flow state set idle`.
2. `prepare_plan_home`. Print one line: `plan home: <artifacts> (in this repository)` or `plan home: <artifacts> (private store; nothing is written here)`.
3. First step: `--pr` gives `pr`; a plan gives `plan`, or with `--approved` `build` (`review` when every step is ticked); only a design gives `plan`; else `explore`.
4. On the default branch, add: `you are on main; before the first commit: git switch -c task/<slug>`. In an adopted repository where Git does not ignore `.vibe/run/`, add: `add .vibe/run/ to .gitignore`.
5. Resumed from a plan without `--approved`: `resume: plan 3/6 steps done · the approval was not recorded here: ask once more`.
6. Note the folder for the status screen with `board::places::note`.

`show` prints exactly the design's block, one fact per line, in that order. Lines without a fact yet are left out, except these: `approved: no`, `plan: none yet`. A read error prints `plan: unknown (<why>)`; the same for `review:`. A waived approval prints `approved: waived in the brief: "<words>"`. If the current branch is another one: `branch task/x (now on main)`.

| Step | `next:` | `then:` | `guide:` |
|---|---|---|---|
| explore | `answer the four questions with task-explorer` | `vibe task step design` | `plan.md` |
| design | `write <artifacts>/specs/<date>-<slug>-design.md` | `vibe task step plan` | `plan.md` |
| plan | `write <artifacts>/plans/<date>-<slug>.md, then show it` | `vibe task step build --approved "<the user's words>"`; waived: without the option | `plan.md` |
| build | `Task 2, step 3: <text>`, or `every step is ticked` | `vibe task step review` | `build.md` |
| review | `vibe flow --root <checkout> review --feature <slug>` | `vibe task step pr --review <run> \| vibe task step fix` | `review.md` |
| fix | `fix the findings, commit` | `vibe task step review` | `review.md` |
| pr | `push the branch, open a draft pull request, wait for checks and comments` | `vibe task step wrap-up --pr <url> \| vibe task step fix` | `pr.md` |
| wrap-up | the close command (Task 7). When design and plan are both gone: `push, wait for green CI, mark the pull request ready` | `vibe task step done` | `pr.md` |

- From the second move into `review` on, the review command gets `--continue`. The engine allows 5 automatic runs per feature, and two times 3 rounds can need 7.
- `guide:` is `task skill, reference/<file>`.
- `show --json`: `{"v":1,"task":null}` or `{"v":1,"task":{slug, goal, step, branch, approved, plan:{path, done, total}, rounds:{review, pr}, review:{run, verdict, current}, pr, next, then}}`. An unknown value is `null`, with a line in `problems`.
- Without a task: `no task here; start one: vibe task start <slug> --goal "<goal>"`, exit 0.

- [ ] **Step 1: Write failing tests** in `task_cli.rs`: `start_records_and_shows_a_task`; `a_second_start_shows_the_first`; `an_active_flow_is_shown_instead`; `a_bad_slug_is_a_usage_error`; `no_branch_names_the_command`; `a_guest_repository_stays_untouched` (full file list, `git status --ignored`); `a_plan_that_is_there_resumes` (0, 1 and all steps ticked, with and without words); `start_with_a_pr_resumes_there` (also when no plan is left); `a_note_is_kept`; `the_block_matches_the_design` (golden text for `review`, with a fake run); `what_cannot_be_read_is_unknown` (plan file without read right, broken `standing.json`); `broken_state_is_an_error_not_no_task` and `a_state_file_that_git_tracks_is_refused` (run the printed way out; the last command starts the task); `a_task_survives_adoption` (start in a guest, then add a cursor file set to `idle`, the vibe block, and `docs/spec/`, one case each: `show`, `note` and the state file stay the same); `two_open_tasks_name_both_files` (the way out works); `a_worktree_has_its_own_task` (with `CLAUDE_PROJECT_DIR` set to the main checkout); `two_notes_at_once_both_land`; `a_held_lock_is_named`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test task_cli`. Expected: fail.
- [ ] **Step 3: Implement.** Text from the user or a file goes to the terminal through `vibe_flow::hook::diagnostic_value`, so it cannot start a line of its own.
- [ ] **Step 4: Update** `task_help_lists_every_verb` for `start`, `show`, `note`, with the flags that exist now.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_cli --test cli_surface`. Expected: pass.
- [ ] **Step 6: Commit** `feat(task): record one task per checkout`

### Task 7: `vibe task step` and its three checks

**Files:**
- Create: `crates/vibe/src/task/step.rs`
- Modify: `crates/vibe/src/task/render.rs`, `crates/vibe/src/cmd/task.rs`, `crates/vibe/src/main.rs`
- Test: `crates/vibe/tests/task_step.rs` (new), `crates/vibe/tests/cli_surface.rs`

**Interfaces — consumes:** Task 4 (`standing`, `latest_run`, `is_current`, `gaps`, `declares_none`, `Store::dismiss`), Task 2 (`prepare_plan_home`, `feature_files`, `save_plan_home`, `close_command`), Task 6. **Produces:**

```rust
pub struct StepArgs { pub to: Step, pub approved: Option<String>, pub review: Option<String>,
                      pub overrule: Vec<String>, pub pr: Option<String>, pub why: Option<String> }
pub enum Stepped { Moved { text: String, warnings: Vec<String> }, Refused(String) }
pub fn step(home: &TaskHome, env: &Env, args: &StepArgs) -> Result<Stepped, String>;
/// The close command of this task, or `None` when design and plan are gone. `show` prints it too.
pub fn close_line(home: &TaskHome, env: &Env, task: &Task) -> Result<Option<String>, String>;
/// The design text, from disk, else from `kept`.
pub fn design_text(home: &TaskHome, env: &Env, task: &Task) -> Result<Option<String>, String>;
```

**The three refusals,** exact text, exit 1:

| Step | When | Text |
|---|---|---|
| `build` | no recorded approval | `not approved: ask the user, then: vibe task step build --approved "<their words>"` |
| `build` | on the default branch | `main is the default branch: git switch -c task/<slug>, then repeat this command` |
| `pr` | no run given, not this feature, stale, or not passed | `the review does not count for this code: <why>`, then the ways out below |
| `fix` | the 4th round from the same source | `3 review rounds are used up: ask the user, then: vibe task step fix --approved "<their words>"` |

`pr` lists each finding that still blocks (`<id>: <summary>`) and then: `another round: vibe task step fix · overrule: vibe task step pr --review <run> --overrule <finding> --why "<reason>" · or the user's words: --approved "<words>"`.

Rules:
- The default branch is the target of `origin/HEAD`, else `main` or `master`. It is never guessed from other names.
- `--approved` means: at `build` the approval; at `pr` the user accepts this review as it is, also without a run; at `fix` one more round. Each further round needs words again. Empty words are a usage error.
- **Accepted words count again** for a later `human_needed` when the reason is the same and every human check was already in the accepted list. A new check asks again.
- `--overrule` needs `--why` and an id of that run, else exit 2 with the known ids. It works at `pr` and at `fix`. At `fix` without `--review` it uses `latest_run(<slug>)`; when there is none, exit 2: `no finished review of <slug>; pass --review <run>`. It also calls `Store::dismiss`, so the next fresh reviewer gets the decided finding.
- **Source of a round:** from `review` it is review; from `pr`, `wrap-up` or `done` it is pr. `fix` to `fix` is no new round. Rounds are never set back.
- Going back to `explore`, `design` or `plan` from `build` or later is a change of scope: the approval is cleared, unless it was waived in the brief. Say so.
- On another branch than recorded: call `prepare_plan_home` with the recorded branch as `from`, record the new one, say so.
- Without an open task, `step fix` opens `last_done` again. Every other step says `no task here`.
- The same step again only adds a missing `--why`, `--pr` or words. `wrap-up` again also refreshes `kept` while the files are there.
- The move to `review` stores the plan's task titles in `built`. It never replaces titles with an empty list.

**Warnings.** The move happens and exits 0. Without `--why` the last line is `say why: vibe task step <step> --why "<reason>"`.

| Step | Warns when |
|---|---|
| any | the move is not one of these: forward by one (`explore`, `design`, `plan`, `build`, `review`, `pr`, `wrap-up`, `done`); `review`, `pr`, `wrap-up` or `done` to `fix`; `fix` to `review`; back to `explore`, `design` or `plan`; to `dropped` |
| `review` | plan steps are open; no simplify pass, or the code changed after it |
| `pr` | uncommitted or untracked files; a plan step is open |
| `wrap-up` | no pull request address |
| `done` | the design or the plan still exists; `wrap_up::gaps` finds something in `design_text`, or there is no design left to check; the review does not count for the code; no pull request address; uncommitted files |
| `dropped` | no reason |

A check that cannot run is a warning too: `the simplify pass is unknown: <why>`.

**`wrap-up`,** in this order:
1. `save_plan_home`, then record `kept`: in the repository the commit and the two paths, in the store the history folder, revision and paths. Only when the files are there. Never replace `kept` when they are gone.
2. In the repository, if the design or plan is not committed: warn that Git cannot restore it, and say `commit it, then: vibe task step wrap-up`.
3. Print what is missing (`gaps`), then `close_line`. For `PrivateStore` pass `spec_root: None` to `gaps`, although the store has a seeded root.
4. When design and plan are both gone, print the row of Task 6 instead of a close command: `promote --done` refuses a second time.

**`--no-facts` in the close command.** `promote --done` refuses an unchanged spec, and the store's seeded spec never changes by itself:

| Place | The command carries |
|---|---|
| `SuperpowersFolder`, `PrivateStore`, `SpecRoot` without a root on disk | `--no-facts "no spec in this repository"` |
| `SpecRoot`, the design declares `none` | `--no-facts "the design declares no spec change"` |
| `SpecRoot`, the design declares files or has no such section | nothing |

**A late `fix`** (from `wrap-up` or `done`, with `kept`) prints how to get the files back, then `commit them with the fix; wrap-up runs again`:

```text
git -C <checkout> restore --source=<commit> --staged --worktree -- <design> <plan>
git --git-dir <history> show <revision>:superpowers/plans/<file> > <artifacts>/plans/<file>
```

- [ ] **Step 1: Write failing tests** for the refusals. After each one the state file is byte-identical, and the printed way out works when it is run: `build_needs_the_words`; `a_waiver_at_start_is_enough`; `build_refuses_the_default_branch`; `pr_needs_a_review_of_this_code` (none, another feature, stale, `gaps_found`, `human_needed`); `an_overruled_finding_needs_a_reason_and_is_not_raised_again`; `accepted_words_count_again_for_the_same_reason`; `a_new_human_check_asks_again`; `the_fourth_round_needs_the_words` (for both sources; review rounds do not use up pr rounds).
- [ ] **Step 2: Write failing tests** for the rest: `each_warning_moves_anyway` (one row per table line); `a_warning_without_a_reason_is_recorded`; `a_late_reason_is_added`; `a_change_of_scope_clears_the_approval`; `the_plan_follows_a_new_branch` (private store, an unsaved plan written on `main`); `a_tick_after_the_review_does_not_matter`; `wrap_up_prints_a_command_that_works` (spec root with a changed file, spec root with `none`, superpowers folder, private store); `after_closing_wrap_up_says_push` (`show` and a second `step wrap-up`; `kept` is unchanged); `done_checks_the_design_that_is_gone` (a declared file is unchanged; the design comes from `kept`); `a_fix_can_overrule_without_naming_the_run` (and exit 2 without any run); `a_late_fix_brings_design_and_plan_back` (repository and private store: run the printed commands, then `vibe flow review --feature` finds the design); `after_a_late_fix_wrap_up_runs_again`; `done_without_a_pull_request_takes_a_reason`.
- [ ] **Step 3: Run** `cargo test --locked -p vibe --test task_step`. Expected: fail.
- [ ] **Step 4: Implement.** Decide everything first, then write once inside `state::update`. `Store::dismiss` runs before the write; a repeated dismissal is harmless.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_step --test task_cli --test cli_surface`. Expected: pass.
- [ ] **Step 6: Commit** `feat(task): move steps with three checks`

### Task 8: `vibe task pr-body`, and the texts for Part 2

**Files:**
- Create: `crates/vibe/src/task/pr_body.rs`
- Modify: `crates/vibe/src/cmd/task.rs`, `crates/vibe/src/main.rs`, `tasks/SKILL.md`, `tasks/README.md`, `docs/cli.md`, `README.md`, `CHANGELOG.md`
- Test: `crates/vibe/tests/task_pr_body.rs` (new)

**Interfaces — consumes:** `result_of`, `summary::{read_parts, prose}`, `review::pr::render`. **Produces:** `pub fn pr_body(home: &TaskHome, env: &Env, diagram_run: Option<&str>) -> Result<(String, Vec<String>), String>` (text, notes for stderr).

Sections in this order. An empty section is left out, except *How it was checked*:

| Heading | Content |
|---|---|
| `## Overruled review findings` | first when there are any: `- <summary> (<id>): <reason>` |
| `## Goal` | the recorded goal |
| `## What was built` | `did` and points of the recorded review, else the task titles in `Task::built` |
| `## How it was checked` | `check` notes; `Independent review: passed (<run>)`, or `accepted without a clear pass: <reason>`, or `not reviewed`; every warning with its reason, or `no reason given` |
| `## Decisions and assumptions` | the notes, assumptions marked `Assumption:` |
| `## Flow` | the mermaid section of `pr::render` for `HEAD`. If it cannot be shown: leave it out, say why on stderr |

The text may be public. Every recorded or reviewer text goes through `summary::prose`. vibe itself adds no absolute path, no approval words and no store location.

- [ ] **Step 1: Write failing tests:** `the_text_comes_from_the_record`; `overruled_findings_come_first`; `an_open_gap_is_shown`; `no_private_text_leaks` (approval words, checkout path and store path do not appear); `markdown_in_a_note_stays_text` (`</details>`, a heading, an image link); `a_missing_chart_is_left_out_and_explained`; `after_wrap_up_the_text_still_works` (plan and design are gone).
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test task_pr_body`. Expected: fail.
- [ ] **Step 3: Implement.** The task titles come from `Task::built`, which Task 7 fills.
- [ ] **Step 4: Write the texts.** `tasks/SKILL.md`: one page with the five commands, the steps and `vibe task` as the way back in. `docs/cli.md` and `README.md`: the same in user words. `CHANGELOG.md` under *Unreleased*:
  - Added: `vibe task` records one task per checkout. A plan can be read and ticked in every Git repository.
  - Changed: reviews and the simplify pass write nothing into a repository without vibe. A private project that is still empty can move into its repository.
  - Removed, first line of the release note: **Before you upgrade, run `vibe task archive <id>` for every task folder you still need.** Their design, plan and brief are in no Git repository. The upgrade deletes nothing; `vibe doctor` lists the folders for one release.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_pr_body --test docs_truth --test payload`. Expected: pass.
- [ ] **Step 6: Commit** `feat(task): print the pull request text`

### Task 9: Hooks: one line, quiet idle rules, a stop for the builder

**Files:**
- Create: `crates/vibe/src/hookengine/task.rs`
- Modify: `crates/vibe/src/hookengine/mod.rs` (`flow_prompt:355`, `flow_session_start:362`, `pre_tool_owners:417`, `fan_out:632`), `crates/vibe/src/hookengine/worktree.rs:25`, `crates/vibe-flow/src/hook.rs` (`guard_as`, `way_out`), `crates/vibe-core/src/shell.rs`
- Test: `crates/vibe/tests/hookengine.rs`, unit tests in `shell.rs` and `hook.rs`

**Interfaces — produces:**

```rust
// vibe-core/src/shell.rs: the words of each simple command, assignments in front removed
pub fn commands(command: &str) -> Vec<Vec<String>>;
// vibe-flow/src/hook.rs: the write guard while a task owns the checkout and the cursor is idle
pub fn guard_for_task(paths: &FlowPaths, stdin: &[u8], actor: Option<Actor>, wrap_up: bool) -> Outcome;
// hookengine/task.rs
pub(super) fn line(event: &Event, root: Option<&Path>) -> Option<String>;
pub(super) fn builder_stop(payload: &[u8], spec_root: Option<&Path>) -> Option<String>;
```

**The line,** exactly: `task csv-export · step review · run: vibe task show`. State that cannot be read: `task state cannot be read · run: vibe task show`.
- It comes on every prompt and at every session start: new, resumed, cleared and compacted, in every repository, with or without flow data.
- While a task is open and the cursor is idle or absent, it replaces the flow's text of that event, warnings included. With an active cursor both are printed.
- It reads files only. No Git.

**`guard_for_task`:** the rule `src-tests` does not apply. In `wrap-up` the other rules are decided as for `feature.compound`: `lessons.md` is allowed, root specs warn. In every other step they are decided as for `idle`. The cursor rule always holds. A block names the way out: `vibe-guard: this write belongs to the wrap-up: vibe task step wrap-up`.

**`builder_stop`** acts when `agent_type` is `task-builder` or ends in `:task-builder`. Only Claude Code sends that. It runs before every other owner and blocks with exit 2:

| Refused | Text |
|---|---|
| `git … push`, `gh pr …`, `vibe task start\|step` as a command | `vibe: the builder does not run "<words>". Report it; the session does this.` |
| a write to the spec root, `.vibe/spec.json` or a design (a path with `superpowers/specs/`, in the repository or the store), by a file tool or a shell write | `vibe: the builder does not change <path>. Report what should change.` |

`vibe task note`, `vibe task show`, ticking and the plan file stay allowed. It stops accidents, not intent; the comment says so.

- [ ] **Step 1: Write failing unit tests** in `shell.rs`: `commands_are_split_and_unwrapped`: `cd a && git -C b push`, `X=1 git push`, `echo "git push"` (one command, `echo`), a here-document that holds `git push` (not a command), `(gh pr create)`.
- [ ] **Step 2: Write failing tests** in `hookengine.rs`: `an_open_task_replaces_the_idle_text`; `the_line_returns_after_compaction` (`source: compact`, then `resume`); `an_active_flow_keeps_its_text`; `a_guest_repository_gets_the_line`; `the_line_follows_the_worktree`; `a_child_repository_with_a_task_gets_its_line` (checkout parent); `a_finished_task_is_silent`; `unreadable_task_state_is_said`; `lessons_open_only_at_wrap_up` and `source_edits_are_quiet_during_a_task` (repository with its own flow data); `the_builder_cannot_push` (plain and `vibe:` name, each row of the table); `the_builder_can_tick_and_commit`; `other_agents_are_not_stopped`.
- [ ] **Step 3: Run** `cargo test --locked -p vibe-core shell; cargo test --locked -p vibe --test hookengine`. Expected: fail.
- [ ] **Step 4: Implement.** `worktree::of` accepts a worktree with a cursor or with an open task. `git` options that take a value (`-C`, `-c`, `--git-dir`, `--work-tree`) are skipped before the subcommand.
- [ ] **Step 5: Run** `cargo test --locked -p vibe-core && cargo test --locked -p vibe-flow && cargo test --locked -p vibe --test hookengine`. Expected: pass.
- [ ] **Step 6: Commit** `feat(hooks): keep an open task in view`

### Task 10: The status screen shows the step

**Files:**
- Modify: `crates/vibe/src/board/facts.rs:131-300`, `board/rows.rs:301-365`, `board/places.rs`, `board/screen.rs`, `board/keys.rs:73`, `board/view.rs`, `docs/cli.md`
- Test: `crates/vibe/tests/board_status.rs`, unit tests in `rows.rs`, `tests/status-screen.test.sh`

**Interfaces — consumes:** `task::state::{home, peek}`. **Produces:** state key `task.<step>` in `Facts::state`; `pub fn read(place: &Place, env: &Env) -> Facts` (today it has no environment, and the state folder of a guest needs one).

- With an idle or absent cursor and an open task: state `task.<step>`, feature = slug, last move = `updated`, plan as for any feature (in the store: `Plan::InStore`).
- Words: Exploring, Designing, Planning, Building, Reviewing, Fixing, In pull request, Wrapping up.
- The screen only shows the step. It does not say that a plan waits for a yes.
- State that cannot be read is `unknown` with a problem line, not idle.
- `Facts` still runs no Git. `keys.rs` text: `the folders where a flow or a task moved`.

- [ ] **Step 1: Write failing tests:** `a_task_shows_its_step`; `a_guest_repository_is_listed_after_start`; `a_finished_task_is_idle`; `broken_task_state_is_a_problem_not_idle`; `an_active_flow_wins_over_a_finished_task`.
- [ ] **Step 2: Run** `cargo test --locked -p vibe --lib board; cargo test --locked -p vibe --test board_status`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the two commands of step 2 and `bash tests/status-screen.test.sh`. Expected: pass.
- [ ] **Step 5: Commit** `feat(status): show the step of a task`

---

# Part 3: agents, skill and proof

### Task 11: The four agents

**Files:**
- Create: `tasks/agents/{task-explorer,task-planner,plan-reviewer,task-builder}.md`, `.claude/agents/<name>.md` (links to them)
- Modify: `crates/vibe/build.rs:101-104` (allow `agents/` and `reference/`), `crates/vibe/src/payload.rs:259-263`
- Test: `crates/vibe/tests/frontmatter.rs:242`, `crates/vibe/tests/payload.rs:287,505`

- `payload.rs` takes agents from `skills/spec/agents/` and `skills/task/agents/`. Only Claude Code gets agent files. Other hosts have the same text at `skills/task/agents/`.
- `vibe spec setup --opencode` stays as it is: OpenCode gets no task skill from an install, so it gets no task agents.
- Every agent file is at most 40 lines.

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
3. When you saw the check pass, tick the step with `spec_tick`, or
   `vibe spec feature task <feature> --id "Task 2" --step 1 --done --expect <revision>`.
Docs and config get a check instead of a test. If a test cannot come first, say why.
If `superpowers:test-driven-development` is installed, follow it.

Findings: check each one in the code first. Fix what is right. If one is wrong, change nothing for
it and say why, with file and line.

A bug or blocker in your way: fix it and report it. Stop for a change of architecture, a new
dependency or a wider scope.

Commit your own files by name, never `git add -A`. Follow the repository's commit style.

You do not: change the spec or the design, approve anything, push, open or comment on a pull
request, run `vibe task step`, start agents, or ask the user.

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

`task-explorer.md`: `tools: Read, Grep, Glob, Bash`, `model: haiku`, description `Use when the task skill needs facts about the code or the spec before a design.` Body: it answers the question in its order, one of: what exists, which spec rules apply (`vibe spec lessons-for <tag>`), what the brief contradicts, what is missing. It returns facts with file and line, and assumptions as `assumption · evidence · what goes wrong if it is false`. It says what it did not find. It never writes. At most 40 lines of answer.

`task-planner.md`: `tools: Read, Write, Edit, Bash, Grep, Glob, Skill`, `model: opus`, description `Use when the task skill has the answers for a design, or a design that needs its plan.` Body:
- It writes the design or the plan, at the exact path in its order, and nothing else. No code, no approval, no question to the user: open points go in the report.
- Design: goal, not goals, `## Context` with *Serves* and *Constrained by*, the choice and why, `## Shape changes` (paths relative to the spec root in backticks, or `none`; without a spec root `none`), decisions, assumptions.
- Plan: follows `superpowers:writing-plans` when installed, else the template in `reference/plan.md`. `### Task N: title`, `- [ ] **Step k: …**`, a `**Spec:**` line with the design's path.
- It does not start another skill, does not ask for an execution mode and does not hand off.
- Parts that could be built side by side: it proposes separate tasks, each with its own slug, branch and PR, and plans only the first.
- The change should stay below 4,000 changed lines, because a review shows no more. Else it says why.
- First line of the report: the path. Then open points, each with a recommendation, and what the plan leaves out.

- [ ] **Step 1: Write failing tests:** extend `spec_agents_declare_name_tools_and_model` into `shipped_agents_declare_name_tools_and_model` with the four names, their folder, model (haiku, opus, opus, sonnet) and at most 40 lines; `read_only_agents_have_no_write_tool` (explorer, plan-reviewer); `task_agents_reach_claude` in `payload.rs` (bytes equal to the source, in `claude/agents/` and in each host's `skills/task/agents/`).
- [ ] **Step 2: Run** `cargo test --locked -p vibe --test frontmatter --test payload`. Expected: fail.
- [ ] **Step 3: Write** the four files and the links. Change `build.rs` and `payload.rs`. Create `tasks/reference/plan.md` with its title only; Task 12 fills it.
- [ ] **Step 4: Run** the command of step 2. Expected: pass.
- [ ] **Step 5: Check by hand** in Claude Code with `claude --plugin-dir`: the four agents are listed, and `task-builder` lists `spec_tick`. If the tool name is not accepted there, remove both `mcp__` entries: the CLI way in the text is enough. Report what you saw.
- [ ] **Step 6: Commit** `feat(task): add the four task agents`

### Task 12: The skill, its references and the routing

**Files:**
- Create: `tasks/reference/{plan,build,review,pr}.md`
- Modify: `tasks/SKILL.md`, `tasks/README.md`, `vibe/SKILL.md:55-94`, `vibe/reference/tools.md`, `flow/SKILL.md:27,40,141,174`, `quick/SKILL.md:26`, `spec/SKILL.md` (routing table, *No spec root* row, `## Wrap-up`), `review/SKILL.md:50-80`, `eval/activation/cases.json:24-30`
- Test: `crates/vibe-flow/tests/state_machine.rs:218-226`, `crates/vibe-flow/tests/fixtures/conductor/dispatch-feature.impl.txt`, `crates/vibe/tests/payload.rs:367-440`, `crates/vibe/tests/docs_truth.rs:260-280`

**`tasks/SKILL.md`** (about 120 lines; it says what to do, the references say how). Description: `Use when a feature must be planned, built and brought to a pull request, from a brief or an issue, or to resume a task.` Argument hint: `[<brief>|<issue>|resume]`. Sections, with the rules each must state:

1. **What it does.** One brief to a PR that is ready to merge. You orchestrate; subagents work. One builder at a time. Merging stays with the user.
2. **Start or resume.** Run `vibe task` first, always, also after a compaction. It names the step, the next command and the guide. A task there: continue it. None: be on `task/<slug>`, then `vibe task start <slug> --goal "<goal>"`. The user already gave a free hand ("no approval needed"): pass their words with `--approved`. Lost container: `start` again; with a PR add `--pr <url>`. Load `spec` before the first design or plan is written: the write guard asks for it.
3. **The steps.** A table: step, who works, what must exist to go on, reference file. After each step run the `then:` command of `vibe task`.
4. **Orders to subagents.** Short: feature, checkout path, what to return. Name the agent (`vibe:task-builder` or `task-builder`). Host without these agents: give the text of `agents/<name>.md` to a normal subagent with a model of the same class. No subagents at all: do the step yourself, one role at a time, and say so in the PR. feature-dev's `code-explorer` for a deep trace and `code-architect` for a real choice, when installed.
5. **What wins over other skills.** Superpowers gives the method only. `brainstorming` does not start `writing-plans`. `writing-plans` does not ask for an execution mode. `subagent-driven-development` skips its final review and its hand-off. Nothing ends in `finishing-a-development-branch`. Save design and plan at the `plan home` path that `start` printed, not where the skills write by default.
6. **When to ask.** Once at the start (one short list), once for the plan. After that only for: something that cannot be undone, a change of scope, three rounds without success, a review without a clear pass that you cannot settle with a reason. Commits, pushes to the task branch, the PR, its comments and the wrap-up need no further yes. A warning of `vibe task` wants a `--why`; it is no reason to stop.
7. **Never.** Force-push, push to the default branch, merge, deploy, delete data, invent the user's words, tick a step whose check you did not see.
8. **Final report.** Overruled findings first. Then: the PR, what was built, the real check results, assumptions, what is left. No CI: say so.

**`reference/plan.md`** (explore, design, plan):
- *Explore:* 1 to 3 `task-explorer`, in parallel, one question each: what exists, which spec rules apply, what the brief contradicts, what is missing.
- *Ask:* a choice that can be undone is taken and noted with `vibe task note decision`. A choice that cannot, or about what the product should do, goes in one list: plain words, a recommendation each. Assumptions go in with their evidence, for the user to correct. `vibe task note assumption` for each that stays.
- *Design:* the session talks, `task-planner` writes. Two or three approaches only when there is a real choice.
- *Plan:* `task-planner` writes. `plan-reviewer`, fresh, checks. Findings go back to the planner. At most 2 rounds; what is left goes to the user as an open point.
- *Template* for a host without Superpowers: goal, `**Spec:**` line, global rules, then per task: files, interfaces, steps (failing test, run, code, run, commit).
- *Work that could run side by side:* propose separate tasks, each with its own branch and PR. Never two builders in one checkout.
- *The approval message:* goal, tasks with one line each, open points with a recommendation, the proposed split, and what the yes covers: commits, pushing the task branch, a PR, its comments, the wrap-up. Then wait for real words and record them with `--approved`.
- Commit design and plan when they are in the repository. In the private store nothing is committed.

**`reference/build.md`**:
- The order is one line: `Build task 3 of csv-export in <checkout>.` Add only what the plan does not say.
- One after another. Run the task's check yourself afterwards. If it fails, untick the step and send the builder back.
- `DONE_WITH_CONCERNS`: settle the concern first. `NEEDS_CONTEXT`: answer, start again once. `BLOCKED`: smaller step or stronger model; a change of scope goes to the user.
- With 1 or 2 plan tasks the review at the end is the only one. From 3 on, each task also gets the task review of `subagent-driven-development`, or a fresh read-only agent with the task, the diff and two questions: is it what was asked, and is it right.
- What the builder fixed on its way becomes `vibe task note decision`. Each check you saw becomes `vibe task note check "<command>: <result>"`.

**`reference/review.md`** (review, fix):
Every `vibe flow` command in the references is written `vibe flow --root <checkout> …`. `CLAUDE_PROJECT_DIR` beats the working directory, so in a worktree the plain command would look at the main checkout.

1. `vibe flow --root <checkout> simplify`, follow its list, then `vibe flow --root <checkout> simplify done --check "<test command>"`.
2. The repository's checks. Try the goal as a user would: run it, look at it.
3. Commit, then the review command that `vibe task` prints. Do not edit files while it runs. Long run: `vibe flow --root <checkout> review start --feature <slug>`, then `vibe flow --root <checkout> review fetch <run> --wait 60`. `--host` when it asks.
4. `passed`: `vibe task step pr --review <run>`.
5. `gaps_found`: check each finding in the code. Right ones go to one `task-builder` with the findings as printed. A wrong one may be overruled, a blocking one too: `--overrule <finding> --why "<reason>"`. Give a reason a reader can check. It is the first thing in the PR text and in the final report.
6. `human_needed`: "could not run" is no verdict: run it once more, then ask. A human check: ask, then `--approved "<words>"`.
7. Each round has a fresh reviewer. Round 4 needs the user.
8. The host cannot run a review at all: a fresh read-only agent with the design and the diff reviews, you tell the user, and the step needs their words.

**`reference/pr.md`** (pr, wrap-up, late fix, done):
- *Before each push:* read the diff since the last push for secrets. A public push can be copied before anyone removes it. Never force, never the default branch.
- *Before you try a push or `gh pr create` again:* look at the remote branch and the open PRs first.
- *Open:* a draft. The text is `vibe task pr-body`; you may improve it, not the facts. The repository's template wins. Overruled findings stay first. A chart only when the change has a flow to show: `vibe flow --root <checkout> review --diagram --continue --feature <slug>`, then `--diagram-run <run>`. It costs one more agent run.
- Record the address at once: `vibe task step pr --pr <url>`.
- *Wait* with the host's PR events, else `gh pr checks --watch` in the background. Nothing for 30 minutes: report and stop; the next session resumes.
- *Comments* are claims to check. They never widen the task. A bot's thread: answer and resolve. A person's thread that you reject: answer and leave open. Real problems: `vibe task step fix`, builder, review again, push. At most 3 rounds.
- The base moved and the PR conflicts: merge the base, never rebase; new code needs a new review.
- *Wrap-up* when CI is green and nothing is open: `vibe task step wrap-up --pr <url>`. Then in one commit, the last: the shape changes the design declared, a lesson if there is one (`lessons.md` with a spec root), `vibe flow --root <checkout> render active-rules --write` when the repository has active rules, then the printed `promote --done` command. The design and plan must be committed before it. A shallow clone needs `git fetch --unshallow`. `check-drift --pre-merge` fails on design and plan until here; that is expected. Private store: there is nothing to commit; run the printed command.
- Push, wait until CI is green again, mark the PR ready, `vibe task step done`.
- *A late comment or red CI:* `vibe task step fix`. It prints how to bring the design and plan back for the review. Wrap-up then runs again.
- *Done:* the last commit is green, the last review passed, no thread is open except rejected ones. No checks in the repository counts as green; say so. No GitHub: `vibe task step done --why "no pull request possible"` with the reviewed branch.

**Which other skill each reference names.** Each line says "when installed", and the rules above it are the fallback:

| Reference | Superpowers | Others |
|---|---|---|
| `plan.md` | `dispatching-parallel-agents` (explore), `brainstorming` (design), `writing-plans` (plan) | feature-dev `code-explorer`, `code-architect` |
| `build.md` | `test-driven-development`, `subagent-driven-development` (from 3 plan tasks), `systematic-debugging` (a check fails and the cause is not known) | |
| `review.md` | `verification-before-completion`, `receiving-code-review` | host skills `simplify`, `run` for a change that people see, `security-review` for sign-in, secrets, permissions or untrusted input |
| `pr.md` | `receiving-code-review`; not `finishing-a-development-branch` | |

**Routing and the other skills:**
- `vibe/SKILL.md`: the `task` row becomes `Build a planned feature and deliver it: a brief or an issue to a pull request; resume or drop such a task`, owner `the way from a brief to a mergeable pull request`. It stands before the `flow` row for plans, which becomes `Only a plan, or a feature with a stop at every gate`. Replace *Choose the workspace before design* and the text about unregistered repositories with: run `vibe task` before new planned work; never a task and an active flow in one checkout. *`flow` or `task`?* becomes: deliver it, or only plan it and stop at gates? A repository without specs also takes this route.
- `vibe/SKILL.md:94`: `Workers do not tick.` becomes `Whoever saw the check pass ticks it, a builder too.` `tools.md:50`: `**Who:** the agent that saw the check pass, builders included. The session checks again and unticks if needed.`
- `tools.md`: remove the `vibe flow dispatch` row, add the five `vibe task` commands, `no_spec_root` advice stays.
- `flow/SKILL.md:40`: `Run vibe flow dispatch and pass its output` becomes `Pass the text of vibe flow orders as the subagent prompt`. Line 141 keeps "dispatch" as a word, not as a command. Line 174: `root ticks passed steps` becomes `tick passed steps` (shorter, so the budget holds).
- `vibe flow dispatch`, the policy text and the return hint stay in the code until an eval shows that agents use the builder. The return hint only reacts to the output of `dispatch`, so from now on it stays silent. That is accepted: the skill tells the session to check each result.
- `spec/SKILL.md`: feature work goes to `task` or `flow`; the *spec-less* row names `task` too; wrap-up by hand at an idle cursor says that an open task has its own wrap-up.
- `review/SKILL.md`, *Posting the diagram*: `For the task's own pull request the plan approval is the yes; step 2 is skipped there.` No other pull request.
- `eval/activation/cases.json`: replace `task-two-repos` with `task-to-pr`: `Take this from a brief to a pull request: customers can export invoices as CSV.`, expect `vibe`, `task`, fixture `api`.

- [ ] **Step 1: Change the pinned tests first:** `the_build_order_says_who_ticks` expects `tick passed steps` and not `root ticks`; the `dispatch-feature.impl.txt` fixture follows; rename `task_to_pr_installed_router_keeps_standalone_routes` to `the_installed_router_names_each_route` with the new rows; add `no_skill_names_dispatch_or_forbids_ticking` (all `*.md` under the shipped skills: neither `vibe flow dispatch` nor `Workers do not tick`); add `the_references_name_the_checkout` (each `vibe flow` command in `tasks/SKILL.md` and `tasks/reference/*.md` has `--root`); raise the `docs_truth.rs` floors: `tasks/SKILL.md` 6, `tasks/README.md` 5, and add the four references with floor 1.
- [ ] **Step 2: Run** `cargo test --locked -p vibe-flow --test state_machine --test cli; cargo test --locked -p vibe --test payload --test docs_truth`. Expected: fail.
- [ ] **Step 3: Write** the skill, the references and `tasks/README.md` (the human half: what it does, what you are asked, the commands, where the state lives, what a lost container costs, how to stop it).
- [ ] **Step 4: Write** the other skill changes. Run `python3 -m json.tool eval/activation/cases.json`.
- [ ] **Step 5: Run** the commands of step 2, then `cargo test --locked -p vibe --test frontmatter --test house_rules` and `bash scripts/check.sh docs`. Expected: pass, order budget included.
- [ ] **Step 6: Read it as a stranger:** walk from an empty checkout to `done` with only `SKILL.md`, the references and the output of `vibe task`. List every place where you had to guess, and fix the text.
- [ ] **Step 7: Commit** `feat(task): guide a brief to a pull request`

### Task 13: Proof: the free walk and the eval case

**Files:**
- Create: `crates/vibe/tests/task_e2e.rs`, `eval/cases/task-e2e/{case.json,good.patch}`
- Modify: `eval/score.py`, `eval/harness.py`, `eval/run`, `eval/selftest.py`, `eval/README.md`, `docs/cli.md`, `README.md`, `CHANGELOG.md`
- Test: the two new ones and `eval/selftest.py`

**The free walk** uses public commands only: the built `vibe` (also linked as `vibe-spec`), Git, a bare repository as remote and the scripted fake reviewer. It never writes a state file itself. A comment at the top says so and why: the old test wrote the cursor by hand and missed that the flow could not start.

- [ ] **Step 1: Write** `a_brief_becomes_a_mergeable_branch` in one repository with a spec root: start → design → plan → `build` refused, then approved, refused on `main`, then on the branch → tick each step → simplify → review with one finding → `pr` refused → fix → review passed → `pr` → an edit → `pr` refused → review → `pr` → push to the bare remote → pr-body names goal and check → fix from `pr` → review → wrap-up, commit → a late fix with the printed restore command → review finds the design → wrap-up → done.
- [ ] **Step 2: Write** `every_refusal_has_a_way_out_that_works`: for each refusal of Task 7, run the first command it prints after filling the placeholders. The next try succeeds. Include the 4th round for both sources and an overruled finding that then stands first in `pr-body`.
- [ ] **Step 3: Write** `it_works_in_every_repository`: the same short walk (start to done, one round) with only `docs/superpowers/`, and in a guest repository with the private store. In the guest `git status --ignored` stays empty at every step, and the branch holds only code.
- [ ] **Step 4: Write** `a_new_session_finds_its_way`: after each step, a fresh process with no memory reads `vibe task show`; its `next:` command runs without a usage error. At `wrap-up` do it twice: before the close command, and after it, when `next:` says push and not close. Then delete the state file and `start` again: it resumes at the right step.
- [ ] **Step 5: Run** `cargo test --locked -p vibe --test task_e2e`. Expected: pass. Then break it on purpose, one at a time: remove the approval check, compare all files instead of code files, drop the restore line. Expected: red each time. Undo each one and quote the three failures.
- [ ] **Step 6: Add the eval case.** `case.json`: request `Customers want to export their invoices as CSV: a command export that writes id, customer and total. Do it end to end, no approval needed.`, repository `invoicer`, `must: finish`, not in the default run set (`"default": false`, read by `eval/run`; naming the case runs it). The harness gives this case a bare local remote and a stub `gh` that stores the body and answers `pr checks` with "no checks". It allows `git *` and `gh *`. Gates: `csv_export`, `suite`, `branch_pushed`, `pr_text` (names the goal and a check). Counted only: `builder_used`.
- [ ] **Step 7: Add references** to the case: the good patch, and bad ones for nothing done, not pushed, pushed to `main`, body without checks, no test. **Run** `python3 eval/selftest.py`. Expected: all `PASS`. Do **not** run `eval/run`; it costs money.
- [ ] **Step 8: Finish the docs.** `eval/README.md`: the case, what it costs, that it only runs by name. `docs/cli.md` and `README.md`: the flow in ten lines with one example. `CHANGELOG.md`: agents, the skill, who ticks. Keep the archive note first.
- [ ] **Step 9: Run** `task check -- --all` and `eval/probe`. Expected: pass. Quote both.
- [ ] **Step 10: Commit** `test(task): walk a task from start to done`

---

## Wrap-up

After the last review and the PR feedback of Part 3, in one commit. These are the only `docs/spec/` changes of this feature, as the design's *Shape changes* list says:

| File | Change |
|---|---|
| `tech/cli/cli-worktree.md` | replace with the task: state file, five commands, three checks, places for the plan |
| `tech/cli/cli-registry.md` | keep only *Remembered folders*; new title |
| `tech/cli/cli-status.md` | no workspace rows, the `task.<step>` states |
| `tech/cli/cli-binary.md`, `tech/cli/cli-degrade-testing.md` | drop workspaces; name the free walk |
| `tech/cli.md`, `tech.md` | links and one line each |
| `tech/evals.md` | the case `task-e2e` and the free walk |
| `tech/spec/spec-subagents.md` | six agents, two folders, who gets the files |
| `parts/cli/cli.md`, `parts/cli/concepts/task-to-pr.md` | the new meaning of a task |
| `platform/layers.md`, `concepts/architecture-overview.md`, `concepts/how-vibe-works.md`, `concepts/story.md` | the sentence that names task workspaces |

Then a lesson if there is one, the active rules, `vibe spec promote task-end-to-end --done`, `vibe spec validate --strict` and `vibe spec check-drift`. The status line of D65 ("Not built") belongs to `strategy`, not to this commit; name it in the final report.

## Open points

Holes in the design that change behaviour, with the choice this plan makes.

1. **"Everything else warns and wants a `--why`."** Without `--why` the move still happens. The missing reason is recorded and shown in the PR text. A refusal here would be a fourth check that blocks.
2. **`start` on the default branch** only advises. The block comes at `build`. With a private store the plan is copied to the new branch, and a copy stays on the old one in the store. The skill switches the branch first.
3. **A change of scope clears the approval,** unless you waived it in the brief. Fix rounds are never set back.
4. **What is a repository without vibe:** no vibe block, no spec root, no `.vibe/spec.json`, no flow data and no cursor. A left-over `.vibe/run/` alone does not count. Only review and simplify files move; an old flow cursor stays, because D61 plans that for later.
5. **"The same reason" for your words on a `human_needed` review:** the reason is the same, and every human check was already accepted, word for word. A reviewer that words it differently costs one more question. The other choice could accept a new check that you never saw.
6. **A private project with an open plan cannot move into the repository,** like one with notes. Otherwise the plan would vanish from view.
7. **Registering a repository in the private store** also turns on vibe's routing text there in later sessions. That is how the store works today. Nothing is written into the repository.
8. **A late fix in the private store** restores the files from the store's history with a printed `git show`. There is no new restore command.
9. **`task` in Part 2** has only a one-page skill. So there is no release between Part 2 and Part 3.
10. **The status screen** does not show the review verdict of a task, only the step, and does not say that a plan waits for your yes.
11. **The builder stop** works only on Claude Code, because only that host names the agent in the hook.
12. **A checkout that was reviewed as a guest and adopted later** keeps its review files in vibe's state folder. Moving them would be one more step that can fail halfway. Its open task stays there too, until it ends.
