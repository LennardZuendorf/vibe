---
type: tech
applies: ["crates/vibe-flow/src/review/**", "crates/vibe-flow/src/cmd/review.rs", "crates/vibe-flow/src/hook.rs", "contracts/review.schema.json", "contracts/exit-codes.json"]
updated: 2026-12-24
---
# Independent review (`vibe-flow review`)
Parent: [tech](../tech.md). Related: [trusted verification receipts](flow-trusted-verification.md).

## Commands and exit codes
- `vibe-flow review [--host <id>] [--base <ref>] [--worktree <path>]... [--feature <name>] [--record] [--continue]` runs to the end. `start` prints the run id and returns; `fetch <run> --wait <s>` polls `status.json` (wait capped at 120 s); `dismiss <finding_id>... [--feature <f>]` stops a finding being raised again.
- `vibe review <args>` is the optional front door: it execs `vibe-flow review <args>` unchanged (sibling of `vibe`, else `PATH`) and relays the exit code; `vibe-flow` absent gives exit 1. See [the vibe binary](cli/cli-binary.md).
- It never moves the cursor and never writes source. The cursor only defaults `--feature` and picks the `--record` target.
- Exit 0 clean, 1 blocking, 2 usage, 3 incomplete. `review` parses its own arguments because `cli.rs` maps clap errors to 1. Pinned in the `review` context of `contracts/exit-codes.json` and `review/mod.rs`; the result shape is `contracts/review.schema.json`.

## Run store
`.vibe/run/flow/reviews/<run>/`: `status.json`, `stages/`, `latest.json`, `report.md`, `verdict.json` (every closed run) and `run.lock`; per-feature `dismissed-<feature>.json` sits beside the runs. Run ids are `rev-<12 hex of candidate>-<n>`. `run.lock` is per run, never the runtime lock.
- Reuse: a new request returns an existing run only when it is running, or done with `passed` or `gaps_found`, on the same candidate, base, host and feature. A `human_needed`, failed or stalled run is never reused, and a done run is not reused once a finding of its feature was dismissed after it finished (the answer says `reused run` and points to `--continue`). `--continue` always starts a fresh run and is exempt from the per-feature cap on automatic runs (`runs_per_feature`, default 5).

## Isolation
- Each agent works in a scratch copy under the vibe state directory, never in the builder's tree: `git worktree add --detach` at HEAD plus an overlay of modified and untracked, non-ignored files. A mismatch of the tracked-and-untracked digest refuses the run.
- The candidate digest skips nested Git repositories, `.vibe/run/flow` and `target`. `current` compares the digest before and after the run.
- Instructions (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `REVIEW.md`, capped) are read with `git show` at the branch point, not from the change. The diff is shown verbatim, in a data fence. Prompts go on stdin.
- The child gets an allowlisted environment: `PATH`, `HOME`, the host's auth variables, `VIBE_*`; `GITHUB_*` and `GH_*` never cross. For `claude`, confinement is procedural: tool restriction and the scratch copy, no OS sandbox. `codex` adds its own OS sandbox (below).

## Hosts
Profiles for `claude`, `opencode`, `codex`, `droid` live in `review/host.rs`. A profile claims a capability (tool restriction, structured answer, turn limit, no auto-loaded instructions) only when a documented flag or the engine enforces it and a probe saw it. A host missing one is `could_not_run`, naming it. `claude`, `codex` and `opencode` claim all four.

- `codex` (probed: 0.180.0, Linux; macOS not): API key only, `CODEX_API_KEY`; no `-m`, so the CLI's default model. `CODEX_HOME` is an empty per-agent directory. A permission profile denies `:root` and allows `:minimal`, the codex install (`node_modules/@openai`, else the binary's directory) and the workspace, all read-only; an install directory that is or contains `HOME`, `~/.codex`, `CODEX_HOME`, the private directory or a reviewed repository is refused, and so is a `codex` binary inside a reviewed repository. `:minimal` holds the platform files, `/etc` included, so the reviewer can read them: do not run vibe as root.
- Limit: codex applies a system config in `/etc/codex` whatever the flags (its instructions reach the model, its MCP servers run outside the sandbox, its permissions merge into the profile), so any entry there is `could_not_run`, naming it. macOS managed preferences are not checked. `shell_environment_policy.ignore_default_excludes=false` keeps the key from the reviewer's shell. `--no-subagents` is required: `--disable multi_agent` alone leaves sub-agent tools whose commands the parent stream does not show.
- Turn limit for `codex`: the engine counts each item that is not a message, reasoning or warning once, by id, whether first seen started or completed. A code-mode call and each command in it count separately. A call refused inside a code-mode script prints no item; the call that runs the script is counted.
- Pre-flight for `codex`, once per run, no model: under the same profile `codex sandbox` must read a file in the workspace and must fail to read a file outside it, write, and open a local connection; else `could_not_run`.
- Inference: `--host`, else the one host whose environment marker is set (`CLAUDECODE`, `CODEX_THREAD_ID`, `OPENCODE`); none, or two hosts' markers, is a usage error listing the ids.
- `opencode` (probed: 1.19.6, Linux): `opencode run --pure --agent vibe-review --format json --dir <copy>`, prompt on stdin, no `--model`. Any other version or OS is `could_not_run`. `OPENCODE_CONFIG_CONTENT` denies `*` at the top level and on the agent and allows `read`, `glob`, `grep`; `external_directory` also names `opencode/tool-output/*` in the data directory, which OpenCode otherwise allows and which holds other sessions' output. `OPENCODE_DISABLE_{PROJECT_CONFIG,CLAUDE_CODE,EXTERNAL_SKILLS,DEFAULT_PLUGINS}`.
- `opencode` start directory: the binary is a Bun program that applies the `tsconfig.json` or `jsconfig.json` of its start directory to its own imports, before any flag (code from the change ran and read `auth.json`). So every `opencode` process starts in an empty private directory. `run` moves to the copy with `--dir`, which does `chdir`; with the hostile files left under their names nothing ran after that move. `bunfig.toml`, `.env` and `package.json` in the start directory ran and changed nothing. Claude Code 2.1.358 ran nothing with the same `tsconfig.json`.
- `opencode` root: it takes the nearest git work tree as the project and allows every file under it. The engine makes each working directory a git root (`git init` in the parent of several copies), and a working directory without one is refused.
- `opencode` environment: `HOME` and `XDG_CONFIG_HOME` are private per agent, because `~/.opencode` tools run code and its MCP servers start under every variable. `XDG_DATA_HOME` (the stored login), `XDG_CACHE_HOME` and `XDG_STATE_HOME` point at the user's. No provider key variable passes. `PATH` keeps only absolute entries outside the reviewed repositories, and an `opencode` binary inside one is refused. Sessions land in the user's `opencode.db`, and the project id in `<repo>/.git/opencode`.
- `opencode` renaming: the engine adds `.vibe-data` to these names, at any depth, before a copy enters the run directory: `.opencode`, `opencode.json[c]` (a second loader imports their plugins, `--pure` or not), `tsconfig.json`, `jsconfig.json`, `AGENTS.md`, `CLAUDE.md`, `CONTEXT.md` (`read` attaches them), `.ignore`, `.rgignore`, `.gitignore` (they hide code from `grep` and `glob`). The list is what probing 1.19.6 found, not a proof that nothing else is loaded.
- `opencode` limits: the turn limit is the engine's count of `step_start` events (`steps` is advice). Entries of `/etc/opencode` and a `wellknown` login in `auth.json` are `could_not_run`. Stderr `Falling back to default agent` voids an answer. OpenCode still installs its plugin SDK into the private config directory in the background.
- Pre-flight for `opencode`, once per run, no model: under the reviewer's environment, `debug config` must show no plugin, MCP server, reference or outside instructions, and `debug agent vibe-review` exactly the three tools and no allow rule that a later deny does not cover. Then `debug agent --tool read`, in private directories shaped like one copy and like several, must read a file inside and be denied one outside.
- Scratch copies are made with `core.hooksPath=/dev/null` and `core.fsmonitor=false`, so no hook of the change runs, on any host.
- Proof: the ignored tests `review_providers_4_canary` (`codex`) and `review_providers_7_canary` and `review_providers_7_canary_escape` (`opencode`) run the installed CLI against a local mock model.

## Stages, findings, verdict
- S-1 checks requirements (through `vibe-spec`), S-2 reviews each worktree, S-3 checks shared contracts across two or more worktrees; S-3 may be skipped only for one worktree, S-1 when no feature is given (reason `no feature`) or, for unresolvable requirements, when settings allow.
- Each finding gets a fresh verifier (at most 4 at once, highest severity first): `confirmed`, `disputed` or rejected. Rejected findings leave the report. A finding no verifier judged is `disputed` and its stage cannot count as run.
- `review/gate.rs` derives the verdict; no caller supplies one. Stale (`current` false) gives `human_needed`; a confirmed, non-pre-existing, unacknowledged finding in a blocking tier gives `gaps_found`; otherwise an incomplete stage, a pending finding or a human-check requirement gives `human_needed`; else `passed`.
- Settings: global `review` object in `<store>/store.json`, then the `review` key of `vibe.json` read at the branch point, which may only tighten; loosening is ignored and listed in `settings_ignored`.

## Evidence and the Stop gate
Every closed run writes `verdict.json` (one line `{"verdict","candidate"}`). `--record` adds `evidence/feature-<feature>.md` or `quick.md` last, with frontmatter `verdict`, `run`, `candidate`, which binds to that `verdict.json`. `review_binding_check` in `hook.rs` runs after the existing receipt-exists-and-newer rule. Staleness stays that mtime rule.
- No `run:` key: the receipt rule alone. Unbound evidence is not caught.
- Blocks: invalid run id; `verdict.json` absent; not the one-line record; verdict or candidate differs from the frontmatter; verdict is not `passed`.
- An OS read error on the store warns and applies the receipt rule only.
- In `flow/SKILL.md` the orders call only `vibe-flow review --record`; the `## verify` prose names `review start` and `review fetch <run> --wait 60` for long runs.
