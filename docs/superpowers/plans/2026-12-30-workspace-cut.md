# Cut the workspaces: implementation plan

**Spec:** `docs/superpowers/specs/2026-12-30-workspace-cut-design.md`

**Goal:** remove the five workspace verbs with their code, tests, docs and spec notes. Nobody loses uncommitted work.

**Where:** a new branch from `main` and a new pull request, PR 3 of 3.

**Depends on:** PR 1 (`task-flow`, #307) and PR 2 (`task-hold`) on `main`. Line numbers below are from `main` at `3a9ecfe`, before both; search for the names.

**In scope:** `vibe task start|list|status|archive|remove`, `crates/vibe/src/workspace/`, its tests, contract and fixtures, the status screen's workspace rows, three reflect rows, docs, spec notes, one release of help in `vibe doctor`.

**Out of scope:** a new worktree command, `task.*` states, the flow engine, `vibe flow review|simplify --worktree` (they stay), the `task` skill and its agents.

## Start here

A fresh clone is `idle`. Design and plan are already written: do not write them again.

1. `git fetch --unshallow origin` if `git rev-parse --is-shallow-repository` says `true`. The wrap-up refuses in a shallow clone.
2. `git fetch origin main && git switch -c claude/workspace-cut origin/main`
3. `vibe flow state set feature.design workspace-cut`, then `vibe flow state set feature.plan`.
4. Get the approval (below), then `vibe flow state set feature.impl --confirm`.

Resume with `vibe flow status`, the ticks and the PR. If the cursor is gone, repeat 3 and 4; the approval written here still counts. `task check` is `bash scripts/check.sh check` when `task` is missing. The lint step needs `shellcheck`.

**Approval:** none yet. Show this plan and its open decisions, and ask once: "Build this and open the PR once review passes?" Write the answer here as `**Approved:** <date> "<words>"`.

**Approved (relayed, not confirmed by the user):** 2026-12-31 "It should be final now. Push theough the night with a /loop and have two more sessions sequentially build the items. Use dubagents. Sonnet and Haikut. Get a review. Present mergable stacked PRs." and "Finally we should have a gh stack of 4 PRs: - spec - impl 1 - 2 - 3". A coordinating session relayed these and read them as: build and open the PR without stopping. The build rests on that task. No gate is crossed with `--confirm`, and nothing is merged. Each open decision takes the recommended option.

**Stacked:** the branch starts from `claude/task-hold` (#311), not from `main`, and the PR's base is that branch. Where this plan says `--base origin/main`, the base is `origin/claude/task-hold`.

## Decisions the maintainer already made

- "I don't think we really need all the workspace and worktree stuff… cut that." D65 records it.
- "7 PRs is crazy and too much as is": three pull requests, this is the last. What does not fit becomes an issue.
- The user merges.

## Open decisions

- **An answer for `vibe task …`.** Old folders hold an `AGENTS.md` that tells agents to run it. Recommended: a hidden command that takes any arguments, prints `vibe no longer manages task folders; vibe doctor lists yours` and exits 2. It goes with the doctor lines. Without it: `unrecognized subcommand`.
- **`task_member_note`** (`crates/vibe-flow/src/cursor.rs:84`) tells an agent in a repository of an old folder where the cursor is. Recommended: keep it for the same release, because mid-flow folders go on.
- **`vibe flow dispatch`.** Recommended: keep. PR 1 takes it out of the skill texts, but the write policy (`flow/content/policy.json:97`) names it and the "delegate returned" hook (`crates/vibe-flow/src/hook.rs:145`) looks for its output. Open an issue.
- **Global lessons.** Only `task start` ever read `<store>/spec/lessons.md`; `vibe spec lessons-for` does not. Recommended: say so in D42, write no code.

### Task 1: `vibe doctor` helps with old folders

**Files:** new `crates/vibe/src/old_workspaces.rs`, new `crates/vibe/tests/fixtures/old-workspaces/{v1,v2}.json`; `crates/vibe/src/lib.rs`, `crates/vibe/src/cmd/doctor.rs` (79-113, 436, 490, 502, 598); test `crates/vibe/tests/cmd_doctor.rs` (1203-1390)

The text for each folder that exists, one `git` line per repository folder still in it. Paths are in single quotes, with `'` escaped:

```text
old task folder '/home/u/vibe-tasks/login-fix': vibe no longer manages it and deleted nothing
  go on there: vibe flow and vibe spec still work in it
  or take a repository out with all its uncommitted files:
    git -C '/code/api' worktree move '/home/u/vibe-tasks/login-fix/api' '/code/api-login-fix'
  its design, plan and brief are in no Git repository: copy them before you delete the folder
```

- [x] **Step 1: Freeze the old format.** While `vibe task start` still exists, save the `workspaces.json` it writes (version 2) as a fixture with placeholder paths. Take version 1 from `docs/spec/tech/cli/cli-registry.md`.
- [x] **Step 2: Failing tests.** Build the folder and worktree by hand from the fixture, not with `task start`. (a) Both versions are listed, and the store and the folder are byte-identical afterwards. (b) Run the printed command on a mid-flow folder with a staged, a changed, an untracked and an ignored file, in a path with a space and a `'`: all four arrive. (c) A folder that is gone is not listed. (d) A file that is no JSON gives one line that names it. (e) The exit code and `--json` do not change.
- [x] **Step 3: Write it.** `pub fn lines(store: &Path) -> Vec<String>`. It needs `id`, `root` and `repos[].{path,main_checkout}` and ignores unknown fields and versions. It only reads. It replaces the workspace lock lines in the plain and the rich report. A comment says: remove in the release after the next one.

Check: `cargo test --locked -p vibe --test cmd_doctor`

### Task 2: The status screen without workspaces

**Files:** `crates/vibe/src/board/{places,facts,rows,screen,view,keys}.rs`, `crates/vibe/src/cmd/board.rs:18`; new `crates/vibe/src/git.rs` (moved from `workspace/git.rs`), `crates/vibe/src/board/ledger.rs` (`now_secs`, `ledger`, `parse_ts` and their tests from `workspace/status.rs`); tests `crates/vibe/tests/{board_places,board_status}.rs`, `crates/vibe/tests/common/ws.rs`

- [x] **Step 1: Failing tests.** An old `workspaces.json`, broken or not, changes nothing on the screen. A repository of an old folder is an ordinary worktree of its project. The root of an old folder is a row when `<state>/seen` names it.
- [x] **Step 2: Move the Git and ledger code** without changes and build. The rest of `workspace/` uses the new place until Task 3.
- [x] **Step 3: Remove** `Kind::Workspace` and with it `Kind`, `read_workspace`, `interrupted`, `extra_repos` (`+N`), `Known::members` and the registry read in `known`. Reword `keys.rs:73` and `NO_TASK_YET`.
- [x] **Step 4: Tests.** Delete those that are about workspaces. Rewrite those that used one only as a fixture (`four_tasks`, the count of Git calls, idle folders) with a plain worktree. Keep the hang and silent-folder tests.
- [ ] **Step 5: Review before the deletion.** Commit, then run `vibe flow review --base origin/main` and fix what it finds. The final review cuts the diff at 4,000 lines and will not show all of Tasks 1 and 2. Say so in the PR text.

Check: `cargo test --locked -p vibe --lib board && cargo test --locked -p vibe --test board_places --test board_status && bash tests/status-screen.test.sh`

### Task 3: Remove the verbs and what only they used

**Files, deleted:** `crates/vibe/src/workspace/`, `crates/vibe/tests/task_*.rs`, `crates/vibe/tests/e2e_task.rs`, `contracts/task-status.schema.json`, `contracts/fixtures/task-status/`
**Files, changed:** `crates/vibe/src/{lib.rs:22,main.rs:262-303,main.rs:892-914,cmd/task.rs,ui/mod.rs:48,git.rs,flow.rs:22,paths.rs:222,tooling.rs:124,reflect/checks.rs}`, `tasks/checks.md`, `crates/vibe-flow/src/cmd/compound.rs:429`, `crates/vibe-spec/src/mcp.rs:23`; tests `crates/vibe/tests/{cli_surface,cmd_flow,cmd_reflect,contracts,common_scratch,config_worktrees}.rs`, `crates/vibe/tests/common/ws.rs`, `crates/vibe-flow/tests/compound.rs:484`, `crates/vibe-spec/tests/mcp.rs:2915`

- [ ] **Step 1: Failing tests.** `vibe task archive x` prints the pointer to doctor and exits 2; `vibe --help` does not list `task`. The MCP introduction and the refusal of `vibe flow compound` outside Git name no workspace command.
- [ ] **Step 2: Delete** the files, then let the compiler and `clippy -D warnings` list what is left: `run_flow`, `store_archive`, and in `git.rs` everything that adds, removes or identifies a worktree. Keep `FlowEnv` (the status screen uses it) and `vibe-core`'s locks.
- [ ] **Step 3: Compound.** `no_git` keeps its refusal and its steps, because old folders still end there. Its last lines become: `The design and plan stay where they are. Commit your work in its repository.`
- [ ] **Step 4: Reflect.** Remove the rows `task.list-first`, `task.stays-inside` and `task.workspace-missing` with `list_first`, `stays_inside`, `workspace()` and its use in `in_spec_root`, and `task` in `changes`. Tests that use `task.stays-inside` only to see how a write is read keep their cases and assert on `edits` and `touched`. If `tasks/checks.md` has no other row left, delete it with `task` in `FILES` and its entry in `crates/vibe/build.rs:104`.
- [ ] **Step 5: Keep** `crates/vibe/tests/workspace_graph.rs` and `crates/vibe/tests/workspace/` (Cargo crates), `crates/vibe/src/hookengine/worktree.rs`, and `Fx` in `common/ws.rs` without its workspace helpers.

Check: `cargo test --workspace --locked --no-fail-fast` and `bash scripts/check.sh lint`

### Task 4: Docs and skill texts

**Files:** `README.md` (152, 176, 179-192, 262), `docs/cli.md` (64-75, 88, 121, 132, 146, 152), `tasks/README.md`, `tasks/SKILL.md` (its description still says "manage task workspaces"), `vibe/SKILL.md`, `vibe/reference/tools.md` (41, 72), `flow/SKILL.md:28`, `quick/SKILL.md:27`, `config/SKILL.md:27`, `crates/{vibe,vibe-core}/README.md`, `docs/brand/metadata.md:5`, `scripts/brand/render.py:265`, `CHANGELOG.md`; tests `crates/vibe/tests/{payload,docs_truth,frontmatter}.rs`

- [ ] **Step 1: Failing test.** In `payload.rs`, no shipped skill file names a workspace verb, `vibe-tasks` or `workspaces.json`. Remove the resume pins that PR 1 moved to `tasks/README.md`.
- [ ] **Step 2: Cut the texts.** `README.md` loses "Work on several repositories at once". The `docs_truth.rs` floor for `tasks/README.md` (263) follows the text. Rebuild brand images only if the script says how.
- [ ] **Step 3: Changelog,** under *Removed*, with these words and commands:

```text
**Task folders.** `vibe task start|list|status|archive|remove` are gone. You need to do nothing before
the upgrade, and it deletes nothing. `vibe doctor` lists your old folders with commands for one release.
Do not run `vibe task archive` on unfinished work: it deletes uncommitted code and ignored files.
W is the task folder, R a repository in it, M that repository's main checkout.

Go on where you are, idle or mid-flow:   vibe flow --root "$W" status
Take a repository out, with every file:  git -C "$M" worktree move "$W/$R" "$M-task"
  its flow state stays in W; copy the documents, then name the state you were in:
  mkdir -p "$M-task/docs/superpowers" && cp -Rn "$W/docs/superpowers/." "$M-task/docs/superpowers/"
  (with a repository named docs they are in "$W/spec/docs/superpowers/")
  vibe flow --root "$M-task" state set feature.design <name>    # then feature.plan, feature.impl --confirm
Finished and committed:                  git -C "$W/$R" status --short --ignored   # "!!" files are deleted next
                                         git -C "$M" worktree remove "$W/$R"
Git refuses to move a worktree with submodules or to another disk. Go on in the folder instead.
What is left in W (spec/, docs/, brief.md) is in no Git repository. Copy it before you delete W.
```

- [ ] **Step 4: Look for rests:** `git grep -nE 'vibe-tasks|task workspace|workspaces\.json|VIBE_WORKSPACES|task (start|list|archive|remove)' -- crates tasks vibe flow quick config README.md docs scripts ':!docs/spec' ':!docs/superpowers'`. Reword the comments in `crates/vibe-flow/src/{simplify,cursor}.rs`, `cmd/compound.rs` and `crates/vibe-flow/tests/simplify.rs` to "old task folder"; their behaviour stays. After that only `old_workspaces.rs`, the hidden command, `task_member_note` and tests of these may match.

Check: `cargo test --locked -p vibe --test payload --test docs_truth --test frontmatter --test readme_recipe`

### Task 5: Upgrade proof, spec and wrap-up

**Files:** the list under "Shape changes" in the design

- [ ] **Step 1: Real upgrade.** Get the old binary with `./install.sh --version 0.10.0 --bin-dir <scratch>/old` and call it by its full path. In a scratch folder with its own `HOME`, `VIBE_STORE`, `VIBE_STATE` and `VIBE_WORKSPACES`: with vibe 0.10.0 make one idle and one mid-flow task folder with uncommitted, untracked and ignored files. Then run the new binary: `doctor`, `status --plain`, `flow --root "$W" status`, the printed `git` command. Compare checksums before and after. Then run every line of the changelog. Put the output in the PR text.
- [ ] **Step 2: Spec.** Write the shape changes at the wrap-up (`feature.compound`); the write policy only warns there. `cli-registry.md` keeps its name because two notes link to it, gets the title "Folders vibe knows", and says what happens to `workspaces.json`. Every link to `cli-worktree.md` goes in the same commit. Order: pass the review, `vibe flow state set feature.compound --confirm`, write the shape changes, tick this step, commit, then `vibe flow compound`.

Check: `vibe spec validate --strict` and `task check -- --all`

## Done when

- [ ] `task check -- --all` passes, and `vibe spec validate --strict` shows 0 errors and 0 warnings.
- [ ] The upgrade proof with a real 0.10.0 folder is in the PR text, with checksums.
- [ ] `vibe flow review --record` ends `passed`, or the PR shows each overruled finding first.
- [ ] An issue exists: remove `old_workspaces.rs`, the hidden command and `task_member_note` one release later.
- [ ] The user merges.
