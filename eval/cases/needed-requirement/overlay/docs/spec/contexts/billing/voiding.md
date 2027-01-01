---
type: capability
updated: 2026-12-31
---

# Voiding

### Requirement: Large invoices stay
The system SHALL refuse to void an invoice whose total is more than 50.00, and SHALL leave it unchanged.

#### Scenario: Voiding a large invoice
- WHEN someone voids an invoice with a total of 92.00
- THEN the command fails and the total stays the same
