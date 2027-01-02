# Strategy

Use Strategy when a product direction, principle, requirement or durable decision needs to
change, including a change to an inherited boundary that affects a single feature. Ask your agent in plain language. For example, “Let billing leads export invoices for
their teams. Help me define what visibility means before we build it.” Bring the goal, the
domain terms and the choices you want to settle. Strategy needs a spec root. In a new
repository, you can seed one with `vibe spec init`.

## From domain language to a rule

Vibe's spec starts with one bounded context. A context is where a model and its language hold.
In a small product, the hubs can describe that first context. Split when a term changes
meaning or a model needs its own rules. For example, Billing might use “issued invoice” for
the customer-facing document, while Accounting uses “posted entry” for a ledger record.

In a split spec, `docs/spec/contexts/billing/README.md` records Billing's language and
invariants and declares ownership with `code: src/billing/`. A capability note next to it,
such as `invoice-export.md`, inherits those paths. Record the requirement with a scenario:
“Invoice exports SHALL contain only invoices visible to the requesting user.” The scenario
can give a billing lead access to one team, export invoices, and check that another team's
invoice is absent. `vibe spec for src/billing/export.rs` points the implementer to the context
and its capability notes.

The product hub records the problem, users, aims, principles and product-wide requirements.
The technical hub records boundaries, deployables and contracts, including the context map
when there are multiple contexts. Keep durable decisions in `decisions/`, including why the
chosen option fits. The [Spec guide](../spec/README.md) explains the file layout and requirement
format.

## From discovery to a reviewed direction

The main session coordinates workers and handles every user decision. In a fresh workspace
with a spec root, a Strategy brief starts from idle in `strategy.brainstorm`. That phase is for
discussion and review. Use `vibe flow status` and `vibe flow orders` to resume the same phase
and revision.

```mermaid
flowchart TD
    Start["Enter strategy.brainstorm"] --> Discover["Workers trace domains and contracts"]
    Discover --> Discuss["Main session discusses options with you"]
    Discuss -->|New constraint| Discover
    Discuss --> Proposal["Label the proposal revision"]
    Proposal --> Delivery["Independent delivery review"]
    Proposal --> Simplicity["Independent simplicity review"]
    Delivery --> Findings["Main session checks both reports"]
    Simplicity --> Findings
    Findings -->|Product choice| Discuss
    Findings -->|In-scope fix| Proposal
    Findings -->|Blocker or missing review| Wait["Keep phase and revision resumable"]
    Wait -->|New evidence| Findings
    Findings -->|Both reports resolved| Approval["Ask for direction approval"]
    Approval -->|Changes requested| Discuss
    Approval -->|Literal approval| Write["Enter strategy.spec and delegate writing"]
    Start -->|Exact wording-only request| Write
    Write --> Validate["Format and validate"]
    Validate -->|In-scope fix| Write
    Validate -->|Changed rule| Start
    Validate -->|Strict validation passed| Review["Run independent Spec Review"]
    Review -->|In-scope fix| Write
    Review -->|Changed rule| Start
    Review -->|Blocked| Open["Keep strategy.spec open"]
    Open -->|New evidence| Review
    Review -->|Current authorized passing receipt| Handoff["Report outcome and return to idle"]
```

Discovery traces each outcome to its owning contexts, capabilities, requirements,
decisions, code and contracts. Workers look up known paths with `vibe spec for <path>...`
and follow context README coverage and inherited capability links. For an idea without
paths they start with its domain language, invariants and scenarios. They check hub and
external contract references and report shared ownership, unknown owners and stale links.

The orchestrator sends a worker the outcome, user requests and corrections, relevant paths or
external sources, revision, allowed work and evidence to return. Workers return findings,
sources, uncertainties and any changed files. The main session handles approvals and the
cursor. Two fresh non-authors review the same proposal before the direction question.
Delivery ties your outcomes to observable proof. Simplicity challenges scope and finds the
first useful test. You make product choices. Workers can fix gaps within the agreed scope
and reviewers assess the revised proposal when it changes materially.

For example, “Yes, but offline folders must never lose a local edit” answers a question about
shared conflict handling. The orchestrator returns to discovery, incorporates the no-loss
scenario and gives it to both reviewers. Their reports precede “Approve this direction and
write it to the spec?” A later approval to that question authorizes the reviewed revision.
A wording-only request authorizes that exact edit. Final Spec Review still applies.

## Write and verify the spec

The delegated author updates the affected hubs, context terms, capability requirements and
scenarios, contracts and decisions. They finish with the order of work in `plan.md`. Strategy
reports what is agreed but unbuilt and resolves or carries tensions with an owner. Format
selected eligible files with `vibe spec format -- <path>` and require zero errors and warnings
from `vibe spec validate --strict`. When a reviewer is unavailable or a finding stays blocking,
the main session explains the blocker once and leaves the work ready to resume.

After the final write, run `vibe spec review --strategy --base <ref>`. Check the receipt on
resume, before completion and at PR handoff with
`vibe spec review --strategy --base <ref> --check-run <id> --json`. Require a complete,
authorized passing receipt for the exact base and candidate. Revalidate and re-review after
a write or a base move. For a requested PR, run strict pre-merge validation and check the
final commit. If the host cannot isolate review, use an approved supported host when available
or keep Strategy blocked. The outcome includes the approved revision, affected contexts,
carried tensions, spec location, verdict, base, candidate and run ID.

## Hand off to Task

A current passing receipt can seed requested delivery. Keep the governing spec PR separate
from delivery. Open PRs when asked. Branch delivery from the verified spec commit. While
the Strategy PR waits, target delivery against that branch so its diff shows only delivery.
After Strategy merges, retarget the delivery PR and rerun checks against the actual base.

Give [Task](task.md) an ordered row per slice with the expected behavior, owning context,
invariant, contract, dependency, target branch and observable proof. For shared sync, a
compatible provider result can preserve both edits before the repository consumer adopts
it. If an unrelated startup change shares the sync folder, give it its own review. If
separating the result writer and journal reader would make offline edits unrecoverable at
an intermediate revision, explain the invariant in a single atomic PR and show that old
journals still replay. Leave unknown ownership visible.

For the offline no-loss scenario, the first observable proof is a conflicting sync that
preserves the offline edit and allows recovery. Carry it into the Task plan. An independent
plan review and separate implementation approval follow direction approval, even when your
initial message asks for both the spec and the build.

Use [Quick](quick-debug.md) for a bounded direct request. A direct request that states the
new behavior may update that requirement. Other requirement changes go through Strategy.
See the [Strategy skill](../strategy/SKILL.md) for cursor moves and approval evidence.
