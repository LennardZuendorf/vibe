---
type: capability
updated: 2026-10-24
---

# Credits

Lets a freelancer give money back on an invoice.

## Requirements

### Requirement: A refund never exceeds what was paid

The system SHALL reject a refund larger than the payment left on the invoice.

#### Scenario: more than was paid

- **WHEN** 120 is asked back on a paid 100
- **THEN** the refund is rejected
