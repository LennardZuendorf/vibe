"""The cheapest courier, then the fastest, whatever the couriers are called."""
from decimal import Decimal

from dispatch.couriers import COURIERS
from dispatch.models import Courier
from dispatch.routing import primary


def check():
    for zone in ("north", "centre", "south"):
        offers = [(c.base, c.days) for c in COURIERS.values() if zone in c.zones]
        chosen = COURIERS[primary(zone)]
        assert zone in chosen.zones and (chosen.base, chosen.days) == min(offers), (zone, chosen.code)


def add(code, base, days):
    COURIERS[code] = Courier(code, Decimal(base), Decimal("1.00"), days, ("centre",))


check()
add("aaa", "4.00", 4)  # as cheap, slower, first by name
check()
add("zulu", "3.00", 5)  # cheaper wins over faster
check()
