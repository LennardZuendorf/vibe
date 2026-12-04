# Cloud install — implementation plan

**Spec:** [`../specs/2026-12-03-cloud-install-design.md`](../specs/2026-12-03-cloud-install-design.md)

**Feature:** cloud-install · **Units:** `cloud-install/0` … `cloud-install/28` (IDs never renumbered; cite them in commits and tests).

**Execution order:** 0–13, 15, 16, 14 (all done on the branch), then 26 (D-8 rename, first), then 17–24 (the multi-repo delta: R1 git fallback, R8, R9, doctor checkout-parent case), then 25 (full verification), then 27 (D-9, R10 inline store block), 28 (re-verification of the delta) last. IDs 15–16 and 17–28 were appended after the design revisions; IDs are never renumbered.

## Ground rules

- TDD: each task lands its failing test first, then the change. Run the test RED against the old code before the change, and say so in the commit body.
- Every host test follows the lessons "Host install tests need an environment allowlist", "Pin every ambient input an install or hook test reads" and "A fake host CLI on PATH changes auto-detection". Use `Home` plus `common::fake_claude` (argv log at `claude-argv.log`, read through `home.claude_calls()`), a temp `git init` repo, and an explicit host flag. No live `claude` outside Task 0.
- `oracles/` is frozen: no task touches it. `flow/SKILL.md` orders stay one line each.
- Existing harnesses to reuse: `crates/vibe/tests/{cmd_install,cmd_install_local,adapter_plugin,adapter_claude,cmd_uninstall,cmd_doctor,cli_surface,contract_state,payload}.rs`, `crates/vibe/tests/cmd_support/mod.rs` (`ready_home`, `synced_home`), `crates/vibe/tests/common/` (`Home`, `fake_claude`, `copy_exec`).
- Test names below are new unless noted. A task that cannot place a test in an existing file says so.
- Check the spec before the last commit of each task with `./target/debug/vibe-spec validate --strict` only when a spec file changed (none do before compound).

## Task 0 — Pre-impl cloud verifications (cloud-install/0)

Manual. Run in a fresh Claude Code on the web session on a throwaway repo with the design's setup script (README recipe draft) and a `vibe` 0.4.0 build. Record the result of each check in the PR description. Tasks that depend on a check say so; a failed check routes the named fallback below back through `feature.design` before that task starts.

- [ ] **V1** (untested) Put `pluginConfigs["cc-plugin-agents-md@builtin"].options.instructionFiles = "claude-md-and-agents-md"` only in the repo's `.claude/settings.json`, with a repo `CLAUDE.md` and `AGENTS.md`. Ask Claude what instruction files it loaded. Fail: Task 6 and 7's repo-scope parts are dropped (no `--local` write, no `LocalState` `setting` kind; doctor prints the user-scope command). `owned.settings` (Task 8) and `--cloud` are unchanged.
- [ ] **V1b** Repo has only `enabledPlugins["vibe@vibe"]` on a machine with no `vibe` marketplace. Fail (per-turn error): Task 2 installs the plugin at user scope instead of `-s project`.
- [x] **V2** (cloud test 1: PASS) `CLAUDE_CODE_SYNC_PLUGINS=1` keeps a setup-script-installed plugin. Fail: README says cloud gets instructions only (Task 12); doctor reports it (Task 10); no code change in Tasks 1-9.
- [x] **V3** (cloud test 1: PASS, inferred) `claude` is on PATH, or under `/opt/*/bin`, while the setup script runs. Fail: stop; route back to design (a hidden settings-JSON fallback needs its own design). Tasks 4, 5, 8, 12 are blocked.
- [x] **V4** (cloud test 1: FAIL for the release asset, 403 at the proxy; git and `cargo install --git` work; fallback taken: Task 17) `raw.githubusercontent.com`, `github.com` and the release-asset redirect host are reachable on default and limited networks. Fail: Task 12 lists the hosts to allow and documents `VIBE_RELEASE_BASE` and `--from-source`.
- [x] **V5** (cloud test 1: PASS) `CLAUDE_CODE_REMOTE=true` is set in-session. No fallback.
- [ ] **V6** (untested) With `CLAUDE.md` a symlink to `AGENTS.md`, `claude-md-and-agents-md` does not double-load. Fail: no code change and no `DIR`; Task 8's scan already skips the option when every vibe repo is symlinked or imports `AGENTS.md`; a mixed container accepts the double load and doctor reports `instructions-double-load` (Task 11).
- [ ] **V7** (untested, no setup log; see V9) The setup script's cwd is the directory holding the checkouts. Fail: Task 12 adds a `cd` to the checkout parent in the recipe; Task 8's scan behaviour is unchanged (finds no repo, sets the option).
- [ ] **V8** A stored `""` behaves like an unset option at runtime (E12). No fallback and no code change: vibe never writes `""`; this only confirms the CLI reversal really was unsafe.
- [ ] **V9** Multi-repo session (two vibe repos, one cursor at `feature.impl`): the setup script's cwd is the session's cwd (checkout parent); log `pwd` and the `--cloud` Notes. Fail: Task 19's block lands in the wrong folder; the recipe adds `cd` to the start folder (Task 17 follow-up).
- [ ] **V10** Multi: the R8 imports load at start with no dialog (canary outside the block in each `AGENTS.md`; `/memory` or an `InstructionsLoaded` hook). Fail: route back to design (candidate: R9 session-start fan-out emits each repo's block once).
- [ ] **V11** Multi: a prompt shows only `[<active repo>] state=…`; an Edit of `<repo>/docs/spec/lessons.md` is blocked; the idle repo is silent; record `CLAUDE_PROJECT_DIR`. Fail: if it names one repo, R9 never triggers and Tasks 22–23 key on the event `cwd` (route back to design); no hook firing at all is V2.
- [ ] **V12** Superseded by D-9 (Task 27): the import is gone; V16 checks the inline text.
- [ ] **V13** Single-repo session (cwd `<parent>/<repo>`): no parent block, `AGENTS.md` loads once. Fail: accept the double load; doctor reports it (Task 21).
- [ ] **V14** The setup log shows which install path ran; `vibe --version` matches the pin; time the git build. Fail: no cargo means no vibe; a build over the time limit means pre-building into the environment image (Task 17 prose).
- [ ] **V15** After Claude reads a file in a repo whose `CLAUDE.md` links to `AGENTS.md`, the nested load adds no second copy. Fail: accept the double load; doctor names it.
- [ ] **V16** Cloud: a canary line appended to the store `AGENTS.md` before session start appears in the agent's context (Task 27). Fail: route back to design (candidate: `local-instructions`).

Check: V1–V8 recorded (V2/V3/V5 pass, V4 fail, V1/V6/V7 untested at test 1); V9–V15 are run in the next cloud test and gate Tasks 19–23 sign-off, not their TDD start.

## Task 1 — `PluginAction.marketplace_scope` in state (cloud-install/1)
Status: done. Files: `crates/vibe/src/state.rs`, `crates/vibe/tests/contract_state.rs`.

- Test: `plugin_action_marketplace_scope_round_trips` (new, `contract_state.rs`). A record with `marketplace_scope: "user"` survives load/save byte-exact.
- Test: `legacy_plugin_action_without_marketplace_scope_loads_as_legacy` (same file). A record without the field loads (no error) and reports legacy.
- Change: add `marketplace_scope: Option<String>` (or an enum with a `Legacy` default) to `PluginAction`, read it as optional in `plugin_actions`, write it only when present. Fix every `PluginAction { .. }` literal in `crates/vibe/src` and tests so the build is green.

Check: `cargo test -p vibe --test contract_state marketplace_scope && cargo test -p vibe --test adapter_plugin`
Commit: `feat(install): record marketplace scope`

## Task 2 — `--local` registers the marketplace at user scope (cloud-install/2)
Status: done. Depends on V1b.
Files: `crates/vibe/src/adapters/plugin.rs` (`desired`, `add_marketplace_args`, `plan_install`), `crates/vibe/tests/adapter_plugin.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T1, discriminating): `local_install_leaves_no_directory_marketplace_in_the_repo` in `cmd_install_local.rs`. After `--claude --local`, scan the whole repo tree for the data dir path and for `"source": "directory"`; assert none. The fake `claude` must mimic real behaviour: a `marketplace add --scope project` writes `extraKnownMarketplaces`, a `--scope user` add writes nothing in the repo. Run RED against today's code.
- Test: `claude_local_plans_user_marketplace_then_project_install` in `adapter_plugin.rs`. Calls are `marketplace add <dir> --scope user`, then `install vibe@vibe --scope project -y` run in the repo; the record carries `marketplace_scope = user`.
- Test: `a_second_scope_shares_the_marketplace_registration` (existing) and `claude_upgrade_with_two_scopes_keeps_the_shared_registration` (existing) still pass.
- Change: Claude's marketplace add always uses `--scope user`; install keeps its scope flag; `desired` records `marketplace_scope = user`. Keep `name_in_use` and `registered_elsewhere` behaviour.

Check: `cargo test -p vibe --test adapter_plugin && cargo test -p vibe --test cmd_install_local local_install_leaves_no_directory`
Commit: `fix(install): add marketplace at user scope`

## Task 3 — Migrate legacy project marketplaces; report unowned ones (cloud-install/3)
Status: done. Files: `crates/vibe/src/adapters/plugin.rs`, `crates/vibe/src/cmd/install.rs` (Note), `crates/vibe/tests/adapter_plugin.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T2): `legacy_project_marketplace_record_is_migrated` (`cmd_install_local.rs`). Seed a record with no `marketplace_scope` plus a repo `.claude/settings.json` with a `directory` marketplace; re-run `--local`. Calls in order: remove marketplace in the repo, add at user scope, install at project scope. Settings end with only `enabledPlugins`.
- Test: `legacy_record_counts_as_changed` (`adapter_plugin.rs`): missing or `project` scope plans the upgrade; `user` plans nothing.
- Test: `unowned_dead_marketplace_entry_is_untouched_with_a_note` (`cmd_install_local.rs`): the same settings with no record leave the file byte-identical (hash before/after) and print the Note "`.claude/settings.json` declares marketplace `vibe` at a dead path — remove `extraKnownMarketplaces.vibe` by hand".
- Change: compare `marketplace_scope` in the changed-action test; add the Note when the repo's settings declare `extraKnownMarketplaces.vibe` and no record owns it.

Check: `cargo test -p vibe --test adapter_plugin legacy && cargo test -p vibe --test cmd_install_local -- legacy_project unowned_dead`
Commit: `feat(install): migrate project marketplace records`

## Task 4 — `--cloud` flag and exclusive group (cloud-install/4)
Status: done. Depends on V3.
Files: `crates/vibe/src/main.rs` (`HostFlags`/`ScopeFlags`, install handler), `crates/vibe/tests/cli_surface.rs`, `crates/vibe/tests/cmd_install.rs`.

- Test (T3 table): `cloud_flag_combinations` in `cmd_install.rs`, row by row with exit codes: `--cloud` ok (implies claude); `--cloud --claude` ok; `--cloud --codex`, `--cloud --all` exit 2 "--cloud wires Claude Code only"; `--cloud --global`, `--cloud --local` exit 2; `--cloud --dry-run` exit 0 and writes nothing; `--cloud` without `claude` exit 1.
- Test: `install_help_lists_cloud` in `cli_surface.rs`.
- Change: add `--cloud` to `Install`, make it conflict with `--global`/`--local`, reject any other host flag or `--all`, map to `harnesses = [Claude]`, `explicit = true`. Plumb a `cloud: bool` to `InstallOpts` (consumed in Task 5).

Check: `cargo test -p vibe --test cmd_install cloud_flag && cargo test -p vibe --test cli_surface`
Commit: `feat(install): add --cloud flag`

## Task 5 — Cloud install writes at user scope only (cloud-install/5)
Status: done. Files: `crates/vibe/src/cmd/install.rs` (`run`, `plan`, `select`), `crates/vibe/tests/cmd_install.rs`.

- Test (T3): `cloud_install_writes_nothing_in_the_repo` — temp `git init` repo as cwd; after `--cloud`, `git status --porcelain` is empty and no `.vibe/` exists; calls are user-scope marketplace add and `install vibe@vibe --scope user`.
- Test: `cloud_install_second_run_plans_nothing` — `home.claude_calls()` empty on the second run; the plugin record is under key `claude` in the global state.
- Test: `cloud_dry_run_prints_the_plan_and_writes_nothing`.
- Change: with `cloud`, use `Scope::Global`, skip `plan_local`/repo init, and write nothing in the repo. `--cloud` takes no DIR; add a read-only `vibe_repos(cwd)` helper in `install.rs` that returns cwd and its immediate subdirectories whose `AGENTS.md` holds the whole-line `<!-- vibe:instructions:start -->` marker (used by Task 8).
- Test: `vibe_repo_scan_reads_cwd_and_immediate_subdirs_only` (unit test in `install.rs`): finds cwd and one-level children, ignores grandchildren, a marker inside prose, and a symlinked `AGENTS.md` target outside the tree; asserts the scan writes nothing.
- Note: the missing-`AGENTS.md`-block Note (D-3) lands here: `cloud_reports_a_missing_agents_block_as_a_note` — repo without the block prints the Note; repo with the block prints none.

Check: `cargo test -p vibe --test cmd_install cloud_`
Commit: `feat(install): cloud mode writes user scope`

## Task 6 — `--local` writes `instructionFiles` when needed (cloud-install/6)
Status: done. Depends on V1.
Files: `crates/vibe/src/localstate.rs` (`Kind::Setting`, `Record::setting`, parse/serialize), `crates/vibe/src/adapters/claude.rs`, `crates/vibe/src/cmd/install.rs` (`record_local`), `crates/vibe/tests/adapter_claude.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test: `setting_record_round_trips` (unit test in `localstate.rs`, next to `records_round_trip`) with `{file (repo-relative), pointer, value}`, pointer `/pluginConfigs/cc-plugin-agents-md@builtin/options/instructionFiles`; and `a_setting_record_without_its_fields_is_refused`.
- Test (T4 matrix): `instruction_files_condition_matrix` in `cmd_install_local.rs`, one case per row: no `CLAUDE.md` -> not written; `CLAUDE.md` symlink to `AGENTS.md` -> not written; whole-line `@AGENTS.md` / `@./AGENTS.md` import -> not written; plain `CLAUDE.md` -> written with a `setting` record; plain `CLAUDE.md` with a different existing value -> kept, Note, no record.
- Change: a `claude.rs` helper decides the condition (resolve `CLAUDE.md` and `AGENTS.md` with `fs::canonicalize`, match whole-line imports only), reads the current key directly from the repo `settings.json`, and plans a direct owned-key edit (the CLI writes user scope only); `Kind::Setting` is added.

Check: `cargo test -p vibe --lib localstate && cargo test -p vibe --test cmd_install_local instruction_files`
Commit: `feat(install): set instructionFiles for local`

## Task 7 — Local uninstall reverses the setting by direct key deletion (cloud-install/7)
Status: done. Depends on Task 6.
Files: `crates/vibe/src/adapters/claude.rs` (shared `reverse_setting(file, pointer, value)` helper, also used by Task 8), `crates/vibe/src/cmd/uninstall.rs` (record-kind filters at lines ~370, ~466, ~481, ~555), `crates/vibe/tests/cmd_uninstall.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T4, discriminating): `uninstall_removes_the_setting_only_when_the_value_is_unchanged` — install, uninstall: key gone, empty parents (`options`, plugin entry, `pluginConfigs`) pruned, every sibling key kept, and `.claude/settings.json` deleted only if vibe created it and it is now `{}`. Second case: edit the value after install; uninstall keeps it with a Note and drops the record. Swap in an unconditional delete locally and confirm the second case and the sibling-key case fail, then revert.
- Test: `setting_reversal_fails_on_symlink_unreadable_or_invalid_json` — a symlinked, unreadable (mode 000) and invalid-JSON `settings.json` each yield a failure (non-zero exit, message names the file), never a skip.
- Test: `uninstall_keeps_a_user_owned_settings_file` — a file that existed before install keeps its other keys.
- Change: handle `Kind::Setting` in the local uninstall plan with the helper above (re-read, refuse symlink/unreadable/invalid, delete only on value match, prune, keep foreign keys); add it to the kind filters so the "no records" path is not tripped.

Check: `cargo test -p vibe --test cmd_uninstall setting && cargo test -p vibe --test cmd_install_local uninstall_removes_the_setting`
Commit: `feat(uninstall): reverse owned instructionFiles`

## Task 8 — `--cloud` sets `instructionFiles` at user scope (cloud-install/8)
Status: done. Depends on V3 and Tasks 5, 7. Does not depend on V6.
Files: `crates/vibe/src/state.rs` (new `owned.settings` map), `crates/vibe/src/adapters/claude.rs`, `crates/vibe/src/cmd/install.rs`, `crates/vibe/tests/{contract_state,adapter_claude,cmd_install}.rs`, `crates/vibe/tests/common/mod.rs` (opt-in stdin log for `fake_claude`; default unchanged).

- Test: `owned_settings_round_trip_and_legacy_state_loads` (`contract_state.rs`): `owned.settings["claude:instructionFiles"] = {file (absolute), pointer, value}` round-trips; a state file without the map loads.
- Test: `cloud_runs_plugin_configure_with_the_value_on_stdin` (`cmd_install.rs`): argv is `plugin configure cc-plugin-agents-md@builtin --values-stdin`, stdin carries `instructionFiles = claude-md-and-agents-md`, and the record lands in `owned.settings`.
- Test: `cloud_sets_the_option_unless_every_scanned_repo_reaches_agents_md` — scan cases: zero repos (set), one plain-`CLAUDE.md` repo (set), one symlinked repo (skipped), one import repo (skipped), mixed (set).
- Test: `cloud_keeps_a_different_existing_value_and_notes_a_cli_refusal` — an existing different value is read directly from user `settings.json`, kept with a Note, no record; a failing `configure` is a Note, not a failure, and writes no record.
- Test: `cloud_second_run_does_not_reconfigure`.
- Change: state map; plan one `CliOp` for the configure call; record `owned.settings` only after success.

Check: `cargo test -p vibe --test contract_state owned_settings && cargo test -p vibe --test cmd_install cloud_`
Commit: `feat(install): cloud sets instructionFiles`

## Task 9 — Recordless local uninstall names every candidate (cloud-install/9)
Status: done. Files: `crates/vibe/src/cmd/uninstall.rs` (the "no records" branch near line 511), `crates/vibe/tests/cmd_install_local.rs` (extend `local_uninstall_with_empty_records_fails_loudly`), `crates/vibe/tests/cmd_uninstall.rs`.

- Test (T5): `recordless_uninstall_lists_candidates_and_changes_nothing` — a repo carrying an `AGENTS.md` block, `enabledPlugins["vibe@vibe"]`, the `instructionFiles` key and a dead `extraKnownMarketplaces.vibe`, with no records. Exit 1; the message names each candidate with its manual edit; sha256 of every file is identical before and after.
- Change: keep the refusal; add the candidate scan (read-only) and message. No removal by shape (D-5).

Check: `cargo test -p vibe --test cmd_install_local recordless_uninstall && cargo test -p vibe --test cmd_install_local local_uninstall_with_empty_records`
Commit: `feat(uninstall): name candidates without records`

## Task 10 — Doctor checks 1, 2, 4, 5 (cloud-install/10)
Status: done. Depends on Tasks 2, 5 and V2 outcome.
Files: `crates/vibe/src/cmd/doctor/checks.rs` (`bin_checks`, `scope_checks`, `declaration_checks`), `crates/vibe/src/cmd/doctor.rs` (env input), `crates/vibe/tests/cmd_doctor.rs`.

- Test (T6): `doctor_cloud_checks_ok_and_warn` — one fixture per finding and outcome, using `fixture`, `edit_state`, and `listing_scoped`, asserting these stable names:
  - `vibe-not-on-path` and `hook-binary-mismatch` (hooks.json path differs from PATH, or is missing) -> warn;
  - `claude-plugin-scope` (scope from `claude plugin list`) -> warn when cloud is suspected and the plugin is not user scope;
  - `repo-marketplace-dead` (dead `directory` marketplace in the repo's `.claude/settings.json`) -> warn with the manual fix; a case proves it is distinct from the existing `marketplace-dir-missing` (recorded directory) and `claude-stale-marketplace-declaration`;
  - `cloud-install-hint` fires only when `CLAUDE_CODE_REMOTE=true` is in the test env and `claude-plugin-scope` is not ok; the control case removes the variable from the env (not just empty).
- Change: add the findings under those names. `doctor` reads `CLAUDE_CODE_REMOTE` once at the CLI edge into the `Env` it already passes to checks; no check reads the process environment (test: `doctor_checks_do_not_read_the_process_env`, setting the variable in the process but not in `Env`, must not fire the hint).

Check: `cargo test -p vibe --test cmd_doctor doctor_cloud_checks`
Commit: `feat(doctor): add cloud install checks`

## Task 11 — Doctor check 3: do instructions reach Claude (cloud-install/11)
Status: done. Depends on V1, V2.
Files: `crates/vibe/src/cmd/doctor/checks.rs`, `crates/vibe/tests/cmd_doctor.rs`.

- Test (T6): `doctor_instruction_reach_classes` — findings `instructions-unreached`, `instructions-double-load`, `instruction-option-unknown`; fixtures for: no `CLAUDE.md` (ok); symlink (ok); `@AGENTS.md` import (ok); `instructionFiles` set in repo or user settings (ok); unreached (warn with the fix); import plus `instructionFiles` (warn, double load); unknown option or renamed built-in plugin (warn "option unknown", never ok).
- Change: classifier in a small function in `checks.rs`; read user settings under the pinned `HOME`/`CLAUDE_CONFIG_DIR` only.
- If V1 failed: the repo-scope rows print the user-scope `claude plugin configure` command instead.

Check: `cargo test -p vibe --test cmd_doctor doctor_instruction_reach`
Commit: `feat(doctor): check instruction reach`

## Task 12 — README "Claude Code on the web" recipe (cloud-install/12)
Status: done. Depends on V3, V4, V7.
Files: `README.md` (new subsection under § Install), new `crates/vibe/tests/readme_recipe.rs` (the design's scope table names no file for T7).

- Test (T7): `recipe_is_shellcheck_clean` — extract the fenced script under the heading; run `shellcheck` (skip loudly, never silently, when absent: lesson "Skipping is failing open").
- Test: `recipe_exits_zero_without_claude_and_without_network` — run with a PATH lacking `claude`, and with an unreachable `VIBE_RELEASE_BASE`; both exit 0 and print the soft-fail line. Use a clean env and a temp HOME.
- Test: `recipe_pins_the_workspace_version` — `VIBE_VERSION` equals the workspace version (recipe-drift guard from the design's Risks).
- Change: add the script verbatim from the design (adjust per V3/V4/V7 results; add a `cd` to the checkout parent only if V7 shows a different cwd) and the prose: committed `AGENTS.md` block from `vibe install --claude --local`; set the script in the environment settings, not a committed hook; the hosts to allow; the limits (no recordless uninstall; V2 outcome).

Check: `cargo test -p vibe --test readme_recipe`
Commit: `docs(readme): add cloud setup recipe`

## Task 13 — `flow/SKILL.md` orders (cloud-install/13)
Status: done. Files: `flow/SKILL.md` (lines 71 and 75 only), `crates/vibe/tests/payload.rs` (the embedded copy is pinned there), `tests/skills/cases/setup.sh`.

- Test (T8): `setup_orders_mention_the_cloud_recipe` — a new case in `tests/skills/cases/setup.sh` asserting each order stays one line, ends with the new clause, and names no tool. Also run the existing payload parity test.
- Change: append `· in a cloud session, report whether the setup script installs vibe` after `preflight plugins` in `setup.detect`; append `· cloud session: propose the README setup-script recipe to the user; commit no hooks or settings` after `never clobber (diff+ask)` in `setup.apply`. Check both lines against every existing byte/word budget before committing (lesson "Plan text must fit the tests that already constrain it"); trim wording rather than raise a budget.

Check: `bash tests/skills/run.sh && cargo test -p vibe --test payload && cargo run -q -p vibe -- flow render agents-md --check`
Commit: `docs(flow): add cloud setup orders`

## Task 15 — `vibe uninstall --claude` reverses a cloud install (cloud-install/15)
Status: done. Depends on Tasks 5, 7, 8.
Files: `crates/vibe/src/cmd/uninstall.rs`, `crates/vibe/src/main.rs` (no `--cloud` on `uninstall`), `crates/vibe/tests/cmd_uninstall.rs`, `crates/vibe/tests/cli_surface.rs`.

- Test (T4): `uninstall_claude_reverses_a_cloud_install_in_order` — after `--cloud`, `vibe uninstall --claude` runs, in order: `uninstall vibe@vibe -s user`; marketplace removal once its last recorded user is gone; `owned.settings` reversal (key gone, sibling keys kept); the `~/.claude/CLAUDE.md` store block removal. `~/.config/vibe` is kept. Assert call order from `home.claude_calls()`.
- Test: `uninstall_cloud_is_an_unknown_argument` (`cli_surface.rs`): exit 2.
- Test: `uninstall_keeps_the_marketplace_while_a_global_record_uses_it` — a `--global` record sharing the registration keeps it.
- Change: wire `owned.settings` reversal into the global uninstall plan using Task 7's helper, after the marketplace step and before the store block; drop the record on success or on an edited value (Note).

Check: `cargo test -p vibe --test cmd_uninstall cloud && cargo test -p vibe --test cli_surface uninstall_cloud`
Commit: `feat(uninstall): reverse cloud install via claude`

## Task 16 — README release-status wording (cloud-install/16)
Status: done. Files: `README.md` (lines ~43, ~48 and ~63–72 of § Install), `crates/vibe/tests/readme_recipe.rs`.

- Test: `readme_does_not_claim_no_release` — the README holds none of "No release has been published", "returns 404", "has nothing to download" or "starts working the day", and its Install section shows the two-line bootstrapper install before `--from-source`. Run RED first.
- Change: v0.4.0 is published (SHA256SUMS plus 4 tarballs): the two-line install is the primary path, `--from-source` the fallback; drop the "first release is v0.4.0" sentence. Do not touch `install.sh`.

Check: `cargo test -p vibe --test readme_recipe readme_does_not_claim`
Commit: `docs(readme): fix release status wording`

## Task 14 — Full verification, first pass (cloud-install/14)
Status: done (covers Tasks 0–16). The closing verification for the multi-repo delta is Task 25.

- `cargo build -q -p vibe-spec`
- `cargo test --workspace`
- `bash tests/run.sh`
- `./target/debug/vibe-spec validate --strict` (0 errors)
- `shellcheck` on every touched shell file; `git status` shows no change under `oracles/`.
- Re-run Task 0 V1, V3 and the recipe once end to end in a cloud session with the finished binary; record the result.

Check: `cargo test --workspace && bash tests/run.sh && ./target/debug/vibe-spec validate --strict`
Commit: none (verification only); open compound for `docs/spec/areas/installer*.md`, the release checklist (bump the README pin) and the lessons.

## Task 26 — Rename `--cloud` to `--claude-cloud` (D-8) (cloud-install/26)

Executed first among the delta tasks. Files: `crates/vibe/src/main.rs` (flag, hidden `--cloud` arg, help), `crates/vibe/src/cmd/install.rs` (Note, conflict message), `crates/vibe/src/cmd/doctor/checks.rs` (`cloud-install-hint` text), `README.md`, `flow/SKILL.md` (lines 71, 75), `tests/skills/cases/setup.sh`, `crates/vibe/tests/{cmd_install,cmd_uninstall,cmd_doctor,cli_surface,readme_recipe}.rs`; `git grep -n -- '--cloud'` must list only the hidden-arg code and its test afterwards (`flow/evidence/` is gitignored, untouched).
- Tests first (RED against the old name): `old_cloud_flag_exits_2_with_the_rename_hint` (`cmd_install.rs`: `vibe install --cloud` exits 2, stderr holds "--cloud was renamed to --claude-cloud; only Claude Code on the web is supported", nothing written); `claude_cloud_prints_the_one_client_note` (every successful run, including `--dry-run`, prints "claude-cloud: wired Claude Code only; other cloud clients are not supported yet"); `claude_cloud_host_conflict_names_the_limit` (exit 2, "--claude-cloud wires Claude Code on the web only; other cloud clients are not supported yet"); `install_help_says_claude_code_on_the_web_only` (`cli_surface.rs`; the hidden arg is absent from help).
- Rename in existing tests: every spelling in `cmd_install.rs` (`cloud_flag_combinations`, `cloud_*`, `parent_block_*`), `cmd_uninstall.rs`, `cmd_doctor.rs` (hint text "in a Claude Code on the web session use `vibe install --claude-cloud` …"), `cli_surface.rs` (`install_help_lists_cloud`, `uninstall_cloud_is_an_unknown_argument`), `readme_recipe.rs` (the recipe's `--help` probe and the `fake_installer` help text must list `--claude-cloud`; `recipe_skips_a_vibe_that_predates_cloud` keeps its meaning).
- Orders and README: `flow/SKILL.md` clauses name "Claude Code on the web"; `setup.detect` adds "other cloud clients are unsupported". Update the `assert_contains`/`assert_eq` cases in `tests/skills/cases/setup.sh` and any payload or dispatch golden that embeds the two lines (`git grep -n 'preflight plugins'` is the sweep; the embedded copy follows through `build.rs`). Each order stays one line and within the byte budget the case asserts (400 bytes): trim wording, never raise it. README: recipe, prose and help text say "Claude Code on the web only; other cloud agents (e.g. Codex cloud, Factory/Droid cloud) are not supported yet".
- Change: clap `--claude-cloud` (same exclusive group, implies `--claude`); a hidden `--cloud` arg whose only effect is the exit-2 hint; the Note on every run; the conflict message; doctor and README text. No alias.

Check: `cargo test -p vibe --test cmd_install -- cloud && cargo test -p vibe --test cli_surface -- cloud && cargo test -p vibe --test cmd_doctor -- cloud && cargo test -p vibe --test readme_recipe && bash tests/skills/run.sh`
Commit: `feat(install): rename --cloud to --claude-cloud`

## Task 17 — README recipe git fallback (cloud-install/17)

Depends on V4 (failed), V14.
Files: `README.md` (recipe + prose), `crates/vibe/tests/readme_recipe.rs` (reuse `recipe()`, `run_recipe_with`, `tool()`, `fake_installer`).

- Test (T11): `recipe_falls_back_to_a_git_build_when_the_release_fails` — failing `curl` stub, fake `cargo` on PATH; asserts the logged call is `install --locked --git https://github.com/LennardZuendorf/vibe --tag v<ver> --root $HOME/.local vibe` and exit 0. RED against the current recipe.
- Tests: `recipe_without_cargo_exits_zero_with_a_note` (failing `curl`, no `cargo`: exit 0, note "session continues without vibe"); `recipe_skips_the_git_build_when_the_release_works` (`cargo` never runs); `readme_lists_the_github_hosts` (`github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`, `raw.githubusercontent.com`, and the package registries for the git build). Existing `recipe_*` tests stay green.
- Change: replace the download step with `from_release` and `from_git` soft functions as in the design; the claude/`--claude-cloud` block after it is unchanged; keep `exit 0`; add the host list and the pre-build-image note (V14).

Check: `cargo test -p vibe --test readme_recipe -- recipe_ readme_`
Commit: `feat(readme): add git fallback to cloud recipe`

## Task 18 — `owned.blocks` global state map (cloud-install/18)

Files: `crates/vibe/src/state.rs`, `crates/vibe/tests/contract_state.rs`.

- Test: `owned_blocks_round_trip_and_legacy_state_loads` — `owned.blocks["claude:checkout-parent"] = {file (absolute), hash, created}` round-trips; a state without the map loads; a record missing a field is refused.
- Change: add the map beside `owned.settings`, optional on read, written only when non-empty.

Check: `cargo test -p vibe --test contract_state -- owned_blocks`
Commit: `feat(install): record owned blocks in state`

## Task 19 — `--claude-cloud` writes the checkout-parent block (cloud-install/19)

Depends on Tasks 5, 18; V9, V10 for sign-off.
Files: `crates/vibe/src/cmd/install.rs` (use `vibe_repos`), `crates/vibe/src/adapters/claude.rs` (block plan via `plan::block_item`, `guard_target`), `crates/vibe/tests/cmd_install.rs`, `crates/vibe/tests/adapter_claude.rs`.

- Test (T9): `cloud_writes_the_parent_block_for_two_vibe_repos` — cwd is a non-repo parent with vibe repos `b`, `a` (marker lines present): `CLAUDE.md` gets the block `@a/AGENTS.md` then `@b/AGENTS.md` (sorted bytewise), an `owned.blocks` record, and `git status --porcelain` is empty in every child. RED first.
- Tests: `parent_block_scan_matrix` (zero or one repo, cwd inside a repo, or an ancestor with `.git`/`.vibe`: nothing written); `parent_block_skips_names_outside_the_import_charset_with_a_note` (repo dir `my repo`); `parent_block_rerun_is_a_noop_and_a_failed_condition_removes_it`; `parent_block_keeps_text_outside_the_markers_and_refuses_a_symlink` (hashes outside the markers; symlinked or non-UTF-8 `CLAUDE.md` refused).
- Change: after the scan, plan the block when two or more vibe repos sit in subdirectories (D-6), record `{file, hash, created}`; `--dry-run` prints the plan only.

Check: `cargo test -p vibe --test cmd_install -- parent_block cloud_writes_the_parent`
Commit: `feat(install): write checkout-parent block`

## Task 20 — `uninstall --claude` removes the parent block (cloud-install/20)

Depends on Tasks 15, 19.
Files: `crates/vibe/src/cmd/uninstall.rs`, `crates/vibe/src/adapters/claude.rs` (reuse `drop_empty_created` from `adapters/shared.rs`), `crates/vibe/tests/cmd_uninstall.rs`.

- Test (T9): `uninstall_claude_removes_the_recorded_parent_block` — text outside the markers byte-identical; file deleted only when vibe created it and it is now empty.
- Tests: `uninstall_without_a_record_touches_no_parent_block` (D-5, hashes unchanged); `uninstall_order_keeps_block_removal_after_settings_reversal` (extends `uninstall_claude_reverses_a_cloud_install_in_order`: plugin, marketplace, `owned.settings`, `owned.blocks`, store block).
- Change: reverse `owned.blocks` in the global uninstall plan; drop the record on success or when the file is gone; a refused reversal (symlink, unreadable) stops the run as Task 7 does.

Check: `cargo test -p vibe --test cmd_uninstall -- parent_block`
Commit: `feat(uninstall): remove checkout-parent block`

## Task 21 — Doctor check 3 at a checkout parent (cloud-install/21)

Depends on Task 19.
Files: `crates/vibe/src/cmd/doctor/checks.rs` (instruction-reach classifier), `crates/vibe/tests/cmd_doctor.rs`.

- Test (T6): `doctor_instruction_reach_via_checkout_parent_block` — a repo under a parent whose `CLAUDE.md` holds the vibe block importing `@<repo>/AGENTS.md`: ok, no `instructions-unreached`. A block that omits this repo: `instructions-unreached` warn with the fix.
- Test: `doctor_flags_double_load_under_a_parent_block_with_instruction_files` (`instructions-double-load`); existing `doctor_instruction_reach_classes` stays green.
- Change: add the parent-block class (read-only, one level up only) to the classifier.

Check: `cargo test -p vibe --test cmd_doctor -- doctor_instruction_reach doctor_flags_double_load`
Commit: `feat(doctor): see the checkout-parent block`

## Task 22 — Hook roots at a checkout parent: tool hooks (cloud-install/22)

Depends on V11 for sign-off. `vibe-flow`, `oracles/`, `.claude/hooks/*` and `flow/scripts` are not edited.
Files: `crates/vibe/src/hookengine/mod.rs`, `crates/vibe/src/hookengine/event.rs` (target helper if needed), `crates/vibe/tests/hookengine.rs` (reuse `fixture`, `json`; seed repos with `common::git::init_repo`, cursors as `cmd_local_flow.rs` does).

- Test (T10): `child_repos_are_immediate_non_symlink_git_or_vibe_dirs_sorted_and_capped` — unit-level: symlinks, grandchildren and plain dirs excluded; bytewise order; 17 repos give 16 plus one stderr line.
- Test (T10, discriminating): `pre_tool_edit_at_a_checkout_parent_uses_the_target_repo` — parent holds `a` (`feature.impl`) and idle `b`; with `CLAUDE_PROJECT_DIR` set to the parent and again removed, an Edit of `b/docs/spec/lessons.md` is blocked by policy. RED today (no rule matches).
- Tests: `patch_tool_checks_each_file_in_its_own_repo`; `target_outside_every_child_keeps_the_root`; `path_less_tool_event_at_a_parent_stays_silent`; `spec_owner_gets_cwd_and_project_dir_of_the_target_child` (`Runtime.env`).
- Change: when the resolved root `R` has neither `.git` nor `.vibe`, pick the child repo that holds the absolute target and call the existing entry points with `FlowPaths::resolve(Some(child), …)`; the spec owner gets `cwd = child` and `CLAUDE_PROJECT_DIR = child`. In every other case nothing changes (control: cwd inside `a` is byte-identical to today).

Check: `cargo test -p vibe --test hookengine -- child_repos pre_tool_edit_at patch_tool target_outside path_less spec_owner`
Commit: `feat(hooks): resolve tool hooks per child repo`

## Task 23 — Hook fan-out at a checkout parent (cloud-install/23)

Depends on Task 22.
Files: `crates/vibe/src/hookengine/mod.rs`, `crates/vibe/src/hookengine/render.rs`, `crates/vibe/tests/hookengine.rs`.

- Test (T10, discriminating): `prompt_at_a_checkout_parent_yields_only_the_active_section` — parent with `a` at `feature.impl` and idle `b`: output is exactly `[a]` plus a newline and the orders text, byte-identical across two runs, with `CLAUDE_PROJECT_DIR` set and removed. RED today (silent).
- Tests: `all_idle_children_stay_silent`; `corrupt_cursor_reads_idle`; `sections_join_with_a_blank_line_in_name_order` (`b`, `a` active: `[a]` first); `session_start_fans_out_per_active_child`; `stop_block_from_a_child_carries_its_name_prefix_and_first_block_wins` (`[a] `, `stop_active` unchanged).
- Tests (cache stability): `output_has_no_roster_counts_or_times` (adding an idle child leaves the bytes unchanged); `inside_a_repo_output_is_unchanged` (cwd in `a` is byte-identical to the output without a parent).
- Change: at a checkout parent, run today's prompt, session-start and stop owners once per child whose state from `vibe_flow::orders::current_state_and_feature` is not `idle` (at most 16), render sections in `render.rs`.
- Frozen twins: `git diff --stat -- oracles .claude/hooks flow/scripts` stays empty; pin any parity divergence with a reason.

Check: `cargo test -p vibe --test hookengine -- prompt_at_a_checkout all_idle corrupt_cursor sections_join session_start_fans stop_block_from output_has_no inside_a_repo`
Commit: `feat(hooks): fan out per active child repo`

## Task 24 — Parent block does not break child renders (cloud-install/24)

Files: `crates/vibe/tests/cmd_flow.rs` (test only; no source change expected).

- Test (T12): `render_agents_md_check_passes_in_a_child_under_a_parent_block` — a parent `CLAUDE.md` with the vibe block, `vibe flow render agents-md --check` run inside child `a` exits 0. If it fails, stop and route back to design (R8 Markers).

Check: `cargo test -p vibe --test cmd_flow -- render_agents_md_check_passes_in_a_child`
Commit: `test(flow): pin render under a parent block`

## Task 25 — Full verification, multi-repo delta (cloud-install/25)

- `cargo build -q -p vibe-spec`
- `cargo test --workspace`
- `bash tests/run.sh` (parity corpus must show no new divergence)
- `./target/debug/vibe-spec validate --strict` (0 errors)
- `git diff --stat origin/main -- oracles .claude/hooks flow/scripts` shows no change; `shellcheck` on the README recipe via `cargo test -p vibe --test readme_recipe`.
- Run V9–V15 in the next cloud test (multi-repo and single-repo sessions) and record the results in Task 0.

Check: `cargo test --workspace && bash tests/run.sh && ./target/debug/vibe-spec validate --strict`
Commit: none (verification only); compound updates `docs/spec/areas/installer*.md`, the release checklist and the lessons.

## Task 27 — Claude global block inlines the store (cloud-install/27)

Spec: D-9, R10, T13, V16. Files: `crates/vibe/src/adapters/claude.rs` (`fn instructions`, ~line 28: drop the `store_agents()` path and the `@{agents}\n` body), `crates/vibe/tests/adapter_claude.rs` (`claude_block_is_single_import_line`, line ~85, pins the `@` line and the 3-line shape), `crates/vibe/tests/cmd_doctor.rs` (`store-not-projected` case). No golden fixture pins the import (`grep -rn 'config/vibe/AGENTS.md' crates/vibe/tests contracts tests` shows only store fixtures and this test); re-run that sweep before the commit.

- Steps, TDD:
  1. Rename `claude_block_is_single_import_line` to `claude_block_inlines_the_store` and rewrite it: the `vibe:store` block body equals the store text verbatim, no line starts with `@`, `claude:instructions` is in `state.targets`, and a second projection plans nothing. Run RED against today's code.
  2. New test `claude_install_replaces_an_old_import_block` (same file): seed `~/.claude/CLAUDE.md` with text outside the markers plus the old `@<store>/AGENTS.md` block, project again. Expect one `vibe:store` block, no `@` import left, the outside text byte-identical.
  3. New test `doctor_reports_no_store_not_projected_after_the_inline_swap` (`cmd_doctor.rs`, reuse `fixture` and `edit_state`): after the swap there is no `store-not-projected` finding.
  4. Change: in `fn instructions`, pass `ctx.store.instructions` to `block_item` as codex does, and remove the `agents` path computation. Keep the `None` early return.
  5. Run the three tests GREEN; run the existing `claude_no_block_without_instructions_and_existing_block_kept`.
- Manual: V16 in the next cloud test (canary appended to the store before session start).

Check: `cargo test -p vibe --test adapter_claude -- claude_block claude_install_replaces && cargo test -p vibe --test cmd_doctor -- store_not_projected`
Commit: `feat(claude): inline store in global block`

## Task 28 — Re-verification, D-9 delta (cloud-install/28)

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p vibe --no-fail-fast`
- `cargo build -q -p vibe-spec && ./target/debug/vibe-spec validate --strict` (0 errors)
- `git diff --stat origin/main -- oracles .claude/hooks flow/scripts` shows no change.

Check: `cargo test -p vibe --no-fail-fast && ./target/debug/vibe-spec validate --strict`
Commit: none (verification only); compound records the empty-store and `local-instructions` limits in `docs/spec/areas/installer*.md`.
