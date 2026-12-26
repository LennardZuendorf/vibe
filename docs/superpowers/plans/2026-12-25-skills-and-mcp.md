# Plan tools over MCP and clearer skills — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every agent host gets a small, clear vibe MCP server after `vibe install`, and the skills say when and how to use it and the CLI.

**Architecture:** The existing server in `vibe-spec` gains a two-tool agent set, better errors and real descriptions. The installer ships its registration inside the plugin payload, or through the shim or config block vibe already writes. One reference file next to the root skill explains MCP and CLI; the other skills link to it.

**Tech Stack:** Rust 1.88, rmcp and Tokio (in `vibe-spec` only), clap, plain JavaScript for the OpenCode shim, Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-25-skills-and-mcp-design.md` (parts 1 and 2). Part 3 (simplify and wrap-up) gets its own plan.

## Global Constraints

- No new dependency. `contracts/spec-mcp-dependencies.json` stays unchanged.
- `vibe spec mcp --stdio` without `--tools` still serves every tool.
- Agent tools have a plain object as input schema: no `oneOf`, `anyOf`, `allOf` or `not` at the root.
- `spec_feature` and `spec_strategy` keep their schemas and ops.
- The CLI's Spec JSON v1 output does not change (`contracts/spec-json.schema.json`, `query::plan_data`).
- Never register the server with `--root`: a call with `checkout` would then mix two repositories.
- Budgets: orders at most 400 bytes each and 275 on average; the `AGENTS.md` block at most 200 words; house rules at most 300 words.
- Do not edit `crates/vibe-spec/src/hook.rs`, `crates/vibe/src/hookengine/` or `crates/vibe/src/workspace/`. Other sessions own them.
- Tests use temporary folders and their own `VIBE_STORE` and `VIBE_STATE`.
- Text for agents is short, plain English. It says when to use a thing first.

## Order

| Tasks | Can start |
|---|---|
| 1 to 6 | in this order, on top of `claude/round2-s1-fixes` (#292); 6 needs only 4 |
| 7 and 8 | after 1 to 6, on the same base, because #292 edits the same skills and orders |
| 9 and 10 | last |

The pull requests are stacked: #292, then `claude/round2-s4-status`, then this branch. Merge the S4 branch in when its pull request is open; do not rebase. S4 also edits `feature_ops.rs` (it shares `plan_rows`), so keep one parser when merging.

## Review Focus

1. Two agents tick different steps at the same moment. Both ticks must land. (Task 3)
2. The plan was edited after the agent read it, so the step number now means another step. Nothing changes, and the reply shows the real text. (Task 3)
3. The agent works in a worktree while the server started in the main checkout. Only the worktree's plan changes. (Task 3)
4. The user already has a server called `vibe`. It keeps working and nothing is overwritten. (Task 6)
5. The host starts the server outside a repository. The answer says to pass `checkout`. (Task 1)

---

### Task 1: Errors name the wrong field

**Files:**
- Create: `crates/vibe-spec/src/mcp/explain.rs`
- Modify: `crates/vibe-spec/src/mcp/schema.rs` (`request`), `crates/vibe-spec/src/mcp.rs` (`failed`), `crates/vibe-spec/src/registry.rs:522`, `crates/vibe-spec/src/feature_ops.rs` (`tick_error`), `crates/vibe-spec/src/query.rs` (`Lookup::miss`)
- Test: `crates/vibe-spec/tests/mcp.rs`

**Interfaces — produces:**

```rust
// mcp/explain.rs
pub(super) struct Problem { pub field: String, pub problem: &'static str, pub message: String }
/// The first reason `value` does not match `schema`. Call it only after `validate` said no.
pub(super) fn explain(schema: &Value, value: &Value) -> Option<Problem>;
```

`problem` is one of `unknown`, `missing`, `wrong_type`, `wrong_value`, `conflict`. The error code stays `invalid_arguments`. `details` becomes `{"field": …, "problem": …}`.

Order: for a schema with ops, check `op`, then only that op's branch. Inside one object: unknown field, missing field, wrong type or value. `checkout` with `branch` comes last.

- [x] **Step 1: Write the failing test** `a_wrong_argument_is_named` in `tests/mcp.rs`. Call `spec_feature` and compare the exact messages:

| Arguments | Message |
|---|---|
| `{op:"tick"}` | `` `op` must be one of status, read, write, task, check, close. You sent "tick". `` |
| `{op:"task",feature:"x",id:"Task 1",step:1,done:true}` | `` Missing field `expected_revision` for op `task`. Required: feature, id, done, expected_revision. `` |
| the same plus `expected_revision:"r"` and `task:"Task 1"` | `` Unknown field `task` for op `task`. Allowed: feature, id, step, done, expected_revision, project, checkout, branch. `` |
| `step:"1"` | `` `step` must be a whole number, 1 or higher. You sent the string "1". `` |
| `checkout:"/a", branch:"b"`, op `status` | `` Pass `checkout` or `branch`, not both. `` |
| `{}` | `` Missing field `op`. It must be one of status, read, write, task, check, close. `` |

Values longer than 60 characters are cut and end in `…`.

- [x] **Step 2: Write the failing test** `a_refusal_says_what_would_work`:
  - `no_spec_root` over MCP ends with ``Pass `checkout` with the absolute path of the repository or worktree you work in.``
  - `checkout: "../wt"` gives `invalid_arguments` and `` `checkout` must be an absolute path. You sent "../wt". ``
  - a missing absolute `checkout` names that path in the message
  - an unknown task id lists the ids of the plan; an unknown feature lists the known features (at most 20, then `and N more`)
- [x] **Step 3: Run** `cargo test --locked -p vibe-spec --test mcp`. Expected: both new tests fail on the message.
- [x] **Step 4: Implement.** Keep `validate` as the gate. Change `registry::expect` to `the spec or its registration changed; read a fresh revision before retrying`. The CLI shares `tick_error` and `miss`, so it gets the same lists; the checkout hint is added in `mcp.rs` only.
- [x] **Step 5: Update** the helper `assert_schema_refusal`: it checks the code and that `details.field` is a string. Update CLI goldens that quote the changed messages.
- [x] **Step 6: Run** `cargo test --locked -p vibe-spec`. Expected: pass.
- [x] **Step 7: Commit** `fix(spec): name the wrong mcp argument`

### Task 2: `spec_plan` shows the steps

**Files:**
- Modify: `crates/vibe-spec/src/tasks.rs`, `crates/vibe-spec/src/feature_ops.rs`, `crates/vibe-spec/src/api.rs`, `crates/vibe-spec/src/mcp/schema.rs` (`input`, `data`, `request`)
- Test: unit tests in `tasks.rs`; `crates/vibe-spec/tests/feature_tools.rs`; `crates/vibe-spec/tests/mcp.rs`

**Interfaces — produces:**

```rust
// tasks.rs
pub(crate) struct Step { pub step: usize, pub text: String, pub done: bool }
pub(crate) struct TaskSteps { pub info: TaskInfo, pub steps: Vec<Step> }
pub(crate) fn task_steps(text: &[u8], form: Form, feature: &str) -> Vec<TaskSteps>;
/// Checkboxes outside code fences, wherever they stand.
pub(crate) fn loose_boxes(text: &[u8]) -> usize;

// feature_ops.rs, as a new SpecRequest::PlanSteps(PlanStepsRequest)
pub struct PlanStepsRequest { pub selector: ContextSelector, pub feature: Option<String> }
```

`text` is the rest of the checkbox line after the box, trimmed, without `**` and without a trailing `\r`.

Result without `feature`: `{v:1, features:[{feature, status, done, total}]}`; a feature that cannot be read is `{feature, error}`.
Result with `feature`:

```json
{"v":1,"feature":"login-form",
 "files":[{"kind":"plan","path":"superpowers/plans/2026-01-02-login-form.md","absolute_path":"/abs/docs/superpowers/plans/2026-01-02-login-form.md"}],
 "done":3,"total":9,
 "tasks":[{"id":"Task 1","title":"Form","status":"in-progress","steps":[{"step":1,"text":"Step 1: Write the test","done":true}]}],
 "next":{"task":"Task 1","step":2,"text":"Step 2: Run it"},
 "note":null}
```

This replaces `rows` and `source` in the MCP tool. The CLI `vibe spec plan` keeps its output.

- [x] **Step 1: Write failing unit tests** in `tasks.rs`: `steps_carry_their_text_and_number`, `a_fenced_box_is_no_step`, `crlf_is_not_part_of_the_text`, `steps_and_counts_agree` (for each task, `steps.len() == info.total`).
- [x] **Step 2: Write failing tests** through the API: `the_plan_shows_the_next_open_step`; `a_finished_plan_has_no_next_step` (`next` is null); `without_a_feature_every_plan_is_listed`; `a_plan_without_task_headings_says_so` with the note `` This plan has checkboxes but no `### Task <n>: title` headings, so its steps cannot be ticked here. ``; `a_table_plan_says_so` with the note `This plan keeps its status in a table. Edit the status cell in the file.`; `the_absolute_path_opens` (the file at `absolute_path` exists, in a repository and in a worktree passed as `checkout`).
- [x] **Step 3: Run** `cargo test --locked -p vibe-spec`. Expected: compile errors for the new names.
- [x] **Step 4: Implement.** `sections()` keeps the step text; `tasks()` and `tick()` keep their behaviour. Take the feature list from the function behind `feature status`. In `mcp.rs` tests, `spec_plan` now requires no field.
- [x] **Step 5: Run** `cargo test --locked -p vibe-spec && cargo test --locked -p vibe --test spec_mcp --test contracts`. Expected: pass.
- [x] **Step 6: Commit** `feat(spec): show plan steps over mcp`

### Task 3: `spec_tick`, and no false conflicts

**Files:**
- Modify: `crates/vibe-spec/src/transaction.rs` (`apply_inner_reported` and its callers), `crates/vibe-spec/src/feature_ops.rs`, `crates/vibe-spec/src/api.rs`, `crates/vibe-spec/src/mcp/schema.rs`
- Test: `crates/vibe-spec/tests/feature_tools.rs`, `crates/vibe-spec/tests/mcp.rs`

**Interfaces — consumes:** `task_steps` (Task 2). **Produces:**

```rust
// transaction.rs: replaces `expected: Option<&str>` in apply_inner_reported
pub(crate) enum Expect<'a> {
    /// The caller's context token must still hold.
    Token(&'a str),
    /// The legacy repo CLI. Refused for global-first, as today.
    Captured,
    /// The planner checks the file itself under the lock. Allowed in both modes.
    Checked,
}
pub(crate) fn apply_checked_planned(
    api: &SpecApi, selector: &ContextSelector,
    plan: impl FnOnce(&SpecContext) -> Result<(Vec<Change>, PlannedResponse), SpecError>,
) -> Result<SpecResponse, SpecError>;

// feature_ops.rs, as SpecRequest::Tick(TickRequest)
pub struct TickRequest { pub selector: ContextSelector, pub feature: String, pub task: String,
                         pub step: usize, pub step_text: String, pub done: bool }
```

Input: `feature`, `task`, `step` (integer, at least 1), `step_text`, optional `done` (default true), optional `checkout`, `project`, `branch`.
Result: `{v:1, feature, task, step, step_text, done, changed, task_status, next}`; `next` as in Task 2.

Text check: remove `**` and join runs of spaces on both sides, then the step's text must start with `step_text`. `step_text` is the full text, or at least 12 characters.

| Refusal | Message |
|---|---|
| `step_text_mismatch` | `` Step 2 of `Task 1` is "…", not "…". Nothing was changed. `` If exactly one other step of the task matches, add `` That text is step 3. `` |
| `step_text_too_short` | `` Send the whole step text, or at least its first 12 characters. `` |
| `step_text_ambiguous` | two steps in the task start with `step_text`: `` More than one step starts with this text. Send the whole step text. `` An exact full match is never ambiguous. |

- [x] **Step 1: Write failing tests:**
  - `a_tick_changes_one_byte_and_returns_the_next_step`
  - `ticking_twice_reports_no_change`: `changed` is false and the file's bytes and modification time stay
  - `done_false_unticks`
  - `a_moved_step_is_not_ticked`: insert a step above, tick with the old number; `step_text_mismatch`, bytes unchanged
  - `the_box_number_counts_boxes_not_labels`: boxes `Step 1`, `Step 2`, `Step 3`, `Step 3b`, `Step 4`; `step: 4` with text `Step 4: …` is refused
  - `parallel_ticks_all_land`: two servers, two tasks, 10 steps each at the same time; 20 of 20 succeed and every box is ticked
  - `parallel_feature_ticks_never_blame_the_registration`: the same with `spec_feature` `op: task`; each refusal names the plan file
  - `a_tick_in_a_worktree_leaves_the_main_checkout_alone`
  - `a_global_first_plan_can_be_ticked`
- [x] **Step 2: Run** `cargo test --locked -p vibe-spec --test feature_tools --test mcp`. Expected: compile errors, then failures.
- [x] **Step 3: Implement.** Use `apply_checked_planned` for `feature_task`, `guarded_write` and the new tick. All three compare the file inside the lock. A tick that changes nothing plans no change and emits no `ChangeEvent`. Keep `spec_feature` `op: task` strict: an old revision and `already_set` are still refusals.
- [x] **Step 4: Run** `cargo test --locked -p vibe-spec` twice, to catch an unstable parallel test. Expected: pass both times.
- [x] **Step 5: Commit** `feat(spec): add spec_tick and stop false conflicts`

### Task 4: The agent tool set

**Files:**
- Modify: `crates/vibe-spec/src/cli.rs` (`Command::Mcp`, `run_process`), `crates/vibe-spec/src/mcp.rs`, `crates/vibe-spec/src/mcp/schema.rs` (`NAMES`, `tools`)
- Test: `crates/vibe-spec/tests/mcp.rs`, `crates/vibe/tests/spec_mcp.rs`

**Interfaces — produces:**

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ToolSet { Agent, #[default] All }
// schema.rs
pub(super) const AGENT: &[&str] = &["spec_plan", "spec_tick"];
pub(super) fn tools(set: ToolSet) -> Vec<Tool>;
// mcp.rs
pub(crate) fn serve_selected(runtime: Runtime, defaults: ContextSelector, tools: ToolSet) -> Result<(), SpecError>;
```

Command: `vibe spec mcp --stdio [--tools agent|all]`. Server info: name `vibe`, version of the crate.

Instructions for the agent set, word for word:

> vibe keeps this repository's feature plans: files with tasks and checkbox steps. Use these tools to follow a plan while you build. Call spec_plan before you start or resume planned work: it lists the plans, or shows one plan with its steps and the next open step. Call spec_tick after a step is done and its check has passed. Use spec_tick instead of editing the checkbox by hand. If you work in a git worktree, or a tool answers no_spec_root, pass checkout with the absolute path of your folder. These tools do not approve a plan, move the workflow, or finish a feature; use the vibe skill or `vibe flow status` for that. For everything else run the CLI, for example `vibe spec lessons-for <tag>` and `vibe spec validate --strict`.

For `all`, replace the last sentence with: `project, checkout and branch in a call replace the ones the server was started with. Take each revision value from the call that the parameter names. Most tools here are for administration.`

- [x] **Step 1: Write failing tests:** `the_agent_set_is_two_tools`; `the_agent_set_is_small` (reply at most 8,192 bytes; names, descriptions and input schemas at most 4,096); `agent_schemas_are_plain_objects`; `the_server_introduces_itself` (name `vibe`, instructions at most 1,500 characters); `without_the_flag_every_tool_is_served` (30); `a_hidden_tool_is_refused_and_never_runs`: `spec_promote` in the agent set gives JSON-RPC error -32602 with `` `spec_promote` is not in this server's tool set (agent). Run `vibe spec promote` instead, or start the server with `--tools all`. ``; `an_unknown_tool_lists_the_real_ones`; `a_wrong_set_name_is_a_usage_error` (exit 2).
- [x] **Step 2: Run** `cargo test --locked -p vibe-spec --test mcp`. Expected: fail.
- [x] **Step 3: Implement.** Change the two counts of 29 in `tests/mcp.rs` to 30.
- [x] **Step 4: Run** `cargo test --locked -p vibe-spec && cargo test --locked -p vibe --test spec_mcp --test workspace_graph`. Expected: pass.
- [x] **Step 5: Commit** `feat(spec): serve a small tool set for agents`

### Task 5: Descriptions, hints and defaults for every tool

**Files:**
- Create: `crates/vibe-spec/src/mcp/about.rs`
- Modify: `crates/vibe-spec/src/mcp/schema.rs` (`tools`, `input`, the `scope` default), `crates/vibe-spec/src/lessons.rs`
- Test: `crates/vibe-spec/tests/mcp.rs`

**Interfaces — produces:**

```rust
pub(super) enum Effect { Read, Add, Change }   // hints: read-only | writes, not destructive | writes, destructive
pub(super) struct About { pub title: Option<&'static str>, pub text: &'static str, pub effect: Effect, pub idempotent: bool }
pub(super) fn about(name: &str) -> About;
```

`Read` is always idempotent. Only the two agent tools have a title.

`spec_plan`, title "Show a plan", `Read`:

> Use this to see what to do next in a planned feature, or to resume one. Without `feature` it lists every feature that has a plan, with done and total steps. With `feature` it returns the plan's tasks, the number and text of every step, whether each step is done, and `next`, the first open step. It also returns the full paths of the plan and design files, so you can open them. It changes no plan. For a one-off fix without a plan you do not need this tool.

`spec_tick`, title "Tick a plan step", `Add`, idempotent:

> Use this right after you finish one step of a plan and its check has passed. It sets that one checkbox and returns the next open step. Take `task`, `step` and `step_text` from spec_plan. If the text does not match the step, nothing changes and the answer shows the real text. Ticking a step that is already ticked is fine: the answer says `changed: false`. Set `done` to false to undo a tick. It changes nothing else in the file and does not close the feature.

| Parameter | Description |
|---|---|
| `feature` | Feature name as spec_plan lists it, for example `login-form`. In spec_plan, leave it out to list all features. |
| `checkout` | Absolute path of the repository or worktree you are working in. Pass it when that is not the folder this server was started in. |
| `task` | Task id exactly as spec_plan shows it, for example `Task 3`. |
| `step` | Position of the checkbox in the task, counted from 1, as spec_plan shows it. It can differ from a label such as "Step 3b". |
| `step_text` | The step's text from spec_plan, or at least its first 12 characters. It guards against ticking the wrong step after the plan changed. |
| `done` | true ticks the step (the default). false unticks it. |

In the agent tools `checkout` is a plain string.

| Tool | Text | Effect |
|---|---|---|
| `spec_projects` | List the spec projects registered on this machine, with the registry revision. | Read |
| `spec_project_show` | Show one registered project, its checkouts and its stored spec branches. | Read |
| `spec_project_init` | Register this repository as a spec project. Only on the user's request. | Add |
| `spec_project_attach` | Add another checkout to a registered project. | Add |
| `spec_branch_init` | Create a stored spec branch from an existing one (global-first projects). | Add |
| `spec_context` | Show which spec folder, code branch and revision_token a call uses. | Read |
| `spec_documents` | List every managed document with its size and revision. | Read |
| `spec_read` | Read one spec or plan document by logical path, for example `spec/product.md`. | Read |
| `spec_write` | Replace one whole document. Needs revision_token from spec_context. | Change |
| `spec_remove` | Delete one document. Needs revision_token from spec_context. | Change |
| `spec_snapshot` | Record hand edits of a global-first spec in its private history. | Add |
| `spec_init` | Create the starter spec files. Only on the user's request. | Add |
| `spec_validate` | Check the spec after you edited it: structure, links and frontmatter. Returns each finding with its file. | Read |
| `spec_feature` | Work on one feature's files: status, read, write, task, check or close. `close` deletes them. | Change |
| `spec_strategy` | Read, replace or check one root spec file (`spec/...`, not `spec/features/`). | Change |
| `spec_lessons` | Read the lessons for one or more tags before you change an area. | Read |
| `spec_list_specs` | List spec notes with their area, type and the code they cover. | Read |
| `spec_scan_merges` | Find facts in feature tech notes that still wait to be merged. | Read |
| `spec_trace` | Show which plan units are cited by commits and tests. | Read |
| `spec_drift` | Find finished features whose documents were not cleaned up. | Read |
| `spec_promote` | Merge a feature's facts into the root spec. `done: true` deletes its documents. | Change |
| `spec_export` | Return the spec as OpenSpec files. Writes nothing to disk. | Read |
| `spec_import` | Import OpenSpec changes as feature folders. | Change |
| `spec_reconcile` | Preview (`dry_run: true`) or apply a merge of two stored spec branches. | Change |
| `spec_reconciliation_status` | Show the state of one spec merge. | Read |
| `spec_reconciliation_read` | Show both sides of one conflicting document in a spec merge. | Read |
| `spec_reconciliation_resolve` | Submit the full resolution of a conflicting spec merge. | Change |
| `spec_refresh` | Run the delayed spec merge check now (global-first projects). | Add, idempotent |

- [x] **Step 1: Write failing tests:** `every_tool_has_its_own_description` (all different, none longer than 700 characters); `read_tools_say_so` (the hints match this table for all 30 names); `every_agent_parameter_is_described`; `validate_and_drift_match_the_cli` (a spec with a link to a code file: no `scope` gives the same error count as `vibe-spec validate` and `vibe-spec check-drift`); `an_unknown_tag_lists_the_real_ones` (`available_tags` is filled when no lesson matches).
- [x] **Step 2: Run** `cargo test --locked -p vibe-spec --test mcp`. Expected: fail.
- [x] **Step 3: Implement.** Without `scope`, use the CLI's rule from `cli.rs:1395`. An explicit `scope` keeps its meaning.
- [x] **Step 4: Run** `cargo test --locked -p vibe-spec`. Expected: pass. Read the real `tools/list` once and check that the texts are as above.
- [x] **Step 5: Commit** `feat(spec): say when to use each mcp tool`

### Task 6: `vibe install` registers the server

**Files:**
- Create: `crates/vibe/payload/claude-format/mcp.json.tmpl`
- Modify: `crates/vibe/src/payload.rs` (`build` and the tree in the module comment), `crates/vibe/payload/opencode/vibe.ts` (`registerServers`), `crates/vibe/src/adapters/hermes.rs` (`plan`), `crates/vibe/payload/claude-format/.claude-plugin/plugin.json` (description), `eval/probe`
- Test: `crates/vibe/tests/payload.rs`, `crates/vibe/tests/shim.test.mjs`, `crates/vibe/tests/adapter_hermes.rs`

Template (its name has no leading dot, because `build.rs` skips dotfiles):

```json
{"mcpServers":{"vibe":{"type":"stdio","command":"{{vibe}}","args":["spec","mcp","--stdio","--tools","agent"]}}}
```

| Host | Where |
|---|---|
| Claude Code, Codex, OMP | `claude/.mcp.json`, `codex/.mcp.json`, `omp/.mcp.json` in the plugin tree |
| Droid | `droid/mcp.json`; Droid ignores `.mcp.json` |
| OpenCode | the shim registers `{type:"local", command:[VIBE,"spec","mcp","--stdio","--tools","agent"]}` when neither the user nor the store has `vibe`, also when the store file is missing or broken |
| Hermes | a built-in server `vibe` in vibe's block, only when vibe's hooks are installed and the store has no server with that name |

- [x] **Step 1: Write failing tests:**
  - `payload.rs`: `every_plugin_registers_the_vibe_server` (the four paths, the absolute command, the exact arguments, no `droid/.mcp.json`)
  - `shim.test.mjs`: the server is registered with no store file, with a broken store file, and next to store servers; a `vibe` of the user or the store wins
  - `adapter_hermes.rs`: `install_registers_the_vibe_server`, `a_users_own_vibe_server_is_kept`, `a_store_server_named_vibe_wins`, `a_sync_without_install_adds_nothing`, `uninstall_removes_the_vibe_server`
- [x] **Step 2: Run** `cargo test --locked -p vibe --test payload --test adapter_hermes` and `node --test crates/vibe/tests/shim.test.mjs`. Expected: fail.
- [x] **Step 3: Implement.** Render the template once in `payload::build`. No change to `doctor`, `state.rs`, `uninstall.rs` or the other adapters.
- [x] **Step 4: Extend `eval/probe`:** after an install, Claude Code's captured request names `spec_plan` and `spec_tick` once each and no other `spec_` tool of vibe.
- [x] **Step 5: Run** the tests of Step 2, then `cargo test --locked -p vibe` and `bash scripts/check.sh e2e`. Expected: pass.
- [x] **Step 6: Check the real hosts.** In an isolated home, install with the built binary, list the servers of Codex, Droid, OpenCode, Hermes and OMP, and note what each shows. No login and no paid call. Report a host that cannot be checked.
- [x] **Step 7: Commit** `feat(install): register the vibe mcp server`

### Task 7: The skills explain the tools

Needs the changes of #292 on this branch.

**Files:**
- Create: `vibe/reference/tools.md`
- Modify: `vibe/SKILL.md`, `spec/SKILL.md`, `flow/SKILL.md`, `quick/SKILL.md`, `strategy/SKILL.md`, `review/SKILL.md`, `tasks/SKILL.md`, `config/SKILL.md`, `spec/README.md`, `crates/vibe/build.rs` (the `vibe` skill also ships `reference/`)
- Test: `crates/vibe/tests/payload.rs`, `crates/vibe/tests/docs_truth.rs`, `crates/vibe/tests/frontmatter.rs`

**New section in `vibe/SKILL.md`,** directly before `## Red Flags`:

```markdown
## The tools

vibe has one CLI and one small MCP server over the same files.

- **Plans:** use the MCP tools `spec_plan` and `spec_tick` when your tool list has them. If not, use the CLI. No step needs MCP.
- **Everything else is CLI:** `vibe flow` for the cursor, orders, gates and reviews, `vibe spec` for lessons and checks, `vibe task` and `vibe config`.
- **In a worktree,** pass its path as `checkout` in every MCP call.
- **Tick** a plan step as soon as you saw its check pass. Workers do not tick.

Before your first plan read, tick or spec check, read [reference/tools.md](reference/tools.md). It has the tool and the command for each job.
```

**Deciding questions,** in `vibe/SKILL.md` after the paragraph that starts "`strategy` and `quick` are the entry arcs":

```markdown
**If two rows seem to fit, ask:**

- `quick` or `flow`? Did they ask for the change, or for a plan first? The change is `quick`, whatever its size.
- `strategy` or `spec`? Does it change a rule, or a document that follows the rules? A rule is `strategy`.
- `flow` or `task`? Does the work need its own folder? Only then load `task`, and `flow` runs inside it.
```

**`vibe/reference/tools.md`:**

```markdown
# vibe tools: MCP and CLI

Both read and write the same files, so you can change from one to the other at any time.

## Which one to use

- **Plans: MCP first.** Your host may add a prefix, so look at the end of the name: `spec_plan`,
  `spec_tick`. If your host loads tools on demand, search once for `spec_plan`. Some hosts show the
  server as a command instead of tools.
- **CLI otherwise.** No vibe tool in the list, or the server does not answer: use the command.
- **A refusal is an answer.** Fix the cause it names. Do not try the other way to get past it.

## Plans, specs and lessons

| Job | MCP tool | CLI |
|---|---|---|
| List the plans and their progress | `spec_plan` `{}` | `vibe spec feature status` |
| Show a plan, its steps and the next one | `spec_plan` `{feature}` | `vibe spec feature status <feature>`, then open the plan file |
| Tick a plan step | `spec_tick` `{feature, task, step, step_text}` | `vibe spec feature task <feature> --id "Task 2" --step 1 --done --expect <revision>` |
| Find lessons for an area | | `vibe spec lessons-for <tag>`; an unknown tag lists the real ones |
| Check the spec | | `vibe spec validate --strict` |
| Find leftovers before a pull request | | `vibe spec check-drift --pre-merge` |
| Print the spec root | | `vibe spec root` |
| List the spec files | | `vibe spec list-specs` |

Read and edit spec notes as normal files.

## Work state, reviews and setup

| Job | Command |
|---|---|
| See where the work is and what to do | `vibe flow status`, then `vibe flow orders` |
| Move the cursor | `vibe flow state set <state> [<feature>]`; add `--confirm` only after the user approved that gate |
| Get the prompt for a worker | `vibe flow dispatch` |
| Ask if a file may be written now | `vibe flow policy decide <path>` |
| Review and record the receipt | `vibe flow review --record`; the `review` skill has the rest |
| Refresh the active rules | `vibe flow render active-rules --write` |
| Preview or finish a promotion | `vibe spec promote <feature> --dry-run`, `vibe spec promote <feature> --done` |
| Task workspaces | `vibe task list --json`, `vibe task status <id> --json` |
| Setup, drift and health | `vibe config status`, `vibe config sync`, `vibe doctor` |

## Tick a plan step

1. Show the plan. It gives the task ids, the step numbers and the step texts.
2. Do the step and see its check pass in this session.
3. Tick that one step with its number and text. The answer names the next open step.

**Who:** the session that conducts the flow. A worker reports its result and does not tick.
**When:** after each step, not all at the end. If a check fails later, untick the step.
Superpowers keeps its own task list. Tick the plan as well: only the plan survives the session.

With the CLI, take the revision from `vibe spec feature status <feature>`. Each tick returns the next one.

| Refusal | Do this |
|---|---|
| `step_text_mismatch` | The plan changed. Show it again and use the new number |
| `revision_changed` | Read the status again and repeat the tick |
| `task_form_unsupported` | The plan keeps its status in a table. Edit that cell |
| `no_spec_root` | Wrong folder, or a repository without specs. Never create a root to get past it |

## In a worktree or another folder

The MCP server starts once, in the folder where the host started. If you work anywhere else, pass
`checkout` with that folder's absolute path in every call. With the CLI, change into the folder, or
put the option before the command: `vibe spec --checkout <dir> feature status`. For the cursor use
`vibe flow --root <dir> status`. `vibe spec --root` names a spec root, not a repository.

## Never

- Cross a gate, or pass `--confirm`, on your own judgement.
- Run `promote --done` before `feature.compound`: it deletes the design and the plan.
- Edit `.vibe/run/flow/state.json`, or tick a step whose check you did not see pass.
```

**Other skills:**

| File | Change |
|---|---|
| `spec`, description | `Use when writing or editing a design, plan, PRD or other spec document, or to check the spec. Rules and decisions: strategy.` |
| `spec`, routing | The rows "Feature, bounded", "Bug" and "Typo, rename, new flag" become one: `A change asked for outright: bug, typo, flag, small feature` / `Load \`quick\`` / `per \`quick\`` |
| `spec`, rule 2 | `No root: work spec-less and do not create one. If the message names a broken config or a missing configured path, fix that first.` |
| `spec`, `## Commands` | starts with `Each job's tool and command: [tools](../vibe/reference/tools.md).` |
| `flow`, `## feature` | The paragraph becomes numbered steps with the same rules. New step: `Tick each plan step once you saw its check pass ([tools](../vibe/reference/tools.md#tick-a-plan-step)).` |
| `flow` and `quick` | Tests first, one wording: `Work test first. Write the test, run it and see it fail for the expected reason, write the least code that passes, then run it again. Docs, config and generated files need a check instead of a test. If a test cannot come first, say why in the report.` |
| `quick`, step 1 | `no tag lists the tags` becomes `an unknown tag lists the real ones` |
| `strategy`, step 4 | `then a topic note in the layout that \`spec\` § Layers describes, only for a real cross-cutting concern` replaces `product-<topic>.md`, `tech-<topic>.md` |
| `strategy`, step 1 | names `vibe spec lessons-for <tag>` |
| `review` | `A review runs only from the CLI; no MCP tool records a verdict.` |
| `task` | `In MCP calls, pass \`checkout\` as in [tools](../vibe/reference/tools.md#in-a-worktree-or-another-folder).` and: `archive` also refuses while the workspace is mid-flow |
| `config` | `\`vibe install\` registers vibe's own MCP server. It is not an entry in your \`mcp.json\`.` Also: remove "or `store.json`" from the edit list, and replace the example host Cursor with Codex |

The reviewer fallback sentence stays in `flow`, `quick` and `review`: `review_prose.rs` requires it, and an agent may load only one of them.

- [x] **Step 1: Write failing tests:** in `docs_truth.rs`, add all eight `SKILL.md` files and `vibe/reference/tools.md` to the list whose commands must exist. In `payload.rs`, add `every_host_ships_the_tools_reference` and copy the reference file in `tooling_skill_reliability_6_deduplicates_an_owned_identical_link`. Add `the_reference_names_only_agent_tools`: each MCP tool named in `tools.md` is served by `--tools agent`.
- [x] **Step 2: Run** `cargo test --locked -p vibe --test docs_truth --test payload`. Expected: fail on the missing file.
- [x] **Step 3: Write the texts above.** Keep every fenced `vibe:` block byte for byte.
- [x] **Step 4: Run** `cargo test --locked -p vibe --test payload --test frontmatter --test docs_truth --test house_rules --test adapter_claude --test cmd_install_local`, `cargo test --locked -p vibe-flow` and `cargo test --locked -p vibe-spec --test hook_session --test shipped_docs`. Expected: pass.
- [x] **Step 5: Commit** `docs(skills): explain the mcp tools and the cli`

### Task 8: Orders, spelling and unused text

**Files:**
- Modify: `flow/SKILL.md` (orders), `flow/state-machine.json` (`idle.inject`, `idle.injectSpecLess`), the eight `SKILL.md` files, `crates/vibe-flow/src/orders.rs` tests, `crates/vibe-flow/tests/{state_machine,review_prose,hook_prompt,cli}.rs`, `crates/vibe-flow/tests/fixtures/conductor/*.txt`, `tests/behaviour/flow.txt`, `crates/vibe/src/repoinit.rs` tests
- Delete: `flow/reference/templates/agents-global.md`

Exact texts:

- `feature.impl`: replace `freeze docs/spec/** + docs/superpowers/** · cite plan tasks · accept: each plan task has a passing test` with `freeze docs/{spec,superpowers} · root ticks passed steps · cite tasks · accept: each task test passes`
- `idle.inject`: `state=idle · do: quick.triage | plan: feature.design | rules: strategy.brainstorm | setup: setup.detect → vibe flow state set <state>`
- `idle.injectSpecLess`: `state=idle · spec-less (no spec root) · do: quick.triage | setup: setup.detect → vibe flow state set <state> · plan and rules need: vibe spec init`

- [x] **Step 1: Write the failing tests:** `idle_says_what_each_state_is_for` and `the_build_order_says_who_ticks` in `state_machine.rs`; `skills_use_one_spelling` in `docs_truth.rs`: outside frontmatter, no `SKILL.md` has `vibe-flow <word>` or `vibe-spec <word>` as a command.
- [x] **Step 2: Run** `cargo test --locked -p vibe-flow --test state_machine` and `cargo test --locked -p vibe --test docs_truth`. Expected: fail.
- [x] **Step 3: Change the texts.** In skills write `vibe flow …`, `vibe spec …` and `vibe flow review …`. Keep `compatibility:` lines, clap usage strings and names of links as they are. Do not raise a budget; if a text does not fit, shorten another order and say so in the report.
- [x] **Step 4: Move** the tests that read `agents-global.md` to texts that ship: the approval rules are in `flow/SKILL.md`, the request rule in the house rules. Then delete the file.
- [x] **Step 5: Update** the goldens. Read each changed line; only these texts may differ.
- [x] **Step 6: Run** `cargo test --locked -p vibe-flow -p vibe` and `bash scripts/check.sh test`. Expected: pass.
- [x] **Step 7: Commit** `docs(flow): say who ticks and what idle offers`

### Task 9: Decisions and documentation

Approving this plan approves these rule changes.

**Files:**
- Modify: `docs/spec/decisions/d55-two-spec-tools-with-ops.md`, `docs/spec/decisions/d48-global-store-and-projection.md`, `docs/spec/tech/spec/spec-projects-mcp.md`, `docs/spec/tech/spec/spec-feature-tools.md`, `docs/spec/areas/installer.md`, `docs/spec/tech/cli/cli-store.md`, `docs/spec-storage.md`, `docs/cli.md`, `CHANGELOG.md`

- [x] **Step 1: Amend D55:** two agent tools beside the full set; `spec_plan` shows steps; `spec_tick` guards with the step's text under the lock instead of a revision; why (one safe call instead of three, and no delete in the agent set).
- [x] **Step 2: Amend D48:** `vibe install` registers vibe's own server through the plugin, the shim or the Hermes block; it is not a store entry. Correct the stale line that Claude's store servers are projected only by `sync`: `install` does it too.
- [x] **Step 3: Update the notes:** 30 tools, `--tools`, the host table with the MCP route, how to switch the server off per host, and the known limits from the design. For Codex, do not document a bare `[mcp_servers.vibe] enabled=false`: it stops Codex from starting.
- [x] **Step 4: Changelog,** under `[Unreleased]`: Added (server registration, `spec_tick`, `--tools`), Changed (`spec_plan` result over MCP, `spec_validate` default), Fixed (false tick conflicts, named arguments).
- [x] **Step 5: Run** `vibe spec validate --strict` and `cargo test --locked -p vibe --test docs_truth`. Expected: 0 errors, 0 warnings, pass.
- [x] **Step 6: Commit** `docs(spec): record the agent tool set`

### Task 10: Check the whole change

- [x] **Step 1: Run** `bash scripts/check.sh check -- --all`. Expected: pass. Quote the result.
- [x] **Step 2: Use it once.** In a scratch repository with a plan, start the server as the plugin does, show the plan, tick every step, and confirm that the file and `vibe spec feature status` agree. Repeat from a worktree with `checkout`.
- [ ] **Step 3: Review** the branch with `vibe flow review --record`, and fix what it finds.
- [ ] **Step 4: Ask the maintainer** whether to run the paid eval (D63; about $4 to $7 by an earlier estimate). Do not start it without a yes.

## Not in this plan

- The simplify step and one-command wrap-up. They get their own plan after #292.
- `vibe flow state` in the generated task instructions prints help instead of the state, and the help of `vibe task archive` names the wrong target. Both are in files that `claude/round2-s4-status` owns or edits; that session gets a note.
- Reading plans in a read-only checkout.
