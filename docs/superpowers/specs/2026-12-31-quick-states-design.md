# Quick owns its states — design

Status: draft, not approved, nothing built.

**The request**, as the coordinator session sent it: "vibe quick flows that own their states and flows instead of relying on vibe flow infra".

**What this design gives, plainly.** The recommended approach A gives `quick` its orders and cursor moves. State storage, edges, requirements, write rules and hooks stay in `flow`. That is less than the literal request. It is recommended because [D68](../../spec/decisions/d68-flow-is-infrastructure.md) says "The machine stays". Approach B is the closest to the literal request.

The mechanism is shared with the strategy design: `docs/superpowers/specs/2026-12-31-strategy-owns-states-design.md` on branch `claude/spec-refactor`, commit 8f00416. "The strategy design" below means that file.

## Context

- **Serves:** [D68](../../spec/decisions/d68-flow-is-infrastructure.md) (workflows are the skills, flow is the infrastructure), [D67](../../spec/decisions/d67-debug-is-diagnosis.md) (`quick` is the one workflow for direct changes), and requirements 5, 7 and 8 in [requirements](../../spec/concepts/requirements.md).
- **Constrained by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D15](../../spec/decisions/d15-content-is-data.md) (`policy.json` is the only source of write rules), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (one writer checks every move), [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) (the session moves the cursor), [D56](../../spec/decisions/d56-the-spec-is-context.md) (only strategy changes rules), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (no gate for direct work), [D60](../../spec/decisions/d60-workflows-not-tools.md) (orders apply only while a cursor is active), [D65](../../spec/decisions/d65-task-runs-end-to-end.md) (a workflow calls the machine), [D66](../../spec/decisions/d66-orchestrator-first.md) (roles). [D62](../../spec/decisions/d62-autopilot-on-a-leash.md) was checked and is not touched.

## Goal

Loading `quick` is enough to take a direct change from start to end: procedure, orders and every cursor move.

**Non-goals:** new states, edges, gates or commands; moving the `feature.*` orders, whose owner D68 leaves open; direct work without a cursor.

## What `quick` depends on

| Fact about `quick` | Today | After A | After B |
|---|---|---|---|
| Procedure and cursor moves | `quick` | `quick` | `quick` |
| **Orders** | `flow/SKILL.md` | **`quick`** | **`quick`** |
| Edges, the simplify requirement | `flow/state-machine.json` | same | **`quick/states.json`** |
| Which states build, verify or start new work; receipt `quick.md`; findings go to `quick.fix` | State names in Rust: `hook.rs`, `inject.rs`, `requires.rs`, `cmd/{state,review,compound}.rs` | same | **`quick/states.json`**, if Rust reads roles instead of names |
| Write rules | `flow/content/policy.json` | same | same (D15) |
| State storage, writer, ledger, hooks | `flow`, one cursor | same | same |

So the answer to the maintainer's "did you move quick cursor from flow into quick?" is: the moves yes, the orders not yet, the cursor itself no.

## Approaches

| | What | For | Against |
|---|---|---|---|
| **A. Quick owns orders and moves (recommended)** | The machine names `quick` as the owning skill | Loading `quick` is enough. Small. Every gate keeps working. Same mechanism as strategy | Less than the literal request |
| B. Quick also declares its states | `quick/states.json` holds edges, the requirement, roles and receipt. One cursor | Closest to the request. A state changes in one folder | More to build, and D68 must change. If the declaration is lost, the simplify requirement goes with it (`quick` has no human gate) |
| C1. Own cursor file | A resolver finds the active cursor | A quick change can run while a feature or strategy cursor is open. Today that work must leave its state first | Two cursors can disagree about write rules. A reader that misses the resolver sees `idle`, and its gate stays silent |
| C2. No cursor | `quick` is only a procedure | It is what [D59](../../spec/decisions/d59-the-request-is-the-approval.md) plans for M2 | Four checks lose their source, see below |

**B without a runtime loader.** A build step can merge `quick/states.json` into the machine, so no file can be missing at run time. This repository reads `flow/state-machine.json` straight from the checkout, so the merged file must be committed, with a test that it is current.

**What the cursor still does for `quick`.** It adds no approval. It tells the checks that a change is open:

1. Stop asks for a passed review.
2. The move to verify asks for a simplify pass and refuses leftover probes.
3. A receipt from earlier work is refused. This check reads the start of the work from the ledger, not from the cursor.
4. A new session can resume.

Requirement 8 wants a review of every code change. So without a cursor, some small record must still say that a change is open, how far it is and when it began. M2 has to choose that record.

## Recommendation

**Build A, together with strategy.** Keep the cursor and the machine shared. Reject C1.

Do not build B now. M2 may remove the `quick` states, and then their declaration is waste. Build B if the maintainer wants the literal request, or when a workflow must change its states without touching `flow`.

## The mechanism

It is the one in the strategy design, section "Change": **the machine names the owning skill, and `orders.rs` reads the orders block from that skill.** A workflow that adopts it does four things:

1. Set `skill` on its states.
2. Move its `vibe:orders:<state>` blocks into its `SKILL.md`.
3. Name there every cursor move and explain every other step that the blocks mention.
4. Check that no other state relied on text in the moved blocks. For `quick` one did, see [Tests](#tests).

The shared part is one resolver fix and one test helper. They are written once, for both.

**The fix is needed.** Checked with the binary built from this branch: in a repository with its own `.agents/flow`, a state that links `quick` and no `.agents/skills/quick`, `vibe flow orders quick.triage` prints `state=unknown · …` and exits 0. With the skill on disk it prints the block. The cause: `embedded_skill` in `paths.rs` answers only when the machine itself comes from the binary. The status screen loses the verdict too, because it reads the receipt path from the orders text.

**Two corrections to the strategy design:**

1. *Lookup order.* It says: disk first, then the binary. The orders should come from where the machine came from:

   | Machine from | Look in |
   |---|---|
   | the binary | the binary, then disk |
   | the repository | disk, then the binary |

   In both cases the first copy that has the block wins. Disk first everywhere would let a stale `.agents/skills/quick` override the orders of a newer binary. Today the binary wins there.
2. *Files.* The fix also needs `paths.rs`, not only `orders.rs`, for the reason above.

With `--vibe-dir`, the named folder is "used as given" today. The plan must say if the binary may fill in there; my proposal is no.

## What is specific to quick

| Where | Change |
|---|---|
| `flow/state-machine.json` | `skill` of the three `quick.*` states becomes `quick` |
| `quick/SKILL.md`, orders | Gains the three blocks at its end, with `skill=quick` and otherwise the same bytes |
| `quick/SKILL.md`, procedure | Gains two steps that only the orders name today. **Reflect:** after `vibe flow compound`, and after a docs-only change goes to `idle`, run `vibe reflect`, give its open questions to one small subagent, store them with `vibe reflect answer`. That procedure is only in `flow/SKILL.md` now, and step 4 of `quick` says "stop here" before it. **Verify:** use `superpowers:verification-before-completion` |
| `quick/SKILL.md`, rest | "`flow` owns the cursor, the gates and the per-turn orders" becomes "`vibe flow` keeps the cursor; this skill holds the orders and moves". Says how to resume and abort, names `vibe:debugger`, says what a worker is |
| `flow/SKILL.md` | Loses the three blocks. Keeps the state table and the `## quick` pointer. `feature.verify` names `superpowers:verification-before-completion` with its prefix |
| `vibe/SKILL.md`, first row of the route table | Continue, approve, abort or "where does it stand" goes to `flow` today, and the first match wins. New: read `vibe flow status`, then load the skill that owns the state. `flow` stays for `/flow`, setup and repair, and states no workflow owns |
| `vibe/SKILL.md`, text below the table | "`flow` takes over once the cursor moves" and "Steering is `flow`" no longer cover `quick` |

**Text that becomes untrue** and changes with it:

| Place | It says |
|---|---|
| `flow/state-machine.json`, `$comment` | Orders live in the linked vibe skill's `SKILL.md` |
| `flow/AGENTS.md:14`, `flow/README.md:119` | `flow/SKILL.md` holds the per-turn orders |
| `AGENTS.md:69` and `:101` | Orders come from the linked `vibe` skill |

- **No gate.** Strategy must carry approval rules; `quick` has none to carry. Its stops are in the request rule.
- **`debug`** has no states and no orders of its own (D67). It works in the `quick.*` states and already names its moves.
- **`task`** needs no change. Its full path uses `feature.*`. Without vibe or a spec root it borrows `quick.*` and already loads `quick`, "it owns these states". Those runs then see the orders of the skill they loaded.
- **Hooks, gates, `policy.json`, ledger, receipts, `vibe flow compound`, status screen, `vibe reflect`:** unchanged.
- **Links that stay:** the builder agent, the role table and the helper list are shared by workflows and remain in `flow`. They are files to open, not a second skill to load.

## Migration

State names, cursor, receipts, ledger and commands stay as they are, so open work continues.

| Repository | What happens |
|---|---|
| No flow data of its own | Machine and orders come from the same binary. Nothing to do |
| Old copy of the machine | Its states still link `vibe` and its own `SKILL.md` still has the blocks. Works as before |
| New machine, no `quick` skill beside it | The binary's copy answers, once the fix is in |
| **Old machine, but `flow/SKILL.md` updated by hand** | The states link `vibe`, and the blocks are gone. Tried on this branch: `vibe flow orders quick.fix` prints `state=unknown`, and `vibe flow doctor` still says `ok   machine`. The `conduct:` line disappears too, because `inject.rs` reads the model tier from the orders |
| This one, with an older installed `vibe` | Works: that binary follows the link, and `.agents/skills/quick` exists |

**Fix for the row in bold:** `vibe flow doctor` resolves the orders of every state and warns, with the state's name, when one does not resolve. That covers every cause and every workflow. No extra fallback in the resolver: guessing a skill from the state name would hide a broken copy.

## Tests

**Claims to test**

| Claim | Test that can fail |
|---|---|
| Orders resolve from each source alone | Binary only; repository with the skill; repository without it; old machine; a disk copy without the block; a stale disk copy next to the binary's machine |
| A broken copy is visible | The partial migration above makes `doctor` warn |
| Orders have one source | Each block is read from the skill that the state names; `flow/SKILL.md` holds no `quick` block |
| Loading `quick` is enough | Remove the orders blocks from `quick/SKILL.md` first. Every `vibe …` command in the blocks, "reflect" and each delegate of a `quick` state must still be in the rest |
| Steering reaches the owner | The route-table test in `crates/vibe/tests/payload.rs` pins the new first row |
| Size | Average at most 275 bytes, rounded down. Today 3565 bytes over 13 states (274.2). After both moves 3576 (275.08), which passes only by rounding, with 11 bytes left. T3 changes the texts, so measure again after it |
| Behaviour holds | Tier 1 evals, above all `go-void`, against the baseline ([evals](../../spec/tech/evals.md)), or a statement that none ran. The plan names the spend |

**Existing tests that change.** I applied the bare move to a scratch copy and ran the `vibe-flow` and `vibe` tests. These fail:

| Test | Needs |
|---|---|
| `state_machine.rs` (3 tests) | Read orders and delegates from the skill the state names. Line 103 also fails for `feature.verify`: the only prefixed `superpowers:verification-before-completion` in `flow` sat in the `quick.verify` block |
| `review_prose.rs:45` | Read the `quick.verify` block from `quick` |
| `cli.rs` (3 golden tests), `hook_prompt.rs:342` | Seed the `quick` skill; goldens get `skill=quick` |
| `orders.rs:432`, `payload.rs:425` in `crates/vibe-flow/src` | The same, and expect `skill=quick` |
| `repoinit.rs:654` | Read the `quick.triage` block from `quick` |

One test keeps passing but proves nothing: `a_missing_closer_never_leaks_the_file_tail` in `orders.rs` breaks the `quick.verify` block in the `vibe` skill, which nobody reads after the move. Point it at a `feature.*` state.

Once, in the plan and not as a permanent test: a diff shows that the three blocks equal the ones they replace, apart from `skill=quick`.

## Decisions

**A needs no change to a rule.** D68 already says: "A state's orders are authored once, in the workflow skill that owns the state." D12, D15, D27, D59, D65 and D67 hold as written. So there is no tension note. After the build, strategy updates one status line in D68:

Old:

```text
**Status:** approved as direction on 2026-12-31. Not built; its own change after `quick` and `debug`
([D67](d67-debug-is-diagnosis.md)).
```

New:

```text
**Status:** approved as direction on 2026-12-31. Built for `quick` and `strategy`. The `feature.*` and
`setup.*` orders still sit in `flow`.
```

**Only if the maintainer picks B,** the second bullet of D68 changes first:

Old:

```text
- *The machine stays.* Cursor, states, gates, review and wrap-up stay one machine, reached through `vibe flow`.
  A workflow calls the machine, never the reverse ([D65](d65-task-runs-end-to-end.md)).
```

New:

```text
- *The engine stays.* Cursor, writer, gate checks, review and wrap-up stay one engine, reached through `vibe flow`,
  with one cursor per checkout. A workflow declares its states, edges and gates as data that the engine reads.
  A workflow calls the engine, never the reverse ([D65](d65-task-runs-end-to-end.md)). Write rules stay in
  `policy.json` ([D15](d15-content-is-data.md)).
```

**Only if the maintainer picks C2 now,** D59 must also say what keeps the review check alive. This design proposes no wording for that; it belongs to M2.

## Shape changes

- `parts/flow/flows/workflow-surface.md` — the orders of a state live in the skill that the machine names
- `plan.md` — the "Spec ahead of the repo" section: the `quick` orders have moved

## Build order

Relayed by the coordinator session, not heard from the maintainer here: the maintainer chose **one pull request for `strategy` and `quick`**, in a single stack on pull request #318 (`quick` and `debug`). The spec refactor session builds it. Nothing merges without the maintainer.

1. Pull request #318.
2. The spec model work T2 and T3. T3 replaces the `quick.triage` and `quick.fix` orders (`2026-12-31-spec-lookup-wiring.md`, Task 3, on `claude/spec-model-rules`). Its text is older than the `debug` skill and the `builder`. Applied as written, it would undo D66 and D67 in the orders. So T3 first rebases these two lines on #318 and adds only the note lookup.
3. This design and the strategy design, together.

## Open choices for the maintainer

1. **How much does `quick` own?** Recommended: orders and moves (A). B also gives it its edges and requirement, which is closer to your request. C1 gives it a cursor of its own.
2. **Does direct work lose its cursor in M2, as D59 says?** Recommended: decide in M2. My lean: none for docs-only changes, and a small record for code changes, because the review check needs one.

## Approvals needed

1. Choice 1. A needs no strategy session before the build; B does.
2. Plan gate, `feature.plan>feature.impl`, once a plan exists. This design approves no code.
3. Ship gate, `feature.verify>feature.compound`. One answer may cover both gates.
