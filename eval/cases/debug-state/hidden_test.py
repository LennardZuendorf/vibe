"""A quote that was discounted for one customer is still full price for the next."""
from decimal import Decimal

from dispatch import promos, quotes
from dispatch.manifest import bill
from dispatch.models import Parcel

full = quotes.quote("north", 1200).price
assert promos.apply(quotes.quote("north", 1200), "acme").price == full * Decimal("0.90"), "discount lost"
assert quotes.quote("north", 1200).price == full, "the list price changed"

parcels = [Parcel(ref, who, "30100", 800) for ref, who in
           (("1", "acme"), ("2", "initech"), ("3", "acme"), ("4", "globex"), ("5", "initech"))]
assert [str(q.price) for _, q in bill(parcels)] == ["4.50", "5.00", "4.50", "4.75", "5.00"]
