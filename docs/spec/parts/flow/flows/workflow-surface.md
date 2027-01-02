---
type: flow
updated: 2027-01-02
---

# Workflow Surface

The five kinds of work are in [how vibe works](../../../concepts/how-vibe-works.md). This note is about the cursor behind planned features and strategy.

**Today** the shipped machine also has `setup` and `quick` flows, and the instructions send every change through a flow. [D59](../../../decisions/d59-the-request-is-the-approval.md) and [D60](../../../decisions/d60-workflows-not-tools.md) replace that for direct requests; the change is planned for M2. Until then `quick` is the one workflow for direct changes. [D67](../../../decisions/d67-debug-is-diagnosis.md) adds a `debug` skill that finds a cause in `quick.triage` and adds no state.

States, delegates, write surfaces and legal edges are **data** in `flow/state-machine.json`. This table says only what a stage is *for*.

| State | What the stage does |
|---|---|
| `idle` | No planned work in progress. |
| `setup.detect`, `setup.apply` | Audit the repository, then merge the bootstrap without overwriting anything. |
| `strategy.brainstorm`, `strategy.spec` | Shape the direction in dialogue, then write it into the root specs. |
| `feature.design`, `feature.plan` | Write a design, then a task plan with a check per task. |
| `feature.impl`, `feature.verify` | Execute the plan test-first, then collect evidence and a review. |
| `feature.compound` | Write the declared shape changes, then `vibe flow compound` records the lesson, removes the design and plan and returns to `idle`. |
| `quick.triage`, `quick.fix`, `quick.verify` | A direct change: name the scope or find the cause, make the change test-first, prove it. |

Three edges are human gates: `feature.plan>feature.impl`, `feature.verify>feature.compound` and `strategy.brainstorm>strategy.spec` ([D56](../../../decisions/d56-the-spec-is-context.md)). The fix and drift edges back from `feature.verify` have no gate. One question may cover both feature gates; shipping on that earlier yes needs the verdict `passed`. In a `task` flow the pull request opens in `feature.verify`, before the wrap-up.

Three edges also need a receipt (`requires` in the machine); `idle` needs none and stays reachable from every state.

| Edge | Receipt |
|---|---|
| `feature.impl>feature.verify`, `quick.fix>quick.verify` | a simplify pass over the current files (`vibe flow simplify done --check "<command>"`); documents and lock files alone need none. A `.md` file that an agent runs or reads is no document here: `SKILL.md`, and any other but `README.md` in a folder named `agents` or `commands` (not under `docs/`) or in or below a folder that holds a `SKILL.md` (a root `SKILL.md` covers neither the root's own files nor `docs/`) |
| `feature.verify>feature.compound` | a current review receipt for the named feature, beside the human gate |

Order: tests pass, simplify, tests again, review. **Wrap-up** (`vibe flow compound`, in `feature.compound` or `quick.verify`) checks everything it can before the first write, so a refusal changes nothing: open plan steps, the declared shape changes, tension notes, the `promote --done` preview and strict validation. With a global spec store, or without Git where a design or plan would be removed, it refuses and lists the steps to wrap up by hand. Then it adds the lesson, renders the active rules, validates, runs `promote --done` and moves to `idle`. It writes no spec facts: that is the work before it, and `promote --done` only checks that the spec changed and deletes the documents. Run again after a stop, a feature wrap-up finishes the work. Leaving `feature.compound` for `idle` another way shows as `unfinished` in `vibe flow status`; after a wrap-up by hand nothing is open. It never pushes, merges or opens a pull request.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{translate:0 -11px}"}}%%
flowchart LR
    subgraph setup
        detect("detect") --> apply("apply")
    end
    subgraph strategy
        brainstorm("brainstorm") -.->|"human gate"| spec("spec")
    end
    subgraph quick
        triage("triage") --> fix("fix") --> check("verify")
        check -->|"findings"| fix
    end
    subgraph feature
        design("design") --> plan("plan") -.->|"human gate"| impl("impl") --> verify("verify")
        verify -.->|"human gate"| compound("compound")
        verify -->|"fix"| impl
        verify -->|"drift"| plan
    end
    idle(("idle")):::key --> detect & brainstorm & triage & design
    triage -->|"needs a plan: task"| design
    apply & spec & check & compound --> done(("idle"))
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
```

Each state's orders block lives in the skill that the machine names for it: `quick`, `strategy`, or `flow` for `setup.*` and `feature.*`. `vibe flow orders` prints the block for the current state.

## Planned workflow ownership

The main session uses Vibe to resume the active owner before considering a fresh route. From idle, an explicit Strategy brief enters `strategy.brainstorm` directly and a feature brief enters `feature.design`. An undecided brief can stay idle. Moving an inherited architectural boundary goes to Strategy even when the change yields one feature. Work within approved boundaries goes to Task. Preserve the direct-request exception under [D56](../../../decisions/d56-the-spec-is-context.md) and [D59](../../../decisions/d59-the-request-is-the-approval.md). If a needed spec root is missing, offer initialization once.

```mermaid
flowchart TD
    Brief[User brief or resumed session] --> Vibe[Main session reads the cursor through Vibe]
    Vibe --> Cursor{Cursor active?}
    Cursor -->|Yes| Resume[Resume the named workflow at its current state]
    Cursor -->|No| Route{Effect of the request}
    Route -->|Direction or inherited rule| Strategy[Strategy owns strategy.brainstorm and strategy.spec]
    Route -->|Planned feature| Task[Task owns all five feature states]
    Route -->|Setup or repair| Config[Config owns setup.detect and setup.apply]
    Route -->|Direct change or diagnosis| Quick[Quick owns quick states and Debug diagnoses in quick.triage]
    Route -->|Undecided| Idle[Stay idle]
    Resume & Strategy & Task & Config & Quick --> Moves[Workflow advises and the main session moves the cursor]
    Moves --> Rust[Rust Flow executes the shared machine]
    Help[Bare Flow skill provides inspection and recovery] --> Vibe
```

Task and Config describe the target owners. Flow continues serving the remaining orders until each transfer ships. [D68](../../../decisions/d68-flow-is-infrastructure.md)

## Planned Strategy feedback and handoff

The main session conducts the conversation, dispatches workers through the host, checks their results and moves the cursor. Workers get the desired outcome, current revision, user corrections, relevant sources, allowed work and expected evidence. They return findings, sources, uncertainties and any changed files. The orchestrator alone seeks approval, interviews the user and dispatches further work. Resolve roles through host and repository preferences, with Sol preferred for most worker passes where configured. [D66](../../../decisions/d66-orchestrator-first.md)

### Discovery and direction

In `strategy.brainstorm`, delegated discovery traces the request through the domain's vocabulary, invariants, requirements, decisions, code and contracts. Scouts start with known paths. A domain worker starts from the idea when no path is known. Check hub references, shared and inherited ownership, and gaps before proposing a direction. The main session works through the alternatives and trade-offs with the user. It can return to discovery when a reply changes the constraints.

Fresh independent delivery and simplicity reviewers challenge the same proposal revision before the human decides. Delivery traces the user's requests to evidence and flags gaps. Simplicity challenges scope and identifies the earliest useful test. Fix confirmed findings, send material revisions back for review and bring unsettled product choices to the user. The main session asks for explicit direction approval when it presents the reviewed revision. An answer to a brainstorming question settles only that question. A material change requires renewed review and consent. The existing wording-only exception still applies and requires final Spec Review.

```mermaid
flowchart TD
    Start[Strategy brainstorm] --> Scouts[Orchestrator and scouts trace domains and contracts]
    Scouts --> Discuss[Orchestrator and user discuss alternatives]
    Discuss -->|New constraint or missing evidence| Scouts
    Discuss --> Proposal[Draft a proposal revision]
    Proposal --> Delivery[Independent delivery review]
    Proposal --> Simplicity[Independent simplicity review]
    Delivery & Simplicity --> Findings{Orchestrator checks both returned reviews}
    Findings -->|Evidence or scope fix| Proposal
    Findings -->|Product choice| Discuss
    Findings -->|Findings resolved| Approval{User explicitly approves the reviewed direction?}
    Approval -->|Requests changes| Discuss
    Approval -->|Approves| Write[Human gate opens strategy.spec]
```

### Spec writing and delivery planning

In `strategy.spec`, the orchestrator assigns a scoped writer, delegates validation and corrects discrepancies within the approved direction. A change to the direction goes back to brainstorming. The final candidate requires strict validation and an independent `vibe spec review --strategy --base <ref>` with existing authorization evidence. On resume, completion and PR handoff, check that the receipt is complete, authorized and passing for the exact base and candidate. Revalidate and re-review after a change to either. Keep PR feedback separate from direction and implementation approval.

A current passing Strategy verdict can seed requested delivery. Hand off one feature at a time with the verified spec revision and ordered slices. Each slice names its owning context, invariant, contract, dependency, target branch and observable evidence. Prefer one bounded context per PR and check the actual diff against the handoff. Sequence compatible provider changes before consumer migration and retire the old contract last. Where splitting would break an invariant, document why the change must be atomic and how review will prove compatibility. If delivery surfaces a rule change, preserve the work, record the tension and leave through idle before re-entering Strategy. [D56](../../../decisions/d56-the-spec-is-context.md)

Use separate governing spec and implementation PRs, even in the same session. Branch from the verified spec commit. While the spec PR is pending, target and review implementation against the Strategy branch. After the user merges the spec PR, rebase as needed, retarget and recheck against the actual governing base. Open PRs when requested.

Every plan receives independent product and user review before approval, including follow-up, guest and plan-only work. The reviewer follows the user's journey, checks the current plan against the request and its corrections, and names the earliest observable proof of value. Keep technical feasibility review as well. Choose the model through host role preferences, using Astra 6.3 on Codex, Opus 5.6 on Claude Code or the strongest available model. Disclose substitutions, and report the model, revision, findings and disposition before asking for approval. Material revisions require renewed review and, where applicable, approval. A combined Strategy brief supplies neither direction approval nor implementation approval. For ordinary Task work a D65 waiver changes the approval question, and review still runs. Return a reviewed plan for a plan-only request. [D65](../../../decisions/d65-task-runs-end-to-end.md) [D66](../../../decisions/d66-orchestrator-first.md)

```mermaid
flowchart TD
    Write[Orchestrator assigns scoped spec writing] --> Validate[Delegated strict validation and independent Spec Review]
    Validate -->|In-scope findings| Write
    Validate -->|Rule change| Brainstorm[Return to Strategy brainstorming]
    Validate -->|Current authorized passing receipt| Finish[Complete Strategy and return to idle]
    Finish -->|Delivery requested| Handoff[Task takes one slice from verified spec revision]
    Handoff --> Plan[Orchestrator and author develop the plan]
    Plan --> Review[Independent product and user review plus technical review]
    Review -->|Plan findings| Plan
    Review -->|Rule change| Tension[Preserve work and record tension, then leave through idle]
    Tension --> Brainstorm
    Review -->|Plan-only request| Return[Return the reviewed plan]
    Review -->|Strategy delivery plan is ready| Approval{User separately approves implementation?}
    Approval -->|Requests changes| Plan
    Approval -->|Approves| Build[Task implements the approved revision]
```

When a required review is missing, seek an independent replacement for the same revision. A fresh review session can supply the independent perspective on a host without native delegation. When review remains unavailable, a blocker survives the existing review budget or progress needs a user decision, report the specific blocker or ask one actionable question. Keep the current state and revision and wait for new input. On resume, recheck material changes. Silence and spent review rounds leave the gate pending.
