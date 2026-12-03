# Cloud install — implementation plan

**Spec:** [`../specs/2026-12-03-cloud-install-design.md`](../specs/2026-12-03-cloud-install-design.md)

**Feature:** cloud-install · **Units:** `cloud-install/0` … `cloud-install/14` (IDs never renumbered; cite them in commits and tests).

## Ground rules

- TDD: each task lands its failing test first, then the change. Run the test RED against the old code before the change, and say so in the commit body.
- Every host test follows the lessons "Host install tests need an environment allowlist", "Pin every ambient input an install or hook test reads" and "A fake host CLI on PATH changes auto-detection". Use `Home` plus `common::fake_claude` (argv log at `claude-argv.log`, read through `home.claude_calls()`), a temp `git init` repo, and an explicit host flag. No live `claude` outside Task 0.
- `oracles/` is frozen: no task touches it. `flow/SKILL.md` orders stay one line each.
- Existing harnesses to reuse: `crates/vibe/tests/{cmd_install,cmd_install_local,adapter_plugin,adapter_claude,cmd_uninstall,cmd_doctor,cli_surface,contract_state,payload}.rs`, `crates/vibe/tests/cmd_support/mod.rs` (`ready_home`, `synced_home`), `crates/vibe/tests/common/` (`Home`, `fake_claude`, `copy_exec`).
- Test names below are new unless noted. A task that cannot place a test in an existing file says so.
- Check the spec before the last commit of each task with `./target/debug/vibe-spec validate --strict` only when a spec file changed (none do before compound).

## Task 0 — Pre-impl cloud verifications (cloud-install/0)

Manual. Run in a fresh Claude Code on the web session on a throwaway repo with the design's setup script (README recipe draft) and a `vibe` 0.4.0 build. Record the result of each check in the PR description. Tasks that depend on a check say so; a failed check routes the named fallback below back through `feature.design` before that task starts.

- [ ] **V1** Put `pluginConfigs["cc-plugin-agents-md@builtin"].options.instructionFiles = "claude-md-and-agents-md"` only in the repo's `.claude/settings.json`, with a repo `CLAUDE.md` and `AGENTS.md`. Ask Claude what instruction files it loaded. Fail: Task 6 and 7 shrink to the design's V1 fallback (no `--local` write, no `setting` record, doctor prints the user-scope command); Task 8 is unchanged.
- [ ] **V1b** Repo has only `enabledPlugins["vibe@vibe"]` on a machine with no `vibe` marketplace. Fail (per-turn error): Task 2 installs the plugin at user scope instead of `-s project`.
- [ ] **V2** `CLAUDE_CODE_SYNC_PLUGINS=1` keeps a setup-script-installed plugin. Fail: README says cloud gets instructions only; Task 11 reports it; no code change in Tasks 1-10.
- [ ] **V3** `claude` is on PATH, or under `/opt/*/bin`, while the setup script runs. Fail: stop; route back to design (hidden settings-JSON fallback needs its own design). Tasks 4, 5, 8, 12 are blocked.
- [ ] **V4** `raw.githubusercontent.com`, `github.com` and the release-asset redirect host are reachable on default and limited networks. Fail: Task 12 lists the hosts to allow and documents `VIBE_RELEASE_BASE` and `--from-source`.
- [ ] **V5** `CLAUDE_CODE_REMOTE=true` is set in-session (already confirmed; re-confirm). No fallback.
- [ ] **V6** With `CLAUDE.md` a symlink to `AGENTS.md`, `claude-md-and-agents-md` does not double-load. Fail: Task 8 gives `--cloud` the optional `DIR` and applies the Task 6 condition to it; Task 12's recipe passes the repo directory.
- Also record the real `claude plugin configure` unset syntax for Task 8's uninstall (see Design gaps in the hand-off).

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
- Change: with `cloud`, use `Scope::Global`, skip `plan_local`/repo init, and skip instruction files in the repo.
- Note: the missing-`AGENTS.md`-block Note (D-3) lands here: `cloud_reports_a_missing_agents_block_as_a_note` — repo without the block prints the Note; repo with the block prints none.

Check: `cargo test -p vibe --test cmd_install cloud_`
Commit: `feat(install): cloud mode writes user scope`

## Task 6 — `--local` writes `instructionFiles` when needed (cloud-install/6)

Depends on V1.
Files: `crates/vibe/src/localstate.rs` (`Kind::Setting`, `Record::setting`, parse/serialize), `crates/vibe/src/adapters/claude.rs`, `crates/vibe/src/cmd/install.rs` (`record_local`), `crates/vibe/tests/adapter_claude.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test: `setting_record_round_trips` (unit test in `localstate.rs`, next to `records_round_trip`) with path, JSON pointer and written value; and `a_setting_record_without_its_fields_is_refused`.
- Test (T4 matrix): `instruction_files_condition_matrix` in `cmd_install_local.rs`, one case per row: no `CLAUDE.md` -> not written; `CLAUDE.md` symlink to `AGENTS.md` -> not written; whole-line `@AGENTS.md` / `@./AGENTS.md` import -> not written; plain `CLAUDE.md` -> written with a `setting` record; plain `CLAUDE.md` with a different existing value -> kept, Note, no record.
- Change: a `claude.rs` helper decides the condition (resolve `CLAUDE.md` and `AGENTS.md` with `fs::canonicalize`, match whole-line imports only) and plans the edit; `Kind::Setting` is added.

Check: `cargo test -p vibe --lib localstate && cargo test -p vibe --test cmd_install_local instruction_files`
Commit: `feat(install): set instructionFiles for local`

## Task 7 — Uninstall reverses the setting only when unchanged (cloud-install/7)

Depends on Task 6.
Files: `crates/vibe/src/cmd/uninstall.rs` (record-kind filters at lines ~370, ~466, ~481, ~555), `crates/vibe/tests/cmd_uninstall.rs`, `crates/vibe/tests/cmd_install_local.rs`.

- Test (T4, discriminating): `uninstall_removes_the_setting_only_when_the_value_is_unchanged` — install, then uninstall: the key is gone, empty parents pruned, and `.claude/settings.json` is deleted only if vibe created it and it is now `{}`. Second case: edit the value after install; uninstall keeps it with a Note. Swap in an unconditional delete locally and confirm the second case fails, then revert.
- Test: `uninstall_keeps_a_user_owned_settings_file` — a file that existed before install keeps its other keys.
- Change: handle `Kind::Setting` in the local uninstall plan; add it to the kind filters so the "no records" path is not tripped.

Check: `cargo test -p vibe --test cmd_uninstall setting && cargo test -p vibe --test cmd_install_local uninstall_removes_the_setting`
Commit: `feat(uninstall): reverse owned instructionFiles`

## Task 8 — `--cloud` sets `instructionFiles` at user scope (cloud-install/8)

Depends on V1 (value semantics), V3, V6.
Files: `crates/vibe/src/adapters/claude.rs`, `crates/vibe/src/cmd/install.rs`, `crates/vibe/src/state.rs` (global record of the setting), `crates/vibe/src/cmd/uninstall.rs`, `crates/vibe/tests/{adapter_claude,cmd_install,cmd_uninstall}.rs`.

- Test: `cloud_runs_plugin_configure_with_the_value_on_stdin` (`cmd_install.rs`). The fake `claude` logs argv and stdin: `plugin configure cc-plugin-agents-md@builtin --values-stdin` with `instructionFiles = claude-md-and-agents-md`. Extend `fake_claude` (in `common/mod.rs`) with an opt-in stdin log; keep the default unchanged.
- Test: `cloud_keeps_a_different_existing_instruction_files_value` — the fake reports an existing different value; no configure call, a Note.
- Test: `cloud_second_run_does_not_reconfigure`.
- Test: `uninstall_claude_reverses_the_cloud_setting_only_when_recorded` (`cmd_uninstall.rs`).
- Change: plan one `CliOp` for the configure call, record it in global state, reverse it on `uninstall --claude`. If V6 failed, add the optional `DIR` and reuse Task 6's condition.

Check: `cargo test -p vibe --test cmd_install cloud_ && cargo test -p vibe --test cmd_uninstall cloud`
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

- Test (T6): `doctor_cloud_checks_ok_and_warn` — one fixture per check and per outcome, using `fixture`, `edit_state`, and `listing_scoped`:
  - check 1 (`vibe` on PATH; hooks.json path differs or is missing) -> warn;
  - check 2 (plugin scope from `claude plugin list`) -> warn when cloud is suspected and the plugin is not user scope;
  - check 4 (dead `directory` marketplace) -> warn with the manual fix; extend `claude-stale-marketplace-declaration`;
  - check 5 (cloud hint) fires only when `CLAUDE_CODE_REMOTE=true` is in the test env and check 2 is not ok; the control case removes the variable from the env (not just empty).
- Change: add the findings under new stable names; thread `CLAUDE_CODE_REMOTE` through `Inputs` from the process env at the CLI edge only.

Check: `cargo test -p vibe --test cmd_doctor doctor_cloud_checks`
Commit: `feat(doctor): add cloud install checks`

## Task 11 — Doctor check 3: do instructions reach Claude (cloud-install/11)

Depends on V1, V2.
Files: `crates/vibe/src/cmd/doctor/checks.rs`, `crates/vibe/tests/cmd_doctor.rs`.

- Test (T6): `doctor_instruction_reach_classes` — fixtures for: no `CLAUDE.md` (ok); symlink (ok); `@AGENTS.md` import (ok); `instructionFiles` set in repo or user settings (ok); unreached (warn with the fix); import plus `instructionFiles` (warn, double load); unknown option or renamed built-in plugin (warn "option unknown", never ok).
- Change: classifier in a small function in `checks.rs`; read user settings under the pinned `HOME`/`CLAUDE_CONFIG_DIR` only.
- If V1 failed: the repo-scope rows print the user-scope `claude plugin configure` command instead.

Check: `cargo test -p vibe --test cmd_doctor doctor_instruction_reach`
Commit: `feat(doctor): check instruction reach`

## Task 12 — README "Claude Code on the web" recipe (cloud-install/12)

Depends on V3, V4, V6.
Files: `README.md` (new subsection under § Install), new `crates/vibe/tests/readme_recipe.rs` (the design's scope table names no file for T7).

- Test (T7): `recipe_is_shellcheck_clean` — extract the fenced script under the heading; run `shellcheck` (skip loudly, never silently, when absent: lesson "Skipping is failing open").
- Test: `recipe_exits_zero_without_claude_and_without_network` — run with a PATH lacking `claude`, and with an unreachable `VIBE_RELEASE_BASE`; both exit 0 and print the soft-fail line. Use a clean env and a temp HOME.
- Test: `recipe_pins_the_workspace_version` — `VIBE_VERSION` equals the workspace version (recipe-drift guard from the design's Risks).
- Change: add the script verbatim from the design (adjust per V3/V4/V6 results) and the prose: committed `AGENTS.md` block from `vibe install --claude --local`; set the script in the environment settings, not a committed hook; the hosts to allow; the limits (no recordless uninstall; V2 outcome).

Check: `cargo test -p vibe --test readme_recipe`
Commit: `docs(readme): add cloud setup recipe`

## Task 13 — `flow/SKILL.md` orders (cloud-install/13)

Files: `flow/SKILL.md` (lines 71 and 75 only), `crates/vibe/tests/payload.rs` (the embedded copy is pinned there), `tests/skills/cases/setup.sh`.

- Test (T8): `setup_orders_mention_the_cloud_recipe` — a new case in `tests/skills/cases/setup.sh` asserting each order stays one line, ends with the new clause, and names no tool. Also run the existing payload parity test.
- Change: append `· in a cloud session, report whether the setup script installs vibe` after `preflight plugins` in `setup.detect`; append `· cloud session: propose the README setup-script recipe to the user; commit no hooks or settings` after `never clobber (diff+ask)` in `setup.apply`. Check both lines against every existing byte/word budget before committing (lesson "Plan text must fit the tests that already constrain it"); trim wording rather than raise a budget.

Check: `bash tests/skills/run.sh && cargo test -p vibe --test payload && cargo run -q -p vibe -- flow render agents-md --check`
Commit: `docs(flow): add cloud setup orders`

## Task 14 — Full verification (cloud-install/14)

- `cargo build -q -p vibe-spec`
- `cargo test --workspace`
- `bash tests/run.sh`
- `./target/debug/vibe-spec validate --strict` (0 errors)
- `shellcheck` on every touched shell file; `git status` shows no change under `oracles/`.
- Re-run Task 0 V1, V3 and the recipe once end to end in a cloud session with the finished binary; record the result.

Check: `cargo test --workspace && bash tests/run.sh && ./target/debug/vibe-spec validate --strict`
Commit: none (verification only); open compound for `docs/spec/areas/installer*.md`, the release checklist (bump the README pin) and the lessons.
