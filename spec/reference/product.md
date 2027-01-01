# Writing `product.md`

The hub that answers **why**, plus the requirements that hold for the whole product.

**Holds:** the problem, the domain and its subdomains (where to invest), users, success measures,
constraints, assumptions, non-goals, principles and product-wide requirements.

**Stays out:** architecture and code ([tech.md](tech.md)); what one context lets someone do
([contexts.md](contexts.md)); feature lists, phases, status, backlog and history.

A requirement is `### Requirement: <title>`, a SHALL sentence and at least one scenario. The title
is its name, so it carries no ID. A line goes in only if an agent would act differently without it
and cannot read it from the code.

## Template

```markdown
---
type: hub
updated: {YYYY-MM-DD}
---

# Product

{What the product is, in one sentence.}

## Problem

{Who has which problem, and what it costs them.}

## Domain

{The business domain. Name the core subdomain, where to invest, and the supporting ones.}

## Users

{Who uses it, concretely.}

## Success measures

{What you would measure to know it works.}

## Constraints

{Limits that no design may break.}

## Assumptions

{What is taken as true and would change the direction if false.}

## Non-goals

{What the product will not do.}

## Principles

{The rules that settle a trade-off.}

## Requirements

### Requirement: {title}

The product SHALL {obligation}.

#### Scenario: {name}

- **WHEN** {action}
- **THEN** {observable result}
```

## Good

```markdown
## Non-goals

- No payroll. Invoices go to clients; wages stay with the accountant's tool.

## Requirements

### Requirement: Books stay readable without us

The product SHALL export every record to plain CSV.

#### Scenario: a freelancer leaves

- **WHEN** they ask for their data
- **THEN** they get every invoice and refund as CSV
```

## Bad

```markdown
## Requirements

- [x] R1 Invoicing (Phase 1, shipped in March)
- [ ] R2 Dashboards (next milestone)
```

Bad because it is a backlog with status: the tracker owns that, and no line says what must hold.
