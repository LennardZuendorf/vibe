---
type: hub
updated: 2026-10-24
---

# Product

Invoicing for freelancers who keep their own books.

## Problem

Freelancers lose paid work in spreadsheets and learn of an unpaid invoice months late.

## Domain

Billing is the core: what is owed, paid and refunded. Tax export is supporting.

## Users

One person who sends a few invoices a month and has no accounting training.

## Success measures

A year closes without a second spreadsheet.

## Constraints

Records stay on the user's machine.

## Assumptions

One user and one currency per workspace.

## Non-goals

No payroll and no bank connection.

## Principles

Money is never guessed: an unclear amount stops the action.

## Requirements

### Requirement: Records export to plain CSV

The product SHALL export every invoice and refund to CSV.

#### Scenario: a user leaves

- **WHEN** they export their workspace
- **THEN** every invoice and refund is in the files
