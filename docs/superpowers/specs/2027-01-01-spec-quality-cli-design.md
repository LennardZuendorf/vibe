# Spec quality commands and mandatory Strategy review

Use Vibe Task to deliver the Spec quality CLI and the skills that use it, as the first PR. Base the work on main at `9a5c6a6` and record the actual main revision used to build the installed Vibe binary. Merge the tools and skills before a separate PR refactors this repository's durable spec (S4).

The user's decision is “spec review MUST be a part of the strategy workflow.” The reviewed quality CLI proposal defines the four command roles. The installed main binary runs the implementation Task. The candidate binary is needed to exercise the new commands and the revised Strategy skill.

## Context

**Serves:** [Product requirements](../../spec/concepts/requirements.md), [Spec adherence](../../spec/tech/spec/spec-adherence.md), and [headless independent review](../../spec/tech/flow-headless-review.md).

**Constrained-by:** [D12](../../spec/decisions/d12-orders-in-the-skill.md) (orders live in the skill), [D27](../../spec/decisions/d27-the-writer-is-the-gate.md) (the writer owns the cursor), [D44](../../spec/decisions/d44-layered-spec-layout.md) (typed spec layout), [D55](../../spec/decisions/d55-two-spec-tools-with-ops.md) (compatible agent tools), [D56](../../spec/decisions/d56-the-spec-is-context.md) (Strategy approval, rule ownership and tension handling), [D59](../../spec/decisions/d59-the-request-is-the-approval.md) (direct-request approval), [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md) (live release evidence), [D65](../../spec/decisions/d65-task-runs-end-to-end.md) (Task delivery and merge ownership), [D68](../../spec/decisions/d68-flow-is-infrastructure.md) (skill-owned workflow).

## Scope

| Command | Contract |
|---|---|
| `vibe spec review --base <ref>` | Independent agentic review of a Git-backed, repo-first spec candidate. It reads a Spec profile and verifies semantic findings through supported host isolation. It returns a private run result tied to the exact candidate, resolved base, spec scope and profile. It does not publish or write Task's verify receipt. |
| `vibe spec format -- <path>...` | Apply two fixed byte-preserving Markdown formatting rules on explicit paths. `--dry-run` previews. Global-first supports side-effect-free preview only. |
| `vibe spec validate [--pre-merge]` | Run existing deterministic rules with no model. Keep existing modes and outputs. The new whole-candidate profile combines Validate and Check-drift under a separate versioned JSON envelope and preserves drift's severity policy. |
| `vibe spec fix -- <path>` | Deterministically repair an eligible link in one file. Optional `--dry-run` previews. An explicit `--agent` form generates a one-file patch proposal. Applying that patch needs a second, explicit operator invocation and freshness and policy checks. |

Spec owns grammar, local selection, deterministic findings and safeguarded document edits. The unified Vibe CLI composes Spec and Flow. Flow owns write policy and independent agent invocation. The installed multicall aliases retain supported behavior. The separately built standalone Spec binary supports validation and deterministic previews, and refuses new authoring and agent actions that need the unified policy/host adapters. Keep prior commands, JSON, hook events and MCP types compatible. This PR adds no Spec MCP tools and leaves `spec tidy` and the consolidator's approval flow intact.

Format only canonicalizes the blank line after well-formed frontmatter and adds a native final newline where safe. It preserves untouched bytes and skips ambiguous, literal, generated or over-budget changes. Fix's mechanical pilot requires one unique Git-verified exact-content rename and the same working anchor. It refuses protected or meaning-changing edits. Agent proposals are confined to scratch and applied only after checking explicit approval against the displayed patch, candidate and old file bytes. Strategy approval remains required for rule changes, and deletion or consolidation follows the existing approval path.

## Mandatory Strategy review

1. Align in `strategy.brainstorm` without authoring. Obtain the user's approval of direction and named rule changes before entering `strategy.spec --confirm`. A wording-only fix is covered by the user's stated request.
2. Author the approved changes. Format eligible files and validate them. Resolve or carry the complete contents and provenance of any tension to an authorized issue or PR body before deleting the branch-local file. A requested draft may be needed for that carry; mark its review provisional.
3. Independently review every Strategy outcome that writes the spec, including wording-only changes. Run `vibe spec review --base <ref>` on the exact candidate once writing is done, including any late fixes, tension deletion, lesson/renderer writes, or follow-up edits. Save run ID, candidate identity and base, outcome and unresolved findings for handoff. Recheck that the run is current on resume and before completion or PR readiness. A compatible new binary is required. Old versions may validate or draft locally and must report Strategy review blocked until upgraded.
4. A confirmed blocker, missing policy evidence, `human_needed` or incomplete review keeps Strategy open. If the native host cannot enforce isolation, name the failed preflight and use an approved supported host with an enforceable boundary. If no such host is available, report blocked. Neither inline review, a hand-written receipt, a fixture result, nor an old run satisfies the mandatory step. A human disposition clears the flagged question and requires a current independent verdict before completion.
5. Open a PR only when the user requests it. Final handoff reports approved rule changes, checks, the review run and exact base/candidate, and unsettled items. The user merges. The existing ability to abandon to idle remains available; abandoning a run does not complete Strategy.

A review-only pass leaves candidate bytes, Git index and managed spec history unchanged. Private scratch and run output are allowed. The review binds operator-attested evidence supplied from outside the checkout: the original request and, where needed, the shown Strategy proposal, affected rules and the user's exact approval. Candidate prose, commits and reviewer statements cannot establish approval.

## Out of scope

S4 repository migration, managed global-first authoring, bulk Fix, a generated authoring schema, model-driven validation, unapproved publishing and paid runs. Do not bring in the prior unpublished remediation branch. Implement only proven prerequisites for this quality surface, including missing review-evidence capture or cache binding where needed.

## Shape changes

None. The first PR implements the quality surface and updates user-facing references outside the durable spec. The follow-up PR owns any authorized changes to the layout or content of this repository's spec.
