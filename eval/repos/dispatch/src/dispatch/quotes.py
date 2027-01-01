"""Prices, cached: a manifest asks for the same lane many times."""
from dataclasses import replace

from .couriers import COURIERS
from .models import Quote
from .routing import primary

_cache = {}


def quote(zone, grams):
    """The list price of a parcel of this weight in this zone."""
    kilos = max(1, -(-grams // 1000))
    key = (zone, kilos)
    if key not in _cache:
        courier = COURIERS[primary(zone)]
        _cache[key] = Quote(courier.code, courier.base + courier.per_kg * kilos, courier.days)
    return replace(_cache[key])
