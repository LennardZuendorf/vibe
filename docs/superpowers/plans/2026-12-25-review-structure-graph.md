# Review Summary and PR Diagram Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `vibe flow review` says what the change does, draws its flow on request (`--diagram`), and prints a pull request section for it (`pr-section`).

**Architecture:** The S-2 and S-1 reviewers return optional data beside `findings`. A new `review/summary.rs` owns that data: types, lenient parsing, limits, cleaning, Mermaid drawing and the report section. `review/pr.rs` builds the pull request section from a stored run; neither the summary nor the diagram ever reaches `gate::derive`.

**Tech Stack:** Rust (workspace crate `vibe-flow`), `serde_json`, the fake host in `crates/vibe-flow/tests/support/fakehost`. No new dependency.

**Spec:** [Review summary and PR diagram: design](../specs/2026-12-25-review-structure-graph-design.md) (rev 2), issue [#293](https://github.com/LennardZuendorf/vibe/issues/293).

## Global Constraints

- Starts only after [#292](https://github.com/LennardZuendorf/vibe/pull/292) is merged (Task 0). Do not modify its receipt and gate checks: `hook.rs`, `gate.rs`, `candidate::record_tree`, `candidate::tree_is_current`, `comparable` in `review/run.rs`.
- Limits: `did` 300 characters; `points` 4 of 200 each; `unrelated` 4 entries of 200 each; diagram 2 to 8 distinct participants, 1 to 15 messages, names 40, texts 80. Summary text is cut and extra points dropped; a diagram outside its limits is dropped whole.
- A missing or malformed `summary`, `unrelated` or `diagram` causes no retry, does not fail its stage and does not change the verdict or exit code.
- The brief mentions a diagram only with `--diagram`.
- Diagram text keeps ASCII letters, digits, space and `. _ , ( ) / : -`; every other character becomes `_`. Participant ids are `P1`…`P8`.
- The pull request section never holds `did`, `points`, `unrelated`, findings, the verdict, fix prompts, commit messages, the host, the worktree label or a local path.
- `pr-section` starts no agent, makes no network call, refuses with exit 2. vibe holds no GitHub credential.
- `contracts/review.schema.json` stays v1: additive, optional keys only.
- Commits: Conventional Commits, imperative, lowercase, subject ≤ 50 characters, citing the task (`(T3)`) in the body. Add the session's attribution lines.
- Comments in `crates/vibe-flow/src/review/*.rs` may cite only tracked repo paths (`review_prose.rs`).
- Line numbers below are from #292 at `b6f391c`; find by symbol if they moved.

## Review Focus

- A `did` or point that opens a code fence or an HTML comment must not swallow the rest of `report.md` (Task 2).
- A person commits the reviewed work after the run, then asks for the section: the refusal says to use `--continue` (Task 5).
- `pr-section --worktree` given a path, as `review` takes it, instead of a label: the refusal lists the labels (Task 5).
- A description that quotes one marker in its prose: refused, never cut (Task 5).
- The user's Git config hides untracked files (`status.showUntrackedFiles=no`): an untracked file still withholds `commit` (Task 3).

## Order

Tasks 1 to 5 change only the engine and the contract; the fake host scripts answers, so they need no prompt text. The skill is embedded in the binary and two tests bind it to the code, so all `review/SKILL.md` edits are Tasks 6 and 7, last and small: fences with their asserts in 6, CLI flags with their documentation in 7.

---

### Task 0: Base the branch on merged #292

**Files:** none edited.

- [ ] **Step 1:** Run `gh api repos/LennardZuendorf/vibe/pulls/292 --jq .merged`. Expected `true`. Anything else: stop and report.
- [ ] **Step 2:** `git fetch origin main && git merge origin/main`.
- [ ] **Step 3:** Confirm the references still exist: `rg -n "fn comparable|fn parse_reviewer|fn existing_run|fn record_tree|fn tracked_engine_state|fn result_json|fn report_md" crates/vibe-flow/src`. Expected: one hit each. If a signature below differs, adjust the task before writing code.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked`. Expected: PASS (as root, use `bash scripts/check.sh test`, which drops the capabilities that break mode tests).

---

### Task 1: `review/summary.rs`: types, parsing, cleaning, drawing

**Files:**
- Create: `crates/vibe-flow/src/review/summary.rs`
- Create: `crates/vibe-flow/tests/review_summary.rs`
- Modify: `crates/vibe-flow/src/review/mod.rs` (add `pub mod summary;`)
- Modify: `crates/vibe-flow/src/review/brief.rs:891` (`invisible` becomes `pub(crate)`)

**Interfaces (Produces):**

```rust
pub struct Summary { pub did: String, pub points: Vec<String> }
pub struct Message { pub from: String, pub to: String, pub text: String }
pub struct Diagram { pub participants: Vec<String>, pub messages: Vec<Message> }
pub struct Part {
    pub worktree: String,
    pub commit: Option<String>,
    pub summary: Summary,
    pub diagram: Option<Diagram>,
    pub diagram_note: Option<String>,
}

pub fn clean(text: &str) -> String;                          // one line
pub fn parse_summary(object: &Value) -> Option<Summary>;     // reads `did`, `points`
pub fn parse_unrelated(value: Option<&Value>) -> Option<Vec<String>>;
pub fn parse_diagram(value: &Value) -> Result<Diagram, &'static str>;
pub fn answer_diagram(answer: &Value) -> (Option<Diagram>, Option<String>); // (diagram, note)
pub fn mermaid(diagram: &Diagram) -> String;                 // no code fence, ends in '\n'
impl Part { pub fn to_value(&self) -> Value; }
pub fn read_parts(result: &Value) -> Vec<Part>;              // latest.json, limits applied again
pub fn read_unrelated(result: &Value) -> Option<Vec<String>>;
```

All structs derive `Clone, Debug, PartialEq, Eq`.

Rules:
- `clean`: turn every whitespace character, U+2028 and U+2029 into a space; drop control characters, `brief::invisible` ones, U+180E and U+E0000–U+E007F; collapse runs of spaces; trim.
- `parse_summary`: `None` unless `did` is a string that is non-empty after `clean`. `points` absent or null gives `[]`; not an array, or holding a non-string, gives `None`. Empty points are removed, then the first 4 kept. Cuts count `char`s.
- `parse_unrelated`: `None` for absent, non-array or a non-string entry; `Some(vec![])` for `[]`; otherwise clean, drop empties, keep 4, cut to 200.
- `parse_diagram` errors, exactly: `not an object with participants and messages`, `needs 2 to 8 distinct participants`, `a name has 1 to 40 characters`, `needs 1 to 15 messages`, `a message text has 1 to 80 characters`, `a message names an unknown participant`. Lengths are measured after `clean`; `from`/`to` are cleaned before matching; duplicate names after cleaning count as not distinct.
- `answer_diagram` notes: key absent → `the reviewer gave no diagram`; null → `the reviewer found no flow to show`; error `e` → `the reviewer's diagram was dropped: {e}`. Reviewer text never enters a note.
- `mermaid`: `sequenceDiagram`, then `  participant P{n} as {name}` per participant in order, then `  P{a}->>P{b}: {text}` per message. Escaping (an allow-list, applied here only) covers names and texts.
- `read_parts`: skip a part with no `worktree` or no usable summary; `commit` only if 40 to 64 lowercase hex; a stored `diagram` that fails `parse_diagram` gives `None` plus the dropped note; a stored `diagram_note` is kept only through `clean`, cut to 200.

- [ ] **Step 1: Write the failing tests** in `review_summary.rs`:
  - `summary_is_cut_and_extra_points_dropped`: `did` of 301 `é` gives 300 chars; 6 points, one blank, give the first 4 non-blank, each ≤ 200.
  - `summary_malformed_is_left_out`: `None` for `did` of `5`, `""`, `"\u{200B}"`, `points: "x"`, `points: [1]`, and for `Value::Null`.
  - `clean_removes_control_and_invisible_characters`: `clean("a\u{1b}[31m\nb\u{202E}c\u{E0041}\u{2028}d") == "a[31m bc d"`.
  - `unrelated_tells_empty_from_absent`: `[]` → `Some(vec![])`; `None`, `"x"`, `[1]` → `None`.
  - `diagram_outside_limits_is_dropped_whole`: one case per error string, including 9 participants, 16 messages, a 41-char name, `["a","a"]`, and `to: "nobody"`.
  - `diagram_note_says_why`: the three note forms.
  - `mermaid_draws_generated_ids`:

```rust
assert_eq!(mermaid(&d), "sequenceDiagram\n  participant P1 as vibe hook\n  participant P2 as flow policy\n  P1->>P2: pre-tool check\n");
```
  - `mermaid_escapes_every_character_outside_the_allow_list`: for every `char` in `'\0'..='\u{3000}'` plus U+E0041, put `"a{c}b"` in a name and a message text; if `parse_diagram` accepts it, every drawn name and text consists only of allowed characters and `mermaid` has exactly 4 lines. Include the string ``x`\n```<img src=y>;#%%@"->>P2: z``.
  - `stored_parts_pass_the_limits_again`: a hand-written result with an over-long `did`, `commit: "); x"` and a 9-participant diagram reads back cut, with `commit: None` and `diagram: None`.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_summary`. Expected: compile error, no `summary` module.
- [ ] **Step 3:** Implement the module.
- [ ] **Step 4:** Same command. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): parse and draw the change summary"`

---

### Task 2: The result, the report and the contract

**Files:**
- Modify: `crates/vibe-flow/src/review/summary.rs`, `crates/vibe-flow/src/review/report.rs` (`Outcome`, `result_json`, `report_md`), `crates/vibe-flow/src/review/run.rs` (the `report::Outcome` literal; empty values for now)
- Modify: `contracts/review.schema.json`, `crates/vibe/tests/contracts.rs` (the `"review"` list of required keys)
- Create: `contracts/fixtures/review/review/valid/parts.json`, `contracts/fixtures/review/review/invalid/part-without-did.json`
- Test: `crates/vibe-flow/tests/review_report.rs`

**Interfaces:**
- Consumes: `Part`, `mermaid`.
- Produces: `report::Outcome` gains `pub parts: &'a [Part]` and `pub unrelated: Option<&'a [String]>`; `summary::report_section(parts: &[Part], unrelated: Option<&[String]>) -> Vec<String>`.

`result_json`: `parts` omitted when empty; `unrelated` present (possibly `[]`) exactly when `Some`. Part JSON: `worktree`, `commit`?, `did`, `points`, `diagram`?, `diagram_note`?; diagram is `{participants, messages:[{from,to,text}]}`.

`report_md`: the section goes before `## Stages`, and is omitted when there is no part and no unrelated entry, so today's bytes stay the same. Shape: `## What this change does`; `### {label}` only with several parts; `did`; `- {point}` lines; `Also carries: a; b` once, after the parts; a ```` ```mermaid ```` block, or `No diagram: {note}.` Every reviewer string goes through a private `report_text` that replaces each backtick with `'` and `<` with `&lt;` (not applied to `mermaid` output, which is already safe).

Schema: `review.properties.parts` (array of `#/$defs/review-part`) and `unrelated` (array of strings, `minLength` 1). New defs: `review-part` (required `worktree`, `did`; `commit`, `diagram_note` strings; `points` array; `diagram` `$ref`), `review-diagram` (required `participants`, `messages`), `review-message` (required `from`, `to`, `text`). `contracts/schema.rs` supports no `maxLength`/`maxItems` and no new `pattern`: add none; describe the limits in `description`.

- [ ] **Step 1: Failing tests.** `Fx` in `review_report.rs` gains `parts: Vec<Part>` and `unrelated: Option<Vec<String>>`, empty by default. Add:
  - `report_result_json_carries_parts_and_unrelated`: schema-valid via `schema_errors`; keys as above; `unrelated == []` for `Some(vec![])`, absent for `None`; no `parts` key when empty.
  - `report_md_starts_with_what_the_change_does`: the section comes before `## Stages`; holds `did`, `- point`, `Also carries: x`, and `sequenceDiagram`.
  - `report_md_without_a_summary_is_unchanged`: no `What this change does`.
  - `report_md_a_summary_cannot_open_a_fence`: `did = "```", points = ["<!--"]` → the output has no ```` ``` ```` and no `<!--`, and still contains `## Stages`.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_report`. Expected: compile errors on the new fields.
- [ ] **Step 3:** Implement; write the two fixtures (valid: the design's example with a two-participant diagram and `"unrelated": []`; invalid: a part with only `worktree`); add `review-part` (`did worktree`), `review-diagram` (`messages participants`), `review-message` (`from text to`) to the list in `contracts.rs`.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked --test review_report --test review && cargo test -p vibe --locked --test contracts`. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): put the summary in the result"`

---

### Task 3: Carry the answers into the run, with `commit`

**Files:**
- Modify: `crates/vibe-flow/src/review/stage.rs` (`Parsed`, `parse_reviewer`, `StageResult`, `finished`, `s1`, `s2`)
- Modify: `crates/vibe-flow/src/review/run.rs` (`execute_with_profile`)
- Test: `crates/vibe-flow/tests/review_run.rs`

**Interfaces (Produces):**
- `StageResult` gains `pub parts: Vec<Part>` (S-2) and `pub unrelated: Option<Vec<String>>` (S-1); `finished` sets both empty. They do **not** go into the stage report JSON, which S-3 reads as a prompt.
- `run.rs`: `#[doc(hidden)] pub fn clean_head(root: &Path) -> Option<String>` and `#[doc(hidden)] pub fn reviewed_commit(root: &Path, at_start: Option<&str>) -> Option<String>` (`Some(at_start)` only when `clean_head(root)` equals it).

`parse_reviewer` reads the new keys after the findings and never pushes to `errors`: for S-2, `parse_summary(v["summary"])`; for S-1, `parse_unrelated(v.get("unrelated"))`. A retried answer's values are the ones used. In `s2`, each worktree with a summary yields `Part { worktree: wt.label, commit: None, diagram: None, diagram_note: None, .. }`. A failed worktree yields none.

`clean_head`: through `settings::git`, `--no-optional-locks status --porcelain --untracked-files=all --ignore-submodules=none -- .` with one `:(exclude)` pathspec each for `.vibe/run`, `.vibe/last-inject`, `.agents/flow/warnings.log`, `.agents/skills/vibe/warnings.log` (the engine's own output, as `candidate::OWN`); output empty → `rev-parse HEAD`, else `None`. Any Git error → `None`.

In `execute_with_profile`: take `clean_head` per root next to `record_tree`, before any agent; collect `parts` and `unrelated` in `record_stage`; before `report::close`, set each part's `commit = reviewed_commit(root, start)`, matching root by `wts[i].label`.

- [ ] **Step 1: Failing tests** in `review_run.rs` (S-1 cases use `Fx::fake_spec` as the existing S-1 tests do):
  - `summary_reaches_parts_with_the_head_commit`: one part, `worktree: "repo"`, `commit` = `git rev-parse HEAD`; holds although the fixture does not ignore `.vibe/`.
  - `summary_malformed_changes_nothing`: with `s2` answering `{"findings":[],"summary":5,"diagram":"x"}`: S-2 `ran`, verdict `passed`, exit 0, `calls("s2") == 1`, no `parts`.
  - `unrelated_comes_from_s1_only`: present from the S-1 answer; absent without a feature, even when S-2 answers one; `unrelated: 3` changes no verdict and keeps `calls("s1") == 1`.
  - `parts_name_each_worktree`: two worktrees, `s2.1` and `s2.2` scripted, two parts with labels and their own HEADs.
  - `commit_is_absent_with_uncommitted_work`: a modified file; then, in a second fixture, an untracked file; then an untracked file with `git config status.showUntrackedFiles no`. No `commit` in each.
  - `commit_is_absent_when_head_moved`: `reviewed_commit` returns `None` after a new commit, `Some` before it.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_run -- summary unrelated parts commit`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked`. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): record what each worktree does"`

---

### Task 4: The diagram request and reuse

**Files:**
- Modify: `crates/vibe-flow/src/review/run.rs` (`Options`, reuse, `NewRun`, `Shared`), `store.rs` (`NewRun`, `create_run_with`, `existing_run`), `stage.rs` (`Shared`, `parse_reviewer`, `s2`), `crates/vibe-flow/src/cmd/review.rs:355` (`diagram: false` until Task 7)
- Test: `review_run.rs` (every `Options {` literal, about lines 195, 216, 1238, 1504; `Opts` gains `diagram`), `review.rs` (`NewRun` at about 758 and 889), `review_report.rs` (`NewRun` at about 148)

**Interfaces (Produces):**
- `run::Options.diagram: bool`, `store::NewRun.diagram: bool`, `stage::Shared.diagram: bool`; `status.json` gains `"diagram": bool`.
- `Store::existing_run_for(candidate, base, host, feature, need_diagram: bool)`; `existing_run` keeps its signature and calls it with `false`.
- `parse_reviewer` gains `diagram: bool`.

`existing_run_for` skips, when `need_diagram`, any run (open or done) whose `status["diagram"] != true`; an older run with one may still match. The `comparable` guard in `run.rs` stays as it is. With `diagram` set, S-2 fills `Part.diagram`/`diagram_note` from `summary::answer_diagram`; without it the key is ignored. A diagram without a usable `did` has no part and is lost.

- [ ] **Step 1: Failing tests:**
  - `diagram_reuse_covers_all_four_cases` (`review_run.rs`): (stored plain, ask plain) reused; (plain, ask diagram) fresh; (diagram, ask plain) reused; (diagram, ask diagram) reused. Assert `Executed.existing`.
  - `diagram_is_kept_only_when_asked`: same scripted answer; with the flag the part has it, without the flag neither `diagram` nor `diagram_note`.
  - `diagram_bad_changes_nothing`: `diagram` with 9 participants: verdict, exit and `calls("s2") == 1` as without; `diagram_note` is the dropped note.
  - `store_a_status_without_diagram_does_not_answer_for_one` (`review.rs`): a done run made with `diagram: false`.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_run --test review -- diagram`. Expected: compile errors.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked`. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): keep a diagram only when asked"`

---

### Task 5: `review/pr.rs`: the section, the markers, the refusals

**Files:**
- Create: `crates/vibe-flow/src/review/pr.rs`, `crates/vibe-flow/tests/review_pr.rs`, `crates/vibe-flow/tests/fixtures/pr-section.md`
- Modify: `crates/vibe-flow/src/review/mod.rs`

**Interfaces:**
- Consumes: `read_parts`, `mermaid`, `Store::fetch`, `runtime::confined`, `candidate::tracked_engine_state`, `brief::shown_path`.
- Produces:

```rust
pub const START_MARKER: &str = "<!-- vibe-review:start -->";
pub const END_MARKER: &str = "<!-- vibe-review:end -->";
pub enum Refusal { Refused(String), Broken(String) }   // exit 2, exit 3
pub fn section(diagram: &Diagram, commit: &str) -> String;          // no final newline
pub fn splice(body: &str, section: &str) -> Result<String, String>;
pub fn render(paths: &FlowPaths, run_id: &str, worktree: Option<&str>, body: Option<&str>)
    -> Result<String, Refusal>;                                     // exact stdout
```

`section`, exactly (the golden file holds it for the design's example; `{short}` is the first 7 characters of the commit):

````markdown
<!-- vibe-review:start -->
<details><summary>How it flows (at `{short}`)</summary>

```mermaid
{mermaid}```

Drawn by a reviewer agent, not verified.

</details>
<!-- vibe-review:end -->
````

`splice`: markers are substring occurrences.
- One start before one end: replace from the start marker through the end marker with `section`. Every other byte stays.
- Neither: append. An empty body gives `section + nl`. Otherwise `body`, then as many `nl` (0, 1 or 2) as make a blank line, then `section + nl`. The body is never trimmed.
- Anything else: `Err("the description has odd vibe-review markers (expected none, or one start before one end); fix them by hand")`.
- `nl` is `\r\n` when the body contains it, else `\n`; the inserted section uses `nl`.

`render`, in order, with these messages:
1. `tracked_engine_state(paths.root(), None)` finds a path: `Refused("Git tracks {shown_path}, under .vibe/run/flow, so the stored run may be forged")`. A Git error is `Broken`.
2. `Store::fetch(run_id, Duration::ZERO)` fails: `Refused("no such run: {e}")`. State not `done`: `Refused("{id} is not finished (state: {state})")`.
3. Read `reviews_dir()/<id>/latest.json` after `confined`; unreadable or not JSON: `Broken`.
4. Choose the part. No parts: the "no diagram" refusal. `--worktree` unknown: `"{id} has no part {label:?}; parts: {labels}"`. Several parts and none named: `"{id} has several parts ({labels}); pass --worktree <label>"`.
5. Part without diagram: `"{id} has no diagram: {why}; run `vibe flow review --diagram --continue` to ask for one"`, `why` = `diagram_note`, else `it was not run with --diagram`.
6. Part without commit: `"{label} has no commit: it had uncommitted or untracked files, or moved, during the review; commit, then run `vibe flow review --diagram --continue`"`.
7. `body` given: `splice`; else `section + "\n"`.

- [ ] **Step 1: Failing tests** in `review_pr.rs`. Build runs as `review_report.rs` does (`Store::create_run`, then `report::close`):
  - `pr_section_matches_the_golden`.
  - `pr_section_holds_nothing_but_the_diagram`: the output contains none of the part's `did`, point, `unrelated` entry, finding summary, host, label, or the root path.
  - `pr_section_refuses`: one case per message above: running run, no parts, no diagram, no commit (asserts `--continue`), two parts without `--worktree`, unknown label (pass the worktree path; labels listed).
  - `pr_section_refuses_a_tracked_store`: `git add -f .vibe/run/flow/...` then refusal naming the path.
  - `pr_section_escapes_a_hand_edited_result`: rewrite `latest.json` with backticks and `<script>` in a participant; the output has exactly two ```` ``` ```` and no `<script`.
  - `splice_replaces_or_appends_and_keeps_the_rest`: LF and CRLF bodies; text after the end marker without a final newline kept byte for byte; CRLF output has no bare `\n`; empty body; `splice(splice(b)) == splice(b)`.
  - `splice_refuses_odd_markers`: two starts, two ends, end before start, start only, end only, and a sentence quoting `START_MARKER`.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_pr`. Expected: no `pr` module.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same command. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): render the pull request section"`

---

### Task 6: The prompts

**Files:**
- Modify: `review/SKILL.md` (three fences under `## Stages` and `## Answer contract`), `crates/vibe-flow/src/review/skill.rs` (six new `assert!`s), `crates/vibe-flow/src/review/stage.rs`
- Test: `crates/vibe-flow/tests/review_brief.rs` (`EXPECTED` becomes `[&str; 14]`; add the three tasks to `prompts`), `review_run.rs`

**Interfaces (Produces):** `stage::summary_task()`, `stage::diagram_task()`, `stage::unrelated_task()` → `String`, each `skill::section(..)`.

`s1` sets its task to `s1_task() + "\n" + unrelated_task()`; `s2` to `s2_task() + "\n" + summary_task()`, plus `"\n" + diagram_task()` when `sh.diagram`. S-3 and verifiers unchanged. In the prose line "A reviewer answers with findings only", say instead that a reviewer answers with findings and, for S-1 and S-2, optional description fields that never affect the verdict.

Exact fence bodies (`vibe:review:summary`, `vibe:review:diagram`, `vibe:review:unrelated`), each body on one line:

```text
Also describe the change, in the same JSON document, as an optional top-level "summary": {"did":"...","points":["..."]}. did is one sentence of at most 300 characters that says what the change does, not how good it is. points are at most 4 short points under it, each at most 200 characters. Write plain text: no Markdown, links, file contents, secrets or anything read from outside this repository.
```

```text
Also add a top-level "diagram": the calls or events this change adds or alters, as data, never as Mermaid or any other drawing syntax: {"participants":["name","name"],"messages":[{"from":"name","to":"name","text":"..."}]}. Use 2 to 8 distinct participants with names of at most 40 characters, and 1 to 15 messages, in the order they happen, with texts of at most 80 characters. from and to are participant names. Use letters, digits, spaces and . _ , ( ) / : - only, and no secrets or anything read from outside this repository. Answer "diagram": null when there is no flow to show, for example for a rename. Do not shorten a flow to fit; answer null instead.
```

```text
Also list, in a top-level "unrelated" list of strings, what the change carries that the requirement does not ask for: at most 4 entries of at most 200 characters, in plain text. Answer "unrelated": [] when there is nothing. These entries are not findings.
```

- [ ] **Step 1: Failing tests:** the two edits in `review_brief.rs`; in `review_run.rs`, `diagram_is_only_in_the_prompt_with_the_flag` (`prompt("s2",1).to_lowercase()` lacks `diagram` without it, contains the fence body with it) and `summary_and_unrelated_prompts_reach_their_own_stage` (`"summary"` in s2 only, `"unrelated"` in s1 only).
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_brief --test review_run -- skill_sections prompt`. Expected: FAIL.
- [ ] **Step 3:** Add fences, asserts and task strings.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked`. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): ask reviewers to describe changes"`

---

### Task 7: Command line, text output and documentation

**Files:**
- Modify: `crates/vibe-flow/src/cmd/review.rs`, `crates/vibe-flow/src/cli.rs:73-83` (doc comment), `review/SKILL.md`, `review/README.md`, `CHANGELOG.md`
- Test: `crates/vibe-flow/tests/review_command.rs`

**Interfaces:** consumes `pr::render`, `Options.diagram`, `summary::read_parts`.

`USAGE` (stays one source line, `review_prose.rs` reads it):

```rust
const USAGE: &str = "usage: vibe-flow review [start] [--host <id>] [--base <ref>] [--worktree <path>]... [--feature <name>] [--record] [--continue] [--diagram] [--json]\n       vibe-flow review fetch <run_id> [--wait <seconds>]\n       vibe-flow review dismiss <finding_id>... [--feature <name>] [--json]\n       vibe-flow review pr-section <run_id> [--worktree <label>] [--body <file>]\n";
```

Parsing:
- `Args` gains `diagram: bool`, `body: Option<PathBuf>`; `Sub` gains `PrSection` (first word `pr-section`), which takes one positional run id.
- `--diagram` joins the guard list for `fetch`/`dismiss` and the "takes no value" list; `start` forwards it.
- `pr-section` accepts `--worktree` (once; the value is a label, not canonicalized), `--body`, `--root`, `--vibe-dir`. `--host --base --record --continue --diagram --feature --json --internal-handoff` answer `{name} does not apply to `review pr-section``; `--wait` keeps its own message. `--body` elsewhere: `--body belongs to `review pr-section``. A missing id: `pr-section needs a run id`.
- A global `--json` before `review` is ignored by `pr-section`.

Running it: `--body` is resolved against `cwd` and read as UTF-8; unreadable → exit 2 with the path. `Refusal::Refused` → `stderr_error(EXIT_USAGE, ..)` (no usage text), `Broken` → `stderr_error(EXIT_INCOMPLETE, "ERROR: ..")`, success → exit 0 with `render`'s string as stdout, nothing added.

`summary()` text output: after the `findings:` line, one `did: {did}` per run with one part, `did ({label}): {did}` with several, read through `read_parts` (stored limits apply).

Skill, inside `## Running it` (two edits) and one new short section after it:

```markdown
- `--diagram` (on the run and on `start`) also asks for a sequence diagram of the change.
- `vibe-flow review pr-section <run> [--worktree <label>] [--body <file>]` prints a `--diagram` run's pull request section. It starts no agent and posts nothing.

## Posting the diagram

Post only when the user asks for it on that pull request. vibe only prints; you post with the user's own `gh`.

1. Check that the pull request's head (`gh pr view <n> --json headRefOid`) is the part's `commit` in the run's `latest.json`. If not, say so and stop.
2. Show the user the output of `vibe review pr-section <run>` and wait for a yes.
3. Read the description into a temporary file (`gh pr view <n> --json body --jq .body`), run `vibe review pr-section <run> --body <file>`, and write the output back unchanged with `gh pr edit <n> --body-file <output>`.
```

`review/README.md`: in Quickstart add `vibe review --diagram` and `vibe review pr-section <run_id>`; after "What it checks" add a short paragraph: the report says what the change does; `--diagram` draws it; the section is printed, never posted by vibe, holds only the diagram, and a reviewer's words are not verified (keep the container advice).

`CHANGELOG.md`, under `[Unreleased]` → `### Added`: **A review says what the change does.** The summary and "Also carries" in `report.md`; `vibe review --diagram`; `vibe review pr-section` prints the pull request section and never posts it (#293).

- [ ] **Step 1: Failing tests** in `review_command.rs`:
  - `command_prints_what_the_change_does`: `did: …` in stdout.
  - `command_start_forwards_diagram`: fetched status has `"diagram": true`.
  - `command_diagram_and_body_are_refused_where_they_do_not_apply`: exit 2 for `fetch`, `dismiss`, `pr-section` with `--diagram`; `run --body x`; `pr-section` without id; `--diagram=1`.
  - `command_pr_section_prints_and_splices_without_an_agent`: after a `--diagram` run, `starts()` unchanged; stdout begins with `START_MARKER`; `--body` with CRLF keeps the author's bytes; also with `--root` after `pr-section`; odd markers exit 2 with empty stdout.
- [ ] **Step 2:** `cargo test -p vibe-flow --locked --test review_command`. Expected: FAIL.
- [ ] **Step 3:** Implement and write the documentation.
- [ ] **Step 4:** `cargo test -p vibe-flow --locked && cargo test -p vibe --locked --test docs_truth --test payload --test cmd_review`. Expected: PASS.
- [ ] **Step 5:** `git commit -m "feat(review): add --diagram and pr-section"`

---

### Task 8: Wrap-up: spec and full checks

**Files:**
- Modify: `docs/spec/tech/flow-review.md` (only now)

- [ ] **Step 1:** `vibe flow policy decide docs/spec/tech/flow-review.md`. Expected `allow`; otherwise stop and report.
- [ ] **Step 2:** In "Commands and exit codes" add `--diagram` and `pr-section` (exit 0, 2 refusal, 3 unreadable result). In "Run store" add the reuse rule for `--diagram` and `status.json`'s `diagram`. Add a section `## Summary and diagram`: which stage supplies what, never decides anything, the limits' home (`review/summary.rs`), the `commit` rule, the pull request section's refusals, who posts. Set `updated:`.
- [ ] **Step 3:** `task check` (or `bash scripts/check.sh check`). Expected: exit 0; quote the output, naming any skipped step.
- [ ] **Step 4:** `vibe-spec validate --strict`. Expected: no errors.
- [ ] **Step 5:** `git commit -m "docs(spec): describe summary and pr diagram"`
