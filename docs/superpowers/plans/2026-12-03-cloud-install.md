# Cloud install — implementation plan

**Spec:** [`../specs/2026-12-03-cloud-install-design.md`](../specs/2026-12-03-cloud-install-design.md)

**Feature:** cloud-install · **Units:** `cloud-install/0` … `cloud-install/16` (IDs never renumbered; cite them in commits and tests).

**Execution order:** 0–13, then 15, 16, then 14 (full verification) last. IDs 15 and 16 were appended after the design revision.

## Ground rules

- TDD: each task lands its failing test first, then the change. Run the test RED against the old code before the change, and say so in the commit body.
- Every host test follows the lessons "Host install tests need an environment allowlist", "Pin every ambient input an install or hook test reads" and "A fake host CLI on PATH changes auto-detection". Use `Home` plus `common::fake_claude` (argv log at `claude-argv.log`, read through `home.claude_calls()`), a temp `git init` repo, and an explicit host flag. No live `claude` outside Task 0.
- `oracles/` is frozen: no task touches it. `flow/SKILL.md` orders stay one line each.
- Existing harnesses to reuse: `crates/vibe/tests/{cmd_install,cmd_install_local,adapter_plugin,adapter_claude,cmd_uninstall,cmd_doctor,cli_surface,contract_state,payload}.rs`, `crates/vibe/tests/cmd_support/mod.rs` (`ready_home`, `synced_home`), `crates/vibe/tests/common/` (`Home`, `fake_claude`, `copy_exec`).
- Test names below are new unless noted. A task that cannot place a test in an existing file says so.
- Check the spec before the last commit of each task with `./target/debug/vibe-spec validate --strict` only when a spec file changed (none do before compound).

## Task 0 — Pre-impl cloud verifications (cloud-install/0)

Manual. Run in a fresh Claude Code on the web session on a throwaway repo with the design's setup script (README recipe draft) and a `vibe` 0.4.0 build. Record the result of each check in the PR description. Tasks that depend on a check say so; a failed check routes the named fallback below back through `feature.design` before that task starts.

- [ ] **V1** Put `pluginConfigs["cc-plugin-agents-md@builtin"].options.instructionFiles = "claude-md-and-agents-md"` only in the repo's `.claude/settings.json`, with a repo `CLAUDE.md` and `AGENTS.md`. Ask Claude what instruction files it loaded. Fail: Task 6 and 7's repo-scope parts are dropped (no `--local` write, no `LocalState` `setting` kind; doctor prints the user-scope command). `owned.settings` (Task 8) and `--cloud` are unchanged.
- [ ] **V1b** Repo has only `enabledPlugins["vibe@vibe"]` on a machine with no `vibe` marketplace. Fail (per-turn error): Task 2 installs the plugin at user scope instead of `-s project`.
- [ ] **V2** `CLAUDE_CODE_SYNC_PLUGINS=1` keeps a setup-script-installed plugin. Fail: README says cloud gets instructions only (Task 12); doctor reports it (Task 10); no code change in Tasks 1-9.
- [ ] **V3** `claude` is on PATH, or under `/opt/*/bin`, while the setup script runs. Fail: stop; route back to design (a hidden settings-JSON fallback needs its own design). Tasks 4, 5, 8, 12 are blocked.
- [ ] **V4** `raw.githubusercontent.com`, `github.com` and the release-asset redirect host are reachable on default and limited networks. Fail: Task 12 lists the hosts to allow and documents `VIBE_RELEASE_BASE` and `--from-source`.
- [ ] **V5** `CLAUDE_CODE_REMOTE=true` is set in-session (confirmed; re-confirm). No fallback.
- [ ] **V6** With `CLAUDE.md` a symlink to `AGENTS.md`, `claude-md-and-agents-md` does not double-load. Fail: no code change and no `DIR`; Task 8's scan already skips the option when every vibe repo is symlinked or imports `AGENTS.md`; a mixed container accepts the double load and doctor reports `instructions-double-load` (Task 11).
- [ ] **V7** The setup script's cwd is the directory holding the checkouts. Fail: Task 12 adds a `cd` to the checkout parent in the recipe; Task 8's scan behaviour is unchanged (finds no repo, sets the option).
- [ ] **V8** A stored `""` behaves like an unset option at runtime (E12). No fallback and no code change: vibe never writes `""`; this only confirms the CLI reversal really was unsafe.

Check: all boxes ticked or a fallback chosen and written down.

## Task 1 — `PluginAction.marketplace_scope` in state (cloud-install/1)

Files: `crates/vibe/src/state.rs`, `crates/vibe/tests/contract_state.rs`.

- Test: `plugin_action_marketplace_scope_round_trips` (new, `contract_state.rs`). A record with `marketplace_scope: "user"` survives load/save byte-exact.
- Test: `legacy_plugin_action_without_marketplace_scope_loads_as_legacy` (same file). A record without the field loads (no error) and reports legacy.
- Change: add `marketplace_scope: Option<String>` (or an enum with a `Legacy` default) to `PluginAction`, read it as optional in `plugin_actions`, write it only when present. Fix every `PluginAction { .. }` literal in `crates/vibe/src` and tests so the build is green.

Check: `cargo test -p vibe --test contract_state marketplace_scope && cargo test -p vibe --test adapter_plugin`
Commit: `feat(install): record marketplace scope`

## Task 2 — `--local` registers the marketplace at user scope (cloud-install/2)

Depends on V1b.
Files: `crates/vibe/src/adapters/plugin.rs` (`desired`, `add_marketplace_args`, `plan_install`), `crates/vibe/tests/adapter_plugin.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T1, discriminating): `local_install_leaves_no_directory_marketplace_in_the_repo` in `cmd_install_local.rs`. After `--claude --local`, scan the whole repo tree for the data dir path and for `"source": "directory"`; assert none. The fake `claude` must mimic real behaviour: a `marketplace add --scope project` writes `extraKnownMarketplaces`, a `--scope user` add writes nothing in the repo. Run RED against today's code.
- Test: `claude_local_plans_user_marketplace_then_project_install` in `adapter_plugin.rs`. Calls are `marketplace add <dir> --scope user`, then `install vibe@vibe --scope project -y` run in the repo; the record carries `marketplace_scope = user`.
- Test: `a_second_scope_shares_the_marketplace_registration` (existing) and `claude_upgrade_with_two_scopes_keeps_the_shared_registration` (existing) still pass.
- Change: Claude's marketplace add always uses `--scope user`; install keeps its scope flag; `desired` records `marketplace_scope = user`. Keep `name_in_use` and `registered_elsewhere` behaviour.

Check: `cargo test -p vibe --test adapter_plugin && cargo test -p vibe --test cmd_install_local local_install_leaves_no_directory`
Commit: `fix(install): add marketplace at user scope`

## Task 3 — Migrate legacy project marketplaces; report unowned ones (cloud-install/3)

Files: `crates/vibe/src/adapters/plugin.rs`, `crates/vibe/src/cmd/install.rs` (Note), `crates/vibe/tests/adapter_plugin.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T2): `legacy_project_marketplace_record_is_migrated` (`cmd_install_local.rs`). Seed a record with no `marketplace_scope` plus a repo `.claude/settings.json` with a `directory` marketplace; re-run `--local`. Calls in order: remove marketplace in the repo, add at user scope, install at project scope. Settings end with only `enabledPlugins`.
- Test: `legacy_record_counts_as_changed` (`adapter_plugin.rs`): missing or `project` scope plans the upgrade; `user` plans nothing.
- Test: `unowned_dead_marketplace_entry_is_untouched_with_a_note` (`cmd_install_local.rs`): the same settings with no record leave the file byte-identical (hash before/after) and print the Note "`.claude/settings.json` declares marketplace `vibe` at a dead path — remove `extraKnownMarketplaces.vibe` by hand".
- Change: compare `marketplace_scope` in the changed-action test; add the Note when the repo's settings declare `extraKnownMarketplaces.vibe` and no record owns it.

Check: `cargo test -p vibe --test adapter_plugin legacy && cargo test -p vibe --test cmd_install_local legacy_project unowned_dead`
Commit: `feat(install): migrate project marketplace records`

## Task 4 — `--cloud` flag and exclusive group (cloud-install/4)

Depends on V3.
Files: `crates/vibe/src/main.rs` (`HostFlags`/`ScopeFlags`, install handler), `crates/vibe/tests/cli_surface.rs`, `crates/vibe/tests/cmd_install.rs`.

- Test (T3 table): `cloud_flag_combinations` in `cmd_install.rs`, row by row with exit codes: `--cloud` ok (implies claude); `--cloud --claude` ok; `--cloud --codex`, `--cloud --all` exit 2 "--cloud wires Claude Code only"; `--cloud --global`, `--cloud --local` exit 2; `--cloud --dry-run` exit 0 and writes nothing; `--cloud` without `claude` exit 1.
- Test: `install_help_lists_cloud` in `cli_surface.rs`.
- Change: add `--cloud` to `Install`, make it conflict with `--global`/`--local`, reject any other host flag or `--all`, map to `harnesses = [Claude]`, `explicit = true`. Plumb a `cloud: bool` to `InstallOpts` (consumed in Task 5).

Check: `cargo test -p vibe --test cmd_install cloud_flag && cargo test -p vibe --test cli_surface`
Commit: `feat(install): add --cloud flag`

## Task 5 — Cloud install writes at user scope only (cloud-install/5)

Files: `crates/vibe/src/cmd/install.rs` (`run`, `plan`, `select`), `crates/vibe/tests/cmd_install.rs`.

- Test (T3): `cloud_install_writes_nothing_in_the_repo` — temp `git init` repo as cwd; after `--cloud`, `git status --porcelain` is empty and no `.vibe/` exists; calls are user-scope marketplace add and `install vibe@vibe --scope user`.
- Test: `cloud_install_second_run_plans_nothing` — `home.claude_calls()` empty on the second run; the plugin record is under key `claude` in the global state.
- Test: `cloud_dry_run_prints_the_plan_and_writes_nothing`.
- Change: with `cloud`, use `Scope::Global`, skip `plan_local`/repo init, and write nothing in the repo. `--cloud` takes no DIR; add a read-only `vibe_repos(cwd)` helper in `install.rs` that returns cwd and its immediate subdirectories whose `AGENTS.md` holds the whole-line `<!-- vibe:instructions:start -->` marker (used by Task 8).
- Test: `vibe_repo_scan_reads_cwd_and_immediate_subdirs_only` (unit test in `install.rs`): finds cwd and one-level children, ignores grandchildren, a marker inside prose, and a symlinked `AGENTS.md` target outside the tree; asserts the scan writes nothing.
- Note: the missing-`AGENTS.md`-block Note (D-3) lands here: `cloud_reports_a_missing_agents_block_as_a_note` — repo without the block prints the Note; repo with the block prints none.

Check: `cargo test -p vibe --test cmd_install cloud_`
Commit: `feat(install): cloud mode writes user scope`

## Task 6 — `--local` writes `instructionFiles` when needed (cloud-install/6)

Depends on V1.
Files: `crates/vibe/src/localstate.rs` (`Kind::Setting`, `Record::setting`, parse/serialize), `crates/vibe/src/adapters/claude.rs`, `crates/vibe/src/cmd/install.rs` (`record_local`), `crates/vibe/tests/adapter_claude.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test: `setting_record_round_trips` (unit test in `localstate.rs`, next to `records_round_trip`) with `{file (repo-relative), pointer, value}`, pointer `/pluginConfigs/cc-plugin-agents-md@builtin/options/instructionFiles`; and `a_setting_record_without_its_fields_is_refused`.
- Test (T4 matrix): `instruction_files_condition_matrix` in `cmd_install_local.rs`, one case per row: no `CLAUDE.md` -> not written; `CLAUDE.md` symlink to `AGENTS.md` -> not written; whole-line `@AGENTS.md` / `@./AGENTS.md` import -> not written; plain `CLAUDE.md` -> written with a `setting` record; plain `CLAUDE.md` with a different existing value -> kept, Note, no record.
- Change: a `claude.rs` helper decides the condition (resolve `CLAUDE.md` and `AGENTS.md` with `fs::canonicalize`, match whole-line imports only), reads the current key directly from the repo `settings.json`, and plans a direct owned-key edit (the CLI writes user scope only); `Kind::Setting` is added.

Check: `cargo test -p vibe --lib localstate && cargo test -p vibe --test cmd_install_local instruction_files`
Commit: `feat(install): set instructionFiles for local`

## Task 7 — Local uninstall reverses the setting by direct key deletion (cloud-install/7)

Depends on Task 6.
Files: `crates/vibe/src/adapters/claude.rs` (shared `reverse_setting(file, pointer, value)` helper, also used by Task 8), `crates/vibe/src/cmd/uninstall.rs` (record-kind filters at lines ~370, ~466, ~481, ~555), `crates/vibe/tests/cmd_uninstall.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T4, discriminating): `uninstall_removes_the_setting_only_when_the_value_is_unchanged` — install, uninstall: key gone, empty parents (`options`, plugin entry, `pluginConfigs`) pruned, every sibling key kept, and `.claude/settings.json` deleted only if vibe created it and it is now `{}`. Second case: edit the value after install; uninstall keeps it with a Note and drops the record. Swap in an unconditional delete locally and confirm the second case and the sibling-key case fail, then revert.
- Test: `setting_reversal_fails_on_symlink_unreadable_or_invalid_json` — a symlinked, unreadable (mode 000) and invalid-JSON `settings.json` each yield a failure (non-zero exit, message names the file), never a skip.
- Test: `uninstall_keeps_a_user_owned_settings_file` — a file that existed before install keeps its other keys.
- Change: handle `Kind::Setting` in the local uninstall plan with the helper above (re-read, refuse symlink/unreadable/invalid, delete only on value match, prune, keep foreign keys); add it to the kind filters so the "no records" path is not tripped.

Check: `cargo test -p vibe --test cmd_uninstall setting && cargo test -p vibe --test cmd_install_local uninstall_removes_the_setting`
Commit: `feat(uninstall): reverse owned instructionFiles`

## Task 8 — `--cloud` sets `instructionFiles` at user scope (cloud-install/8)

Depends on V3 and Tasks 5, 7. Does not depend on V6.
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

Files: `crates/vibe/src/cmd/uninstall.rs` (the "no records" branch near line 511), `crates/vibe/tests/cmd_install_local.rs` (extend `local_uninstall_with_empty_records_fails_loudly`), `crates/vibe/tests/cmd_uninstall.rs`.

- Test (T5): `recordless_uninstall_lists_candidates_and_changes_nothing` — a repo carrying an `AGENTS.md` block, `enabledPlugins["vibe@vibe"]`, the `instructionFiles` key and a dead `extraKnownMarketplaces.vibe`, with no records. Exit 1; the message names each candidate with its manual edit; sha256 of every file is identical before and after.
- Change: keep the refusal; add the candidate scan (read-only) and message. No removal by shape (D-5).

Check: `cargo test -p vibe --test cmd_install_local recordless_uninstall && cargo test -p vibe --test cmd_install_local local_uninstall_with_empty_records`
Commit: `feat(uninstall): name candidates without records`

## Task 10 — Doctor checks 1, 2, 4, 5 (cloud-install/10)

Depends on Tasks 2, 5 and V2 outcome.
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

Depends on V1, V2.
Files: `crates/vibe/src/cmd/doctor/checks.rs`, `crates/vibe/tests/cmd_doctor.rs`.

- Test (T6): `doctor_instruction_reach_classes` — findings `instructions-unreached`, `instructions-double-load`, `instruction-option-unknown`; fixtures for: no `CLAUDE.md` (ok); symlink (ok); `@AGENTS.md` import (ok); `instructionFiles` set in repo or user settings (ok); unreached (warn with the fix); import plus `instructionFiles` (warn, double load); unknown option or renamed built-in plugin (warn "option unknown", never ok).
- Change: classifier in a small function in `checks.rs`; read user settings under the pinned `HOME`/`CLAUDE_CONFIG_DIR` only.
- If V1 failed: the repo-scope rows print the user-scope `claude plugin configure` command instead.

Check: `cargo test -p vibe --test cmd_doctor doctor_instruction_reach`
Commit: `feat(doctor): check instruction reach`

## Task 12 — README "Claude Code on the web" recipe (cloud-install/12)

Depends on V3, V4, V7.
Files: `README.md` (new subsection under § Install), new `crates/vibe/tests/readme_recipe.rs` (the design's scope table names no file for T7).

- Test (T7): `recipe_is_shellcheck_clean` — extract the fenced script under the heading; run `shellcheck` (skip loudly, never silently, when absent: lesson "Skipping is failing open").
- Test: `recipe_exits_zero_without_claude_and_without_network` — run with a PATH lacking `claude`, and with an unreachable `VIBE_RELEASE_BASE`; both exit 0 and print the soft-fail line. Use a clean env and a temp HOME.
- Test: `recipe_pins_the_workspace_version` — `VIBE_VERSION` equals the workspace version (recipe-drift guard from the design's Risks).
- Change: add the script verbatim from the design (adjust per V3/V4/V7 results; add a `cd` to the checkout parent only if V7 shows a different cwd) and the prose: committed `AGENTS.md` block from `vibe install --claude --local`; set the script in the environment settings, not a committed hook; the hosts to allow; the limits (no recordless uninstall; V2 outcome).

Check: `cargo test -p vibe --test readme_recipe`
Commit: `docs(readme): add cloud setup recipe`

## Task 13 — `flow/SKILL.md` orders (cloud-install/13)

Files: `flow/SKILL.md` (lines 71 and 75 only), `crates/vibe/tests/payload.rs` (the embedded copy is pinned there), `tests/skills/cases/setup.sh`.

- Test (T8): `setup_orders_mention_the_cloud_recipe` — a new case in `tests/skills/cases/setup.sh` asserting each order stays one line, ends with the new clause, and names no tool. Also run the existing payload parity test.
- Change: append `· in a cloud session, report whether the setup script installs vibe` after `preflight plugins` in `setup.detect`; append `· cloud session: propose the README setup-script recipe to the user; commit no hooks or settings` after `never clobber (diff+ask)` in `setup.apply`. Check both lines against every existing byte/word budget before committing (lesson "Plan text must fit the tests that already constrain it"); trim wording rather than raise a budget.

Check: `bash tests/skills/run.sh && cargo test -p vibe --test payload && cargo run -q -p vibe -- flow render agents-md --check`
Commit: `docs(flow): add cloud setup orders`

## Task 15 — `vibe uninstall --claude` reverses a cloud install (cloud-install/15)

Depends on Tasks 5, 7, 8.
Files: `crates/vibe/src/cmd/uninstall.rs`, `crates/vibe/src/main.rs` (no `--cloud` on `uninstall`), `crates/vibe/tests/cmd_uninstall.rs`, `crates/vibe/tests/cli_surface.rs`.

- Test (T4): `uninstall_claude_reverses_a_cloud_install_in_order` — after `--cloud`, `vibe uninstall --claude` runs, in order: `uninstall vibe@vibe -s user`; marketplace removal once its last recorded user is gone; `owned.settings` reversal (key gone, sibling keys kept); the `~/.claude/CLAUDE.md` store block removal. `~/.config/vibe` is kept. Assert call order from `home.claude_calls()`.
- Test: `uninstall_cloud_is_an_unknown_argument` (`cli_surface.rs`): exit 2.
- Test: `uninstall_keeps_the_marketplace_while_a_global_record_uses_it` — a `--global` record sharing the registration keeps it.
- Change: wire `owned.settings` reversal into the global uninstall plan using Task 7's helper, after the marketplace step and before the store block; drop the record on success or on an edited value (Note).

Check: `cargo test -p vibe --test cmd_uninstall cloud && cargo test -p vibe --test cli_surface uninstall_cloud`
Commit: `feat(uninstall): reverse cloud install via claude`

## Task 16 — README release-status wording (cloud-install/16)

Files: `README.md` (lines ~43, ~48 and ~63–72 of § Install), `crates/vibe/tests/readme_recipe.rs`.

- Test: `readme_does_not_claim_no_release` — the README holds none of "No release has been published", "returns 404", "has nothing to download" or "starts working the day", and its Install section shows the two-line bootstrapper install before `--from-source`. Run RED first.
- Change: v0.4.0 is published (SHA256SUMS plus 4 tarballs): the two-line install is the primary path, `--from-source` the fallback; drop the "first release is v0.4.0" sentence. Do not touch `install.sh`.

Check: `cargo test -p vibe --test readme_recipe readme_does_not_claim`
Commit: `docs(readme): fix release status wording`

## Task 14 — Full verification (cloud-install/14)

- `cargo build -q -p vibe-spec`
- `cargo test --workspace`
- `bash tests/run.sh`
- `./target/debug/vibe-spec validate --strict` (0 errors)
- `shellcheck` on every touched shell file; `git status` shows no change under `oracles/`.
- Re-run Task 0 V1, V3 and the recipe once end to end in a cloud session with the finished binary; record the result.

Check: `cargo test --workspace && bash tests/run.sh && ./target/debug/vibe-spec validate --strict`
Commit: none (verification only); open compound for `docs/spec/areas/installer*.md`, the release checklist (bump the README pin) and the lessons.
