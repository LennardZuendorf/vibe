# Doctor flags the retired skill name: plan

**Spec:** `docs/superpowers/specs/2026-12-30-doctor-retired-name-design.md`

**Goal:** `vibe doctor` gives one `retired-skill-name` warning when the store's `AGENTS.md` contains `vibe-root` as a whole word.

**Where:** branch `claude/doctor-retired-name`, made from `claude/task-end-to-end` (#307). Pass `--base origin/claude/task-end-to-end` to `simplify`, `review` and `compound`. The PR text says: merge #307 first, then point this PR at `main`.

**Approved:** 2026-12-30 "get a review on the plan, do the changes based on your recommendations. When approved by the reviewer work through the full plan end to end using sol subagents and present me with a finished, reviewed and fixed PR that is green and ready to be merged" (relayed word for word by the coordinating session; the user's answer to its question about `task-flow`, whose plan contains this change as option A and one small extra PR. The plan reviewer approved this plan first. No "Sol" model exists here: the builder is Sonnet, reviewers are Opus.)

**Out of scope:** other files, other retired names, an automatic fix, `docs/spec/**` (the wrap-up writes the shape changes).

### Task 1: The `retired-skill-name` warning

**Files:** `crates/vibe/src/cmd/doctor/checks.rs`, `crates/vibe/tests/cmd_doctor.rs`, `CHANGELOG.md`

- [x] **Step 1: Failing tests** in `cmd_doctor.rs`. Use `fixture(..)`, `fx.home.write(".config/vibe/AGENTS.md", ..)`, `fx.doctor(..)`, `findings` and `findings_text`.
  - `doctor_warns_once_about_the_retired_skill_name`: the file is `"# Global rules\n\nLoad `vibe-root` first.\nThen vibe-root again.\n"`. With `--claude --codex` there is exactly one `retired-skill-name` finding, severity `warning`, host `None`, exit code 0. Its message contains the file's path followed by `:3`, and `` write `vibe` ``. The file's bytes are the same afterwards.
  - `doctor_ignores_text_without_the_retired_skill_name`: no finding for the fixture's own file, for `"Load vibe first.\n"`, for each longer word `my-vibe-root`, `vibe-root-old`, `vibe-roots`, `vibe-root_2`, `_vibe-root`, `xvibe-root`, `vibe-root2`, `évibe-root`, for a missing file, and for a file that is not UTF-8.
  - `doctor_finds_the_retired_skill_name_after_a_longer_word`: `"my-vibe-root and vibe-root.\n"` gives one finding at line 1; so does `"vibe-root"` as the whole file.
- [x] **Step 2: See the first and third test fail** because the finding is absent. The second passes already: after step 3, replace the whole-word test with a plain `contains`, see the second fail, and restore it.
- [x] **Step 3: Implement** `fn retired_name_check(c: &Inputs, o: &mut Out)` in the store section of `checks.rs`, called in `check()` directly after the host loop. Read with `fs::read_to_string`; an error returns. A word character is `char::is_alphanumeric()`, `-` or `_`. Check every match in a line, not only the first. Message: `{file}:{line}: the skill \`vibe-root\` is now called \`vibe\` — write \`vibe\` instead`. Use `o.add(.., Severity::Warning, None, ..)` and write the dash as `\u{2014}`, like its neighbours.
- [x] **Step 4: Changelog.** Under `[Unreleased]`, `### Added`: "`vibe doctor` warns once (`retired-skill-name`) when the store's `AGENTS.md` still names the skill `vibe-root`, with the file and the line. It never edits the file."

Check: `env -u CLAUDE_PROJECT_DIR cargo test --locked -p vibe --test cmd_doctor`, then `bash scripts/check.sh lint`.

## Done when

- [x] `bash scripts/check.sh check --base origin/claude/task-end-to-end` passes. CI runs its parts as jobs: `spec`, `lint`, `test`, `test (macos)`, `e2e` and `ci` are green on `30ebc94` (#308). On the build machine `spec` and `test` pass (3189 Rust tests, 0 failed, and every script suite). `lint` and `e2e` fail there without this change too: shellcheck 0.9.0 flags the untouched `tests/install-bootstrap.sh`, and `eval/probe` fails the same two lines with a `vibe` built from the base commit.

The two shape changes are written in `feature.compound`, after the review. `vibe flow compound` checks them.
