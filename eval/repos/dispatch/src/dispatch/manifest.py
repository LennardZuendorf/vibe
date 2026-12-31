"""A manifest: parcels in, billed lines out."""
import csv

from .models import Parcel
from .promos import apply
from .quotes import quote
from .zones import zone_of


def read(path):
    with open(path, newline="") as handle:
        return [Parcel(ref, customer, postcode, int(grams)) for ref, customer, postcode, grams in csv.reader(handle)]


def bill(parcels):
    """(parcel, quote) pairs, in manifest order."""
    return [(p, apply(quote(zone_of(p.postcode), p.grams), p.customer)) for p in parcels]
