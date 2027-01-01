# Strategy and Quick Own Their States Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Loading `quick` or `strategy` is enough: each skill holds its orders and every cursor move.

**Architecture:** The machine names the owning skill, and `orders.rs` reads the block from that skill. Orders come first from where the machine came from, then from the other source. Cursor, states, edges, gates, policy and hooks do not change.

**Tech Stack:** Rust (`vibe-flow`, tests in `vibe`), Markdown skills, JSON state machine.

**Spec:** `docs/superpowers/specs/2026-12-31-strategy-quick-states-design.md`

**Approved:** 2027-01-01 "Approve plan and ship for strategy-quick-states"

## Base

The work sits on `claude/kind-ride-wene2g` (pull request #322, lessons), above `spec-lookup-wiring`. Text quoted here was read at `e892906` (the top of `spec-lookup-wiring`). When this plan was written, #322 did not yet contain `spec-lookup-wiring`. Task 1 reads the text again on the joined base.

Where #322 touches the same files:

| File | #322 changes | Effect here |
|---|---|---|
| `flow/SKILL.md` orders | `feature.design` and `quick.triage` use `vibe memory for <path>`. The `strategy.*` blocks do not change | `quick.triage` moves with the joined text. Both lines change the byte total |
| `flow/SKILL.md` text | "Ten skills", feature step 1, `vibe memory tidy` after compound, the doctrine line | Keep them; Task 6 edits other sentences |
| `quick/SKILL.md` | Step 1 runs `vibe memory for <path>...` instead of `vibe spec lessons-for`; step 5 ends with `vibe memory tidy` | Task 4 edits around both |
| `strategy/SKILL.md` | Align uses `vibe memory for`; Write step 5 is `vibe memory learn`, then `vibe memory tidy` | Task 5 edits around both |
| `flow/content/policy.json` | The two lessons rules also match `lessons/*` | Not edited here |
| `vibe/SKILL.md` | `memory` in `argument-hint`, "nine capability skills", a `memory` route row | Task 6 edits the first route row and the text under the table |
| Tests | `review_prose.rs` skill list and `payload.rs` / `frontmatter.rs` count `memory`; goldens `dispatch-quick.triage` and `dispatch-feature.design`; a new test at the end of `cli.rs` | Add `memory` to the new skill list in Task 4 |

`orders.rs`, `paths.rs`, `doctor.rs` and `state-machine.json` are not touched by #322.

## Global Constraints

- Do not change states, edges, gates, `policy.json`, the ledger, receipts or hooks.
- Moved order blocks keep their bytes, apart from `skill=<owner>`, and `load strategy: ` leaving the two strategy blocks (Task 4).
- Orders: at most 400 bytes a block. The average over 13 states, rounded down, is at most 275: the total is at most 3587 bytes.
- No new dependencies. With `--vibe-dir`, the binary fills in nothing.
- Each task leaves `cargo test -p vibe-flow -p vibe` green. Commit per task, Conventional Commits.
- Do not run paid evals. Do not edit `docs/spec/**` in these tasks; the design's Shape changes list it.
- If a write to a skill or `AGENTS.md` is blocked by a hook, load the `vibe:spec` skill and retry.

## Review Focus

- A repository with its own `.agents/flow` and no `strategy` or `quick` skill must print real orders, not `state=unknown`.
- A stale `.agents/skills/quick` beside the binary's machine must not override the binary.
- An agent that loads only `quick` or `strategy` finds how to enter, move, finish, abort and resume.

---

## Risk: spare order bytes

About 24 bytes are free on the current base. Joining #322 conflicts in the `flow`, `quick`, `vibe` and `task` skills, `vibe/reference/tools.md` and two goldens. Restoring ` · accept: design exists` in `feature.design` while resolving them would pass the ceiling and stop Task 1.

Mitigation: resolve the order lines to the shortest wording that keeps both meanings (`vibe memory for` or `vibe spec for`, no restored clause), measure before any move, and stop and ask if the total is still above 3606. Do not raise the limit.

### Task 1: Confirm the base and measure

**Notes:** `docs/spec/decisions/d68-flow-is-infrastructure.md`, `docs/spec/parts/flow/flows/workflow-surface.md`

**Files:** Modify: this plan (the measured numbers and any quoted text that differs).

- [x] **Step 1: Check the base.** All three must succeed, else stop and report:

```bash
git fetch origin claude/kind-ride-wene2g
git merge-base --is-ancestor origin/claude/kind-ride-wene2g HEAD
git merge-base --is-ancestor e892906 HEAD || git log --oneline -30 | grep -q 'put note lookup into the orders'
```

- [x] **Step 2: Read the blocks, the skills and the route table again.**

```bash
sed -n '/^## Orders/,$p' flow/SKILL.md
cat quick/SKILL.md strategy/SKILL.md
sed -n '/^## Which skill loads when/,/^## The tools/p' vibe/SKILL.md
```

  Replace every quote in Tasks 4 to 6 that no longer matches. Keep the edit's meaning.

- [x] **Step 3: Measure.**

```bash
python3 - <<'E'
import json, re
s = open('flow/SKILL.md').read()
t = {m[1]: len(m[2].encode()) for m in re.finditer(r'<!-- vibe:orders:(\S+) -->\n(.*?)\n<!-- /vibe:orders -->', s, re.S)}
t['idle'] = len(json.load(open('flow/state-machine.json'))['states']['idle']['inject'].encode())
print(len(t), sum(t.values()), max(t.values()))
E
```

  At `e892906` this prints `13 3582 367`; on #322 alone, `13 3556 355`. The moves add 3 bytes (`skill=quick`) and 8 bytes (`skill=strategy`), and the trim removes 30. So the measured total must be at most **3606**. If it is larger, stop and report the number. Do not shorten a block that the plan does not name.

- [x] **Step 4: Run** `cargo test -p vibe-flow -p vibe` — PASS before any edit. Write the total here: `measured: 13 3581 367`.

### Task 2: Orders resolve from where the machine came from

**Notes:** `docs/spec/decisions/d12-orders-in-the-skill.md`, `docs/spec/tech/rust/rust-flow-runtime.md`

**Files:**
- Create: `crates/vibe-flow/tests/orders_sources.rs`
- Modify: `crates/vibe-flow/src/orders.rs` (`orders_text`), `crates/vibe-flow/src/paths.rs` (`embedded_skill`)

**Interfaces:**
- Produces: `pub fn block(paths: &FlowPaths, skill: &str, state: &str) -> Option<String>` in `orders.rs`; `FlowPaths::embedded_skill` answers for a repository's own machine too.

- [x] **Step 1: Write the failing tests**

```rust
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Where a state's orders come from: the source of the machine first, then the other.
mod support;

use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{NoEnv, scratch};
use vibe_flow::orders::{GENERIC_FALLBACK, orders_text};
use vibe_flow::paths::{Embedded, FlowPaths};

const MACHINE: &str =
    r#"{"states":{"quick.fix":{"skill":"quick","inject":null,"next":["idle"]}}}"#;

fn binary(rel: &str) -> Option<&'static [u8]> {
    match rel {
        "flow/state-machine.json" => Some(MACHINE.as_bytes()),
        "quick/SKILL.md" => Some(
            b"<!-- vibe:orders:quick.fix -->\nfrom-binary\n<!-- /vibe:orders -->\n",
        ),
        _ => None,
    }
}

const ON_DISK: &str = "<!-- vibe:orders:quick.fix -->\nfrom-disk\n<!-- /vibe:orders -->\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn orders(root: &Path, vibe_dir: Option<&Path>) -> String {
    let paths = FlowPaths::resolve(Some(root), vibe_dir, root, &NoEnv).with_embedded(Embedded(binary));
    orders_text(&paths, "quick.fix", &Value::Null)
}

#[test]
fn a_repository_without_flow_data_reads_the_binary() {
    let root = scratch("orders-binary");
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn a_stale_skill_on_disk_does_not_override_the_binarys_machine() {
    let root = scratch("orders-stale");
    write(&root, ".agents/skills/quick/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn a_repositorys_machine_reads_its_own_skill_first() {
    let root = scratch("orders-disk");
    write(&root, ".agents/flow/state-machine.json", MACHINE);
    write(&root, ".agents/skills/quick/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-disk");
}

#[test]
fn a_repositorys_machine_without_the_skill_falls_back_to_the_binary() {
    let root = scratch("orders-no-skill");
    write(&root, ".agents/flow/state-machine.json", MACHINE);
    assert_eq!(orders(&root, None), "from-binary");
    // A copy that has no block is skipped too.
    write(&root, ".agents/skills/quick/SKILL.md", "no orders here\n");
    assert_eq!(orders(&root, None), "from-binary");
}

#[test]
fn an_old_machine_still_reads_the_flow_skill() {
    let root = scratch("orders-old");
    write(&root, ".agents/flow/state-machine.json", &MACHINE.replace("\"quick\"", "\"vibe\""));
    write(&root, ".agents/flow/SKILL.md", ON_DISK);
    assert_eq!(orders(&root, None), "from-disk");
}

#[test]
fn a_named_data_home_is_used_as_given() {
    let root = scratch("orders-pinned");
    write(&root, "pinned/state-machine.json", MACHINE);
    assert_eq!(orders(&root, Some(&root.join("pinned"))), GENERIC_FALLBACK);
}
```

- [x] **Step 2: Run** `cargo test -p vibe-flow --test orders_sources` — FAIL: `a_repositorys_machine_without_the_skill_falls_back_to_the_binary` prints `state=unknown`. The others pass already.
- [x] **Step 3: Implement.** In `paths.rs`:

```rust
    /// The embedded `SKILL.md` of a skill. A `--vibe-dir` home is used as given, so none then.
    pub fn embedded_skill(&self, skill: &str) -> Option<String> {
        let embedded = self.embedded.filter(|_| !self.pinned)?;
        let bytes = (embedded.0)(&format!("{skill}/SKILL.md"))?;
        String::from_utf8(bytes.to_vec()).ok()
    }
```

  In `orders.rs`, add `block` and replace the whole `if let Some(skill) = skill { … }` body of `orders_text`:

```rust
/// The orders block for `state`, from the first copy of `skill` that has one.
pub fn block(paths: &FlowPaths, skill: &str, state: &str) -> Option<String> {
    let disk = |name: &str| std::fs::read_to_string(skills_dir(paths).join(name).join("SKILL.md")).ok();
    let copies = if skill == "vibe" {
        // Some supported installs split the machine and legacy flow skill.
        // A router has no orders block, so it cannot impersonate flow here.
        let data = paths.read_data("SKILL.md").ok();
        [data.and_then(|bytes| String::from_utf8(bytes).ok()), disk("vibe")]
    } else if paths.uses_embedded() {
        [paths.embedded_skill(skill), disk(skill)]
    } else {
        [disk(skill), paths.embedded_skill(skill)]
    };
    copies.into_iter().flatten().find_map(|text| {
        let block = extract(&text, &format!("vibe:orders:{state}"))?;
        let block = strip_trailing_newlines(&block);
        (!block.is_empty()).then(|| block.to_string())
    })
}
```

```rust
        if let Some(found) = skill.and_then(|skill| block(paths, skill, state)) {
            return interpolate(&found, feature);
        }
```

- [x] **Step 4: Run** `cargo test -p vibe-flow -p vibe` — PASS.
- [x] **Step 5: Commit** `fix(flow): find orders beside any machine`

### Task 3: Doctor names a state without orders

**Notes:** `docs/spec/parts/flow/areas/flow-tool.md`

**Files:**
- Modify: `crates/vibe-flow/src/doctor.rs` (new `check_orders`, called in `check_embedded` and in `run` after `check_machine`)
- Test: `crates/vibe-flow/tests/orders_sources.rs`

**Interfaces:**
- Consumes: `orders::block` (Task 2), `Machine::state_keys`.
- Produces: one line `warn orders <state>: …` for each state that does not resolve; no line when all do.

- [x] **Step 1: Write the failing test** (append to `orders_sources.rs`). It is the half-updated install: an old machine beside a `flow` skill that lost the block.

```rust
#[test]
fn doctor_names_a_state_whose_orders_are_gone() {
    let root = scratch("orders-doctor");
    write(&root, ".agents/flow/state-machine.json", &MACHINE.replace("\"quick\"", "\"vibe\""));
    write(&root, ".agents/flow/SKILL.md", "no orders here\n");
    let (code, stdout, _) = support::run(&root, &["doctor"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("warn orders quick.fix: "), "{stdout}");
    write(&root, ".agents/flow/SKILL.md", ON_DISK);
    let (_, stdout, _) = support::run(&root, &["doctor"]);
    assert!(!stdout.contains("warn orders"), "{stdout}");
}
```

- [x] **Step 2: Run** `cargo test -p vibe-flow --test orders_sources doctor` — FAIL, no such line.
- [x] **Step 3: Implement**

```rust
/// A warning for each state whose skill has no orders block to print.
fn check_orders(paths: &crate::paths::FlowPaths) -> String {
    let Ok(machine) = Machine::load_paths(paths) else {
        return String::new();
    };
    let text = |value: Option<&serde_json::Value>| {
        value.and_then(serde_json::Value::as_str).filter(|text| !text.is_empty()).map(str::to_string)
    };
    machine
        .state_keys()
        .iter()
        .filter(|state| text(machine.inject(state)).is_none())
        .filter_map(|state| Some((state, text(machine.skill(state))?)))
        .filter(|(state, skill)| crate::orders::block(paths, skill, state).is_none())
        .map(|(state, skill)| warn("orders", &format!("{state}: no orders block in the `{skill}` skill")))
        .collect()
}
```

  In `check_embedded`: `lines.push_str(&check_orders(paths));` before `check_cursor`. In `run`: `stdout.push_str(&check_orders(paths));` after `check_machine`.

- [x] **Step 4: Run** `cargo test -p vibe-flow -p vibe` — PASS. A test fixture that newly warns is missing a skill file: seed the file, do not change the expected report.
- [x] **Step 5: Commit** `feat(flow): warn when a state has no orders`

### Task 4: Move the quick states to `quick`

**Notes:** `docs/spec/decisions/d67-debug-is-diagnosis.md`, `docs/spec/decisions/d59-the-request-is-the-approval.md`, `docs/spec/decisions/d66-orchestrator-first.md`

**Files:**
- Modify: `flow/state-machine.json`, `flow/SKILL.md`, `quick/SKILL.md`
- Modify tests: `crates/vibe-flow/tests/{state_machine.rs,review_prose.rs,cli.rs,hook_prompt.rs,support/mod.rs}`, `tests/fixtures/conductor/dispatch-{quick.triage,quick.fix,quick.verify,strategy.brainstorm,strategy.spec}.txt`, unit tests in `crates/vibe-flow/src/{orders.rs,payload.rs,doctor.rs}`, `crates/vibe/src/repoinit.rs`

**Interfaces:**
- Produces: `state_machine.rs` helpers `skill_text(machine, state)`, `orders(machine, state)`, `prose(skill)`; `support::seed_skill(root, name)`. Task 5 uses all of them.

- [x] **Step 1: Make the tests read the owning skill.** In `state_machine.rs`, replace `orders` and use the helpers everywhere a state's orders or delegates are read (delete the `let skill = read("flow/SKILL.md")` that only fed `orders`; the heading, table and doctrine checks still read `flow/SKILL.md`).

```rust
/// The `SKILL.md` that a state's machine entry names; `vibe` and `null` mean the flow skill.
fn skill_text(machine: &Value, state: &str) -> String {
    match machine["states"][state]["skill"].as_str() {
        None | Some("vibe") => read("flow/SKILL.md"),
        Some(name) => read(&format!("{name}/SKILL.md")),
    }
}

/// A state's orders: its block in the owning skill; idle's sit in the machine.
fn orders(machine: &Value, state: &str) -> String {
    if state == "idle" {
        return machine["states"]["idle"]["inject"].as_str().unwrap().into();
    }
    let open = format!("<!-- vibe:orders:{state} -->");
    block(&skill_text(machine, state), &open, "<!-- /vibe:orders -->")
}

/// A skill's text without its orders blocks, on one line.
fn prose(skill: &str) -> String {
    let mut inside = false;
    let mut out = Vec::new();
    for line in read(&format!("{skill}/SKILL.md")).lines() {
        if line.starts_with("<!-- vibe:orders:") {
            inside = true;
        } else if line == "<!-- /vibe:orders -->" {
            inside = false;
        } else if !inside {
            out.extend(line.split_whitespace().map(str::to_string));
        }
    }
    out.join(" ")
}
```

  In `every_state_has_orders_that_follow_the_machine`, replace the final marker loop, so a block has one home:

```rust
    for dir in ["flow", "vibe", "strategy", "quick", "spec", "review", "tasks", "config", "debug", "memory"] {
        let owner = if dir == "flow" { "vibe" } else { dir };
        for line in read(&format!("{dir}/SKILL.md")).lines() {
            if let Some(rest) = line.strip_prefix("<!-- vibe:orders:") {
                let state = rest.trim_end_matches(" -->");
                assert_eq!(m["states"][state]["skill"], owner, "{dir} holds orders for {state}");
            }
        }
    }
```

  Add the completeness test:

```rust
/// D68: an agent that loaded only the workflow skill can take every step its orders name.
#[test]
fn a_workflow_skill_is_complete_without_its_orders() {
    let m = machine();
    let workflows: [(&str, &[&str]); 1] = [(
        "quick",
        &[
            "vibe flow state set quick.triage",
            "vibe flow state set quick.fix",
            "vibe flow state set quick.verify",
            "vibe flow state set idle",
            "vibe spec for",
            "vibe memory for",
            "vibe memory tidy",
            "vibe flow simplify",
            "vibe flow review --record",
            "vibe flow compound --lesson <file>",
            "--no-lesson",
            "vibe reflect answer",
            "vibe flow status",
            "vibe flow orders",
        ],
    )];
    for (name, commands) in workflows {
        let text = prose(name);
        for command in commands {
            assert!(text.contains(command), "{name} omits `{command}`");
        }
        let owned: Vec<_> = states(&m).into_iter().filter(|s| m["states"][*s]["skill"] == name).collect();
        assert!(!owned.is_empty(), "{name} owns no state");
        for state in owned {
            for delegate in strings(&m["states"][state]["delegates"]) {
                assert!(text.contains(delegate), "{name} omits `{delegate}`");
            }
        }
    }
}
```

- [x] **Step 2: Update the other tests.**
  - `support/mod.rs`:

```rust
/// Installs a shipped workflow skill beside `root`'s data home.
pub fn seed_skill(root: &Path, name: &str) {
    let dir = root.join(".agents").join("skills").join(name);
    fs::create_dir_all(&dir).expect("skill dir");
    fs::copy(manifest().join(format!("../../{name}/SKILL.md")), dir.join("SKILL.md")).expect("copy skill");
}
```

  - `cli.rs` `conductor::sandbox` and `hook_prompt.rs` `flow_root`: call `seed_skill` for `"quick"` and `"strategy"` (`strategy` from Task 5 on; seeding it now is harmless).
  - The three quick goldens: `skill=vibe` becomes `skill=quick`.
  - `review_prose.rs`: read each verify block from its skill:

```rust
    for (rel, state) in [("flow/SKILL.md", "feature.verify"), ("quick/SKILL.md", "quick.verify")] {
        let open = format!("<!-- vibe:orders:{state} -->");
        let text = read(rel);
        let orders = text.lines().skip_while(|l| *l != open).nth(1).unwrap();
```

  - `orders.rs` unit tests: `installed` also copies `quick/SKILL.md` to `.agents/skills/quick/SKILL.md`; `an_explicit_state_argument_wins_over_the_cursor` expects `skill=quick`; `a_missing_closer_never_leaks_the_file_tail` uses `feature.verify` (marker and cursor), because nobody reads a `quick.verify` block in the `vibe` skill.
  - `payload.rs` unit tests: `install` also copies `quick/SKILL.md`; `refresh_keeps_seq_and_follows_the_cursor` expects `skill=quick`.
  - `doctor.rs` `a_complete_old_install_reports_ok_lines_in_order`: copy `quick/SKILL.md` and `strategy/SKILL.md` to `.agents/skills/`.
  - `repoinit.rs` `the_request_rule_has_one_source`: the `block` closure takes the text; read the `quick.triage` block from `QUICK` and the doctrine from `FLOW`.

- [x] **Step 3: Run** `cargo test -p vibe-flow -p vibe` — FAIL: `quick` omits commands, the three goldens differ, the machine still names `vibe`.
- [x] **Step 4: Trim the strategy blocks** in `flow/SKILL.md` and in the two strategy goldens: delete `load strategy: ` (15 bytes each). `skill=strategy` names the skill after Task 5. The lines become:

```text
skill=vibe · align, write nothing · delegate superpowers:brainstorming (sonnet) · read hubs, decisions, tensions, lessons · ask "Approve this direction and write it to the spec?" · yes → vibe flow state set strategy.spec --confirm
skill=vibe · write · delegate spec (sonnet) · rules: hubs, contexts, decisions · resolve or carry tensions · accept: vibe spec validate --strict passes · lesson? tag in lessons.md, regen rules · done → vibe flow state set idle
```

- [x] **Step 5: Save the old blocks, then move them.** Save for Task 7: `sed -n '/^## Orders/,$p' flow/SKILL.md > "${TMPDIR:-/tmp}/orders-before.txt"`.
  - `flow/state-machine.json`: `"skill": "quick"` on `quick.triage`, `quick.fix`, `quick.verify`.
  - Cut the three `vibe:orders:quick.*` blocks from `flow/SKILL.md`, append them to `quick/SKILL.md` under `## Orders (D12)` with the line "Per-turn orders, one byte-stable block per state. `vibe flow orders` prints the current one.", and change only `skill=vibe` to `skill=quick`.

- [x] **Step 6: Edit `quick/SKILL.md`.**
  - Intro: replace "This skill owns the three `quick.*` states and the request rule; `flow` owns the cursor, the gates and the per-turn orders." with "This skill owns the three `quick.*` states, their orders and moves, and the request rule. `vibe flow` keeps the cursor."
  - `## Who does the work`: replace "the builder is a worker." with "the builder is a worker: the model the repository's instructions name, else the host's mid tier."
  - Step 1: after "load [debug](../debug/SKILL.md): it proves the cause with runs, and you continue at the fix step." add "Claude Code offers `vibe:debugger` for the runs."
  - Step 4: "and stop here." becomes "and go to step 6." In "run the real checks, then `vibe flow review --record`" insert " (`superpowers:verification-before-completion`)" after "the real checks".
  - After step 5 add:

```markdown
6. Reflect. After `vibe flow compound`, and after a docs-only change went to `idle`, run `vibe reflect`. Give its
   open questions to one small subagent, so that you do not grade yourself, and store its answers with
   `vibe reflect answer <report> --file <answers.json>`. Answer them yourself only with `--self`.
```

  - Replace the last paragraph ("`vibe flow status` prints … `state.json`.") with:

```markdown
## Resume or abort

`vibe flow status` prints where the work is and `vibe flow orders` prints what the current state asks for:
continue from that step. `vibe flow state set idle` aborts from any state. Never hand-edit
`.vibe/run/flow/state.json`.
```

- [x] **Step 7: Edit `flow/SKILL.md`.**
  - `## quick`: "The entry arc for a direct request is the `quick` skill: it owns the `quick.*` states, their orders and moves, and the request rule. This skill keeps the cursor."
  - `## verify`: "Run the real checks, then" becomes "Run the real checks (`superpowers:verification-before-completion`), then". `feature.verify` needs the prefixed name, which only the moved block had.

- [x] **Step 8: Run** `cargo test -p vibe-flow -p vibe` — PASS, the size test included. `cargo run -q -p vibe-flow -- orders quick.fix` prints `skill=quick · …`.
- [x] **Step 9: Commit** `feat(quick): hold the quick orders and moves`

### Task 5: Move the strategy states to `strategy`

**Notes:** `docs/spec/decisions/d56-the-spec-is-context.md`, `docs/spec/decisions/d68-flow-is-infrastructure.md`

**Files:**
- Modify: `flow/state-machine.json`, `flow/SKILL.md`, `strategy/SKILL.md`, `crates/vibe-flow/tests/{state_machine.rs,cli.rs}`, `tests/fixtures/conductor/dispatch-strategy.{brainstorm,spec}.txt`

**Interfaces:** Consumes the helpers of Task 4.

- [x] **Step 1: Write the failing tests.** In `a_workflow_skill_is_complete_without_its_orders`, make the array `[(&str, &[&str]); 2]` and add:

```rust
        (
            "strategy",
            &[
                "vibe flow state set strategy.brainstorm",
                "vibe flow state set strategy.spec --confirm",
                "vibe flow state set idle",
                "vibe spec validate --strict",
                "vibe flow render active-rules --write",
                "vibe memory learn",
                "vibe memory tidy",
                "vibe reflect answer",
                "vibe flow status",
                "vibe flow orders",
                "Approval is the user's own words",
            ],
        ),
```

  In `cli.rs`:

```rust
/// One walk through both strategy states with the shipped files: idle, gate, write, idle.
#[test]
fn a_strategy_walk_prints_the_strategy_skills_orders() {
    let root = support::root("strategy-walk");
    fs::create_dir_all(root.join("docs/spec")).expect("spec root");
    support::seed_skill(&root, "strategy");
    let orders = || run(&root, &["orders"]).1;
    assert_eq!(run(&root, &["state", "set", "strategy.brainstorm"]).0, 0);
    assert!(orders().starts_with("skill=strategy · align"), "{}", orders());
    assert_ne!(run(&root, &["state", "set", "strategy.spec"]).0, 0, "the gate is closed");
    assert_eq!(run(&root, &["state", "set", "strategy.spec", "--confirm"]).0, 0);
    assert!(orders().starts_with("skill=strategy · write"), "{}", orders());
    assert_eq!(run(&root, &["state", "set", "idle"]).0, 0);
    assert!(orders().starts_with("state=idle"), "{}", orders());
}
```

  Change `skill=vibe` to `skill=strategy` in the two strategy goldens.

- [x] **Step 2: Run** `cargo test -p vibe-flow` — FAIL on the walk, the goldens and `strategy` omitting commands.
- [x] **Step 3: Move.** `"skill": "strategy"` on both `strategy.*` states. Cut both blocks from `flow/SKILL.md`, append them to `strategy/SKILL.md` under the same `## Orders (D12)` heading and line as in `quick`, and change only `skill=vibe` to `skill=strategy`.
- [x] **Step 4: Edit `strategy/SKILL.md`.**
  - Intro: replace "`flow` owns the cursor, the state machine, the gates and the per-turn orders." with "This skill holds the orders and moves of `strategy.brainstorm` and `strategy.spec`. `vibe flow` keeps the cursor, the gate and the write rules."
  - Before `## 1. Align` add:

```markdown
## Moves

| From | To | Command |
|---|---|---|
| `idle` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` |
| `strategy.brainstorm` | `strategy.spec` | `vibe flow state set strategy.spec --confirm`, after approval |
| `strategy.spec` | `strategy.brainstorm` | `vibe flow state set strategy.brainstorm` |
| either | `idle` | `vibe flow state set idle`: finish or abort |

To resume, `vibe flow status` prints where the work is and `vibe flow orders` prints what the current state asks
for. Never hand-edit `.vibe/run/flow/state.json`.

If a delegate is unavailable, say so and do the step inline, once. Doing it yourself by choice needs the
user's explicit word. Set the model on every dispatch; the repository's instructions name it.
```

  - `## 2. Approve`: add "Approval is the user's own words: a literal reply naming the gate (`approve direction`) or a clear yes to the question above. Silence, another gate, another agent, a standing instruction not to ask, or your own judgement is not approval."
  - `## 3. Write`, step 5: append "Refresh the rules digest with `vibe flow render active-rules --write`."
  - `## Exit verdict`: after "Report the verdict, then `vibe flow state set idle`." add "Then run `vibe reflect`, give its open questions to one small subagent, and store its answers with `vibe reflect answer <report> --file <answers.json>`."
  - Delete `## Hand back to the machine` and its paragraph.
- [x] **Step 5: Edit `flow/SKILL.md`.** `## strategy`: replace "This skill keeps the cursor and the orders." with "It holds their orders and moves. This skill keeps the cursor."
- [x] **Step 6: Run** `cargo test -p vibe-flow -p vibe` — PASS. `cargo run -q -p vibe-flow -- orders strategy.spec` prints `skill=strategy · write · …`.
- [x] **Step 7: Commit** `feat(strategy): hold the strategy orders and moves`

### Task 6: Steering reaches the owner, and the text is true

**Notes:** `docs/spec/decisions/d68-flow-is-infrastructure.md`

**Files:**
- Modify: `vibe/SKILL.md`, `flow/SKILL.md`, `flow/state-machine.json` (`$comment`), `flow/AGENTS.md`, `flow/README.md`, `AGENTS.md`, `CHANGELOG.md`
- Test: `crates/vibe/tests/payload.rs` (`task_to_pr_installed_router_keeps_standalone_routes`)

- [x] **Step 1: Change the test.** Replace the first route pair with:

```rust
        (
            "About the active flow: continue, approve, abort or where it stands",
            "the owner of the state that `vibe flow status` prints: `quick`, `strategy`, else `flow`",
        ),
        (
            "`/flow`, or set up or repair vibe in a repository",
            "`flow`",
        ),
```

- [x] **Step 2: Run** `cargo test -p vibe --test payload standalone_routes` — FAIL.
- [x] **Step 3: Edit `vibe/SKILL.md`.** Replace the first table row with:

```markdown
| About the active flow: continue, approve, abort or where it stands | the owner of the state that `vibe flow status` prints: `quick`, `strategy`, else `flow` | that state's orders and moves |
| `/flow`, or set up or repair vibe in a repository | `flow` | the cursor, the state machine and the gates |
```

  Under the table, replace "`flow` takes over once the cursor moves. `spec` and `flow` are not alternatives. `flow` sequences the work and hands its spec states to `spec`; `spec` decides what the rules are, `flow` decides when they are written. `review` is called by `flow`'s verify state" with "Each keeps its own states once the cursor moves; `flow` keeps the feature and setup states. `spec` says what a spec holds, and `strategy` decides when its rules change. `review` is called by the verify states". In "`flow` or `task`?", replace "Steering is `flow`; the rest is `task`." with "Steering takes the first row; the rest is `task`."
- [x] **Step 4: Fix the untrue text.**
  - `flow/SKILL.md` under `## Orders (D12)`: "Per-turn orders, one byte-stable block per state that links `vibe`; only `<feature>` interpolates. The `strategy.*` and `quick.*` blocks are in those skills. `vibe flow orders` resolves the current one."
  - `flow/state-machine.json` `$comment`: "the orders live in the linked vibe skill's SKILL.md `## Orders (D12)` section" becomes "the orders live in the `## Orders (D12)` section of the skill that the state names (`vibe` means the flow skill)".
  - `flow/AGENTS.md` row `SKILL.md`: "Flow procedures, doctrine, and the orders of the `feature.*` and `setup.*` states".
  - `flow/README.md` row `SKILL.md`: "The flow procedures, and the orders of the feature and setup states".
  - `AGENTS.md`: the "Per-turn inject / D12 orders-in-skills" row says "**Live** — orders sourced from the skill each state names, via `vibe flow orders`"; the **Routing** bullet says "per-turn orders live in the skill each state names (D12, D68): `quick`, `strategy`, else `flow`; the machine holds the `skill` link, not prose. `vibe flow orders` resolves the current state's orders." Edit nothing inside the managed markers.
  - `CHANGELOG.md`, under `## [Unreleased]` `### Changed`: "- The `quick` and `strategy` skills hold their own work orders and cursor moves; loading one is enough. `vibe flow doctor` warns when a state has no orders."
- [x] **Step 5: Run** `cargo test -p vibe-flow -p vibe` — PASS.
- [x] **Step 6: Commit** `docs(skills): send steering to the state's owner`

### Task 7: Whole check

**Notes:** `docs/spec/tech/ci.md`, `docs/spec/tech/evals.md`

**Files:** none.

- [x] **Step 1: The blocks moved unchanged.** Compare the saved blocks with the new ones; only the `skill=` word may differ:

```bash
for s in quick.triage quick.fix quick.verify strategy.brainstorm strategy.spec; do
  f=${s%.*}/SKILL.md
  diff <(grep -A1 "<!-- vibe:orders:$s -->" "${TMPDIR:-/tmp}/orders-before.txt" | sed -n 2p | sed 's/^skill=vibe/skill=X/') \
       <(grep -A1 "<!-- vibe:orders:$s -->" "$f" | sed -n 2p | sed 's/^skill=[a-z]*/skill=X/') && echo "same $s"
done
```

  Expected: five `same` lines.
- [x] **Step 2: Run** `bash scripts/check.sh check --base origin/claude/kind-ride-wene2g` — spec, lint, tests, `eval/selftest.py` and the free e2e probe pass.
- [x] **Step 3: Run** `cargo run -q -p vibe-spec -- validate --strict` — 0 errors, 0 warnings.
- [x] **Step 4: State the eval result.** D63: no model eval ran; the user excluded paid evals. Report that nothing measures whether agents follow the moved text, `go-void` included.
