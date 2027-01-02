---
type: decision
updated: 2027-01-02
---

# D68 — Flow is infrastructure, workflows are the skills

**Decision.** Vibe routes work and coordinates the cursor. Workflow skills own the procedure. Rust Flow executes the shared machine.

- *Vibe coordinates.* The main session reads the cursor first and resumes the active owner. From idle it routes by the effect of the request. The main session takes the owner's advised moves through `vibe flow state set`.
- *Loading a workflow is enough.* Each workflow skill holds its procedure, orders, handoffs, exit criteria and every cursor move it needs, including revision and abandonment. Each state's orders are authored once in its owner's skill.
- *Task owns planned features.* `task` owns `feature.design`, `feature.plan`, `feature.impl`, `feature.verify` and `feature.compound`, including standalone plan-first work without a Task workspace. [D65](d65-task-runs-end-to-end.md)
- *Config owns setup.* `config` owns `setup.detect` and `setup.apply`, including repository repair. Detect reads the repository. Apply preserves user content and initializes a spec only on request.
- *Strategy, Quick and Debug keep their roles.* `strategy` owns `strategy.*`. `quick` owns `quick.*` and `debug` handles diagnosis in `quick.triage` without a separate state. [D67](d67-debug-is-diagnosis.md)
- *Rust Flow provides the shared infrastructure.* One machine retains atomic cursor I/O, transition data, gates, policy, evidence, hooks, status, order lookup, review and wrap-up through `vibe flow`. During the transfers, existing local procedures retain precedence and old built-in rows whose orders have moved can resolve the new owner. The `flow` skill provides inspection, recovery and a pointer to the active owner.

**Why.** A session that loads the workflow can follow it from entry through review, revision and finish. Keeping each procedure with its orders prevents a split like Quick's missing move to `quick.verify`.

**Status.** The workflow ownership principle is built for Quick and Strategy. Task and Config ownership, expanded Strategy orchestration, Vibe coordination and the narrower `flow` skill are planned. Until their transfers ship, `feature.*` and `setup.*` still get their orders from `flow`.

The [Workflow Surface](../parts/flow/flows/workflow-surface.md) shows routing, reviews and handoff. This decision amends [D12](d12-orders-in-the-skill.md) so the linked skill is the state's workflow.

**Amended by [D69](d69-instruct-injects-root-rules.md):** `instruct` is shared infrastructure too. Injection hooks are its
domain; guard and gate hooks stay with Flow. Not built.
