# Cloud install — design

**Feature:** cloud-install · **Date:** 2026-12-03 · **State:** feature.design
**Parents:** [installer](../../spec/areas/installer.md), [installer lifecycle](../../spec/areas/installer-lifecycle.md), [D48](../../spec/decisions/d48-global-store-and-projection.md)

## Problem

Each Claude Code on the web session runs in a fresh container. The container clones
the repo, runs the environment's setup script as root, and then starts Claude.
`vibe install` assumes a persistent machine, which causes three failures:

1. `--local` commits a machine-local marketplace path into the repo's `.claude/settings.json`. That path is dead in every other container and on every other machine.
2. A repo that has its own `CLAUDE.md` never loads the vibe `AGENTS.md` block. Claude loads `AGENTS.md` only when no `CLAUDE.md` exists.
3. An agent asked to "set up vibe" has no cloud-correct recipe. A naive setup script can stop the session from starting.

## Evidence

Reproduced with the vibe 0.4.0 release and `claude` 2.1.335. Each probe used an isolated HOME and a throwaway `git init` repo.

| # | Finding | Source |
|---|---|---|
| E1 | `--local` runs `claude plugin marketplace add <data>/plugins/<ver> --scope project`. Claude then writes `extraKnownMarketplaces.vibe.source = {source: directory, path: <abs>}` plus `enabledPlugins["vibe@vibe"]` to the repo's `.claude/settings.json`. | `crates/vibe/src/adapters/plugin.rs:42-47`, `:116-121` |
| E2 | The plugin's `claude/hooks/hooks.json` embeds the absolute `vibe` path. | `crates/vibe/src/payload.rs:167-214` |
| E3 | A user-scope marketplace plus `claude plugin install vibe@vibe -s project` writes **only** `{"enabledPlugins": {"vibe@vibe": true}}` to the repo. It contains no path. | probe rev3 |
| E4 | A stale committed project marketplace with a missing directory is shadowed by a user-scope `vibe@vibe`. Both `plugin list` and `marketplace list` show the user-scope copy. | probe rev1/home2 (CLI only, not a live session) |
| E5 | Claude ships `cc-plugin-agents-md@builtin`. Its option `instructionFiles` takes, per `configure --json`, `claude-md`, `claude-md-or-agents-md` (the default), `claude-md-and-agents-md` or `managed-only`. `claude plugin configure … --values-stdin` stores it at user scope under `pluginConfigs["cc-plugin-agents-md@builtin"].options.instructionFiles`. | `claude plugin configure`, probe rev1 |
| E12 | `configure` has no unset. `{"instructionFiles":""}` stores `""` and then reports "not set"; `null` is rejected ("isn't a JSON object of strings"); `{}` reports "No configuration changes". Deleting the key from `~/.claude/settings.json` by hand returns "not set" and keeps the other keys. What Claude does at runtime with a stored `""` is unverified. | probe rev4 |
| E6 | With that key present only in the repo's `.claude/settings.json`, `claude plugin configure` still reports "not set". It is unknown whether project scope is honoured. | probe rev3 (see V1) |
| E7 | `vibe install --claude` with no `claude` on PATH exits 1 ("`claude` CLI not found on PATH"). In a setup script, that stops the session from starting. | probe rev2 |
| E8 | `--global` writes `~/.claude/CLAUDE.md` → `@~/.config/vibe/AGENTS.md`. That file is the user's store stub, not the flow block, so it is no fallback for repo instructions. | `crates/vibe/src/adapters/claude.rs:16-37` |
| E9 | Repo records live in gitignored `.vibe/install-state.json`, and plugin actions live in `~/.local/state/vibe`. `uninstall --local` refuses when there are no records. | `crates/vibe/src/repoinit.rs:20-25`, `crates/vibe/src/cmd/uninstall.rs:511-513` |
| E10 | `install.sh` installs the latest release unless `--version` is passed. Tags are `v<ver>`. | `install.sh:36`, `:90-91` |
| E11 | `claude plugin` commands work with a fresh HOME and no login. | every probe above |

## Decisions

### D-1 Use Claude's own `instructionFiles` option, not an `@AGENTS.md` block in CLAUDE.md

vibe sets `instructionFiles = "claude-md-and-agents-md"` so that Claude loads `AGENTS.md` beside `CLAUDE.md`.

**Rejected: a managed `@AGENTS.md` import block inside the user's `CLAUDE.md`.**
- It edits a user-owned file to do work the host already offers as a setting.
- It double-loads when the user already has `@AGENTS.md`, or later turns the option on.
- It adds a third marker grammar target to a file that the lints ([contracts-marker-grammar](../../spec/tech/contracts/contracts-marker-grammar.md)) treat as refuse-on-ancestor.

### D-2 `--cloud` is an explicit flag; no environment auto-detect

**Rejected: switching scope when `CLAUDE_CODE_REMOTE=true`.**
- The variable is confirmed inside a session. It is probably absent in the setup script (unverified), and the setup script is where the install runs.
- Every child process inherits it.
- It sits beside `CLAUDE_CODE_ENTRYPOINT=remote_desktop` and `CLAUDE_CODE_HOSTED_DESKTOP`, which may mark persistent machines.
- Silent scope changes break the rule that the user picks the scope.

The variable only drives a `doctor` hint (R6).

### D-3 `--cloud` writes no tracked repo file

The setup script runs before anyone can review a diff. A tracked write there leaves a dirty tree that the agent may commit by accident. `--cloud` therefore acts at user scope only:
- the store,
- the plugin,
- `instructionFiles`.

The repo's `AGENTS.md` block must already be committed by a `--local` run on a dev machine. `--cloud` reports a missing block as a Note.

This is stricter than the scope wording "repo instruction files only". `--cloud` takes no repo path. It may *read*, never write, its working directory and that directory's immediate subdirectories. It uses this to find the vibe repos for the R4 condition: a vibe repo is one whose `AGENTS.md` holds the whole-line `<!-- vibe:instructions:start -->` marker. The setup script normally starts in the parent of the checkouts (V7).

### D-4 The marketplace is always registered at user scope; the plugin install keeps its scope

`--local` registers the marketplace at user scope and installs the plugin with `-s project`. Per E3, the repo then gets only `enabledPlugins`, with no path. This applies everywhere, not only in cloud.

### D-5 Uninstall without records keeps its documented limit; no recordless removal by shape

Neither JSON keys nor a value match prove that vibe wrote them. A user can set the same `instructionFiles` value, or keep an old `vibe` marketplace entry deliberately. Three lessons apply:
- "Uninstall must surgically invert the install"
- "Match ownership markers by exact line"
- "Recovery owns its writes, not later edits"

Each says removal needs ownership proof. Without records, uninstall keeps refusing (E9). It now lists exactly what vibe would have owned, and `doctor` prints the manual fix.

The `AGENTS.md` block already has whole-line markers. Recordless removal of that one block can follow later as a separate change. It is not in scope.

## Requirements

### R1 README "Claude Code on the web" recipe

A new subsection under `README.md` § Install. It holds this setup script:

```bash
#!/bin/bash
# vibe for Claude Code on the web. Never stops the session from starting.
VIBE_VERSION=0.4.0
export PATH="$HOME/.local/bin:$PATH"
if ! command -v claude >/dev/null 2>&1; then
  for d in /opt/*/bin; do [ -x "$d/claude" ] && PATH="$d:$PATH"; done
fi
tmp=$(mktemp) || exit 0
if curl -fsSL "https://raw.githubusercontent.com/LennardZuendorf/vibe/v${VIBE_VERSION}/install.sh" -o "$tmp" \
  && sh "$tmp" --version "$VIBE_VERSION"; then
  if command -v claude >/dev/null 2>&1; then
    vibe install --cloud || echo "vibe: install --cloud failed; session continues without vibe" >&2
  else
    echo "vibe: claude CLI not on PATH; plugin skipped" >&2
  fi
else
  echo "vibe: download failed; session continues without vibe" >&2
fi
rm -f "$tmp"
exit 0
```

The script follows these rules:
- **Pinned version.** It fetches `install.sh` from the release tag and passes `--version`. A pin needs a published release, and `v0.4.0` is published. The README's "no published release" wording is fixed in the same change (Scope).
- **Soft fails.** Every step soft-fails and the script ends with `exit 0`. It has no `A && B || C` (shellcheck lesson SC2015).
- **Explains cloud prerequisites.** The prose around the script says:
  - the repo's `AGENTS.md` block must be committed, from `vibe install --claude --local`;
  - set the script through the environment's settings, not a committed hook;
  - which hosts the network must allow (see V4).

### R2 `vibe install --cloud`

The flag composes with the others as follows:

| Combination | Result |
|---|---|
| `--cloud` | Implies `--claude`. Projects the store; registers the marketplace at user scope; installs `vibe@vibe -s user`; sets `instructionFiles` at user scope (R4). No repo writes. |
| `--cloud --claude` | Same as `--cloud`. |
| `--cloud` + any other host flag, or `--all` | Usage error, exit 2: "--cloud wires Claude Code only". |
| `--cloud --global` or `--cloud --local` | Usage error, exit 2. All three flags form one mutually exclusive group. |
| `--cloud --dry-run` | Prints the plan and writes nothing. |
| `--cloud` with no `claude` CLI | Exit 1, as for any flagged host (E7). The recipe guards against this. |

Running it twice is a no-op. The global state records plugin actions as `--global` does today, under key `claude`, plus `owned.settings` (R4). That state disappears with the container, which is acceptable.

**Reversing a cloud install.** There is no `uninstall --cloud` and none is added. Uninstall is record-driven, and a cloud install's records are ordinary user-scope records, so `vibe uninstall --claude` reverses it:
- **What it reverses**, in the same order as `--global` does today:
  1. the user-scope plugin (`uninstall vibe@vibe -s user`);
  2. the marketplace, once its last recorded user is gone (`name_in_use`);
  3. `owned.settings` (the R4 reversal);
  4. the `~/.claude/CLAUDE.md` store block.
- **The store stays.** `~/.config/vibe` is kept, as the installer-lifecycle rule already says.
- **Flags.** The `--cloud`/`--global`/`--local` exclusive group exists on `install` only. `vibe uninstall --cloud` is an unknown argument and exits 2. `uninstall --global` is the default scope.
- **Shared records.** A later `--global` install on the same machine shares these records, which is correct: they are the same scope.

### R3 `--local` stops committing a `directory` marketplace

**What `--local` writes now.**
- `PluginAction` gains `marketplace_scope` (`user` | `project`).
- New installs always record `user` and run `marketplace add <dir> --scope user`, then `install vibe@vibe -s project -y`.
- The repo's `.claude/settings.json` then holds only `enabledPlugins` (E3).
- `name_in_use` and `registered_elsewhere` (`crates/vibe/src/adapters/plugin.rs:145-162`) already share one user registration across scopes.

**Migration.**
- A recorded action whose `marketplace_scope` is missing or `project` counts as changed, and the existing upgrade path runs. The removal runs inside the repo and clears the project declaration (`live_project`, `crates/vibe/src/adapters/plugin.rs:178-183`). The new user-scope registration and project install follow.
- An entry with no record is not touched (D-5). It is reported by `doctor` (R6) and by an install Note: "`.claude/settings.json` declares marketplace `vibe` at a dead path — remove `extraKnownMarketplaces.vibe` by hand".

### R4 `instructionFiles`

| Mode | Where | When |
|---|---|---|
| `--local` | Repo `.claude/settings.json`, `pluginConfigs["cc-plugin-agents-md@builtin"].options.instructionFiles = "claude-md-and-agents-md"` | Only when the repo has a `CLAUDE.md` that does not resolve to the same file as `AGENTS.md`, and has no whole-line `@AGENTS.md` / `@./AGENTS.md` import. With no `CLAUDE.md`, the default mode already loads `AGENTS.md`. A symlink or an import already reaches it, so writing the key there would double-load. |
| `--cloud` | User settings, via `claude plugin configure cc-plugin-agents-md@builtin --values-stdin` | Unless every vibe repo found by the D-3 scan reaches `AGENTS.md` through a symlink or an import. With no vibe repo found, it is set anyway: without a `CLAUDE.md`, the value behaves like the default. This rule does not depend on V6. |
| `--global` | Not written | `--global` changes no per-project instruction loading on a dev machine. |

**Ownership.**
- **Reading the current value.** vibe reads the key directly from the target `settings.json`. A present value that differs is user-owned: it is kept, with a Note, and no record is written.
- **One record shape for both scopes:** `{file, pointer, value}`, where the pointer is `/pluginConfigs/cc-plugin-agents-md@builtin/options/instructionFiles`.
  - Repo scope: a new `LocalState` kind `setting` in `.vibe/install-state.json`, with `file` relative to the repo.
  - User scope: a new global-state map `owned.settings` (`crates/vibe/src/state.rs`), keyed `claude:instructionFiles`, with an absolute `file`. It sits beside `owned.plugin_actions` (D48 `owned.*`).
- **Setting the value.**
  - User scope: through `claude plugin configure --values-stdin`, so the host validates both the option and the plugin id. A refusal is a Note, not a failure, and writes no record.
  - Repo scope: through a direct owned-key edit, since the CLI writes user scope only (E5).
- **Reversal at both scopes: a direct owned-key edit, never the CLI.** The CLI has no unset, and `""` leaves a residue whose runtime meaning is unverified (E12).
  - Re-read the file. Refuse a symlink, unreadable file or invalid JSON as a failure, never a skip (lesson "Skipping is failing open").
  - Delete the key only when the current value equals the recorded `value`. Prune parents left empty (`options`, the plugin entry, `pluginConfigs`) and keep every other key.
  - Delete the file only when vibe created it and it is now `{}`.
  - An edited value is kept with a Note, and the record is dropped.

  JSON formatting outside the key is not preserved; Claude rewrites the file the same way.

### R5 Uninstall across containers

The rule is D-5. When records are absent, `vibe uninstall --local` keeps exit 1. Its message now names each candidate:
- the `AGENTS.md` block markers,
- `enabledPlugins["vibe@vibe"]`,
- the `instructionFiles` key,
- a dead `extraKnownMarketplaces.vibe`.

For each, the message gives the manual edit. `installer-lifecycle.md` states the limit at compound.

### R6 `vibe doctor` checks

Each check is read-only. Each one emits a `Finding` whose `name` is stable, in the style of `crates/vibe/src/cmd/doctor/checks.rs`. `doctor` reads `CLAUDE_CODE_REMOTE` once, at the CLI edge, into the `Env` it already passes to checks. No check reads the process environment.

1. **`vibe` on PATH** — `vibe-not-on-path`, `hook-binary-mismatch`. Warn when the `hooks.json` binary path differs from the one on PATH, or does not exist.
2. **Claude plugin scope** — `claude-plugin-scope`. Reports the plugin's scope from `claude plugin list`. Warn when cloud is suspected and the plugin is not at user scope.
3. **Instructions reach Claude** — `instructions-unreached`, `instructions-double-load`, `instruction-option-unknown`. Classify the repo as one of:
   - no `CLAUDE.md`;
   - `CLAUDE.md` is a symlink to `AGENTS.md`;
   - `CLAUDE.md` imports `@AGENTS.md`;
   - `instructionFiles` is set (repo or user);
   - unreached → warn, with the fix.
   It also warns when both the import and `instructionFiles` are present (double load).
4. **Dead `directory` marketplace in the repo's `.claude/settings.json`** — `repo-marketplace-dead`. This is distinct from the existing `marketplace-dir-missing`, which checks the *recorded* directory. Warn, with the manual fix.
5. **Cloud hint** — `cloud-install-hint`. When `CLAUDE_CODE_REMOTE=true` and check 2 is not `ok`, the hint reads "in a cloud session use `vibe install --cloud` from the environment setup script; see README".

### R7 flow/SKILL.md orders

Each change is one clause appended inside the existing single line, with no tool names (D12, D23).

- `setup.detect`, after `preflight plugins`: add `· in a cloud session, report whether the setup script installs vibe`.
- `setup.apply`, after `never clobber (diff+ask)`: add `· cloud session: propose the README setup-script recipe to the user; commit no hooks or settings`.

Line lengths grow from 263 to about 330 characters and from 260 to about 340.

## Open verifications (in a real cloud session, before impl)

| ID | Check | If it fails |
|---|---|---|
| V1 | A project-scope `pluginConfigs` `instructionFiles` loads `AGENTS.md` beside `CLAUDE.md`. E6 hints it may not. | `--local` writes nothing for it. `doctor` check 3 warns and prints the user-scope `claude plugin configure` command. R4's `--local` row and the `LocalState` `setting` kind are dropped. `owned.settings` and `--cloud` are unchanged. |
| V1b | A repo with only `enabledPlugins["vibe@vibe"]` degrades quietly on a machine that has no `vibe` marketplace: no per-turn error. | R3 also writes `enabledPlugins` only from `--local`, behind an explicit prompt-free Note, and the README warns teammates. If Claude errors on every turn, R3 drops the project-scope install and `--local` installs at user scope. |
| V2 | `CLAUDE_CODE_SYNC_PLUGINS=1` keeps a plugin that the setup script installed. | The plugin cannot survive in cloud. The README says that cloud sessions get instructions only, with no hooks. `doctor` reports it. A later feature ships a git-sourced marketplace whose hooks call `vibe` on PATH (non-goal here). |
| V3 | `claude` is on PATH, or under `/opt/*/bin`, while the setup script runs. | The recipe skips the plugin with its note. `--cloud` gains a hidden fallback: it writes the user-scope settings JSON directly. That needs its own design, so impl stops and routes back to design. |
| V4 | `raw.githubusercontent.com`, `github.com` and the release-asset redirect host are reachable on the default and limited networks. | The README lists the hosts to allow, and documents `VIBE_RELEASE_BASE` (a mirror) and `--from-source` (needs package registries) as fallbacks. |
| V5 | `CLAUDE_CODE_REMOTE` is set in-session. Confirmed. Whether it is set in the setup script does not matter: D-2 only uses it in-session. | None. |
| V6 | With `CLAUDE.md` a symlink to `AGENTS.md`, `claude-md-and-agents-md` does not double-load. | No design change, and no `DIR`. The D-3 scan already skips the option when every vibe repo found is symlinked or imports `AGENTS.md`. A mixed container (one plain `CLAUDE.md` and one symlink) accepts the double load: losing the instructions is worse than loading them twice. `doctor` reports `instructions-double-load`. |
| V7 | The setup script starts in the directory that holds the checkouts. The environment documentation says "normally"; unverified. | The scan finds no repo and the option is set (the safe default). The README recipe adds `cd` to the checkout parent, but only if V7 shows a different cwd. |
| V8 | A stored `""` behaves like an unset option at runtime (E12). | Nothing changes: vibe never writes `""`. This check only confirms that the rejected CLI reversal really was unsafe. |

## Scope (owned files)

| File | Change |
|---|---|
| `crates/vibe/src/main.rs` | `--cloud` flag and the exclusive group |
| `crates/vibe/src/cmd/install.rs` | cloud mode and host validation |
| `crates/vibe/src/adapters/plugin.rs` | marketplace at user scope, plugin scope kept, migration |
| `crates/vibe/src/state.rs` | `PluginAction.marketplace_scope` (read and write; absent means legacy); new `owned.settings` map (R4) |
| `crates/vibe/src/adapters/claude.rs` | `instructionFiles` project and user projection, and its uninstall |
| `crates/vibe/src/localstate.rs` | `Kind::Setting` record |
| `crates/vibe/src/cmd/uninstall.rs` | setting reversal at both scopes, cloud-install reversal via `--claude` (R2), recordless message (R5) |
| `crates/vibe/src/cmd/doctor.rs`, `crates/vibe/src/cmd/doctor/checks.rs` | R6 checks; `CLAUDE_CODE_REMOTE` read at the edge into `Env` |
| `crates/vibe/tests/{cmd_install,cmd_install_local,adapter_plugin,adapter_claude,cmd_uninstall,cmd_doctor}.rs` | tests below |
| `crates/vibe/tests/readme_recipe.rs` (new) | T7: extracts the R1 recipe from `README.md`, runs `shellcheck` on it, and runs it with failing inputs |
| `README.md` | R1, plus the release-status fix: lines 43, 48 and 63–72 still say no release is published. v0.4.0 is published, so the two-line install becomes the primary path. |
| `flow/SKILL.md` | R7 (the embedded payload copy follows through `build.rs`) |

`docs/spec/areas/installer*.md` is updated at compound, not in impl.

## Non-goals

- Hosts other than Claude in cloud; Codex web and others.
- A git-sourced or remote marketplace, or hooks that resolve `vibe` from PATH.
- Recordless removal of any repo edit (D-5).
- Editing the user's `CLAUDE.md`; auto-detecting cloud; committing a SessionStart hook.
- Changes to `install.sh`.

## Test strategy

Every host test follows the lessons "Host install tests need an environment allowlist" and "Pin every ambient input". That means a clean env, temp HOME/XDG paths, a temp `git init` repo, an explicit host flag, and CLI doubles. Live `claude` runs only in the opt-in probe leg.

- **T1 (R3, discriminating).** `--local` leaves no `directory` and no absolute path anywhere in the repo. Grep the whole repo tree for the data dir and for `"source": "directory"`. The test must fail against today's `--scope project` marketplace add.
- **T2 (R3 migration).** Seed a legacy record plus a project marketplace, then re-run `--local`. Expect remove-in-repo, then user add, then project install; the settings hold only `enabledPlugins`. Seeding the same settings with no record yields an untouched file plus a Note.
- **T3 (R2).** `--cloud` writes nothing under the cwd repo; check `git status --porcelain` is empty. The plugin is at user scope, and a second run plans nothing. The flag-combination table is checked row by row, including exit codes.
- **T4 (R4).** The condition matrix: no `CLAUDE.md`, symlink, existing import, plain file, and a pre-set different value.
  - Run it for `--local`, and for the `--cloud` scan: zero, one and mixed repos.
  - Uninstall removes only an unchanged value, at both scopes. An edited value survives, and so does a sibling key in the same file (discriminating test: swap in an unconditional delete and it must fail).
  - A symlinked `settings.json` fails reversal.
  - Run `vibe uninstall --claude` after `--cloud` and assert the user plugin, marketplace and key are gone and the store is kept.
- **T5 (R5).** Records absent: exit 1 and every candidate named. No file changes; compare hashes before and after.
- **T6 (R6).** One fixture per doctor check, each in `ok` and `warn`. The cloud hint fires only with `CLAUDE_CODE_REMOTE=true` set in the test env, and is removed (not just unset) in its control case.
- **T7 (R1).** Extract the README recipe and run `shellcheck` on it. Run it with `PATH` lacking `claude` and with an unreachable `VIBE_RELEASE_BASE`; it must exit 0 both times.
- **T8 (R7).** The existing skills lint and order tests pass, and `vibe flow orders` renders both lines.
- **Gate.** `cargo test -p vibe`, the umbrella suite, and `vibe-spec validate --strict`.

## Risks

- **V1 fails.** The repo-level instruction fix shrinks to a doctor warning, and dev machines need a user-scope setting.
- **Claude renames the built-in plugin or option.** E5 depends on `cc-plugin-agents-md@builtin`. Doctor check 3 must report "option unknown" rather than pass.
- **Shared user marketplace.** With user scope, every repo on a machine shares one marketplace registration. The existing `name_in_use` rule must keep it until its last user is gone.
- **Recipe drift.** Each release must bump the pinned version in the README. Add it to the release checklist at compound.
- **Uninstall limit stays.** Recordless uninstall keeps failing in cloud and on teammates' machines. Users must follow the printed manual fix.
