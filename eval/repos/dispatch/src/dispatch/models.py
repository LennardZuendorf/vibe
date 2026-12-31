from dataclasses import dataclass
from decimal import Decimal


@dataclass(frozen=True)
class Courier:
    code: str
    base: Decimal
    per_kg: Decimal
    days: int
    zones: tuple


@dataclass
class Parcel:
    ref: str
    customer: str
    postcode: str
    grams: int


@dataclass
class Quote:
    courier: str
    price: Decimal
    days: int
