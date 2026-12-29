---
type: tech
applies:
  - "crates/vibe-spec/**"
  - "crates/vibe/**"
  - "spec/**"
updated: 2026-12-29
---

# Spec projects and MCP

Back to [Spec Framework — Tech](../spec.md).

## Implemented branch surface

One Rust application API serves embedded `vibe spec`, compatibility `vibe-spec`
and local stdio MCP. Local verification and independent review passed.
Release distribution and installer delivery remain separate. Source delivery does not establish release/install or CI. The canonical root remains `docs/spec/`.

Repo-first keeps durable and feature specs in the code repository. Operations
follow a selected or matching ambient checkout; otherwise project-only access
uses the registered main checkout's actual branch. Selection never switches code.
Global-first keeps the entire durable spec and feature designs/plans outside
code, per registered project and stored code branch. The design and plan of a task will lie in the checkout instead ([D65](../../decisions/d65-task-runs-end-to-end.md), not built). Matching clones/worktrees
share a branch's spec; different branches stay isolated. Stored branches survive
code-branch deletion. Code, durable-spec and feature-artifact anchors are separate.
Branch init uses exact stored refs and only its caller's matching code anchor; otherwise it reports stored-only context, without selecting another clone/main.

Global history uses project-private Git and branch worktrees. Locks and opaque
expected revisions protect writers; raw edits require explicit snapshots.
Recorded drafts may have semantic diagnostics. Completed reconciliation requires
zero validation errors; warnings remain visible. Code Git/index stays untouched.

Explicit reconciliation previews exact captured inputs; saved plans apply without
selection overrides. Conflicts retain an isolated workspace and readable base,
source, target and proposed content. Resolution submits the full manifest bundle
with separate target/workspace tokens; canonical content changes only on success.
Previews neither recover nor refresh. Explicit record operations do not run a
broader refresh; later selected reads observe final context/report state.

Only explicit snapshots capture exact code/spec bindings. First observation
baselines; subsequent reads can reconcile a newly observed direct two-parent
merge only with unique clean unchanged evidence for both sides. Squash/rebase,
intervening history and missing/ambiguous evidence need explicit reconcile.
There is no code-merge blocker, daemon, fetch or automatic artifact cleanup.

MCP is local stdio with immutable launch defaults and per-call selection. `vibe spec mcp --stdio` serves 30 typed tools, among them `spec_strategy`, `spec_feature`, `spec_plan` and `spec_tick` ([feature tools](spec-feature-tools.md)). `--tools agent` serves only `spec_plan` and `spec_tick`; a call to another tool is a protocol error that names the CLI command. `vibe install` registers that set ([per host](../../areas/installer-mcp.md)). The server names itself `vibe` with its version and sends instructions on when to call the tools.

- Each tool's description starts with its use, and its read-only, destructive and idempotent hints say what it does. A wrong argument is named (`details.field`, `details.problem`), a `checkout` that is relative or holds `..` is refused, and `no_spec_root` says to pass `checkout`, or, when one was passed, that its folder has no spec root and none is created unasked.
- Without `scope`, `spec_validate` and `spec_drift` check with code, as the CLI does, and fall back to the spec alone when the code is unavailable.
- Every read takes a lock file, so it fails in a read-only checkout; the CLI's `lessons-for` and `validate` work there.
- A read of a global-first project can run the delayed merge or finish an interrupted write in vibe's private store. Its tool is still marked read-only: no project file changes.

The reviewed rmcp/Tokio dependency closure is spec-only. Admission is bounded at 32 application operations. Documents have an 8 MiB UTF-8 bound; encoded frames/envelopes include newline in their separate 8 MiB bound. Stdout is protocol-only. Post-publication cancellation finishes bookkeeping and preserves results; a reply may be absent.

No mode migration, remote transport, multi-machine sync, Flow/Instruct or
general Spaces is included. Locks are never stolen by age.
Unrecorded interrupted merge workspaces remain preserved needs-input material.

The durable [contract](../../parts/spec/concepts/spec-framework-contract.md) records scope.
