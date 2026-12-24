# More review providers — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-24, with the design's recommended answers. #272 was
still open at approval, so this work merges it in when it lands.

**Goal:** `vibe review` runs on Codex and OpenCode, and the spec, skills, orders and code agree
about review.

**Architecture:** Each host profile says how to start its CLI, how to read its answer, how to
count its steps and how to prove its sandbox. The engine adds what a CLI lacks: a step cap, a
process-group kill and a scratch copy without escaping symlinks.

**Tech Stack:** Rust 1.88 workspace, no new dependencies, Markdown skills, the shell fake host.

**Spec:** [design](../specs/2026-12-24-review-providers-design.md)

## Global Constraints

- No new dependency (D19). No paid model call in tests.
- A capability is claimed only when a flag or the engine enforces it and a probe saw it.
- A host that cannot prove it is safe is `could_not_run` before any model call.
- Versions: codex probed 0.180.0; OpenCode claimed for `1.19.x` only.
- `limits.turns` default stays 40. Exit codes and `contracts/review.schema.json` do not change.
- No skill is renamed or restructured.
- Work starts after #272 lands, or rebases on it (`cmd/review.rs`).
- Every task: failing test first, then code, then `bash tests/run.sh` green, then commit. Test
  names start `review_providers_<task>_`.

## Review Focus

- A symlink chain, a relative `../..` link, or a link to a directory that leaves the scratch copy.
- A CLI newer than the probed one that renames a flag or variable: the run must not proceed open.
- A child that ignores the kill and leaves a grandchild holding stdout: the run must still end.
- A review of two worktrees: private directories stay unreadable to every agent.
- Two host markers set at once: a usage error naming `--host`, never a silent pick.

---

### Task 1: Spawn — variables, step cap, group kill

**Files:** `crates/vibe-flow/src/review/spawn.rs`; test `crates/vibe-flow/tests/review_host.rs`,
`tests/support/fakehost`.

**Produces:** `SpawnRequest { set_env: Vec<(String, String)>, step_cap: Option<StepCap>, .. }`,
`StepCap { max: u64, is_step: fn(&str) -> bool }`, `SpawnError::StepLimit(u64)`.

- [ ] Tests: `set_env` reaches the child; a fake host printing 41 step lines with `max: 40`
  returns `StepLimit(40)`; 40 lines succeed; a fake host that forks a `sleep` child leaves no
  process after a cap and after a deadline; `GITHUB_TOKEN` in `set_env` is still refused.
- [ ] Implement: start with `CommandExt::process_group(0)`, kill the group (`kill -KILL -<pgid>`,
  only while the child is unreaped), read stdout by lines.
- [ ] Note in the doc comment: a terminal Ctrl-C no longer reaches the group; forward it or
  rely on the deadline. Test the chosen behaviour.

### Task 2: Scratch — no symlink leaves the copy

**Files:** `crates/vibe-flow/src/review/scratch.rs`; test `tests/review_scratch.rs`.

**Produces:** `fn neutralise_links(root: &Path) -> Result<Vec<String>, String>` (paths replaced),
called in `fill` **after** the digest comparison.

- [ ] Tests: absolute, `../..`, chained and directory links leaving the copy become plain files
  holding `symlink to <target> (not followed by review)`; a link inside the copy stays; the
  digest check still passes; the live tree is untouched.
- [ ] Implement with canonical paths; a dangling or looping link is replaced too.

### Task 3: Profile interface, Claude unchanged

**Files:** `review/host.rs`, `review/stage.rs` (`unwrap_answer`, `ask`, `tier`); test
`tests/review_host.rs`.

**Produces:**

```rust
pub struct RunContext<'a> { pub cwd: &'a Path, pub private: &'a Path, pub binary: &'a Path,
    pub model: Option<&'a str>, pub turns: u64, pub env: &'a dyn Env }
pub struct Prepared { pub args: Vec<String>, pub set_env: Vec<(String, String)> }
// Profile fields
prepare: fn(&RunContext) -> Result<Prepared, String>,
answer: fn(stdout: &str) -> Result<String, String>,
is_step: Option<fn(&str) -> bool>,
preflight: Option<fn(&RunContext) -> Result<(), String>>,
```

- [ ] Tests: the pinned Claude argv is byte-identical; a retry prompt quotes the answer text,
  not the raw stream; a failing `preflight` gives `could_not_run` and starts no model process;
  the private directory is outside every agent cwd (one and two worktrees) and is gone after.
- [ ] Implement; `preflight` runs once per run; `unwrap_answer` loses its `host_id` branch.

### Task 4: Codex profile

**Files:** `review/host.rs`; test `tests/review_host.rs`, `tests/support/fakehost`.

**Consumes:** tasks 1–3.

- [ ] Tests: argv equals the design's invocation, `--skip-git-repo-check` and
  `ignore_default_excludes=false` included; `CODEX_HOME` is the private directory; only
  `CODEX_API_KEY` passes; missing key → `could_not_run` naming it; the answer is the last
  `agent_message`; a `turn.failed` is a failed answer; an `item` of type `error` alone is not;
  `is_step` counts `item.started` tool items, not `agent_message` or `reasoning`.
- [ ] Tests for the install grant: npm layout grants `node_modules/@openai`; a binary in
  `$HOME` itself, or a parent of `$HOME`, is refused.
- [ ] Tests for pre-flight with a fake `codex sandbox`: readable canary, writable workspace or
  open connection → `could_not_run`.
- [ ] Implement; claim all four capabilities; marker `CODEX_THREAD_ID`; two hosts' markers →
  `ResolveError::Undetermined`; `verified_against: "codex 0.180.0 …"`.
- [ ] Ignored test `review_providers_4_canary`: real `codex`, local mock model. No canary
  reaches the request; a read outside, a write and `env | grep CODEX_API_KEY` all fail.
- [ ] Docs: `README.md`, `review/README.md`, `docs/spec/tech/flow-review.md` § Hosts.

### Task 5: S-1 gets the cited rules from the branch point

**Files:** `review/stage.rs` (`resolve_requirements`), `review/brief.rs`; `review/SKILL.md`
(`vibe:review:stage-s1`); test `tests/review_brief.rs`.

**Produces:** `pub fn cited_rules(root: &Path, branch_point: &str, requirements: &str) -> String`.

- [ ] Tests: a `## Context` link to a decision appears in the S-1 brief with its branch-point
  text; a change that edits that decision does not alter the brief; a link outside the spec
  root or to a missing file is listed as skipped; the text stays inside the line caps.
- [ ] Implement with `git show <branch_point>:<path>`; extend the S-1 fence by one sentence.

### Task 6: Skills, orders and notes agree

**Files:** `flow/SKILL.md`, `quick/SKILL.md`, `review/SKILL.md` (outside fences),
`spec/feature.md`, `docs/spec/tech/flow-review.md`, `docs/spec/tech/flow-headless-review.md`,
`review/host.rs` line 1; test `tests/skills/cases/docs.sh`.

- [ ] Tests: `flow` and `quick` state one identical fallback sentence; no skill says `done`
  includes `gaps_found`; `review/SKILL.md` lists every flag in `cmd/review.rs` `USAGE` and the
  four exit codes; no Rust file cites a path `git ls-files` lacks.
- [ ] Fix rows 1–4 and 6–10 of the design's alignment table. The fallback sentence:
  `Fallback only when vibe review says the host cannot enforce a capability, or no host is
  named: review with code-reviewer (opus), write the receipt without run:, and state
  independent: false at the gate. Any other failure is not a verdict.`
- [ ] Run the eval baseline comparison (requirement 10) before release, or record that it is
  still open. It needs paid model calls: the owner runs it.
- [ ] `vibe-spec validate --strict`.

Open for the owner: the eval baseline comparison has not been run.

### Task 7: OpenCode profile

**Files:** `review/host.rs`; test `tests/review_host.rs`, `tests/support/fakehost`.

**Consumes:** tasks 1–3.

- [ ] Tests: argv `run --pure --agent vibe-review --format json`; `OPENCODE_CONFIG_CONTENT`
  denies `*` at the top level and on the agent and allows only `read`, `glob`, `grep`; the four
  `OPENCODE_DISABLE_*` variables of the design; `XDG_CONFIG_HOME` private; `XDG_DATA_HOME`
  passes; version outside `1.19.` → `could_not_run`; stderr "Falling back to default agent" →
  failed answer; the answer is the last step's `text`; `is_step` counts `step_start`.
- [ ] Implement and claim all four.
- [ ] Ignored test `review_providers_7_canary`: repo plugin does not run, no canary reaches the
  request, only three tools offered, a symlinked outside file is not readable.
- [ ] Probe OpenCode's session marker, and whether `~/.opencode/opencode.json` or a `read` call
  starts a server, formatter or MCP process. A started process from repo content blocks the
  claim.
- [ ] Docs as in task 4.

## Not planned: droid

It stays unclaimed until one live run with a Factory key proves the event shape, the user-level
isolation and a countable step (design question 5). Plan it then.
