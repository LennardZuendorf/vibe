"""Customer discounts."""
from dataclasses import replace
from decimal import ROUND_HALF_UP, Decimal

DISCOUNTS = {"acme": Decimal("0.10"), "globex": Decimal("0.05")}


def apply(quote, customer):
    """The quote as this customer pays it."""
    rate = DISCOUNTS.get(customer, Decimal(0))
    price = (quote.price * (1 - rate)).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)
    return replace(quote, price=price)
