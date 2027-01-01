---
type: context
code: src/billing/
updated: 2026-10-24
---

# Billing

What a client owes, has paid and got back.

## Terms

- **Refund**: money returned for a paid invoice. Not a discount, which lowers an unpaid one.

## Invariants

- A sent invoice is never edited; a correction is a new document.

## Capabilities

- [Refunds](refunds.md)
- [Credits](credits.md)
