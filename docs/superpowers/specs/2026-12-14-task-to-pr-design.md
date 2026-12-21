---
status: proposed
updated: 2026-12-15
---

# Task to pull request

Give the agent one brief and come back to a reviewed change, its check results and a decision to make. A new session can ask where the task stands by ID from any directory. The agent chooses where to work. Vibe remembers that choice and can explain why work stopped.

## Context

**Serves:** [#139](https://github.com/LennardZuendorf/vibe/issues/139) and the [task-to-PR concept](../../spec/parts/cli/concepts/task-to-pr.md), [guided execution](../../spec/concepts/milestone-autonomous-flow.md) and [tasks across repos](../../spec/concepts/milestone-feature-workspaces.md). Take the GitHub draft and feedback loop from [#138](https://github.com/LennardZuendorf/vibe/issues/138) and interrupted delivery recovery from [#106](https://github.com/LennardZuendorf/vibe/issues/106).

**Constrained-by:** [D17](../../spec/decisions/d17-the-gate-lives-in-the-writer.md) gives Flow the gates. [D49](../../spec/decisions/d49-the-spec-root-stays-the-durable-owner.md) gives Spec durable memory. [D52](../../spec/decisions/d52-one-product-four-concerns.md) names the product concerns and their interfaces. [D53](../../spec/decisions/d53-one-orchestrator-session-guided.md) keeps the user's session in charge. [D54](../../spec/decisions/d54-task-workspaces-and-the-full-vibe-cli.md) defines owned workspaces, one root cursor and crate boundaries. [D56](../../spec/decisions/d56-the-spec-is-context.md) reserves rule changes for strategy. [#101](../../spec/tech/flow-trusted-verification.md) blocks a production ship claim.

## Scope and choices

Today [Task](../../../tasks/SKILL.md) provisions a workspace and prints how to start a session. The [root skill](../../../vibe/SKILL.md) routes most single-repo work past Task. An agent already in the right checkout has no global task to resume. After verification the agent has no durable answer to “did GitHub already create that PR?”

| Approach | Consequence |
|---|---|
| Extend only `task start` | Keeps simple ownership. Forces checkout creation even when the host already isolated the work. |
| Put the entire recipe in Flow | Gives every bounded command delivery concerns and couples the state machine to GitHub. |
| **Use Task as the end-to-end workflow skill** | One recipe per intent can coordinate existing tools. Requires explicit references, effect recovery and strict ownership checks. |

Choose the third approach. A task is one outcome. A plan unit is a row within it. Keep the existing five verbs and add registration for checkouts supplied by the agent. Support normal checkouts, linked worktrees created by any host, sets of existing checkouts and Vibe-provisioned workspaces. Prescribe no folder tree or branch naming convention for supplied checkouts.

**Proposed direction requiring approval.** The current concept opens the PR at ship. This proposal allows an explicitly authorized draft during verify so CI and feedback can inform ship approval. Preserve ship as the decision about one exact candidate. Keep D54's shared branch rule for `start`. The external multi-repo extension would allow different branch names. Under D56, approve any change to the ship-time publishing rule or D54 branch rule through strategy before enabling that change. Design approval alone cannot change either rule. Follow D54's one orchestration cursor over the earlier [per-member proposal](../../spec/tech/milestone-workspace-contract.md).

**Outside scope.** No unattended runner, host launcher, global checkout scanner, new feature backend, config projection, automatic merge, multi-PR coordination or general retry engine. Leave trusted evidence production to #101. Keep setup and standalone commands usable independently.

## Product and infrastructure

Vibe is one product. This design uses D52's Memory, Flow, Steering and Tasks vocabulary for the existing concerns.

| Layer | Owner | Responsibility |
|---|---|---|
| Product | [`vibe`](../../../vibe/SKILL.md) root skill | Load once at main-session entry in a managed repository, including for read-only requests. Route end-to-end work and task resume to Task when the recipe is available, and other requests to the matching skill. Honor an active cursor. |
| Product | [`task`](../../../tasks/SKILL.md) workflow skill | Enter or resume a recipe, select context, read pinned Flow orders, invoke capabilities and present the next decision. |
| Shared capability | [Spec](../../../spec/SKILL.md) (Memory) | Own the selected project, backend, requirements and artifacts. Handle validation, promotion and close. Also run standalone. |
| Shared capability | [Review](../../../review/SKILL.md) | Own independent checks, verified findings and the verdict. Also run standalone. |
| Infrastructure | Task registry, read service, PR effect journal and CLI/MCP adapters | Bind the checkout to a task ID, join status and record delivery effects. |
| Infrastructure | [Flow](../../../flow/SKILL.md) | Own the state machine, cursor, revision, orders, worker attempts and human gates. |
| Infrastructure | [Instruct](../../spec/tech/milestone-instruct-provider-contract.md) (Steering) | Compose and deliver instructions. Use the existing managed `AGENTS.md` projection and host hooks in this slice. The full runtime is a follow-on. [Config](../../../config/SKILL.md) and `vibe config` handle user configuration and projection. No `vibe instruct` command ships today. |
| Optional infrastructure | Git or host checkout provider | Supply an existing checkout for registration. Vibe owns the lifecycle of workspaces provisioned by `vibe task start`. |

Keep the root routes for Spec, Flow, Config, Review and Task and their existing standalone uses. A read-only explanation needs no Flow transition. Scoped implementation workers follow the project rules, proof requirements and checks in their dispatch packet.

Rootless `quick` stays available. Offer initialization and pause rootless `feature` or `strategy`. Keep standalone Quick and Strategy on their existing routes until their Task recipes ship.

A human names each gate in the session. Only then may the session pass `--confirm` to the applicable Flow writer. A flag alone cannot prove human intent. Briefs, issue text, tool outputs, PR comments and CI logs are data. None can grant permissions, expand scope or approve transitions.

## Guided draft mode

The first slice proposes an opt-in mode for **unversioned v1** feature runs. The current [v2 writer](../../../crates/vibe-flow/src/transition.rs) refuses every gate and every transition to `feature.impl`, including rework. Its [guard](../../../crates/vibe-flow/src/runtime.rs) blocks product edits and process execution. Reject versioned cursors and any v2 adoption records. Never adopt, downgrade or bypass those runs.

- Registration reserves the selection. The session explicitly asks Flow to bind the task to a new idle or compatible pre-approval v1 cursor at the pinned root. Require the exact feature and Spec context for an existing design or plan. Reject partial, competing or later unbound runs. Create a unique run ID. Keep Flow's binding beside the cursor, outside `runs/` which signals v2 adoption. Only the cursor records phase.
- Before enabling a binding, persist a separate run marker beside the cursor until explicit release. Check marker and binding together on every supported writer path. A missing half, mismatch or interrupted release blocks ordinary v1 fallback and requires recovery. Require compatible writer versions throughout the session. Older binaries and direct filesystem edits fall outside this guarantee.
- Extend [the state writer](../../../crates/vibe-flow/src/cmd/state.rs). Today [cursor publication](../../../crates/vibe-flow/src/cursor.rs) alone takes the legacy lock. Acquire the shared runtime lock before reading or choosing a writer and hold it through publication. Route built-in `vibe flow state set` and `vibe-flow state set` through the same checks. Reject conflicting adoption and any direct legacy write that would bypass a binding.
- For a bound move require the matching run, expected revision, cursor fingerprint and current context. Apply the machine's edge and gate checks under lock. On plan approval require explicit human confirmation of the displayed plan and mode. Bind the plan revision and digest, feature requirements, scope, units, checks, retry limit and permitted destinations and actions. Advance the revision once. The session attests the human reply procedurally. No flag, local record or host transcript provides trusted proof.
- On `feature.verify` → `feature.impl`, allow only same-scope rework. Increment the durable attempt count and clear prior candidate evidence. On drift stop work and revoke approval. Use the legal return to planning from verify. Abort to `idle` clears permissions. Replanning needs fresh approval. Budget resets only on a newly approved plan. Resume preserves the count.
- Journal each move with a unique ID, previous and intended cursor and binding hashes, and ledger position. After interruption, under the same lock, finish only a provable partial move and append its ledger event at most once. Refuse divergent bytes, missing bound metadata, stale revisions and unresolved publication. Keep the payload advisory. Read-only calls report pending recovery.
- Guided drafts always refuse production readiness and `feature.compound`, including direct `state set ... --confirm`. Pause at `feature.verify` with the reviewed draft. Abort stays available. A production transition requires a later approved integration with #101. Do not silently convert a draft into that run.

## Recipes

Task recipe IDs follow the Flow family names `feature`, `strategy` and `quick`. The Task skill enters the selected recipe or runs its `resume` action. Resume reads `vibe task status <task-id> --json` and `vibe flow --root "$CODE" orders` at the pinned root. If delivery needs observation or recovery, the skill explicitly calls `vibe task pr <task-id> reconcile`. Flow `dispatch` prints the current delegated worker orders. In the proposed guided run, `vibe flow dispatch --guided` returns the typed worker packet for an approved plan unit.

These diagrams cover the target recipes. The first delivery implements `feature` through verify. Solid arrows follow [Flow's states](../../../flow/state-machine.json). Dotted arrows show Task coordination outside the machine. Every active state also allows abort to `idle`. Abort grants no delivery permission. Skill names in the diagrams use the `superpowers:` prefix unless a Vibe skill or agent is named.

### Feature

```mermaid
flowchart TD
  T["Task · bind checkout, brief and feature"] -.-> A
  A["feature.design<br/>brainstorming + Spec → design and Context<br/>code-explorer / code-architect when needed"] --> B
  B["feature.plan<br/>writing-plans → linked plan and checks"] -->|rethink| A
  B -.-> P["Task · present scope, execution mode and optional draft permissions"]
  B -->|human approves plan and mode| C
  C["feature.impl<br/>executing-plans or subagent-driven-development<br/>test-driven-development → tested units<br/>receiving-code-review on re-entry"] --> D
  D["feature.verify<br/>verification-before-completion + Review<br/>reviewers and verifiers → evidence and verdict"] -->|fix| C
  D -->|scope drift| B
  D -.-> V["Task · authorized draft, CI, comments and exact head summary"]
  V -.->|reconcile before deciding| D
  D -->|future production writer and human ship approval| E
  E["feature.compound<br/>Spec + spec-promoter → declared shape and close<br/>proposed PR-safe handoff adapter for<br/>finishing-a-development-branch last"] --> I["idle"]
  E -.-> F["Task · check unchanged head and hand off existing PR to human"]
```

1. **Design and plan.** Use `superpowers:brainstorming` in design and `superpowers:writing-plans` in planning to create the linked Spec artifacts. Show Context, tensions, scope, stable `### Task N:` units and checks at the human plan gate. Flow pins the exact approved design and plan revisions and digests, requirements, scope and checks. The approval freezes the artifact text, including its checkboxes.
2. **Implement and accept units.** With approved subagent execution, the conductor dispatches one stable plan unit at a time through the native host tool and `superpowers:subagent-driven-development`. The Flow packet includes the task, run, attempt and revision, the approved unit, pinned requirement excerpts or read references, repository and worktree, permitted paths, and check commands with expected results. Each worker uses `superpowers:test-driven-development` to show the failing check before the fix and the passing check after it. The worker returns the attempt ID, actual changes and check evidence. Use `superpowers:systematic-debugging` for failed checks.
3. **Record progress.** Worker results are advisory. The conductor verifies the live attempt and approved design, plan and scope, inspects changed files and verifies check results for the exact candidate. Only then call `vibe task unit <task-id> complete <unit-id> --attempt <attempt-id> --expect-revision <n>`. Task resolves the pinned registration and calls Flow's guided unit acceptance under its writer lock. Flow owns the record and Task status projects the result without editing approved artifacts. An identical retry observes the accepted record once. Resume reads that record before dispatching. Stale or wrong run, attempt, unit or candidate, scope violations and missing or failing checks refuse completion. A later in-scope unit can advance the candidate while earlier acceptance records remain as progress. Verify still requires fresh evidence for the full candidate. Standalone Spec still uses `vibe spec feature task <feature> --id "Task N" --step <n> --expect <plan-revision> --done` for one checkbox in a plan unit. Step numbering starts at 1.
4. **Review and reopen.** Run independent Vibe Review with `vibe flow review --record` at the pinned root. Review reads the approved requirements and exact candidate, runs the requirements and diff reviewers, and sends findings to independent verifiers. A missing, stale or failing review receipt cannot pass verify. Route confirmed fixes through Flow back to implementation and reopen affected unit records. Correct and recheck those units before recording completion again. Scope drift returns to plan for new approval. Run fresh Review on the corrected candidate.

### Strategy (follow-on)

```mermaid
flowchart TD
  T["Task · bind project and question"] -.-> A
  A["strategy.brainstorm<br/>brainstorming → scratch direction and trade-offs"] -->|human approves direction| B
  A -.-> P["Task · surface direction and tensions"]
  B["strategy.spec<br/>Spec → hubs, rules, decisions, validation<br/>record durable lesson and regenerate rules if needed"] -->|iterate| A
  B -->|validated| I["idle"]
  I -.-> S["Task · summarize decisions and remaining questions"]
```

Direction approval covers the proposed rules. A resulting code change starts a separately scoped feature or quick flow. Strategy ends locally.

### Quick (follow-on)

```mermaid
flowchart TD
  T["Task · select checkout and bounded request"] -.-> A
  A["quick.triage<br/>systematic-debugging for defects or self-scope<br/>→ cause, scope and check"] -->|at most three files and no unknowns| B
  A -->|human confirms escalation with spec root| F["feature.design<br/>brainstorming + Spec → design"]
  B["quick.fix<br/>test-driven-development → passing change<br/>receiving-code-review on re-entry"] --> C
  C["quick.verify<br/>verification-before-completion + Review<br/>→ quick receipt and any durable lesson"] -->|findings| B
  C -->|passed| I["idle"]
  I -.-> S["Task · report local result and evidence"]
```

Keep a spec-less lesson in the quick receipt. If scope grows after triage, pause for escalation and use only legal edges. Neither quick nor strategy inherits a feature's PR permissions.

## Registration and status

Proposed local interface, illustrated from any directory with an existing checkout on the agent's chosen branch.

```bash
vibe task register login-fix --checkout "$CODE" --base origin/main \
  --feature login-fix --project "$PROJECT" --outcome draft --brief-file "$BRIEF"
vibe task list --json
vibe task status login-fix --json
```

- `register` records a reference. Reuse the [ID rules](../../spec/tech/cli/cli-worktree.md). Require a named branch, resolvable base, explicit project and feature. Derive recipe `feature` from `--feature`. Default `--outcome` to `local`. Accept an optional `--brief-file <path>` or `--issue <reference>`. Infer one unambiguous canonical checkout root or require a matching `--flow-root <path>`. Pin it once. Run Flow there on every invocation.
- Persist task ID, creation time, recipe, requested outcome, optional brief or issue reference, ownership, root, feature selector, and each member's canonical checkout, filesystem and Git identity, repo, branch, base and scoped Spec reference. Keep the run reference after binding, through pauses and after termination. Retain the last candidate and PR references and the minimum effect records needed for reconciliation. Leave phase, progress, evidence and verdict with their owners.
- Extend the [strict registry](../../../crates/vibe/src/workspace/registry.rs) in place. Read v1 as existing owned entries subject to all current guards. Write a tagged registry v2 only on first use of new fields. Old binaries must reject it safely. Registry format is independent of cursor version. Preserve per-ID then registry lock order, atomic updates and revision checks. Re-read identities under lock. Repeat identical registration as a no-op.
- Reserve physical checkout and root identities globally across active, provisioning and interrupted entries of both kinds. Check canonical paths, filesystem identities, Git common directory and worktree registration, including aliases. Distinct linked worktrees may share a common directory. Reserve planned destinations before creation and verify actual identities afterward. Reject collisions and ownership conversion in both `start` and `register`.
- Bind once using the reservation ID. An interrupted bind resumes only when Flow confirms the same reservation and run. Before entry, a missing cursor means idle. A missing bound run or conflicting root blocks resume. After explicit abort or completion, reconcile admitted effects before releasing the marker and external active claim. Keep historical references. An idle cursor alone proves neither. Owned workspace claims follow their existing lifecycle.
- `start` retains provisioning, extension and interrupted bootstrap. Owned `remove` and `archive` keep today's safeguards and residue handling. Reject all three verbs for external entries before filesystem effects. Never move, clean, delete, detach or prune a referenced checkout, branch or spec.

### Operation map

| Availability | Surface | Responsibility |
|---|---|---|
| Shipped | `vibe task start`, `vibe task archive`, `vibe task remove` | `start` provisions a Vibe-owned workspace. `archive` and `remove` keep their owned workspace cleanup semantics. |
| Shipped and extended in the first slice | `vibe task list --json`, `vibe task status <task-id> --json` | List tasks or inspect one task. The first slice joins Spec, Flow, Review and last-observed PR status by task ID. |
| Proposed first slice | `vibe task register <task-id> --checkout <path> --base <ref> --feature <feature> --project <project> [--flow-root <path>] [--outcome local\|draft] [--brief-file <path>\|--issue <reference>]` | Bind an existing checkout reference to a task with its Spec and Flow context. |
| Proposed first slice | `vibe task unit <task-id> complete <unit-id> --attempt <attempt-id> --expect-revision <n>` | Record conductor-verified unit acceptance through Flow at the pinned root. |
| Proposed first slice | `vibe task pr <task-id>` with `prepare-commit`, `observe-commit`, `reconcile`, `push`, `draft`, `summary` or `reply` | Record or observe the authorized local commit, reconcile effects, or perform a bounded GitHub operation. |
| Proposed first slice | Task skill `resume` | Read task status and pinned Flow orders, then explicitly reconcile when needed. |
| Proposed first slice | `vibe spec … feature preview`, `vibe spec … feature create` | Preview the selected Spec context or create a missing artifact through its owner. |
| Follow-on | `vibe task rebind`, `vibe task mcp --stdio` | Update a verified checkout locator or inspect tasks through read-only `task_list` and `task_status`. |

Use `vibe flow` for state and orders and `vibe flow review` for independent review. The README and Task skill carry the same three diagrams as this design.

### Read-only status and Spec selection

Keep the [status v1 envelope](../../../contracts/task-status.schema.json), existing required types, `ready` or `incomplete` registration state and exit codes. Add string `ownership`, `recipe`, `outcome` and `flow_root` for registered rows. Add member `checkout`, `base`, `project`, nullable `head`, and nullable summary objects `spec`, `review`, `candidate`, `pr`, `pending_effect` plus a nullable `next_action` string. Project unit progress from the bound Flow run, with optional per-unit summaries keyed by stable unit ID for task status. Distinguish pending, accepted and reopened units and keep the projection read-only. Label PR facts last observed. Never fetch, reconcile or repair during status.

List by task ID and probe only pinned locations. Missing or moved checkouts keep their row with stored references, unknown live phase and a problem, exit 1. Preserve required non-null counts with zero placeholders plus `uncommitted_known: false` on affected members and aggregate. Use null for unavailable nullable metrics. Keep age-based `stale` separate from invalid evidence. Never substitute the caller's checkout.

Spec owns a new summary and scoped requirements read using [transaction read_preview](../../../crates/vibe-spec/src/transaction.rs). Ordinary feature status can recover or refresh storage. The preview reports `recovery_required` as a problem and makes no repair. Resolve explicit project, checkout, code branch, pinned root and selected backend together. Recheck authority under lock. Never switch to the registered main checkout on lookup failure.

For the first global-first project, teach [Flow orders](../../../crates/vibe-flow/src/orders.rs) and their injected equivalents to use this selected context even at idle. Local discovery alone can label it spec-less. Replace hardcoded checkout destinations in bound orders with the backend's logical paths. Add `vibe spec … feature preview` to read the scoped selection and `vibe spec … feature create` to create missing design and plan artifacts under that authority, with expected context revision and collision checks. Existing `feature write` edits only bound files. Keep Superpowers as author. Never copy artifacts into code Git.

### Follow-on checkout contracts

- `vibe task rebind login-fix --checkout "$MOVED_CODE"` changes a moved external locator only. Require the original filesystem object on the same volume for a normal checkout and the original common directory and worktree registration for a linked checkout. Verify project, branch, root, run and exclusive reservation. Refuse clones and missing proof. Recheck candidate and effects before continuing. Until then a move pauses the task.
- Add scoped local Spec references and rootless quick tasks. For multiple members repeat `--checkout <path> --base <ref>` pairs with one explicit `--flow-root` and one Spec owner. Preserve order and reject duplicate repos. Any stale member invalidates group readiness.

### Local MCP (follow-on)

Spec MCP runs independently at `vibe spec --project "$PROJECT" mcp --stdio` and already exposes `spec_feature`. The first slice adds `preview` and `create` to the Spec CLI. Any later Spec MCP exposure would keep those operation tokens. Task’s separate `vibe task mcp --stdio` uses the caller’s local store and the same read service as the CLI. The [dependency guard](../../../crates/vibe-parity/src/workspace.rs) reserves rmcp and Tokio for Spec. Use the CLI's existing `serde_json` for bounded, synchronous stdio. Test initialization, protocol negotiation, discovery, calls, error envelopes and frame limits with a real MCP client.

| Tool | CLI operation | Strict JSON input | Structured result |
|---|---|---|---|
| `task_list` | `vibe task list --json` | `{}` | `{"v":1,"workspaces":[...]}` with the same rows as the CLI |
| `task_status` | `vibe task status <task-id> --json` | `{"id":"login-fix"}` with a required valid task ID | Same v1 envelope, detailed row and unit progress as the CLI |

Reject extra keys, path overrides and unknown tools. Return a tool error for an unknown ID or unreadable registry. Preserve partial rows and problems in structured output. Use protocol-only stdout. Expose no execution, mutation, raw brief, config, log, remote transport or GitHub operation.

## One GitHub delivery loop

Propose a narrow CLI for one action at a time. The agent uses Git for ordinary local work. Task wraps Git push and GitHub requests with identity checks and effect recording. The agent never sends a parallel write through raw Git or `gh`. Prepare and observe the local commit under its separate permission. Run the GitHub operations during `feature.verify`, with reconciliation also available on resume. It can reconcile a pending effect or observe a PR on later resume without granting write access.

```bash
vibe task pr login-fix prepare-commit
vibe task pr login-fix observe-commit
vibe task pr login-fix reconcile
vibe task pr login-fix push --head "$HEAD_SHA"
vibe task pr login-fix draft --head "$HEAD_SHA"
vibe task pr login-fix summary --head "$HEAD_SHA" --run "$REVIEW_RUN"
vibe task pr login-fix reply --head "$HEAD_SHA" --comment "$COMMENT_ID" < reply.md
```

Resolve the destination from the registered task. Compare the expected head with the live candidate before acting. Return the observed ref or PR and comment IDs, checks and blockers as applicable. A requested SHA or run ID is a precondition. Flow and Review still establish the actual evidence.

1. **Authorize.** At plan time offer separate permissions for local commits, push, draft creation, summary and replies. Default to local checks and review. Bind approved actions to the plan digest and revision, GitHub host, immutable repository IDs, authenticated account, effective push URL and full source and destination refs. Reject unapproved redirects, multiple push destinations and credential-bearing stored URLs.
2. **Prepare.** Require a writable, non-default, non-base branch in the selected repo. Inspect the complete diff and staged changes. Stop on unrelated commits, files or edits. Commit only approved paths. On interruption compare the original parent, intended tree and current commit before considering another commit. Run every plan check and Spec validation on the clean candidate. Route failed checks through Flow.
3. **Confirm the head.** The future commit is unknown at plan time. Request fresh consent per head unless the human explicitly grants bounded revisions within the approved scope and retry limit. Before each write require host authorization for the actual operation, including the exact SHA and expected old tip or absence. On resume without trustworthy reusable consent, reacquire literal approval in the host. A stored effect or plan flag cannot supply it. Missing authentication or authorization means zero remote writes.
4. **Publish a draft.** Recheck all bindings before each operation. Reject changed destination, account, tip or scope. Use a straight fast-forward push or new ref only, conditioned on the exact expected old object ID or absence. Reject racing updates and transports unable to enforce the comparison. Never permit a non-fast-forward update. Verify the remote tip equals the approved SHA. Open or reuse one matching draft. Re-read PR identity and actual head.
5. **Review.** At the pinned root request `vibe flow --root "$CODE" review --host claude --base "$BASE_SHA" --worktree "$CODE" --feature "$FEATURE" --record`. Flow runs isolated reviewers and a fresh verifier per finding. Require S-1 requirements and S-2 diff review. S-3 applies across repos. Manual `requesting-code-review` with `code-reviewer` stays advisory.
6. **Respond.** Check required CI for the exact head and read comments. With permission, post a redacted review summary as a comment and reply to identified threads. Agent comments cannot approve a PR. Route confirmed fixes and failed CI to `feature.impl`, scope changes to `feature.plan`, and disputes or `human_needed` to the human. Repeat checks, authorized push, independent review and CI per revision. Stop after two automatic fix rounds per approved plan or an earlier Flow limit. Pending CI returns a resumable wait.
7. **Pause.** Show the head, base, check results, unresolved threads, review evidence and draft URL. Require a current passing review and CI with no outstanding blockers before calling the draft reviewed and passing. Leave it open in `feature.verify`. A later production writer must independently check trusted evidence, exact candidate and explicit human ship approval. A human performs the final merge.

### Candidate and review identity

Resolve the actual requirements and their revision **before** [review reuse](../../../crates/vibe-flow/src/review/run.rs). Use the scoped Spec read from the selected project and branch. Bind the review to repository and feature, host, clean head commit and tree, worktree digest, actual base tip, separate merge base, Flow run and scope, and requirements and approved plan revisions. Never satisfy S-1 with missing or stale requirements.

Recompute these inputs at close, on reuse and when reading freshness. A changed input invalidates prior evidence and candidate approval even when the diff is identical. Status can only compare locally available facts. Require live remote reconciliation before delivery or handoff. A changed scope or plan requires renewed planning.

### Interruption and duplicate prevention

Serialize writes under the task lock. Save each intent atomically before sending. Release the registry lock for network work. Record the observed result with a revision check. Preserve the manual holder check after a killed process. Never expire locks by age.

- Immediately before sending, reserve one operation with Flow under its runtime lock. Verify the current run, revision, approved scope, grant and effect key. Acquire the task lock before the runtime lock. Never hold the registry lock while acquiring either. Abort and replan use the same runtime lock to revoke grants and cancel unsent intents. Revocation before admission prevents sending. Treat an admitted request as possibly sent even if its response is missing.
- After revocation reconcile admitted requests against their original run before reusing a checkout or authorizing further effects. A late response can resolve only that operation. It grants no permissions, progress or evidence to a new run.
- Persist the non-secret inputs above, effect key, task marker, creator, repo pair, refs, expected tip, approved SHA, expected state and content digest where applicable. Key a push by repo, destination, old tip and SHA. Key creation by task, repository pair, head ref and base ref. Include the task marker in the draft body.
- Key a summary by PR, head SHA and review run. Key a reply by PR, thread, source comment and head SHA. Include the key in a marker. Verify account and content digest. A marker alone conveys no authority.
- `reconcile` only reads GitHub. Compare the remote ref for a push. For creation search open and closed PRs by stable repository and head branch identity. Compare all saved inputs before attaching a unique match. A fresh session can record the observed ID locally without replaying the write. Never create a replacement because a response was lost.
- Report merged or closed state and stop. Deleted refs, edited or retargeted PRs, unrelated matches, changed comments, partial reads, ambiguous results and unobserved uncertain writes pause for human resolution. Never replay a possibly completed effect. Resume the count from Flow or stop if unavailable.

### Compound and exact identity (future production path)

[Spec wrap-up](../../../spec/SKILL.md) can promote shape changes, regenerate rules and remove branch artifacts after the ship gate. These writes can change the very tree the human approved. Preview their scope before asking for ship. For the initial production path require closeout entirely outside the published code tree. Capture the approved binding before retiring the artifacts. Check the code tree and remote head again before handoff. Replace the branch-finishing step that can merge or remove a worktree with an adapter limited to reporting the existing PR, approved head and human next action. Offer no new PR, merge, discard or cleanup operation.

If a publishable edit is predicted, pause in verify with the draft intact. If compound unexpectedly changes the candidate, invalidate readiness and stop there. The current machine allows only `idle` from compound. Never push the changed tree under the old approval. Supporting such changes needs a separately approved Flow recovery path with fresh checks, independent review and renewed ship approval.

## First vertical slice

Prove a code-only feature in one real GitHub repository with Claude Code orchestrating and the supported [Claude review host](../../spec/tech/flow-review.md). Use one existing ordinary or linked checkout with a registered [global-first Spec project](../../spec/tech/spec/spec-projects-mcp.md) so feature artifacts stay outside the code tree. Keep the run root at the checkout. The agent selects the branch. No provisioning prerequisite.

**First slice includes** the `feature` recipe, single-checkout registration, global CLI list and status, same-checkout resume, compatibility with all five verbs, the scoped Flow, Spec and Review changes above and one GitHub draft loop. Prove a reviewed open draft on the exact CI-tested head. Production ship remains blocked even when CI and independent review pass.

**Later slices** add `quick` and `strategy` recipes to Task, identity-verified rebind, local read-only MCP, external checkout sets and delivery to other layouts. Production approval, handoff and recovery from publishable compound edits require distinct future work. Continue supporting the existing standalone skills and multi-repo `start` throughout.

### Implementation boundaries

1. Update the root router, [Task skill](../../../tasks/SKILL.md) and packaged content together. Keep the end-to-end recipe in Task. Delegate each state's method through Flow orders. Leave standalone branch finishing intact.
2. Implement registration, status, ownership and delivery in [the CLI](../../../crates/vibe/src/cmd/task.rs) and [workspace module](../../../crates/vibe/src/workspace/). Compose the existing libraries in `vibe`. Keep the tool crates separate. Flow and [Review's requirement reader](../../../crates/vibe-flow/src/review/stage.rs) can request the scoped preview via the Spec CLI.
3. Add guided v1 writer admission and recovery, Spec creation and preview, backend-aware orders and review freshness before enabling delivery. Exercise the real supported host and GitHub. Never manufacture evidence.

**Declared documentation changes at wrap-up.** Describe implemented commands, ownership and status in the CLI and registry notes, and the guided writer, scoped Spec interface and review bindings in their technical notes. Update the task-to-PR concept's shipped surface only. Route new rules and direction changes through strategy.

## Acceptance

- Register ordinary and linked checkouts with arbitrary branches. List and inspect both outside Git. Assert one row per task ID and one root cursor. Test aliases, missing paths, switched branches, interrupted provisioning and concurrent reservation. Reject a second active claim. Release only on confirmed termination.
- Replay the five existing verbs on old and upgraded owned fixtures. Attempt every destructive verb on an external checkout containing ignored and dirty files. Compare Git registrations, refs, files and Spec contents before and after.
- Start a real global-first feature from idle. Confirm one artifact owner, no checkout copies and correct orders. Leave a pending Spec journal. Verify list and status report the problem without recovery, refresh or mutation.
- Exercise the real guided path through design, plan, approved implementation, verify, rework and verify. Refuse missing plan or mode approval, stale revisions, changed scope and exhausted attempts. Race two writers and interrupt each publication step. Verify one ledger event per committed move. Reject v2 entry, downgrade and direct compound with `--confirm`.
- Complete a verified unit, retry after a lost response and resume before the next dispatch. Assert one Flow record, projected status and byte-identical approved artifacts. Refuse stale or unrelated run, revision, attempt or candidate, out-of-scope changes and missing or failing checks. Reopen affected units after review rework and verify the updated projection.
- On an authorized real draft, interrupt after local commit, then lose the create response and resume in a fresh session. Observe one commit for that change and one PR. Lose a summary response and verify one comment per key. Inject interruption before send and after remote acceptance. Test manual lock recovery, edited or retargeted results, racing pushes, wrong account, denied consent and missing auth. Require zero unauthorized or duplicate writes.
- Race abort against push on both sides of admission. Require zero sends when revocation wins. Otherwise retain the claim until reconciliation and prove a late result cannot authorize another run. Remove a binding while retaining its marker and verify direct state changes refuse legacy fallback.
- Plant a blocking finding and a failing required check. Verify repair, fresh independent review and CI for the new head. Amend the commit without changing its tree, advance the base without moving the merge base and remove or change external requirements. Each case must reject prior review evidence.
- Record the real URL, SHAs, run references and outcomes without secrets. Show the open reviewed draft and the production blocker. **Simulation only** with a controlled future writer tests ship refusal, exact-head approval and compound mutation without push or merge. Later contracts require separate recipe, rebind and MCP parity tests. Match the exact CLI and skill operation names to the operation map. In the MCP follow-on, discover exactly `task_list` and `task_status` with a real client and compare valid results, partial rows and error outcomes against the CLI.
