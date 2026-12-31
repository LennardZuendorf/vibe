"""Which courier takes a parcel."""
from .couriers import COURIERS, serving


def primary(zone):
    """The cheapest courier of the zone; between equally cheap ones the fastest."""
    return min(serving(zone), key=lambda code: (COURIERS[code].base, COURIERS[code].days, code))
