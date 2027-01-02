---
type: decision
updated: 2027-01-02
---

# D69 — instruct injects root rules

**Decision:** every agent session gets root rules that fit its folder, also in a repository you may
not edit. A change to a repository file goes through vibe. A session that changes none does not.
The boundary is an effect, not a judgement.

- *Five cases.* Each folder is one of these:

| Case | What the session must do |
|---|---|
| Spec in the repository | Use vibe for a change. Read the spec that covers the files. |
| Global spec outside the repository (local sessions only) | Use vibe for a change. Read that spec. Write none of it into the repository. |
| vibe set up without a spec | Use vibe for a change. Work without a spec and create none unasked. |
| Guest: no vibe, no spec | Use vibe for a change. The repository gets no vibe files and no setup offer ([D61](d61-a-guest-leaves-no-trace.md), with the local design and plan of [D65](d65-task-runs-end-to-end.md)). |
| Not a repository | Nothing more: the case block is one short line. |

  In this table, the global-spec and no-spec cases are distinct from the guest case. The no-footprint
  rule of [D61](d61-a-guest-leaves-no-trace.md) still holds in every repository that has not adopted
  vibe, the global-spec case included.
- *Which folder.* The case follows the repository that holds the file being changed, also when the
  session starts in a parent folder.
- *What "use vibe" means.* The request is routed through vibe. Loading a skill is not a precondition
  for an edit ([D60](d60-workflows-not-tools.md)), and no cursor is needed
  ([D59](d59-the-request-is-the-approval.md)).
- *`instruct` is shared.* It is Steering ([D52](d52-one-product-four-concerns.md)) and owns injection
  points, detection, delivery and registration. Only workflows register. The first is `config`, and no
  other registers yet. `vibe config` later scopes instructions, MCP servers and skills in one model.
- *Core and case.* A block in each global file carries the core, so it loads in every session. A hook
  adds the block for the detected case and writes nothing into a repository. No text appears in both.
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

**Instead of:** rules written into each repository, and asking the agent to judge whether a session
needs vibe.

Amends [D22](d22-provider-payload-contract.md), [D48](d48-global-store-and-projection.md),
[D58](d58-present-everywhere.md) and [D68](d68-flow-is-infrastructure.md).

**Status:** approved as direction, not built: `instruct`, path scopes for folders set by the CLI,
non-persistent rules scoped to a project, an optional headless review of a global file, scopes for
MCP servers and skills, registration by other workflows, and the `config` skill's jobs (set up, add
and scope an item, apply, check drift, review). Today the running binary replaces the global block,
whatever its version, and the guest case still needs the `.vibe/run/` fix of D61.

**Open:** who registers lesson injection, because memory is not a workflow. Who owns the spec router of
[D47](d47-router-tooth.md) at session start.
