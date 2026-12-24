"""Formatting of amounts."""
from decimal import Decimal


def euros(amount: Decimal) -> str:
    return f"{amount:.2f} EUR"
