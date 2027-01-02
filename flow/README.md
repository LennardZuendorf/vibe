# flow

A state machine for agent work, with your approval where it counts. It tells the agent which step it
is on, what that step asks for and where it may go next, and it does not enter the coding step until
the plan is confirmed. Vibe routes the request and coordinates cursor decisions. Workflow skills own their procedures:
[Task](../docs/task.md) owns `feature.*`, Config owns `setup.*`, and Strategy and Quick own their
tracks. Flow provides shared state, gates, policy, evidence and hooks. Its skill offers inspection
and recovery and points to the active owner.

## Use

```bash
vibe install --local     # wire this repository
```

In your agent (Codex: ask the `$vibe` skill; no `/flow` in yours: run `vibe flow state set`):

```text
/flow feature.design csv-export   # start a feature
/flow feature.impl confirm        # approve the plan
/flow idle                        # stop; always allowed
```

From any shell:

```bash
vibe flow status     # state, next steps, delegate and evidence
vibe flow orders     # what the current step asks for
vibe flow doctor     # health of the flow in this repository
```

### The tracks

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{translate:0 -11px}"}}%%
flowchart LR
    idle(("idle"))
    subgraph feature
        design("design") --> plan("plan") ==>|"you approve"| impl("impl") --> verify("verify")
        verify ==>|"you approve"| compound("compound")
        verify -->|"fix"| impl
        verify -->|"rethink"| plan
        plan -->|"revise"| design
    end
    subgraph quick
        triage("triage") --> fix("fix") --> check("verify")
        check -->|"findings"| fix
    end
    subgraph strategy
        brainstorm("brainstorm") ==>|"you approve"| spec("spec")
        spec -->|"iterate"| brainstorm
    end
    subgraph setup
        detect("detect") --> apply("apply")
    end
    idle --> design
    idle --> triage
    idle --> brainstorm
    idle --> detect
    triage -->|"needs a plan"| design
    classDef key fill:#E4E4E7,color:#18181B,stroke:#A1A1AA,stroke-width:2px
    class idle key
```

| Track | Use it for |
|---|---|
| **feature** | Work you want designed and planned first |
| **quick** | A direct request: a fix, a rename, a new flag. The request is the approval |
| **strategy** | Principles, requirements and decisions |
| **setup** | Wiring or repairing a repository |

Each track ends at `idle`. Thick arrows are gates: `vibe flow state set` refuses to cross one
without `--confirm`. The flow cannot tell who typed the confirm, so the agent is told to wait for you.

Some moves also need a receipt: entering a verify step needs a simplify pass, and leaving
`feature.verify` for `feature.compound` needs a current review. `idle` is always open.

```bash
vibe flow simplify                                  # changed files and a checklist
vibe flow simplify done --check "<test command>"    # run the check and record the pass
vibe flow compound --lesson lesson.md               # wrap up in one step
```

Details: [simplify, review and wrap-up](../docs/flow.md#simplify-review-and-wrap-up).

### What the agent sees

- **Every turn:** two short lines with the state and the command that leaves it, plus a short style rule.
- **After a move:** the full orders, once, on the turn after the cursor moves. If a compaction loses
  them, `vibe flow orders` recovers them.

Hooks carry this. A missing piece degrades to a warning, not to a blocked session.

| Hook | What it does |
|---|---|
| Session start | Gives the agent the working model |
| Prompt | Adds the state, and the orders after a move |
| Before a tool runs | Can block file edits to protected paths; warns on shell commands (Edit/Write/MultiEdit/NotebookEdit/Bash) |
| Stop | Blocks the end of a verify step that has no fresh evidence, a receipt that Git tracks, or a review receipt that is stale, does not match its run or says `gaps_found`. A current `human_needed` one ends the turn with a warning, so that you can be asked |

Not every agent has every hook; `vibe doctor` names the gaps. The guard is a guard rail, not a
sandbox: a shell command can still write a protected path.

### Make it yours

Put a `vibe.json` in the repository root to add your own rules or silence shipped ones. An install
never rewrites it. The [flow reference](../docs/flow.md) covers channels, blocks and the write policy.

```bash
vibe flow policy decide docs/spec/product.md   # may this file be written now?
vibe flow render agents-md --check             # is the AGENTS.md block current?
```

The steps lean on [superpowers](https://github.com/obra/superpowers) and, on Claude Code, the
`feature-dev` agents. If either is missing, the agent does that step itself.

## Layout

| Path | What it is |
|---|---|
| [SKILL.md](SKILL.md) | Inspection, recovery and forwarding to the active workflow; machine-readable doctrine |
| [state-machine.json](state-machine.json) | States, gates, delegates and legal moves, as data |
| [content/policy.json](content/policy.json) | The write policy, as data |
| [content/](content/) | Shipped text blocks and channel defaults |
| [reference/](reference/) | Dependencies and the `AGENTS.md` template |
| `.vibe/run/` | Runtime state in your repository; ignored by Git |

Part of [Vibe Kit](../README.md).
