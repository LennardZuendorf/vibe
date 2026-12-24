# More review providers — design

Status: **approved by the owner on 2026-12-24**. The owner accepted the recommended answer to every open question, with droid last.

## Working reading (confirmed at approval)

"More review providers" means: **other agent CLIs run the independent review** — Codex first,
then OpenCode, then droid.

The other reading is outside review services (GitHub Copilot review, CodeRabbit comments) as
sources of findings. That is **out of scope** here.

## Context

- **Serves:** [requirement 8](../../spec/concepts/requirements.md) (independent review of every
  code change); M1 known bug "feature review against the real binary"
  ([plan](../../spec/plan.md)).
- **Constrained-by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the
  skill), [D19](../../spec/decisions/d19-rust-static-zero-runtime-deps.md) (no runtime
  dependencies), [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (vibe starts
  a process only for an independent check),
  [D56](../../spec/decisions/d56-the-spec-is-context.md) (spec rules are strategy's),
  [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) and requirement 10 (changed
  skills and orders are compared with an eval baseline before release).

## Goal

`vibe review` gives a real verdict from a session that does not run on Claude Code. Today
[`host.rs`](../../../crates/vibe-flow/src/review/host.rs) has four profiles and only `claude`
claims the four capabilities. Every other host ends `human_needed` before a process starts
([flow-review](../../spec/tech/flow-review.md)).

A host claims a capability only when a flag, or the engine itself, **enforces** it. A prompt
that asks the model to behave is not enforcement.

## Approaches

| | Approach | Gain | Cost |
|---|---|---|---|
| **A (recommended)** | Extend the per-host profile: argv, private environment, answer parser, step counter, pre-flight | Keeps all four guarantees; one host at a time | Per-host code to keep current |
| B | Drop "turn limit" from the required set; rely on `wall_seconds` | Less code; no output streaming | Weakens the contract for every host; a looping reviewer spends until the deadline |
| C | One protocol adapter (`droid acp`, `opencode acp`, `codex app-server`) | One event shape | Three different protocols, one marked experimental; none probed |

## Capabilities per CLI

Versions probed: codex 0.180.0, opencode 1.19.6, droid 1.41.0, claude 2.1.358.
Evidence: **probe** = observed against a local mock model (no paid call); **help** = the CLI's
`--help`; **docs** = the vendor's documentation; **unverified** = not shown by any of these.

### Codex — all four can be met

| Capability | Result | How | Evidence |
|---|---|---|---|
| Tool restriction | **Holds** | A permission profile: `:root` deny, `:minimal` read, the workspace read. Writing, reading outside the workspace, and reading through a symlink that leaves it all failed inside `codex exec`; `curl` failed under `codex sandbox`. `--web-search disabled`, `--disable multi_agent goals view_image hooks plugins apps` | probe |
| Structured answer | **Holds** | `--json`: the last `item.completed` of type `agent_message`. `--output-schema` exists and is not used (the engine validates and retries, as for Claude) | probe, help |
| Turn limit | **Missing; replaced** | No flag or setting. 16 tool calls ran unchecked. Replacement: the engine counts every tool item in the stream once, by id, and kills the child at `limits.turns` | probe, help, docs |
| No auto-loaded instructions | **Holds, with an empty `CODEX_HOME`** | `project_doc_max_bytes=0` removes the repo `AGENTS.md` but **not** the global one; an empty `CODEX_HOME` removes it. `--ignore-user-config`, `--ignore-rules`, `skills.include_instructions=false`; an untrusted project's `.codex/` is not loaded | probe |

Invocation, prompt on stdin:

```
codex exec --json --strict-config --ephemeral --ignore-user-config --ignore-rules
  --web-search disabled --no-subagents --disable multi_agent --disable goals --disable view_image
  --disable hooks --disable plugins --disable apps --disable image_generation
  --disable computer_use --disable browser_use --disable browser_use_external
  --disable browser_use_full_cdp_access --disable in_app_browser --disable tool_suggest
  --disable shell_snapshot --disable remote_plugin --disable skill_mcp_dependency_install
  --disable workspace_dependencies
  -c approval_policy="never" -c project_doc_max_bytes=0 -c skills.include_instructions=false
  -c shell_environment_policy.ignore_default_excludes=false --skip-git-repo-check
  -c default_permissions="vibe-review"
  -c permissions.vibe-review.filesystem={":root"="deny",":minimal"="read","<codex install>"="read",":workspace_roots"={"."="read"}}
  -
env: CODEX_HOME=<private empty dir>  CODEX_API_KEY
```

- **By default the reviewer's shell sees `CODEX_API_KEY`** (probe). With
  `ignore_default_excludes=false` it does not, and a search of `/proc/*/environ` for the key
  found nothing (probe, Linux). The setting is mandatory.
- `--skip-git-repo-check` is needed: a review of several worktrees starts in a directory that
  is not a git repository, and `codex exec` refuses it (probe).
- The install directory of `codex` must be readable, or the sandbox cannot start (probe). The
  engine resolves the binary through links: for an npm install it grants `node_modules/@openai`,
  otherwise the binary's own directory. It refuses a directory that is `HOME` or contains it.
- Pre-flight, once per run, no model: under the same profile `codex sandbox` must fail to read
  a canary outside the workspace, fail to write, and fail to open a connection. Otherwise the
  host is `could_not_run`. This covers machines without the sandbox. macOS is unverified.
- `git` inside the sandbox cannot reach the main repository's git directory. The brief already
  carries the diff.
- Permission profiles are documented as beta.
- A system codex config is refused: any entry in `/etc/codex` makes the host `could_not_run`,
  because no flag switches it off.

### OpenCode — three hold, the turn limit is replaced

| Capability | Result | How | Evidence |
|---|---|---|---|
| Tool restriction | **Holds, with two traps closed** | A `permission` block that denies `*` and allows `read`, `glob`, `grep`, at the **top level and** on the agent. The model saw exactly those three; a `bash` call failed; reading an outside path was denied. **But a symlink inside the directory that points outside it was read** — see "Symlinks" below. Trap 1: an unknown `--agent` falls back to the default agent with all tools — the top-level deny covers it. Trap 2: a repo's own `opencode.json` and `.opencode/` plugin apply by default — the plugin **ran** — so project config must be off | probe |
| Structured answer | **Holds** | `--format json`: the `text` parts of the last step | probe |
| Turn limit | **Missing; replaced** | `steps` is advice: with `steps: 3` the model kept its tools and made 20 calls. No flag. Replacement: the engine counts `step_start` events and kills at `limits.turns` | probe |
| No auto-loaded instructions | **Holds** | `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `…_CLAUDE_CODE=1`, `…_EXTERNAL_SKILLS=1`, `…_DEFAULT_PLUGINS=1`, `--pure`, and an empty `XDG_CONFIG_HOME` (the only thing that removed the global `AGENTS.md`) | probe |

Invocation, prompt on stdin: `opencode run --pure --agent vibe-review --format json`, with the
variables above and `OPENCODE_CONFIG_CONTENT` holding the agent and permissions.

- An unknown model hung until killed (probe). The deadline covers it.
- `~/.opencode` is not switched off by any variable. Its plugin did not run and its `AGENTS.md`
  did not load. Its `opencode.json` (MCP servers) is unverified.
- The docs site describes a 2.x line with a different permission format. The profile claims
  capabilities only for the versions probed (1.19.x); any other is `could_not_run`. Isolation rests
  on environment variables that a release could rename, and a repo plugin is code from the diff.

### droid — not claimable yet

| Capability | Result | How | Evidence |
|---|---|---|---|
| Tool restriction | **Holds** | `--only-tools Read,Grep,Glob,LS`: `--list-tools` shows exactly those four enabled | help, probe |
| Structured answer | **Probably** | `-o json` gives `result` and `is_error`; seen only on an auth failure | docs, probe (failure only) |
| Turn limit | **Missing** | `--max-turns` is an unknown option. An engine cap on `-o stream-json` events needs the event shape | help; replacement unverified |
| No auto-loaded instructions | **Partly** | `--require-folder-trust` skips the folder's `AGENTS.md`, skills, hooks and MCP. User-level files remain; an empty `HOME` should remove them | help; user level unverified |

A model call needs a valid Factory key, so no mock probe was possible. droid stays unclaimed
until one live run proves the rows above. That run costs money and is the owner's call.

### Claude (unchanged)

All four stay claimed. `--max-turns` is still accepted and still absent from `--help`.

## Design

**Symlinks.** The scratch copy recreates symlinks with any target (`scratch.rs` `copy_entry`),
and OpenCode follows them out (probe). After the digest check, the engine replaces every link
that resolves outside the scratch copy with a plain file that names the target. This applies to
every host. Claude denied the same link, a direct outside path and an outside `Grep` (probe,
2.1.358), so today's reviewer is not exposed by this.

**Profile.** `Profile` gains, in `host.rs`:

| Member | Purpose | Claude |
|---|---|---|
| `prepare(context)` | argv and variables for the child, files written for it; the context holds the working directory, private directory and resolved binary | today's argv |
| `answer(stdout)` | return the answer **text**; replaces the `host_id == "claude"` branch in `stage.rs`, and the retry prompt quotes this text, not the raw event stream | today's code |
| `is_step(line)` | count one step; `None` when the CLI limits turns itself | `None` |
| `preflight(context)` | prove the restriction holds before any model call | none |
| `stderr_refusals` | text on stderr that voids an answer, such as a fallback to another agent | empty |

A **step** is one `item.started` of a tool type for Codex and one `step_start` for OpenCode.
The same `limits.turns` (40) applies.

**Spawn.** `spawn.rs` gains set-variables, a per-line callback and a kill on the step cap. It
also starts each child in its own process group and kills the group: today only the direct
child is killed, so an npm wrapper's real binary would survive the cap or the deadline. A
capped agent is a failed answer (`turn limit reached`), so its stage cannot pass.

**Private directory.** One per agent, outside every agent's working directory — not under the
run's scratch directory, which is the working directory for several worktrees. Removed with the
agent. It holds `CODEX_HOME` or `XDG_CONFIG_HOME`.

**Claim rule.** The module comment changes from "a documented flag provides it" to "a documented
flag or the engine enforces it, and a probe saw it".

**Host inference.** Codex sets `CODEX_THREAD_ID` in its shell (probe): add it as a marker. When
markers of two hosts are present (one CLI started inside another), answer with the usage error
and ask for `--host`. OpenCode and droid markers are unverified; probe before adding.

**Models.** Claude keeps its tier names. Other hosts use their own default model. An isolated
config directory also drops a user's custom providers and default model.

**Credentials.** Slice 1 supports API keys only for Codex (`CODEX_API_KEY`). OpenCode keeps
`HOME`, so its stored login works; `XDG_DATA_HOME` must pass through. No provider key variable
passes in this slice (question 7).

**What does not change.** Stages, verifiers, the derived verdict, the run store, the exit codes,
`contracts/review.schema.json`.

## Review alignment: where spec, skills, orders and code disagree

| # | Disagreement | Evidence | Fix in this feature |
|---|---|---|---|
| 1 | The verify orders call `vibe-flow review --record` with no `--host`. In a session without the Claude marker that is a usage error (exit 2) | run against the real binary | Codex marker (above); the orders say "pass `--host` if asked" |
| 2 | On an unsupported host, `--record` writes a bound `human_needed` receipt. The Stop gate refuses it. The skills then say "record the verdict yourself"; a hand-written receipt without `run:` passes on the freshness rule alone. `gate.rs` says no caller supplies a verdict | run; `hook.rs` `review_binding_check`; `flow`, `quick` skills | Define the fallback once: when it applies, and that the receipt says `independent: false` (question 3) |
| 3 | "`else code-reviewer`" in the orders has no condition; the skills say "when no host can run headless", which is not the same as exit 3 | `flow`, `quick` orders | Same text as row 2 |
| 4 | `quick` exit verdict contradicts itself: "done" includes `gaps_found` and `human_needed`, the next paragraph routes both back to `quick.fix` | `quick/SKILL.md` § Exit verdict | Done means `passed`, or the fallback of row 2; the other two route back |
| 5 | The `flow` feature arc says the verify review is `superpowers:requesting-code-review` and checks the `## Context` rules. The verify section and orders use `vibe-flow review`, which never resolves those links | `flow/SKILL.md`, `stage.rs` `resolve_requirements`, D56 | Prose names `vibe-flow review`. The engine loads the cited rules with `git show` at the branch point and gives them to S-1. The reviewer must not read them from the change, which could weaken its own rule |
| 6 | The `review` skill names `vibe-flow review` but no flags, exit codes or fallback | `review/SKILL.md` | Short "Running it" section outside the fences |
| 7 | `spec/feature.md` "Verified against plan" never mentions a review; requirement 8 asks for one on every code change | `spec/feature.md` § Lifecycle | One line pointing at `vibe review` |
| 8 | `flow-review.md` says the verify orders use `review start` and `fetch`; only the skill prose does | `flow/SKILL.md` orders | Correct the note |
| 9 | `flow-headless-review.md` says "Nothing here exists yet" and describes another finding format; a different engine shipped | the note vs `flow-review.md` | Add a status line pointing at `flow-review.md`; retiring it is strategy's |
| 10 | `host.rs` cites `flow/reference/host-surfaces.json`, which no longer exists | `git ls-files` | Correct the comment |

Direct requests outside a flow get no review instruction in the shipped `AGENTS.md` block. The
approved [M2 design](2026-12-23-do-it-anywhere-design.md) fixes that; it is not repeated here.

No skill is renamed or restructured.

## Out of scope

Outside review services. Skill renames or restructuring. An OS sandbox for Claude or OpenCode.
Hermes and OMP profiles. Picking a reviewer host different from the builder's automatically.
`vibe task review`. The M2 changes to `--record` and docs-only skipping (#272).

## Proof

- Fake-host tests per profile: argv, environment, answer parsing, step cap, group kill,
  symlink replacement, pre-flight refusal.
- One canary probe per CLI against a mock model, kept as an ignored test: no canary reaches the
  request, only the allowed tools are offered.
- One live review of a real change per CLI, run by the owner. The existing
  `host_live_smoke_*` tests only check exit 0 on "Reply OK" and prove no capability.

## Open questions (answered at approval: the recommendation in each row)

| # | Question | Recommendation |
|---|---|---|
| 1 | Is the reading right: other CLIs, not Copilot or CodeRabbit? | Yes. Take services as a separate feature if wanted |
| 2 | Is an engine-enforced step cap an acceptable turn limit for Codex and OpenCode? | Yes (approach A). B weakens every host |
| 3 | May a self-recorded fallback verdict still cross the ship gate? | Yes, **only** when no host can run (a capability gap), never after a timeout, login or pre-flight failure. `independent: false` is text shown at the gate; no code reads it, and the Stop hook already accepts an unbound receipt. Refusing it blocks ship on every unsupported host |
| 4 | Codex with a ChatGPT login and no API key? | API key first. Add the stored login later, after a live check that a token refresh in a private `CODEX_HOME` cannot break the real login |
| 5 | droid: spend a live run to verify it? | **Owner: droid is probably the least important.** It stays out of the plan; Codex and OpenCode ship first |
| 6 | Order against M2 (`cmd/review.rs` changes in #272)? | Let #272 land first; this work sits mainly in `host.rs`, `spawn.rs` and `stage.rs` |
| 7 | OpenCode's model and keys under an isolated config? | Stored login only, no key variables, no model setting. Add a per-host model setting when someone needs it |
