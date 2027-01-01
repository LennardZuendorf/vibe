# Writing `contexts/`

The notes that answer **what**. A bounded context is where one model and its language hold. A
capability is what that context lets someone do. A context is not a service or a code folder;
[tech.md](tech.md) says which deployables hold which contexts.

**Holds:** `contexts/<context>/README.md` has the purpose, the terms, the invariants and the
`code:` paths. `contexts/<context>/<capability>.md` has the capability and its requirements, and
inherits the context's `code:`. A term with two meanings says what it is not.

**Stays out:** how it is built ([tech.md](tech.md)); a reason that spans contexts (`concepts/`);
the choice and its rejected option ([decisions.md](decisions.md)); status, history and backlog.

A repository starts as one context with no folder. Split when a term changes meaning or a model
needs its own rules. A requirement is `### Requirement: <title>`, a SHALL sentence and at least
one scenario.

## Template

```markdown
---
type: context
code: {src/context/}
updated: {YYYY-MM-DD}
---

# {Context}

{Its purpose in one or two sentences.}

## Terms

- **{Term}**: {meaning}. Not {the other meaning}.

## Invariants

- {What is always true in this model.}
```

## Capability template

```markdown
---
type: capability
updated: {YYYY-MM-DD}
---

# {Capability}

{What it lets someone do.}

## Requirements

### Requirement: {title}

The system SHALL {obligation}.

#### Scenario: {name}

- **WHEN** {action}
- **THEN** {observable result}
```

## Good

```markdown
## Terms

- **Credit**: money we owe a client on a later invoice. Not a bank card's credit.

## Requirements

### Requirement: A refund never exceeds what was paid

The system SHALL reject a refund larger than the payment left on the invoice.

#### Scenario: a second refund

- **WHEN** 80 of a paid 100 is already refunded and 30 more is asked
- **THEN** the refund is rejected
```

## Bad

```markdown
## Requirements

The RefundService class calls the payment client and retries three times. TODO: partial refunds.
```

Bad because it restates the code and holds a task, and states nothing that must stay true.
