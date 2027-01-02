# Strategy

Use Strategy when a product direction, principle, requirement or durable decision needs to
change. Ask your agent in plain language. For example, “Let billing leads export invoices for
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

## Align, approve and write

1. **Align.** The agent enters `strategy.brainstorm`, reads the spec and any open tension
   notes, and works through the language, boundaries, requirements and direction with you.
   Repo writes wait while you align.
2. **Approve.** The agent names the requirements or decisions it will change and asks
   “Approve this direction and write it to the spec?” A wording-only fix is covered by your
   request. For direction changes, the agent waits for your approval before entering
   `strategy.spec`.
3. **Write and check.** The agent records the agreement, formats eligible files with
   `vibe spec format -- <path>` and runs `vibe spec validate --strict`. It reports what
   is agreed but still unbuilt and names any tension that needs a decision.
4. **Review.** After all writes, run `vibe spec review --strategy --base <ref>`. This independent check
   is required for every Strategy change, including wording fixes. Before handing over or
   marking a requested PR ready, run
   `vibe spec review --strategy --base <ref> --check-run <id> --json` to verify that the passing,
   affirmatively authorized run is still current. Rerun after any write or base move.
   If the host cannot isolate the review, use an approved supported host or report the
   workflow blocked. Resolve human decisions and obtain a fresh passing review.

You get the agreed change, validation result and the exact candidate’s review result. Send the work to [Task](task.md)
once there is a feature to implement. Use [Quick](quick-debug.md) for a bounded direct request.
A direct request that states the new behavior may update that requirement. Other requirement
changes go through Strategy.

Use `vibe flow status` and `vibe flow orders` to resume. See the [Strategy skill](../strategy/SKILL.md)
for gate wording and tension handling.
