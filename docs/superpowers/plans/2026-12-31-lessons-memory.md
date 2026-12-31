# Lessons Memory Implementation Plan (stage 1)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lessons live in topic files, in one of three places, and `vibe memory` records, looks up and cleans them.

**Architecture:** `vibe-spec` gets one `memory` module (parse, place, lookup, record, cleanup) used by the `vibe memory` CLI and two MCP tools. Path matching reuses the spec engine's `vibe_core::scope`. A tenth skill, `memory`, owns the instructions.

**Tech Stack:** Rust workspace (`vibe-core`, `vibe-spec`, `vibe-flow`, `vibe`), Markdown skills, JSON policy data.

**Spec:** `docs/superpowers/specs/2026-12-28-compound-knowledge-design.md`

Stage 1 only. Injection (stage 2), the shared wrap-up and the recall eval (stage 3) are out.

## Dependency on the spec engine

`docs/superpowers/plans/2026-12-31-spec-engine.md` comes first (design, "Order"). **Its code is not on this branch** at the time of writing (`973fcd2f`): there is no `crates/vibe-core/src/scope.rs` and no `vibe spec tidy`.

| Stage 1 needs | From | Used by |
|---|---|---|
| `Frontmatter::paths(&self, key) -> Vec<String>` (list, or one comma line) | spec-engine Task 1 | Task 5 |
| `vibe_core::scope::covers(entry: &str, path: &str) -> Option<Rank>`, `Rank` ordered smaller-first | spec-engine Task 2 | Tasks 5, 7 |
| MCP `AGENT` list already holding `spec_for` (merge order only) | spec-engine Task 2 | Task 9 |

- Tasks 1–4, 10 and 11 need nothing from it and can be built now.
- Tasks 5–9 start after spec-engine Tasks 1 and 2 are on the branch. Check: `grep -n "pub fn covers" crates/vibe-core/src/scope.rs` prints one line. Do not write a second matcher.
- Spec-engine Tasks 3–5 are not needed. Its Task 5 changes `flow/content/policy.json` too; Task 3 here only extends existing `match` lists, so rule counts do not change.

## Global Constraints

- No new dependencies.
- Topic files: `lessons/<topic>.md`, at most 8, no folders inside `lessons/`. Frontmatter: `type: lessons`, `description`, `applies`, `updated`. `lessons.md` applies everywhere.
- Entry: `### Title`; `**Rule:**` (required, at most 300 characters); optional `**Applies:**`, `**When:**`, `**Agents:**`, `**Level:**` (`hint` default, `must`), `**Source:**`, `**Pinned-by:**`; `Pattern`, `Tags`, `Date` stay. Unknown fields warn and are ignored. Id = heading slug.
- Places: spec root in the checkout; a global-first project's spec root in the store; a repository without a vibe spec uses `<store>/memory/<repo-key>/` and nothing is written into the repository. `<store>` = `$VIBE_STORE`, else `~/.config/vibe`. No `--store` flag.
- Lookup: `must` before `hint`, closest path entry, newest, id. At most 5 lessons and 1,500 characters; a `must` is never cut.
- `vibe spec lessons-for` keeps working, with the same JSON fields.
- Write each test first and see it fail for its own reason. No tests that pin docs wording. No paid eval runs.
- Add a `CHANGELOG.md` entry under `## [Unreleased]` in the task that changes behaviour. Set `updated:` on every spec note you change.

## Review Focus

1. A queried path is absolute: under the project root it is stripped; outside it the command exits 2 and matches nothing (Task 5).
2. `### ` inside an HTML comment or a code fence is not a lesson (Task 1).
3. A topic such as `../x` or `a/b` is refused before any file is written (Task 6).
4. A linked worktree of a guest repository reads the same store folder as the main checkout (Task 4).
5. A file with CRLF line ends or no final newline keeps every other entry byte-exact after `retire` (Task 8).

---

### Task 1: Read topic files and the new entry fields

**Files:**
- Create: `crates/vibe-spec/src/memory.rs`, `crates/vibe-spec/tests/memory.rs`
- Modify: `crates/vibe-spec/src/{lib,lessons,api,cli}.rs`, `crates/vibe-spec/tests/lessons.rs`, `CHANGELOG.md`

**Interfaces:**
- Produces: `pub enum Level { Hint, Must }`; `pub struct Entry { id: String, title: String, rule: Option<String>, applies: Vec<String>, when: Option<String>, agents: Vec<String>, level: Level, tags: Vec<String>, pinned: bool, date: Option<String>, unknown: Vec<String>, file: String, block: std::ops::Range<usize> }`; `pub fn parse(file: &str, text: &[u8]) -> Vec<Entry>` (file is `lessons.md` or `lessons/<topic>.md`); `pub fn read_dir(dir: &Path) -> Vec<Entry>` (`lessons.md`, then topic files by name). `applies` holds the entry's own field only.

- [ ] **Step 1: Write the failing tests.**
  - In `tests/lessons.rs`, `a_tag_is_found_in_a_topic_file`: a lesson tagged `rust` only in `lessons/rust.md`; `lessons-for rust` exits 0 and prints its title, and the output holds no `type: lessons`.
  - In `tests/memory.rs`, `entry_fields_are_read`: `**Level:** must`, `**Agents:** a, b`, `**Colour:** red` give `level == Level::Must`, `agents == ["a","b"]`, `unknown == ["Colour"]`; a tag-less entry is valid; `id` of `### Quote it, always` is `quote-it-always`.
  - `commented_and_fenced_headings_are_not_lessons` (Review Focus 2): one real entry plus `<!--\n### No\n-->` and a fenced `### No` gives `len() == 1`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test lessons --test memory` — the new tests fail.
- [ ] **Step 3: Implement.** `lessons.rs` takes its input from `lessons.md` plus `lessons/*.md` (strip each frontmatter, end each file with a newline) on all three paths: CLI, `--json` and `SpecRequest::Lessons` in `api.rs`, plus the managed-root read in `cli.rs`.
- [ ] **Step 4: Run** the same command — pass. The `behaviour` test of `vibe-spec` passes unchanged: `cargo test -p vibe-spec --test behaviour`.
- [ ] **Step 5: Commit** `feat(spec): read lesson topic files`.

### Task 2: Validate topic files

**Files:**
- Modify: `crates/vibe-spec/src/{layered,validate}.rs`, `crates/vibe-spec/tests/{layered,validate}.rs`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `memory::parse`.
- Produces: `layered::place(&["lessons", "<t>.md"]) == Place::Lessons`.

- [ ] **Step 1: Write the failing tests.**
  - `tests/layered.rs`, `a_topic_file_is_a_lessons_file`: a 250-line `lessons/rust.md` gives no layout or size finding.
  - `tests/validate.rs`: `nine_topic_files_fail` and `a_folder_in_lessons_fails` (errors); `a_lesson_without_a_rule_warns` (warning naming title and file); `a_lesson_without_tags_is_clean`; `an_unknown_field_warns`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test layered --test validate` — they fail.
- [ ] **Step 3: Implement.** Replace the `sf16` missing-Tags warning with the missing-Rule and unknown-field warnings, over every lessons file. Use the next free codes for the two new errors.
- [ ] **Step 4: Run** the same command, then `vibe spec validate --strict` with the built binary (`cargo run -q -p vibe -- spec validate --strict`) — 0 errors 0 warnings.
- [ ] **Step 5: Commit** `feat(spec): validate lesson topic files`.

### Task 3: Guards and digest cover topic files

**Files:**
- Modify: `flow/content/policy.json`, `crates/vibe-flow/src/{hook,active_rules}.rs`, `crates/vibe-flow/tests/{policy,cli}.rs`, `AGENTS.md` (rendered blocks only), `CHANGELOG.md`

- [ ] **Step 1: Write the failing tests.**
  - `tests/policy.rs`, `topic_files_follow_the_lessons_rule`: `docs/spec/lessons/x.md` and `.spec/lessons/x.md` are blocked in `feature.impl`, allowed in `feature.compound`.
  - `hook.rs` tests, `the_sniffer_guards_topic_files`: `echo x >> docs/spec/lessons/rust.md` outside the allowed states is reported.
  - `tests/cli.rs`, `the_digest_includes_topic_lessons`: a lesson only in `lessons/rust.md` appears in `render active-rules`.
- [ ] **Step 2: Run** `cargo test -p vibe-flow topic` — all three fail.
- [ ] **Step 3: Implement.** Add `docs/spec/lessons/*` and `.spec/lessons/*` to the two existing rules' `match`; extend the sniffer's lessons needles to the folders; `lessons_text` reads the topic files after `lessons.md`. State orders need no change: they call `lessons-for` (Task 1).
- [ ] **Step 4: Run** `cargo test -p vibe-flow` — pass. Then `cargo run -q -p vibe -- flow render agents-md --write` and keep only changes to managed blocks.
- [ ] **Step 5: Commit** `feat(flow): guard and digest lesson topic files`.

### Task 4: The three places

**Files:**
- Modify: `crates/vibe-spec/src/{memory,registry}.rs`, `crates/vibe-spec/tests/memory.rs`

**Interfaces:**
- Consumes: `root::discover`, `registry::{store_root, canonical_remote, origin_alias}`, `context::common_dir`.
- Produces: `pub struct Home { dir: PathBuf, project_root: PathBuf, place: PlaceKind }`, `pub enum PlaceKind { Checkout, StoreSpec, Guest }`, `pub fn home(cwd: &Path, env: &vibe_core::dirs::Env) -> Result<Home, SpecError>` (adapt the env type to what `discover` takes). Guest `dir` = `<store>/memory/<key>`, `key` = canonical remote, else git common directory, else folder path, with `%` written `%25` and `/` written `%2F`.

- [ ] **Step 1: Write the failing tests:** `a_repo_with_a_spec_uses_its_spec_root`; `a_global_first_project_uses_the_store_spec_root`; `a_guest_repo_uses_the_store_by_remote` (ssh and https forms of one remote give one folder); `a_worktree_shares_the_guest_folder` (no remote; Review Focus 4); `outside_git_the_folder_path_is_the_key`. Each sets `VIBE_STORE` to a temporary folder.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test memory` — fails to compile on `home`.
- [ ] **Step 3: Implement `home`** as above. It creates no directory.
- [ ] **Step 4: Run** the same command — pass.
- [ ] **Step 5: Commit** `feat(spec): resolve where lessons live`.

### Task 5: `vibe memory for`

**Files:**
- Create: `crates/vibe/src/cmd/memory.rs`
- Modify: `crates/vibe-spec/src/{memory,cli}.rs`, `crates/vibe/src/{main.rs,cmd/mod.rs}`, `crates/vibe-spec/tests/memory.rs`, `crates/vibe/tests/cli_surface.rs`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `scope::{covers, Rank}`, `Frontmatter::paths`, `home`, `read_dir`.
- Produces: `vibe memory <sub> …` forwards to `vibe_spec::run_process` as `vibe-spec memory <sub> …`; `pub struct Query { paths: Vec<String>, state: Option<String>, agent: Option<String>, topic: Option<String> }`; `pub fn lookup(home: &Home, q: &Query) -> Result<Vec<Entry>, SpecError>`; `--json` gives `{"v":1,"lessons":[{"id","title","rule","level","file"}]}`.

Selection: an entry's match list is its `**Applies:**`, else its topic file's `applies`; an entry in `lessons.md` with neither always matches. With paths, keep entries that cover one. `--state s` keeps entries tagged `s`. `--agent a` drops entries whose `Agents` is non-empty and lacks `a`. `--topic t` keeps that file. `--task <feature> <n>` adds the backticked paths of task `<n>`'s `**Files:**` block in that feature's plan (parser: `crates/vibe-spec/src/tasks.rs`), with `:line` suffixes removed.

- [ ] **Step 1: Write the failing tests:** `must_comes_first_then_closest_then_newest_then_id`; `an_entry_applies_overrides_its_file`; `at_most_five_and_1500_characters`; `a_must_is_never_cut` (six `must` entries give six); `an_absolute_path_is_made_relative` and `a_path_outside_the_project_exits_2` (Review Focus 1); `a_path_that_does_not_exist_still_matches`; `agent_and_topic_filter`; `task_paths_select_lessons`; in `cli_surface.rs`, `vibe_memory_for_is_a_command`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test memory && cargo test -p vibe --test cli_surface` — they fail.
- [ ] **Step 3: Implement.** Ranking uses the smallest `Rank` over the entry's list and the queried paths.
- [ ] **Step 4: Run** the same commands, plus `cargo test -p vibe --test docs_truth` — pass.
- [ ] **Step 5: Commit** `feat(cli): add vibe memory for`.

### Task 6: `vibe memory learn`

**Files:**
- Modify: `crates/vibe-spec/src/memory.rs`, `crates/vibe-spec/tests/memory.rs`, `CHANGELOG.md`

**Interfaces:**
- Produces: `vibe memory learn "<text>" [--topic <t> [--description <d>]] [--applies <a,b>] [--now]`; `pub fn learn(home: &Home, note: &Note) -> Result<Saved, SpecError>`, `pub enum Saved { Lesson { id, file }, Candidate { path } }`. Title = first line, cut at a word within 60 characters; `**Rule:**` = the text on one line; `**Date:**` = today.

Inside a flow (`<project_root>/.vibe/run/flow/state.json` exists with a flow other than idle): append `{"v":1,"text","applies","topic","updated"}` to `.vibe/run/flow/candidates.jsonl` and print that path. Nothing consumes it before stage 3, so the skill (Task 10) tells the agent to write listed candidates at the wrap-up with `learn --now`, which saves directly.

- [ ] **Step 1: Write the failing tests:** `learn_appends_an_entry_that_for_returns`; `a_guest_repo_stays_clean` (`git status --porcelain` empty, file under `VIBE_STORE`); `a_new_topic_file_gets_frontmatter`; `a_bad_topic_is_refused` (`../x`, `a/b`, a ninth topic; exit 2, no file; Review Focus 3); `text_over_300_characters_is_refused`; `a_duplicate_id_is_refused`; `inside_a_flow_a_candidate_is_recorded`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test memory` — they fail.
- [ ] **Step 3: Implement.** Topic names match `[a-z0-9][a-z0-9-]*`.
- [ ] **Step 4: Run** the same command — pass.
- [ ] **Step 5: Commit** `feat(cli): add vibe memory learn`.

### Task 7: `vibe memory tidy`

**Files:**
- Modify: `crates/vibe-spec/src/memory.rs`, `crates/vibe-spec/tests/memory.rs`, `CHANGELOG.md`

**Interfaces:**
- Produces: `vibe memory tidy [--json]`, read-only, exit 0; `{"v":1,"findings":[{"kind","ids","file","detail"}]}` with `kind` one of `duplicate` (same id, or same rule ignoring case and spacing), `dead_glob` (an `applies` entry covering no path of `git ls-files -z`; skipped outside Git), `no_match` (topic entry with no `applies` of its own or its file's), `long_rule` (over 300 characters), `small_topic` (topic file with fewer than 2 entries).

- [ ] **Step 1: Write the failing test** `tidy_reports_each_kind_and_changes_nothing`: one fixture per kind; asserts the five kinds and that every file's bytes are unchanged.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test memory tidy` — fails.
- [ ] **Step 3: Implement.** If spec-engine Task 3 is present, reuse its tracked-file listing from `tidy.rs`.
- [ ] **Step 4: Run** the same command — pass.
- [ ] **Step 5: Commit** `feat(cli): add vibe memory tidy`.

### Task 8: Apply cleanup: `move`, `merge`, `retire`

**Files:**
- Modify: `crates/vibe-spec/src/memory.rs`, `crates/vibe-spec/tests/memory.rs`, `CHANGELOG.md`

**Interfaces:**
- Produces: `vibe memory move <id> <topic> [--description <d>]` (topic `lessons` means `lessons.md`); `vibe memory merge <id> <into-id>` (removes `<id>`, keeps `<into-id>`'s text, unions `Tags` and `Applies`); `vibe memory retire <id>`.

Guard: in a checkout, refuse when `git status --porcelain` is not empty, so each step is committed before the next. In the store there is no guard; copy each changed file to `<file>.bak` first. An unknown or ambiguous id exits 1.

- [ ] **Step 1: Write the failing tests:** `retire_removes_one_block_only` (CRLF, no final newline; Review Focus 5); `move_keeps_the_entry_bytes`; `merge_unions_tags_and_applies`; `a_dirty_tree_is_refused`; `the_store_keeps_a_bak_file`; `an_ambiguous_id_is_refused`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test memory` — they fail.
- [ ] **Step 3: Implement** by splicing `Entry::block`; write through a temporary file and rename.
- [ ] **Step 4: Run** the same command — pass.
- [ ] **Step 5: Commit** `feat(cli): apply lesson cleanup`.

### Task 9: MCP `memory_for` and `memory_learn`

**Files:**
- Modify: `crates/vibe-spec/src/{api.rs,mcp.rs,mcp/schema.rs,mcp/about.rs}`, `crates/vibe-spec/tests/mcp.rs`, `crates/vibe/tests/{spec_mcp,contracts}.rs`, `contracts/`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `lookup`, `learn`.
- Produces: `memory_for {paths?, state?, agent?, topic?}` (read-only) and `memory_learn {text, topic?, applies?}`, both in the `AGENT` set, answering the CLI `--json` shapes.

- [ ] **Step 1: Write the failing tests:** update the listed-names assertions to include both tools; add `memory_learn_then_memory_for_round_trips`.
- [ ] **Step 2: Run** `cargo test -p vibe-spec --test mcp` — fails.
- [ ] **Step 3: Implement**, mirroring `spec_lessons`; add each contract file the way the existing tools have one (`crates/vibe/tests/contracts.rs` names the required ones).
- [ ] **Step 4: Run** `cargo test -p vibe-spec --test mcp && cargo test -p vibe --test spec_mcp --test contracts` — pass.
- [ ] **Step 5: Commit** `feat(mcp): add memory tools`.

### Task 10: The `memory` skill

**Files:**
- Create: `memory/SKILL.md`
- Modify: `crates/vibe/build.rs` (`SKILLS`), `crates/vibe/src/cmd/install.rs` (`TOOLKIT_DIRS`), `crates/vibe/src/cmd/doctor/checks.rs`, `crates/vibe-flow/tests/review_prose.rs`, `crates/vibe/tests/payload.rs`, `scripts/{changes.sh,changes.test.sh}`, `.agents/skills/` and `.claude/skills/` links as the other skills have them, `spec/{SKILL.md,strategy.md,README.md}`, `flow/SKILL.md`, `quick/SKILL.md`, `strategy/SKILL.md`, `tasks/SKILL.md`, `review/SKILL.md`, `vibe/SKILL.md`, `CHANGELOG.md`

The skill owns the entry format, lookup, capture, compound, cleanup (run `tidy`, propose, one approval, apply one command at a time and commit each) candidate write-up, and the one-line notice at wrap-up when `tidy` has findings. `spec` drops the lesson format and points to it; its `## Lessons` section moves. `flow`, `quick`, `strategy`, `task` and `review` name the `vibe memory` commands and load no second skill (D68). `vibe` routes "remember this" and "clean up the lessons" to `memory`. The design says "ninth skill"; it is the tenth.

- [ ] **Step 1: Write the failing tests:** add `memory` to the skill lists in `payload.rs`; add `row memory/SKILL.md 'test e2e'` to `changes.test.sh`.
- [ ] **Step 2: Run** `cargo test -p vibe --test payload; bash scripts/changes.test.sh` — both fail.
- [ ] **Step 3: Write the skill, add it to every list above, add `memory/*` to the skill rule in `changes.sh`, and edit the pointers.**
- [ ] **Step 4: Run** `bash scripts/check.sh check` — pass.
- [ ] **Step 5: Commit** `feat(skills): add the memory skill`.

### Task 11: Migrate this repository's lessons

**Files:**
- Modify: `docs/spec/lessons.md`, `CHANGELOG.md`
- Create: `docs/spec/lessons/<topic>.md` (at most 8)

72 entries today (the design counted 71). Lessons writes need an allowed flow state (`setup.apply` or `feature.compound`); the root moves the cursor, not the worker.

- [ ] **Step 1: Write the check first:** `grep -h '^### ' docs/spec/lessons.md | sort > "$TMPDIR/before"`.
- [ ] **Step 2: Propose the assignment** (title → topic, each topic's `applies`, and the new wording of the one rule over 300 characters, "A guard is only as strong as the capability it bans") and get the user's approval.
- [ ] **Step 3: Move the entries** without other text changes. Keep in `lessons.md` only those that apply everywhere.
- [ ] **Step 4: Run** `grep -h '^### ' docs/spec/lessons.md docs/spec/lessons/*.md | sort | diff "$TMPDIR/before" -` (empty), `cargo run -q -p vibe -- spec validate --strict` (0 errors 0 warnings) and, after Task 7, `vibe memory tidy` built from this branch (no `long_rule`, `no_match` or `dead_glob`).
- [ ] **Step 5: Commit** `docs(spec): split lessons into topics`.
