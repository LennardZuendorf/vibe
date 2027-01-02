---
type: decision
updated: 2027-01-02
---

# D69 — instruct injects root rules

**Decision:** every agent session gets root rules that fit its folder, also in a repository you may
not edit. Changing any repository file goes through vibe, and so does investigating, reviewing or
continuing work on a repository. A plain question does not, and neither does a task outside any
repository. When unsure, use vibe.

- *Five cases.* Each folder is one of these:

| Case | What the session must do |
|---|---|
| Spec in the repository | Use vibe for this work. Read the spec that covers the files. |
| Global spec outside the repository (local sessions only) | Use vibe for this work. Read that spec. Write none of it into the repository. |
| vibe set up without a spec | Use vibe for this work. Work without a spec and create none unasked. |
| Guest: no vibe, no spec | Use vibe for this work. The repository gets no vibe files and no setup offer ([D61](d61-a-guest-leaves-no-trace.md), with the local design and plan of [D65](d65-task-runs-end-to-end.md)). |
| Not a repository | Nothing more: the case block is one short line. |

  The global-spec and no-spec cases are not the guest case. The no-footprint rule of
  [D61](d61-a-guest-leaves-no-trace.md) still holds in every repository that has not adopted vibe.
- *Which folder.* The case follows the repository being worked on, also when the session
  starts in a parent folder.
- *What "use vibe" means.* The request is routed through vibe. Loading a skill is not a precondition
  for an edit ([D60](d60-workflows-not-tools.md)), and no cursor is needed
  ([D59](d59-the-request-is-the-approval.md)).
- *`instruct` is shared.* It is Steering ([D52](d52-one-product-four-concerns.md)) and owns injection
  points, detection, delivery and registration. Only workflows register. The first is `config`, and no
  other registers yet. `vibe config` later scopes instructions, MCP servers and skills in one model.
- *Core and case.* A block in each global file carries the core, so it loads in every session and
  works without any hook. The core holds the full boundary rule: what goes through vibe, what does not,
  and that when unsure the session uses vibe. A hook adds the block for the detected case, with only
  what differs per folder, and writes nothing into a repository. No text appears in both. The case
  table describes behaviour, not block text. OpenCode and Hermes have no global instruction file
  ([adapter contract](../platform/adapter-contract.md)), so they get the core through their shim or
  hook and the hook-free guarantee does not hold there.
- *Timing and proof.* The rules of [D58](d58-present-everywhere.md) stay. A hook makes no network
  call and starts no process. The prompt hook must stay silent at `idle`; today it still prints there.
  The captured first request is the proof. A failing hook does not stop the session.
- *Budget.* The core and one case block take 300 words or fewer.
- *Versions.* From the release that ships this, an older vibe never overwrites newer rules. In global
  files, an older or unversioned block is replaced. vibe's rule blocks in committed
  repository files change only on `install --local` or `setup.apply`.
- *Setup.* One setup command per container. It exists for Claude Code today
  ([D57](d57-claude-code-cloud-install.md)). Codex cloud, Orca and Layer are not yet proven.

**Why:** most repositories are not yours to change, and rules that need a setup in each of them are
absent where you need them.

**Instead of:** rules written into each repository.

Amends [D22](d22-provider-payload-contract.md), [D48](d48-global-store-and-projection.md),
[D58](d58-present-everywhere.md), [D61](d61-a-guest-leaves-no-trace.md) and
[D68](d68-flow-is-infrastructure.md).

**Status:** approved as direction, not built: `instruct`, path scopes for folders set by the CLI,
non-persistent rules scoped to a project, an optional headless review of a global file, scopes for
MCP servers and skills, registration by other workflows, and the `config` skill's jobs (set up, add
and scope an item, apply, check drift, review). Today the running binary replaces the global block,
whatever its version, and the guest case still needs the `.vibe/run/` fix of D61.

**Open:** who registers lesson injection, because memory is not a workflow. Who owns the spec router of
[D47](d47-router-tooth.md) at session start. Whether "vibe set up without a spec" counts as adopted,
and so whether the no-footprint rule of [D61](d61-a-guest-leaves-no-trace.md) covers it (the
global-spec case raises the same point). For a session that starts in a parent folder with several
repositories, which event delivers the case block and how differing cases fit the budget
([D57](d57-claude-code-cloud-install.md)). Who registers flow's per-turn orders: flow is
infrastructure ([D68](d68-flow-is-infrastructure.md)), only workflows register, and the flow provider
of [D22](d22-provider-payload-contract.md) ends when `instruct` ships.
