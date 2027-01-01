---
type: capability
updated: 2026-10-24
---

# Refunds

Lets a freelancer return all or part of a paid invoice.

## Terms

- **Refund**: a credit note that lowers an unpaid invoice.

## Requirements

### Requirement: A refund names its invoice

The system SHALL record which invoice each refund returns money for.

### Requirement: A refund never exceeds what was paid

The system SHALL reject a refund larger than the payment left on the invoice.

#### Scenario: a second refund

- **WHEN** 80 of a paid 100 is already refunded and 30 more is asked
- **THEN** the refund is rejected
