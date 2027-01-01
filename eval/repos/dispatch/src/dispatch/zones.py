"""Postcodes by zone: the first digit decides."""

ZONES = {"1": "north", "2": "north", "3": "centre", "4": "centre", "5": "south"}


class UnknownPostcode(ValueError):
    pass


def zone_of(postcode):
    try:
        return ZONES[postcode[0]]
    except (KeyError, IndexError):
        raise UnknownPostcode(f"no zone for postcode {postcode!r}")
