"""The couriers under contract."""
from decimal import Decimal

from .models import Courier


def _courier(code, base, per_kg, days, *zones):
    return Courier(code, Decimal(base), Decimal(per_kg), days, zones)


COURIERS = {c.code: c for c in (
    _courier("arrow", "4.00", "1.00", 1, "centre"),
    _courier("bolt", "4.00", "1.00", 1, "centre"),
    _courier("comet", "4.00", "1.00", 1, "centre"),
    _courier("dart", "4.00", "1.00", 1, "centre"),
    _courier("mule", "4.00", "1.00", 3, "centre"),
    _courier("polar", "6.00", "1.50", 2, "north"),
    _courier("tundra", "7.00", "1.00", 1, "north"),
    _courier("delta", "5.00", "1.25", 2, "south"),
)}


def serving(zone):
    return {code for code, courier in COURIERS.items() if zone in courier.zones}
