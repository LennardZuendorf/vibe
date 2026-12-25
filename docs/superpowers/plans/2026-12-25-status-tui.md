# Status screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bare `vibe` opens a read-only screen that lists every local task with its flow state and plan progress.

**Architecture:** A new `board` module in `crates/vibe`. `places` finds folders, `facts` reads them, `rows` (pure) turns facts into sorted rows. `plain` prints rows, `view` (pure) draws them, `screen` owns the terminal and the reader thread. `vibe-spec` and `vibe-flow` each gain small read functions.

**Tech Stack:** Rust 1.88, `ratatui-core` 0.1, `ratatui-crossterm` 0.1, `crossterm` 0.29, `std::thread`.

**Spec:** [docs/superpowers/specs/2026-12-25-status-tui-design.md](../specs/2026-12-25-status-tui-design.md)

## Global Constraints

- Do not touch `crates/vibe/src/cmd/hook.rs` or `crates/vibe/src/hookengine/`.
- The screen is read-only: it moves no cursor and writes nothing in a repository.
- Never scan the disk. Folders come from `workspaces.json`, `spec/registry.json`, `<state>/seen/` and `git worktree list`.
- New dependencies: `ratatui-core`, `ratatui-crossterm`, `crossterm`, for the `vibe` crate only. Zlib is allowed for `foldhash` alone. No tokio in `vibe`.
- `vibe-flow` never reads or writes a per-user directory. `vibe-spec` and `vibe-flow` never depend on each other.
- `unsafe_code` is forbidden. No `unwrap` or `expect` outside tests. MSRV 1.88.
- `vibe task list`, `vibe task status` and `vibe --help` keep their output.
- Every state has a symbol and a word. Output stays readable with `NO_COLOR` and in ASCII.
- Git runs through `workspace/git.rs` with `GIT_OPTIONAL_LOCKS=0`.
- Name a test after the behaviour it covers. No comment that narrates the obvious.
- Commits: Conventional Commits, lowercase imperative subject of at most 50 characters, with the task named in the body (`Plan: status-tui Task N`).

## Review Focus

1. The same folder reached through a symlink (`/tmp` and `/private/tmp` on macOS): one row, not two. Task 3.
2. A file time in the future (clock change, restored backup): shown as `now`, never a crash or a huge number. Task 4.
3. A git worktree whose folder was deleted without `git worktree prune`, and a bare main repository: no row and no error for either. Task 3.
4. A long or non-ASCII task name or folder path: cut with `~` (ASCII) or `…`, and the columns stay aligned. Task 5.
5. The terminal is closed or its input ends while the screen is open: the process exits and does not spin. Task 6.

---

### Task 1: Plans in `vibe task` workspaces are visible

**Files:**
- Modify: `crates/vibe/src/workspace/{layout,bootstrap,instructions,residue,archive,remove,start}.rs`
- Test: `crates/vibe/tests/{task_bootstrap,task_archive,task_remove,task_start,e2e_task,task_locks}.rs`
- Docs: `docs/spec/tech/cli/cli-worktree.md` (tree, Bootstrap, `archive`), and any skill or README text that names the old path

**Interfaces:**
- Produces: `Layout::artifacts(&self) -> PathBuf` (`<root>/docs/superpowers`), `Layout::old_artifacts(&self) -> PathBuf` (`<root>/spec/docs/superpowers`), and `Layout::artifact_home(&self, repos: &[Repo]) -> PathBuf`: the old place when a repository folder is named `docs`, else the new one.

Rules:
- `spec/` stays: it is the spec root that `.vibe/spec.json` names. Only `docs/superpowers` moves.
- `bootstrap::run` creates `specs/` and `plans/` with `.gitkeep` in `artifact_home`, and the instructions print absolute paths under it.
- Migration runs in `bootstrap::run`, so re-running `vibe task start <id>` does it. It moves every file under the old place except empty `.gitkeep` files, then removes the emptied old folders. A target that exists stops the whole move before the first file: the error names that file.
- `start --repo docs` on a workspace that already uses `<root>/docs/superpowers` is refused: `docs holds this task's plans; a repository named docs cannot be added`.
- `archive` moves files from both places. Files from the new place go to `<store>/archive/<id>/workspace-docs/`. Its `after == 0` check covers both.
- `remove` recognises `docs` as its own only when it is not a repository folder and holds nothing except `superpowers/`. Any other content is a stray, as today. The warning about lost files names files in both places and points to `archive`.
- Symlinks are never followed: a symlinked `docs` is a stray.

- [x] **Step 1: Write failing tests**
  - `a_new_workspace_keeps_its_plans_where_the_tools_read_them`: after `task start x --brief b`, write `docs/superpowers/plans/2026-12-25-x.md` with `### Task 1: a` and one ticked box and the matching `-design.md` at the printed paths. `vibe-spec feature status --json` in the workspace lists `x` with `done: 1`, and `vibe flow status` prints `artifact: present`.
  - `starting_an_old_workspace_again_moves_its_plans`: files at the old place are at the new place with equal bytes, the old folder is gone, and a second run changes nothing.
  - `a_name_clash_stops_the_move_before_the_first_file`: both places hold `plans/a.md`, the old one also `plans/b.md`. Exit is not 0, stderr names `a.md`, and all three files are unchanged.
  - `a_repository_named_docs_keeps_the_old_place`: the plan folders are under `spec/docs/superpowers`, and nothing is written into the worktree.
  - `a_docs_repository_cannot_join_a_workspace_that_keeps_plans_there`.
  - `archive_rescues_plans_from_both_places` and `remove_warns_about_plans_in_both_places`.
  - `remove_keeps_a_docs_folder_it_did_not_make`: with `docs/notes.txt` it refuses and names `docs`.
- [x] **Step 2: Run them.** `cargo test -p vibe --test task_bootstrap --test task_archive --test task_remove --test task_start --test e2e_task`. Expected: the new tests fail.
- [x] **Step 3: Implement.** Archive, remove and bootstrap change in one commit.
- [x] **Step 4: Run the same command plus `--test task_locks --test task_isolation --test task_parity`.** Expected: all pass.
- [x] **Step 5: Commit** `fix(task): keep plans where vibe reads them`

### Task 2: Read plan progress and projects without Git

**Files:**
- Create: `crates/vibe-spec/src/progress.rs`
- Modify: `crates/vibe-spec/src/lib.rs`, `crates/vibe-spec/src/feature_ops.rs` (share `plan_rows`), `crates/vibe-flow/src/status.rs`
- Test: `crates/vibe-spec/tests/progress.rs`, unit tests in `crates/vibe-flow/src/status.rs`

**Interfaces (produces):**

```rust
// vibe_spec
pub struct PlanTask { pub id: String, pub title: Option<String>, pub status: TaskStatus, pub done: usize, pub total: usize }
pub enum TaskStatus { Todo, InProgress, Done }
pub struct PlanProgress { pub plan: PathBuf, pub design: Option<PathBuf>, pub others: Vec<PathBuf>, pub tasks: Vec<PlanTask> }
/// Reads the plan of `feature` below `project`. Never runs Git. `Ok(None)`: there is no plan.
pub fn plan_progress(project: &Path, artifacts: &Path, feature: &str) -> Result<Option<PlanProgress>, String>;
/// The design of `feature`, also when there is no plan yet.
pub fn feature_design(artifacts: &Path, feature: &str) -> Option<PathBuf>;
pub struct KnownProject { pub name: String, pub global_first: bool, pub main_checkout: PathBuf, pub checkouts: Vec<PathBuf> }
/// Reads `<store>/spec/registry.json`. A missing file is an empty list.
pub fn known_projects(runtime: &Runtime) -> Result<Vec<KnownProject>, String>;

// vibe_flow::status
pub struct Receipt { pub verdict: String, pub written: SystemTime }
/// The review receipt that the orders of `state` name, for `feature`.
pub fn receipt(paths: &FlowPaths, state: &str, feature: Option<&str>) -> Option<Receipt>;
```

Rules:
- `artifacts` is the `docs/superpowers` folder to read. The caller passes it, because an old workspace keeps it elsewhere.
- Plan choice follows the design: the superpowers plan first, then `<spec root>/features/<feature>/plan.md`. `"featureLayer": "vibe"` selects the second only; `"superpowers"` selects the first only. The newest date wins and the rest go in `others`.
- An invalid feature name (`query::valid_name`) is `Err`. It must never reach a path.
- Rows come from the one parser that `feature status` uses. Do not copy it.

- [x] **Step 1: Write failing tests**
  - `progress_equals_feature_status` for three plans: `### Task` headings with a fenced fake task, a `| Unit | Status |` table, and `### <feature>/<n>` headings. Compare id, title, status, done and total with the `rows` of `vibe-spec feature status <f> --json`.
  - `the_newest_plan_counts_and_the_others_are_named`; `no_plan_is_not_an_error`; `the_fallback_layer_can_be_forced`; `a_feature_name_cannot_leave_the_folder` with `../x` and `/etc/passwd`.
  - `reading_progress_runs_no_git`: works with an empty `PATH` in a folder that is not a repository.
  - `a_missing_registry_is_an_empty_list`; `known_projects_reports_mode_and_checkouts`.
  - In flow: `a_receipt_carries_its_verdict_and_time`; `a_state_without_a_receipt_has_none`.
- [x] **Step 2: Run** `cargo test -p vibe-spec --test progress` and `cargo test -p vibe-flow --lib status`. Expected: compile errors for the missing names.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run both again, then `cargo test -p vibe-spec -p vibe-flow`.** Expected: all pass.
- [x] **Step 5: Commit** `feat(spec): read plan progress without git`

### Task 3: Find every folder that holds a task

**Files:**
- Create: `crates/vibe/src/board/mod.rs`, `crates/vibe/src/board/places.rs`
- Modify: `crates/vibe/src/lib.rs`, `crates/vibe/src/cmd/flow.rs`, `crates/vibe/src/cmd/uninstall.rs`, `crates/vibe/src/paths.rs`, `crates/vibe/src/workspace/git.rs`
- Test: unit tests in `places.rs`, `crates/vibe/tests/board_places.rs`, `crates/vibe/tests/cmd_uninstall.rs`
- Docs: `docs/spec/tech/cli/cli-registry.md`

**Interfaces:**
- Consumes: `vibe_spec::known_projects` (Task 2), `workspace::registry::{load, Entry, Repo, State}`.
- Produces:

```rust
pub enum Kind { Checkout, Workspace(Entry) }
pub struct Place { pub path: PathBuf, pub kind: Kind, pub group: String, pub global_first: bool }
pub struct Known { pub places: Vec<Place>, pub problems: Vec<String> }
/// Files only, no Git.
pub fn known(env: &Env, paths: &Paths, cwd: &Path) -> Known;
/// Adds the other worktrees of every repository in `known`; one Git call per repository.
pub fn with_worktrees(known: Known) -> Known;
/// Best effort: notes that a cursor moved in `folder`. Never fails the caller.
pub fn note(paths: &Paths, folder: &Path);
// paths.rs
impl Paths { pub fn seen_dir(&self) -> PathBuf } // <state>/seen
// workspace/git.rs
pub fn worktrees(dir: &Path) -> Result<Vec<PathBuf>, String>; // git worktree list --porcelain -z; skips `bare` and `prunable`
pub fn run_within(dir: &Path, args: &[&str], limit: Duration) -> Result<String, String>; // kills and reaps the child at the limit
```

Rules:
- `seen/<hash>.json` holds `{"v":1,"path":"/abs","seen":"<RFC3339 UTC>"}`. `<hash>` is `vibe_core::markers::hash_bytes` of the canonical path. Written atomically. A file that cannot be read is skipped.
- `note` removes entries whose folder is gone.
- `cmd/flow.rs::run_argv` calls `note` with the resolved flow root when the exit code is 0 and the subcommand is `state set`, also behind `--root <dir>`. It resolves the root as `FlowPaths` does.
- Folders are canonicalised, then de-duplicated. A member worktree of a workspace is not a place. The home directory and `/` are never places.
- `group` is the folder name of the main checkout, found without Git: `.git` is a folder, or a file whose `gitdir:` leads to `<main>/.git/worktrees/<n>`. For a workspace it is the first repository's `main_checkout` name.
- `cwd` contributes its nearest ancestor that holds `.git` or `.vibe`.
- `uninstall` removes `<state>/seen` in the global scope and lists it in `--dry-run`, as it does for other state files.
- The limit for every Git call of the board is 5 seconds.

- [x] **Step 1: Write failing tests**
  - `a_flow_move_is_remembered_and_a_refused_one_is_not`, through the built binary, for `vibe flow state set`, the `vibe-flow` link and `--root`.
  - `a_flow_move_succeeds_when_the_state_dir_is_read_only`.
  - `registered_noted_and_workspace_folders_are_found_once`, including one folder through a symlink.
  - `worktrees_made_by_hand_are_found`; `deleted_and_bare_worktrees_are_skipped`; `workspace_members_are_not_places`.
  - `a_corrupt_registry_is_a_problem_and_hides_nothing_else`.
  - `a_git_call_that_hangs_is_stopped`: a shim that sleeps 60 s and a limit of 200 ms returns within 2 s.
  - `uninstall_removes_the_remembered_folders`.
- [x] **Step 2: Run** `cargo test -p vibe --test board_places --test cmd_uninstall`. Expected: fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run them again plus `cargo test -p vibe --lib board` and `--test cmd_flow`.** Expected: all pass.
- [x] **Step 5: Commit** `feat(cli): find every folder with a task`

### Task 4: `vibe status` prints the tasks

**Files:**
- Create: `crates/vibe/src/board/{facts,rows,plain}.rs`, `crates/vibe/src/cmd/board.rs`
- Modify: `crates/vibe/src/board/mod.rs`, `crates/vibe/src/cmd/mod.rs`, `crates/vibe/src/main.rs`, `crates/vibe/src/ui/mod.rs`, `crates/vibe/src/workspace/status.rs` (share `parse_ts` as `pub(crate)`)
- Test: unit tests in `rows.rs` and `plain.rs`, `crates/vibe/tests/board_status.rs`, `crates/vibe/tests/{cli_brand,cli_surface}.rs`

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces:

```rust
// facts.rs — all times are epoch seconds
pub enum Plan { None, InStore, Read(vibe_spec::PlanProgress), Unreadable(String) }
pub struct RepoGit { pub name: String, pub path: PathBuf, pub branch: Option<String>, pub unsaved: usize, pub touched: Option<u64> }
pub struct GitFacts { pub repos: Vec<RepoGit>, pub old: bool }
pub struct Facts { pub place: Place, pub state: String, pub feature: Option<String>, pub moved: Option<u64>, pub plan: Plan, pub design: Option<PathBuf>, pub plan_touched: Option<u64>, pub verdict: Option<String>, pub moves: Vec<String>, pub git: Option<GitFacts>, pub problems: Vec<String> }
pub fn read(env: &Env, place: &Place) -> Facts;                       // files only
pub fn read_git(place: &Place, previous: Option<&GitFacts>) -> GitFacts; // two calls per folder

// rows.rs — pure
pub enum Status { ApproveShip, ApprovePlan, CheckPlan, ReviewNeedsYou, Broken, FixFindings, Active(&'static str), Quiet, Idle }
impl Status { pub fn needs_you(&self) -> bool; pub fn rank(&self) -> u8 }
pub struct Row { pub name: String, pub group: String, pub extra_repos: usize, pub state: String, pub progress: Progress, pub status: Status, pub changed: Option<u64>, pub facts: Facts }
pub enum Progress { Dash, NoPlanYet, NoSteps, InStore, Unreadable, Count { done: usize, total: usize } }
pub struct Board { pub rows: Vec<Row>, pub idle: usize, pub problems: Vec<String> }
pub fn board(facts: Vec<Facts>, problems: Vec<String>, now: u64, show_idle: bool) -> Board;
pub fn age(changed: u64, now: u64) -> String; // now, 12s, 2m, 3h, 16d; a future time is `now`
pub fn status_text(row: &Row, now: u64) -> String; // "Building · 2m", "Quiet 16d", "Approve ship"

// cmd/board.rs
pub fn run(plain: bool, bare: bool) -> u8;
```

Rules:
- Ranks, words, thresholds (2 minutes, 24 hours), order, names and the receipt rule are the tables in the design, § What is a row and § Status words. A receipt counts when its time is not before the last flow move (`written >= moved`).
- Active words by state: `feature.design` Designing, `feature.plan` Planning, `feature.impl` Building, `feature.verify` Reviewing, `feature.compound` Wrapping up, `quick.triage` Triage, `quick.fix` Fixing, `quick.verify` Checking, `strategy.brainstorm` Brainstorming, `strategy.spec` Writing spec, `setup.*` Setting up, any other state `Active`.
- `quick.verify` uses the receipt too: `human_needed` and `gaps_found` apply. `passed` stays `Checking`.
- Before Git facts exist, `changed` uses the file times. "Approve plan" also needs that time to be at least 2 minutes old.
- Git per folder: `status --porcelain=v2 --branch -z` and `log -1 --format=%ct`. `touched` is the newest of the last commit and the changed files' times (at most 200 files are checked). Folders are read by at most 4 threads.
- For a workspace, facts come from its root; the plan is read from `artifacts()`, else `old_artifacts()`.
- Plain table: columns `TASK  PROJECT  FLOW  PLAN  STATUS  FOLDER`, one row per task, urgent rows first, ASCII unless the locale is UTF-8, no colour when piped. Below it, problems go to stderr. `Nothing active. 3 idle folders.` when all are idle. Exit 0.
- `vibe status` with nothing known prints: `vibe knows no task yet. A folder appears here after its first flow move (vibe flow state set) or vibe task start.` Exit 0.
- Bare `vibe` without a terminal: the table when something is known, else today's help on stderr and exit 2. In this task a terminal also gets the table; Task 6 opens the screen.
- `ui::help` lists `status` first in `WORK`. `vibe --help` changes only by that word; update the pinned help tests.

- [ ] **Step 1: Write failing tests**
  - In `rows.rs`: one test per rank; `an_old_receipt_belongs_to_the_previous_round`; `a_plan_that_just_changed_is_still_planning`; `groups_follow_their_most_urgent_row`; `idle_is_counted_and_hidden`; `a_future_time_is_now`; `a_task_is_named_by_workspace_then_feature_then_branch`.
  - In `board_status.rs`, through the binary: one registered checkout in `feature.impl` with a 1 of 2 plan, one hand-made worktree in `quick.fix`, one workspace in `feature.design`, one corrupt cursor. All four print with their words; `1/2` is present; the exit code is 0.
  - `an_old_workspace_shows_its_progress`; `a_plan_in_the_store_is_named_not_guessed`.
  - `bare_vibe_without_any_task_prints_help_and_exits_two`; `status_without_any_task_explains_how_tasks_appear`.
  - `status_makes_two_git_calls_per_folder_and_one_per_repository`, with a counting shim.
  - `status_writes_nothing_in_a_repository`: file list, bytes and mtimes of the checkout, `.git/index` included, are equal before and after.
- [ ] **Step 2: Run** `cargo test -p vibe --lib board` and `cargo test -p vibe --test board_status`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them again plus `--test cli_brand --test cli_surface --test task_status`.** Expected: all pass.
- [ ] **Step 5: Commit** `feat(cli): print every task with vibe status`

### Task 5: Draw the screen

**Files:**
- Create: `crates/vibe/src/board/view.rs`
- Modify: `Cargo.toml`, `crates/vibe/Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/vibe/tests/workspace/mod.rs`, `crates/vibe/tests/workspace_graph.rs`, `contracts/spec-mcp-dependencies.json`, `crates/vibe/src/ui/style.rs` (tone to `ratatui_core::style::Color`)
- Test: unit tests in `view.rs`
- Docs: `docs/spec/tech/rust/rust-workspace.md`

**Interfaces:**
- Consumes: `Board`, `Row`, `Status`, `Progress`, `age`, `status_text` (Task 4), `ui::style::Style`.
- Produces:

```rust
pub enum Key { Up, Down, Open, Back, PageUp, PageDown, Home, End, ToggleIdle, Refresh, Help, Quit }
pub enum Effect { None, Quit, Refresh, ShowIdle(bool) }
pub struct View { /* private */ }
impl View {
    pub fn new(style: Style) -> View;
    pub fn update(&mut self, board: Board); // keeps the selected folder selected
    pub fn key(&mut self, key: Key) -> Effect;
    pub fn draw(&mut self, frame: &mut ratatui_core::terminal::Frame, now: u64);
}
```

Rules:
- The dependency lines are `ratatui-core = "0.1"`, `ratatui-crossterm = { version = "0.1", default-features = false, features = ["crossterm_0_29"] }`, `crossterm = { version = "0.29", default-features = false, features = ["events"] }`. The graph test allows exactly these three, with these features, for `vibe` alone. `deny.toml` uses a per-crate licence exception for `foldhash`.
- The frame follows the two mock-ups in the design, § The screen: logo and counts, `Tasks` rail with position, columns `Task Flow Plan Status`, group lines, selected task below, key line.
- The selected row is marked with `›` (`>` in ASCII) and bold or reversed text, so it is visible without colour.
- The bar has 8 cells, `█` and `░` (`#` and `-` in ASCII). It is full only when every task is done.
- The list scrolls so that the selected row stays visible. The details below the list give up space first.
- `Next` names the first task that is not done, or `all N tasks done`.
- Sizes, keys and the narrow layouts are those of the design. Home shortens to `~` in paths. A cut path keeps its end.
- `?` lists the keys and says how a folder gets into the list.
- Git facts that are not there yet show `…` (`...`). Old ones show `old`.

- [ ] **Step 1: Write failing tests** with `TestBackend`
  - `the_overview_matches_the_design` at 100×30 and 80×24 as full-text frames, with the five invented rows of the design.
  - `narrow_terminals_drop_logo_bar_and_flow` at 48×18; `a_tiny_terminal_says_so` at 20×4.
  - `ascii_frames_hold_only_ascii`; `without_colour_every_cell_uses_the_terminal_colours`.
  - `the_selection_follows_its_folder_when_rows_move`; `the_selected_row_stays_visible` with 60 rows at 80×24.
  - `long_and_wide_names_keep_the_columns_aligned` with a 60-character name and `日本語-タスク`.
  - `details_list_every_plan_task_and_scroll`; `an_empty_board_explains_itself`; `control_characters_never_reach_the_terminal` with `\x1b[2J` in a feature name.
  - No panic for every size from 1×1 to 120×40.
- [ ] **Step 2: Run** `cargo test -p vibe --lib board::view`. Expected: fail.
- [ ] **Step 3: Implement**, dependencies first.
- [ ] **Step 4: Run it again, then `cargo test -p vibe --test workspace_graph` and `bash scripts/check.sh lint`.** Expected: all pass, `cargo-deny` included.
- [ ] **Step 5: Commit** `feat(cli): draw the status screen`

### Task 6: Open the screen from `vibe`

**Files:**
- Create: `crates/vibe/src/board/screen.rs`, `tests/status-screen.test.sh` (drives a pseudo-terminal with `python3`)
- Modify: `crates/vibe/src/cmd/board.rs`, `scripts/check.sh` (the `test` job runs the new suite), `scripts/changes.sh` and its test if a rule needs it
- Docs: `README.md`, `CHANGELOG.md`, `docs/spec/tech/cli/cli-binary.md`, `docs/spec/tech/cli.md` if it lists commands, and the `task` or `vibe` skill where it says how to see all tasks

**Interfaces:**
- Consumes: `View`, `Key`, `Effect` (Task 5); `places`, `facts`, `rows` (Tasks 3 and 4).
- Produces: `pub fn open(env: Env, paths: Paths, cwd: PathBuf, style: Style) -> std::io::Result<()>`.

Rules:
- The screen opens only when stdin and stdout are terminals and `TERM` is not `dumb`. Otherwise the plain table prints. `--plain` always prints.
- One reader thread sends whole boards over a channel. Files every 2 seconds, Git every 10 seconds, worktree discovery with Git. `r` reads both now. Drawing never waits for the reader.
- The first frame shows what the files give. When the files name no folder, `cmd/board.rs` waits at most 1 second for `with_worktrees` before it decides between the screen and the help.
- The screen redraws on a key, a new board, a resize, and once a second for the ages. It does not redraw otherwise.
- A guard restores the terminal on return, on an error and on a panic (the hook runs before the message prints). When input ends or fails, `open` returns.
- `Ctrl-C` quits with exit code 0, as `q` does.
- `COLUMNS` does not override the real size.

- [ ] **Step 1: Write the failing suite** `tests/status-screen.test.sh`
  - Opens `vibe` in an 80×24 pseudo-terminal with two tasks; sees both names; moves down; opens details; sees a plan task title; goes back; quits with `q`. Exit code 0, and the output ends by leaving the alternate screen and showing the cursor.
  - A resize to 48×18 redraws without the logo.
  - A plan box ticked on disk changes the count within 5 seconds without a key.
  - `Ctrl-C` restores the terminal. Closing the terminal ends the process within 3 seconds.
  - A git shim that hangs does not delay the first frame beyond 1 second.
  - `TERM=dumb vibe` prints the table.
- [ ] **Step 2: Run** `bash tests/status-screen.test.sh`. Expected: fail, because the table prints.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Measure** the first frame with 20 folders in a release build, and write the number in the report. Target: under 100 ms.
- [ ] **Step 5: Run** `bash tests/status-screen.test.sh`, `shellcheck tests/status-screen.test.sh`, `cargo test -p vibe`. Expected: all pass.
- [ ] **Step 6: Write the docs**, then `vibe-spec validate --strict`. Expected: 0 errors, 0 warnings.
- [ ] **Step 7: Commit** `feat(cli): open the status screen with vibe`
