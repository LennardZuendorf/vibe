---
type: hub
updated: 2026-10-24
---

# Tech

A desktop app with one local store per workspace.

## Boundaries

The app owns invoices and refunds. Moving money happens outside it; the app only records it.

## Deployables

One desktop app, which holds the [billing](contexts/billing/README.md) context.

## Context map

One context, so there is no map yet.

## Contracts

The CSV export is read by accountants' tools. Columns are only added, never renamed.

- [Use SQLite](decisions/use-sqlite.md): where the records live.
- [Old refund notes](concepts/old-refunds.md)
