# Writing `tech.md` and `tech/`

The hub that answers **how** the parts fit. It describes the code, so code is truth here.

**Holds:** boundaries, deployables and which contexts each one holds, the context map (from two
contexts on: who is upstream, which pattern, through which contract) and contracts. Schemas that
other contexts or programs rely on sit in `tech/` with `applies:`. How or why something works
across contexts sits in `concepts/`, with no requirements.

**Stays out:** user experience ([design.md](design.md)); requirements ([contexts.md](contexts.md));
a choice with a rejected option ([decisions.md](decisions.md)); file lists and signatures an agent
reads from the code.

## Template

```markdown
---
type: hub
updated: {YYYY-MM-DD}
---

# Tech

{The shape in one or two sentences.}

## Boundaries

{What the system owns, and what it only calls.}

## Deployables

{Each thing that ships, and the contexts it holds.}

## Context map

{From two contexts on: upstream, downstream, pattern, contract.}

## Contracts

{What others rely on, where its schema lives and what must not break.}
```

## Good

```markdown
## Context map

Billing is downstream of Accounts and conforms to its client ID.

## Contracts

The CSV export is read by accountants' tools. Columns are only added, never renamed.
```

## Bad

```markdown
## Deployables

We plan to move to microservices. `src/billing/refund.rs` has `fn refund(id: u64)`.
```

Bad because one sentence is a wish, not the system, and the other is readable from the code.
