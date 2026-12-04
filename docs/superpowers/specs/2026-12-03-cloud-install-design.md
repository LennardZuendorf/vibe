# Cloud install — design

**Feature:** cloud-install · **Date:** 2026-12-03, revised 2026-12-04 after cloud test 1, amended 2026-12-04 (D-9) · **State:** feature.design
**Parents:** [installer](../../spec/areas/installer.md), [installer lifecycle](../../spec/areas/installer-lifecycle.md), [D48](../../spec/decisions/d48-global-store-and-projection.md)

## Problem

Each Claude Code on the web session runs in a fresh container. The container clones
the repo, runs the environment's setup script as root, and then starts Claude.
`vibe install` assumes a persistent machine, which causes three failures:

1. `--local` commits a machine-local marketplace path into the repo's `.claude/settings.json`. That path is dead in every other container and on every other machine.
2. A repo that has its own `CLAUDE.md` never loads the vibe `AGENTS.md` block. Claude loads `AGENTS.md` only when no `CLAUDE.md` exists.
3. An agent asked to "set up vibe" has no cloud-correct recipe. A naive setup script can stop the session from starting.
4. *(Revision, cloud test 1.)* A session with two or more repos starts in the checkout parent, which is not a repo. No repo's instructions load at start, every flow hook goes silent, and the release download is refused by the proxy (E13).

The branch already implements R1–R7. This revision adds the delta: R1's git fallback, R8, R9 and R10.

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
| E8 | `--global` writes `~/.claude/CLAUDE.md` → `@~/.config/vibe/AGENTS.md`. That file is the user's store stub, not the flow block, so it is no fallback for repo instructions. D-9 replaces the import with the store text. | `crates/vibe/src/adapters/claude.rs:16-37` |
| E9 | Repo records live in gitignored `.vibe/install-state.json`, and plugin actions live in `~/.local/state/vibe`. `uninstall --local` refuses when there are no records. | `crates/vibe/src/repoinit.rs:20-25`, `crates/vibe/src/cmd/uninstall.rs:511-513` |
| E10 | `install.sh` installs the latest release unless `--version` is passed. Tags are `v<ver>`. | `install.sh:36`, `:90-91` |
| E11 | `claude plugin` commands work with a fresh HOME and no login. | every probe above |
| E13 | Cloud test 1 (two repos): session cwd `/home/user` is the checkout parent, not a repo. V2, V5 pass; the branch's `--cloud` (renamed by D-8) installed and configured. The release asset (`SHA256SUMS`) is 403 at the proxy; `git clone` and `cargo install --git` from github.com work. No repo instruction text and no vibe hook output reached the session. | cloud test 1 notes |
| E14 | cwd = a non-repo parent `ws/` of git repos `a/`, `b/`. `ws/CLAUDE.md` loads at start. Its relative `@a/AGENTS.md` and `@b/AGENTS.md` load as `include` with no approval. An absolute import of a file outside `ws/` from the same file is dropped. `a/CLAUDE.md` does not load at start. | probe rev5: claude 2.1.336, isolated HOME, `InstructionsLoaded` hook log |
| E15 | Same probe: `~/.claude/CLAUDE.md` → absolute `@<HOME>/.config/vibe/AGENTS.md` loads as `User include` with no approval. The loader's external-include list skips `User` files. Cloud test 1 could not tell: the store stub has no canary. | probe rev5; `strings` on the CLI |
| E16 | cwd = `ws/a`: the ancestor `ws/CLAUDE.md` loads; its `@a/AGENTS.md` loads (inside the session's bounds), `@b/AGENTS.md` is dropped. With `instructionFiles = claude-md-and-agents-md`, `cc-plugin-agents-md` also finds `a/AGENTS.md` ("found 1 of 7 directories"): a probable double load. At cwd `ws/` it finds none: it does not look into subdirectories. | probe rev5, `--debug` log |
| E17 | `--add-dir a b` with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` loads `a/CLAUDE.md` only: no `AGENTS.md`. vibe does not choose a cloud session's start flags. | probe rev5 |
| E18 | Hooks resolve one root: `CLAUDE_PROJECT_DIR`, then `VIBE_ROOT`, then the nearest `.vibe`/`.git` ancestor of the event `cwd`, else `cwd`. The guard matches the target relative to that root. At the parent, `repo_has_flow` is false, so prompt, session-start and stop are silent, and a target `vibe/docs/spec/lessons.md` matches no policy rule. | `crates/vibe-flow/src/paths.rs:135`, `:296-313`; `crates/vibe/src/hookengine/mod.rs:103`, `:122`; `event.rs:321`; `crates/vibe-flow/src/hook.rs:249` |

## Decisions

### D-1 Use Claude's own `instructionFiles` option, not an `@AGENTS.md` block in CLAUDE.md

vibe sets `instructionFiles = "claude-md-and-agents-md"` so that Claude loads `AGENTS.md` beside `CLAUDE.md`.

**Rejected: a managed `@AGENTS.md` import block inside the user's `CLAUDE.md`.**
- It edits a user-owned file to do work the host already offers as a setting.
- It double-loads when the user already has `@AGENTS.md`, or later turns the option on.
- It adds a third marker grammar target to a file that the lints ([contracts-marker-grammar](../../spec/tech/contracts/contracts-marker-grammar.md)) treat as refuse-on-ancestor.

### D-2 `--claude-cloud` is an explicit flag; no environment auto-detect

**Rejected: switching scope when `CLAUDE_CODE_REMOTE=true`.**
- The variable is confirmed inside a session. It is probably absent in the setup script (unverified), and the setup script is where the install runs.
- Every child process inherits it.
- It sits beside `CLAUDE_CODE_ENTRYPOINT=remote_desktop` and `CLAUDE_CODE_HOSTED_DESKTOP`, which may mark persistent machines.
- Silent scope changes break the rule that the user picks the scope.

The variable only drives a `doctor` hint (R6).

### D-3 `--claude-cloud` writes no tracked repo file

The setup script runs before anyone can review a diff. A tracked write there leaves a dirty tree that the agent may commit by accident. `--claude-cloud` therefore acts at user scope only:
- the store,
- the plugin,
- `instructionFiles`.

The repo's `AGENTS.md` block must already be committed by a `--local` run on a dev machine. `--claude-cloud` reports a missing block as a Note.

This is stricter than the scope wording "repo instruction files only". `--claude-cloud` takes no repo path. It may *read*, never write, every repo in its working directory and that directory's immediate subdirectories. Its one non-user-scope write is the checkout-parent block (D-6), and that file sits in no repo. It uses this to find the vibe repos for the R4 condition: a vibe repo is one whose `AGENTS.md` holds the whole-line `<!-- vibe:instructions:start -->` marker. The setup script normally starts in the parent of the checkouts (V7).

### D-4 The marketplace is always registered at user scope; the plugin install keeps its scope

`--local` registers the marketplace at user scope and installs the plugin with `-s project`. Per E3, the repo then gets only `enabledPlugins`, with no path. This applies everywhere, not only in cloud.

### D-5 Uninstall without records keeps its documented limit; no recordless removal by shape

Neither JSON keys nor a value match prove that vibe wrote them. A user can set the same `instructionFiles` value, or keep an old `vibe` marketplace entry deliberately. Three lessons apply:
- "Uninstall must surgically invert the install"
- "Match ownership markers by exact line"
- "Recovery owns its writes, not later edits"

Each says removal needs ownership proof. Without records, uninstall keeps refusing (E9). It now lists exactly what vibe would have owned, and `doctor` prints the manual fix.

The `AGENTS.md` block already has whole-line markers. Recordless removal of that one block can follow later as a separate change. It is not in scope.

### D-8 The flag names its one cloud client: `--claude-cloud`

The branch's `--cloud` reads as "any cloud agent", but it wires only Claude Code on the web. Other cloud clients (Codex cloud, Factory/Droid cloud) have their own setup paths, which vibe has not probed. The flag is renamed `--claude-cloud` before any release, so no alias is kept.
- **Old spelling.** `vibe install --cloud` exits 2 with a dedicated hint: "--cloud was renamed to --claude-cloud; only Claude Code on the web is supported". It is a hidden clap argument plus one check: cheap. It beats clap's bare unknown-argument error because branch-built setup scripts (cloud test 1) already use `--cloud`, and the hint names the limit. The hidden argument is dropped after one release.
- **Warnings.** The help text and README say "Claude Code on the web only; other cloud agents (e.g. Codex cloud, Factory/Droid cloud) are not supported yet". Every `--claude-cloud` run prints the Note "claude-cloud: wired Claude Code only; other cloud clients are not supported yet". A host-flag conflict names the limit (R2).
- **Doctor.** `cloud-install-hint` keeps keying on `CLAUDE_CODE_REMOTE` only. vibe knows no reliable environment marker for other cloud clients, so it gets no finding for them (non-goal).
- **Future hosts.** Each host that gains cloud support gets its own `--<host>-cloud` flag (for example `--codex-cloud`), in the same exclusive scope group. Each flag carries that host's verified recipe and user-scope rules. A generic `--cloud` composed with host flags is possible once two or more hosts share one model. Neither is in scope.

**Rejected:** `--claude-web`, because "cloud" matches the environment docs and the setup-script context; keeping `--cloud` as an alias, because nothing has been released.

### D-6 Multi-repo instructions: a vibe block in the checkout parent's `CLAUDE.md`

When the session starts in the checkout parent, Claude loads `<parent>/CLAUDE.md`. It also loads that file's relative imports into the parent's subdirectories, with no approval (E14). `--claude-cloud` therefore writes a vibe-managed block there with one `@<repo>/AGENTS.md` line per vibe repo (R8).

**When.** Only when the D-3 scan finds two or more vibe repos, all in subdirectories, and neither the cwd nor any ancestor holds `.git` or `.vibe`. A single-repo session starts in `<parent>/<repo>`. There, the parent file is an ancestor and loads too. With `instructionFiles` set, the repo's `AGENTS.md` would load twice (E16). The setup script sees the same checkouts as the session, so a count of one means a single-repo session.

**Rejected.**
- *Absolute imports in `~/.claude/CLAUDE.md`.* Cloud test 1 read them as dropped for lack of external-include approval (`hasClaudeMdExternalIncludesApproved`). The local probe loads them (E15), so that reading is unproven (V12). Either way they load in every session on the machine, single-repo ones included (double load), and they put container paths in a user-scope file.
- *`--add-dir` plus `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD`.* vibe does not set session flags, and the flag loads `CLAUDE.md`, not `AGENTS.md` (E17).
- *Importing each repo's `CLAUDE.md`.* It is user-owned and need not reach `AGENTS.md`. The vibe block lives in `AGENTS.md`.
- *Absolute imports in the parent file.* A project file's import outside the cwd is dropped without approval (E14).

### D-7 Multi-repo hooks: resolve per target, fan out per active repo

Hooks keep today's root resolution (E18). Only when that root is a *checkout parent*, meaning a directory with neither `.git` nor `.vibe`, does the hook engine pick roots itself (R9):
- tool hooks use the target path's repo;
- prompt, session-start and stop hooks run once per repo whose cursor is not idle.

The change sits in `crates/vibe/src/hookengine/` only. It calls the existing `vibe-flow` entry points with a root override (`FlowPaths::resolve(Some(root), …)`). No `vibe-flow` hook function and no frozen twin changes (`.claude/hooks/*`, `flow/scripts`, `oracles/`). The parity corpus drives the `vibe-flow` candidate, not the engine (`tests/parity/flow.json:15-16`), so no divergence is expected. If a case ever runs the engine from a checkout parent, its divergence is pinned with a reason. Regeneration alone proves nothing (lesson "Before adding a key to data a frozen oracle reads").

**Rejected:** a cwd-only scan (it loses tool targets); emitting idle repos too (noise on every turn); teaching `vibe-flow` about many roots (it widens the frozen-oracle surface for an adapter concern).

### D-9 The Claude global block carries the store text inline, not an `@` import

`~/.claude/CLAUDE.md` gets the store's `AGENTS.md` text between the `vibe:store` markers, where `fn instructions` in `crates/vibe/src/adapters/claude.rs` wrote `@<abs path>\n`. Codex (`adapters/codex.rs`) and Droid/OMP (`adapters/factory.rs`) already inline `ctx.store.instructions`; Claude now matches.
- **Why.** `@`-import expansion is a Claude Code feature, and no cloud session proved it: the 2026-12-04 run could not tell an empty store from a failed import (E15, V12). Other cloud clients do not follow Claude-specific imports. Inline text makes every harness the same and drops the dependency.
- **Consequence.** Editing the store needs `vibe sync` to refresh `~/.claude/CLAUDE.md`, as for Codex, Droid and OMP today. Doctor's `store-not-projected` already flags a stale block by hash.
- **Existing installs.** The next install or sync replaces the import block with the inline block. The managed block hash changes and `block_item` handles the replacement.
- **Known limit (out of scope).** A fresh cloud container gets a fresh, empty store. A user's personal `~/.config/vibe/AGENTS.md` from their laptop does not travel.
- **Follow-up feature `local-instructions` (out of scope).** Local and cloud installs write the block into each harness's uncommitted local file. Claude uses `CLAUDE.local.md`. Codex `AGENTS.override.md` replaces rather than adds, so it is unusable. Other hosts need research.

## Requirements

### R1 README "Claude Code on the web" recipe

A new subsection under `README.md` § Install holds the setup script, as shipped on this branch: it puts `claude` on PATH (checking `/opt/*/bin`), installs the pinned release through `install.sh --version`, and runs `vibe install --claude-cloud` only when `vibe` is on PATH and its `--help` lists `--claude-cloud`.

**Revision (V4 failed, E13): git fallback.** The download step becomes two soft functions; the claude/`--claude-cloud` block after it is unchanged and runs when `vibe` is on PATH:

```bash
from_release() {
  tmp=$(mktemp) || return 1
  curl -fsSL "https://raw.githubusercontent.com/LennardZuendorf/vibe/v${VIBE_VERSION}/install.sh" -o "$tmp" \
    && sh "$tmp" --version "$VIBE_VERSION"
  rc=$?; rm -f "$tmp"; return "$rc"
}
from_git() {
  command -v cargo >/dev/null 2>&1 || return 1
  cargo install --locked --git https://github.com/LennardZuendorf/vibe --tag "v${VIBE_VERSION}" --root "$HOME/.local" vibe
}
if ! from_release; then
  echo "vibe: release download failed; trying a git build" >&2
  from_git || echo "vibe: git build failed or no cargo; session continues without vibe" >&2
fi
```

Hosts to allow: `github.com` (git and releases), `objects.githubusercontent.com` and `release-assets.githubusercontent.com` (asset redirects), `raw.githubusercontent.com` (`install.sh`). The git build also needs the package registries, which are allowed by default. The script still ends with `exit 0`.

The script follows these rules:
- **Pinned version.** It fetches `install.sh` from the release tag and passes `--version`. A pin needs a published release, and `v0.4.0` is published. The README's "no published release" wording is fixed in the same change (Scope).
- **Soft fails.** Every step soft-fails and the script ends with `exit 0`. It has no `A && B || C` (shellcheck lesson SC2015).
- **Explains cloud prerequisites.** The prose around the script says:
  - Claude Code on the web only; other cloud agents (e.g. Codex cloud, Factory/Droid cloud) are not supported yet (D-8);
  - the repo's `AGENTS.md` block must be committed, from `vibe install --claude --local`;
  - set the script through the environment's settings, not a committed hook;
  - which hosts the network must allow (see V4).

### R2 `vibe install --claude-cloud`

The flag composes with the others as follows:

| Combination | Result |
|---|---|
| `--claude-cloud` | Implies `--claude`. Projects the store; registers the marketplace at user scope; installs `vibe@vibe -s user`; sets `instructionFiles` at user scope (R4). No repo writes. |
| `--claude-cloud --claude` | Same as `--claude-cloud`. |
| `--claude-cloud` + any other host flag, or `--all` | Usage error, exit 2: "--claude-cloud wires Claude Code on the web only; other cloud clients are not supported yet". |
| `--cloud` (old spelling) | Usage error, exit 2, with the D-8 hint. |
| `--claude-cloud --global` or `--claude-cloud --local` | Usage error, exit 2. All three flags form one mutually exclusive group. |
| `--claude-cloud --dry-run` | Prints the plan and writes nothing. |
| `--claude-cloud` with no `claude` CLI | Exit 1, as for any flagged host (E7). The recipe guards against this. |

Every successful run also prints the D-8 Note.

Running it twice is a no-op. The global state records plugin actions as `--global` does today, under key `claude`, plus `owned.settings` (R4). That state disappears with the container, which is acceptable.

**Reversing a cloud install.** There is no `uninstall --claude-cloud` and none is added. Uninstall is record-driven, and a cloud install's records are ordinary user-scope records, so `vibe uninstall --claude` reverses it:
- **What it reverses**, in the same order as `--global` does today:
  1. the user-scope plugin (`uninstall vibe@vibe -s user`);
  2. the marketplace, once its last recorded user is gone (`name_in_use`);
  3. `owned.settings` (the R4 reversal);
  4. the `~/.claude/CLAUDE.md` store block.
- **The store stays.** `~/.config/vibe` is kept, as the installer-lifecycle rule already says.
- **Flags.** The `--claude-cloud`/`--global`/`--local` exclusive group exists on `install` only. `vibe uninstall --claude-cloud` is an unknown argument and exits 2. `uninstall --global` is the default scope.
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
| `--claude-cloud` | User settings, via `claude plugin configure cc-plugin-agents-md@builtin --values-stdin` | Unless every vibe repo found by the D-3 scan reaches `AGENTS.md` through a symlink or an import. With no vibe repo found, it is set anyway: without a `CLAUDE.md`, the value behaves like the default. This rule does not depend on V6. |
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
   - at a checkout parent (D-6), the vibe block imports this repo's `AGENTS.md`;
   - unreached → warn, with the fix.
   It also warns when both the import and `instructionFiles` are present (double load).
4. **Dead `directory` marketplace in the repo's `.claude/settings.json`** — `repo-marketplace-dead`. This is distinct from the existing `marketplace-dir-missing`, which checks the *recorded* directory. Warn, with the manual fix.
5. **Cloud hint** — `cloud-install-hint`. When `CLAUDE_CODE_REMOTE=true` and check 2 is not `ok`, the hint reads "in a Claude Code on the web session use `vibe install --claude-cloud` from the environment setup script; see README".

### R7 flow/SKILL.md orders

Each change is one clause appended inside the existing single line, with no tool names (D12, D23).

- `setup.detect`, after `preflight plugins`: add `· in a Claude Code on the web session, report whether the setup script installs vibe; other cloud clients are unsupported`.
- `setup.apply`, after `never clobber (diff+ask)`: add `· Claude Code on the web: propose the README setup-script recipe to the user; commit no hooks or settings`.

Line lengths grow from 263 to about 330 characters and from 260 to about 340.

### R8 Checkout-parent block (D-6)

- **Body.** One line `@<name>/AGENTS.md` per vibe repo, sorted bytewise. A name outside `[A-Za-z0-9._-]` is skipped with a Note, because import syntax ends at whitespace.
- **Mechanism.** The existing `block_item` path (HTML markers, `vibe-core` grammar), on `<cwd>/CLAUDE.md`. Bytes outside the markers are never touched, and a symlinked or non-UTF-8 file is refused (`guard_target`).
- **Record.** A new global-state map `owned.blocks`, keyed `claude:checkout-parent`: `{file (absolute), hash, created}`. A re-run with the same repos is a no-op. A re-run where the D-6 condition fails removes a recorded block.
- **Reversal.** `vibe uninstall --claude` removes the block from the recorded `file` and deletes the file only when vibe created it and it is now empty (the existing `drop_empty_created` rule). With no record, nothing is touched (D-5).
- **Markers.** The ancestor refusal of the marker grammar targets the instruction blocks. No Rust implementation of it was found (grep). T12 pins that a render inside a child repo still passes under this block.

### R9 Hook root selection at a checkout parent (D-7)

Let `R` be today's resolved root. When `R` has neither `.git` nor `.vibe`, the *child repos* are its immediate subdirectories that do. Symlinks do not count. They are sorted bytewise, at most 16; beyond that, one stderr line. In every other case nothing changes.

| Event | Root used at a checkout parent |
|---|---|
| PreToolUse, PostToolUse with a target (each file of a patch too) | The child repo holding the absolute target. The flow owners get `FlowPaths::resolve(Some(child), …)`. The spec owner gets `cwd = child` and `CLAUDE_PROJECT_DIR = child` in its `Runtime.env`. A target outside every child keeps `R`. |
| Path-less tool events (the Bash sniffer, Agent/Task return) | `R`, as today: silent. Known gap; the sniffer is warn-only. |
| UserPromptSubmit, SessionStart, Stop | Each child whose state from `vibe_flow::orders::current_state_and_feature` is not `idle`. A corrupt cursor reads idle in the prompt and SessionStart hooks, as in `orders`; Stop fails closed (see below). Each child runs today's owners. A non-empty context becomes the section `[<dir name>]` plus a newline and the text. Sections join with a blank line, in name order. |

- **Idle children** add nothing; all idle is silent, as today. **Stop:** at a checkout parent, Stop combines every blocking child's reason as `[<dir name>] <reason>` lines in name order; the `stop_active` rule is unchanged. A present but corrupt child cursor fails closed: Stop blocks and does not treat the child as idle. Only absence means idle.
- **Prompt-cache stability.** Output depends only on the active children's own outputs and names. It has no roster, counts or times. A section appears or leaves only when its cursor leaves or enters idle.
- **Local effect.** This also applies when a local session starts in a non-repo folder that holds repos. Before, such a session got no flow output at all, so the change only adds output for active cursors.

### R10 Claude global block inlines the store (D-9)

- **Body.** `~/.claude/CLAUDE.md` holds the `vibe:store` block with the store's `AGENTS.md` text verbatim, as `adapters/codex.rs` does. It holds no `@` import line. With no store instructions, nothing is written, as today.
- **Mechanism.** The existing `block_item` path. `claude:instructions` stays the target key, and `block_item` replaces an old import block in place. Bytes outside the markers are untouched.
- **Doctor.** `store-not-projected` is unchanged: a block that differs from the recorded hash warns.

## Open verifications (in a real cloud session, before impl)

Cloud test 1 (E13) results are given in the Check column. V9–V15 are for the next test: run a multi-repo session (two vibe repos, one cursor at `feature.impl`) and a single-repo session.

| ID | Check | If it fails |
|---|---|---|
| V1 | A project-scope `pluginConfigs` `instructionFiles` loads `AGENTS.md` beside `CLAUDE.md`. E6 hints it may not. | `--local` writes nothing for it. `doctor` check 3 warns and prints the user-scope `claude plugin configure` command. R4's `--local` row and the `LocalState` `setting` kind are dropped. `owned.settings` and `--claude-cloud` are unchanged. |
| V1b | A repo with only `enabledPlugins["vibe@vibe"]` degrades quietly on a machine that has no `vibe` marketplace: no per-turn error. | R3 also writes `enabledPlugins` only from `--local`, behind an explicit prompt-free Note, and the README warns teammates. If Claude errors on every turn, R3 drops the project-scope install and `--local` installs at user scope. |
| V2 | **Pass.** `CLAUDE_CODE_SYNC_PLUGINS=1` keeps a plugin that the setup script installed. | The plugin cannot survive in cloud. The README says that cloud sessions get instructions only, with no hooks. `doctor` reports it. A later feature ships a git-sourced marketplace whose hooks call `vibe` on PATH (non-goal here). |
| V3 | **Pass (inferred).** `claude` is on PATH, or under `/opt/*/bin`, while the setup script runs. | The recipe skips the plugin with its note. `--claude-cloud` gains a hidden fallback: it writes the user-scope settings JSON directly. That needs its own design, so impl stops and routes back to design. |
| V4 | **Fail.** The release asset is 403; git works. `raw.githubusercontent.com`, `github.com` and the release-asset redirect host are reachable on the default and limited networks. | Taken: R1's git fallback, plus the host list. |
| V5 | **Pass.** `CLAUDE_CODE_REMOTE` is set in-session. Confirmed. Whether it is set in the setup script does not matter: D-2 only uses it in-session. | None. |
| V6 | With `CLAUDE.md` a symlink to `AGENTS.md`, `claude-md-and-agents-md` does not double-load. | No design change, and no `DIR`. The D-3 scan already skips the option when every vibe repo found is symlinked or imports `AGENTS.md`. A mixed container (one plain `CLAUDE.md` and one symlink) accepts the double load: losing the instructions is worse than loading them twice. `doctor` reports `instructions-double-load`. |
| V7 | **Unknown (no setup log); see V9.** The setup script starts in the directory that holds the checkouts. The environment documentation says "normally"; unverified. | The scan finds no repo and the option is set (the safe default). The README recipe adds `cd` to the checkout parent, but only if V7 shows a different cwd. |
| V8 | A stored `""` behaves like an unset option at runtime (E12). | Nothing changes: vibe never writes `""`. This check only confirms that the rejected CLI reversal really was unsafe. |
| V9 | Multi: the setup script's cwd is the session's cwd (the checkout parent). Log `pwd` and the `--claude-cloud` Notes. | The block lands in the wrong folder. The recipe adds `cd` to the session's start folder, and nothing else changes. |
| V10 | Multi: the R8 imports load at start with no dialog. Put a canary line outside the block in each repo's `AGENTS.md`; check `/memory` or an `InstructionsLoaded` hook. | Route back to design. The candidate is that the R9 session-start fan-out emits each vibe repo's block once, as Hermes's `store_instructions` does. |
| V11 | Multi: a prompt shows only `[<active repo>] state=…`. An Edit of `<repo>/docs/spec/lessons.md` is blocked. The idle repo is silent. Record `CLAUDE_PROJECT_DIR` as the hooks see it. | If `CLAUDE_PROJECT_DIR` names one repo, R9 never triggers. Then R9 keys on the event `cwd`, not on `R`. If no plugin hook fires at all, this is V2: the README says cloud gets instructions only. |
| V12 | Both: the `~/.claude/CLAUDE.md` store import expands in cloud (E15). | Superseded by D-9: the import is gone, V16 checks the inline text. |
| V13 | Single: session cwd is `<parent>/<repo>`. No parent block is written. `AGENTS.md` loads once. | If the scan sees more checkouts than the session uses, the ancestor block double-loads. Accept it (losing instructions is worse), and `doctor` reports `instructions-double-load`. |
| V14 | Both: the setup log shows which path installed vibe, and `vibe --version` matches the pin. Time the git build. | With no cargo or no registries, the session continues without vibe. If the build exceeds the setup time limit, the README says to pre-build into the environment image. |
| V15 | Multi: after Claude reads a file in a repo whose `CLAUDE.md` links to `AGENTS.md`, the nested load does not add a second copy. | Accept the double load. `doctor` names it. |
| V16 | Cloud (R10): append a canary line to the store `AGENTS.md` before session start; the canary appears in the agent's context. | The block is not loaded from `~/.claude/CLAUDE.md` in cloud. Route back to design; the candidate is `local-instructions` (D-9 follow-up). |

## Scope (owned files)

| File | Change |
|---|---|
| `crates/vibe/src/main.rs` | `--claude-cloud` flag, the exclusive group, the help-text limit, the hidden `--cloud` hint (D-8) |
| `crates/vibe/src/cmd/install.rs` | cloud mode and host validation; R8 condition from `vibe_repos` |
| `crates/vibe/src/hookengine/mod.rs` (+ `event.rs` if a target helper is needed) | R9 root selection and section rendering |
| `crates/vibe/src/adapters/plugin.rs` | marketplace at user scope, plugin scope kept, migration |
| `crates/vibe/src/state.rs` | `PluginAction.marketplace_scope` (read and write; absent means legacy); new `owned.settings` map (R4); new `owned.blocks` map (R8) |
| `crates/vibe/src/adapters/claude.rs` | `instructionFiles` project and user projection, and its uninstall; R8 block plan and reversal; R10 inline store block |
| `crates/vibe/src/localstate.rs` | `Kind::Setting` record |
| `crates/vibe/src/cmd/uninstall.rs` | setting reversal at both scopes, cloud-install reversal via `--claude` (R2), recordless message (R5) |
| `crates/vibe/src/cmd/doctor.rs`, `crates/vibe/src/cmd/doctor/checks.rs` | R6 checks; `CLAUDE_CODE_REMOTE` read at the edge into `Env`; the check-3 checkout-parent case |
| `crates/vibe/tests/{cmd_install,cmd_install_local,adapter_plugin,adapter_claude,cmd_uninstall,cmd_doctor,hookengine}.rs` | tests below |
| `crates/vibe/tests/readme_recipe.rs` | T7 and T11: extracts the R1 recipe from `README.md`, runs `shellcheck` on it, and runs it with failing inputs |
| `README.md` | R1 with the git fallback, the host list and the D-8 limit, plus the release-status fix: lines 43, 48 and 63–72 still say no release is published. v0.4.0 is published, so the two-line install becomes the primary path. |
| `flow/SKILL.md` | R7 (the embedded payload copy follows through `build.rs`) |

`docs/spec/areas/installer*.md` is updated at compound, not in impl.

## Known limits / unverified

- Cloud checks V1, V10, V11, V13, V15 and V16 were not run in a real cloud session. The feature shipped on unit-test evidence by maintainer decision on 2026-12-04.
- Path-less hooks (the Bash sniffer, Agent/Task return) at a checkout parent use the parent root.
- A corrupt cursor reads as idle in the prompt hook; only Stop fails closed.
- Guard spellings not tried: `//`, trailing slash, case-insensitive filesystems, hard links, TOCTOU link swaps.
- A fresh cloud container has an empty vibe store. The personal store does not travel from the user's machine.
- Follow-up feature `local-instructions`: per-harness uncommitted local instruction files.

## Non-goals

- Hosts other than Claude in cloud; Codex cloud, Factory/Droid cloud and others. This includes detecting them in `doctor` (D-8).
- A git-sourced or remote marketplace, or hooks that resolve `vibe` from PATH.
- Recordless removal of any repo edit (D-5).
- Editing the user's `CLAUDE.md`; auto-detecting cloud; committing a SessionStart hook.
- Changes to `install.sh`.
- Carrying a user's personal store from their laptop into a cloud container; writing the block into harness-local files (`local-instructions`, D-9). The global block carries only the store text (E8), never repo instructions.
- Repos nested deeper than one level below the checkout parent; path-less tool hooks at the parent (R9).

## Test strategy

Every host test follows the lessons "Host install tests need an environment allowlist" and "Pin every ambient input". That means a clean env, temp HOME/XDG paths, a temp `git init` repo, an explicit host flag, and CLI doubles. Live `claude` runs only in the opt-in probe leg.

- **T1 (R3, discriminating).** `--local` leaves no `directory` and no absolute path anywhere in the repo. Grep the whole repo tree for the data dir and for `"source": "directory"`. The test must fail against today's `--scope project` marketplace add.
- **T2 (R3 migration).** Seed a legacy record plus a project marketplace, then re-run `--local`. Expect remove-in-repo, then user add, then project install; the settings hold only `enabledPlugins`. Seeding the same settings with no record yields an untouched file plus a Note.
- **T3 (R2).** `--claude-cloud` writes nothing under the cwd repo; check `git status --porcelain` is empty. The plugin is at user scope, and a second run plans nothing. The D-8 Note prints on every run, and `--help` states the limit. The flag-combination table is checked row by row, with exit codes, including the `--cloud` hint row.
- **T4 (R4).** The condition matrix: no `CLAUDE.md`, symlink, existing import, plain file, and a pre-set different value.
  - Run it for `--local`, and for the `--claude-cloud` scan: zero, one and mixed repos.
  - Uninstall removes only an unchanged value, at both scopes. An edited value survives, and so does a sibling key in the same file (discriminating test: swap in an unconditional delete and it must fail).
  - A symlinked `settings.json` fails reversal.
  - Run `vibe uninstall --claude` after `--claude-cloud` and assert the user plugin, marketplace and key are gone and the store is kept.
- **T5 (R5).** Records absent: exit 1 and every candidate named. No file changes; compare hashes before and after.
- **T6 (R6).** One fixture per doctor check, each in `ok` and `warn`. The cloud hint fires only with `CLAUDE_CODE_REMOTE=true` set in the test env, and is removed (not just unset) in its control case.
- **T7 (R1).** Extract the README recipe and run `shellcheck` on it. Run it with `PATH` lacking `claude` and with an unreachable `VIBE_RELEASE_BASE`; it must exit 0 both times.
- **T8 (R7).** The existing skills lint and order tests pass, and `vibe flow orders` renders both lines.
- **T9 (R8).** Scan matrix: zero, one and two vibe repos; cwd inside a repo; a repo name with a space.
  - Two repos give the sorted block and an `owned.blocks` record; a re-run plans nothing; one repo removes it. `git status --porcelain` stays empty in every child.
  - `uninstall --claude` removes the block and keeps text outside the markers (compare hashes). It deletes the file only when vibe created it.
  - A symlinked parent `CLAUDE.md` is refused.
- **T10 (R9, discriminating, `hookengine.rs`).** Fixture: a parent holding repo `a` at `feature.impl` and idle repo `b`. Run once with `CLAUDE_PROJECT_DIR` set to the parent, and once with it removed.
  - A prompt yields only the `[a]` section, byte-identical across two runs (RED today: silent). An Edit of `b/docs/spec/lessons.md` is blocked by policy. A Stop block from `a` carries `[a] `.
  - Control: with cwd inside `a`, the output is byte-identical to the output without a parent.
- **T11 (R1).** With a failing `curl` and a fake `cargo` on PATH, the recipe calls `cargo install --locked --git … --tag v<ver> --root $HOME/.local vibe` and exits 0. With no `cargo`, it exits 0 and prints its note.
- **T12 (R8 markers).** Under a parent with the block, `vibe flow render agents-md --check` in a child repo exits 0.
- **T13 (R10, `adapter_claude.rs`).** The Claude global block contains the store text verbatim and no `@` import line. Re-install over an old import block replaces it: one `vibe:store` block, no import left. Doctor reports no `store-not-projected` afterwards. Discriminating: the test fails against today's `@{agents}` write.
- **Gate.** `cargo test -p vibe`, the umbrella suite, and `vibe-spec validate --strict`.

## Risks

- **V1 fails.** The repo-level instruction fix shrinks to a doctor warning, and dev machines need a user-scope setting.
- **Claude renames the built-in plugin or option.** E5 depends on `cc-plugin-agents-md@builtin`. Doctor check 3 must report "option unknown" rather than pass.
- **Shared user marketplace.** With user scope, every repo on a machine shares one marketplace registration. The existing `name_in_use` rule must keep it until its last user is gone.
- **Recipe drift.** Each release must bump the pinned version in the README. Add it to the release checklist at compound.
- **Uninstall limit stays.** Recordless uninstall keeps failing in cloud and on teammates' machines. Users must follow the printed manual fix.
- **Import bounds change.** D-6 rests on the probed loader rule: relative imports inside the cwd need no approval. V10 re-checks it in cloud, and doctor check 3 reports a regression.
- **Git build time.** A cold `cargo install` adds minutes to every container start (V14).
- **Fan-out cost.** Each prompt reads up to 16 cursors; the cap bounds it.

The plan gains units for R1's fallback, R8, R9 and R10 after approval. Existing IDs are not renumbered.
