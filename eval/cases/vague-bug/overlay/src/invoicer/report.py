"""A summary per item."""
from decimal import Decimal

from invoicer import store


def by_item() -> dict[str, Decimal]:
    totals: dict[str, Decimal] = {}
    for invoice in store.load():
        totals[invoice.item] = totals.get(invoice.item, Decimal("0.00")) + invoice.total
    return totals
