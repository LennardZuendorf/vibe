import sys
import unittest
from decimal import Decimal
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from dispatch.manifest import bill  # noqa: E402
from dispatch.models import Parcel  # noqa: E402


class ManifestTest(unittest.TestCase):
    def test_centre_parcel_arrives_next_day(self):
        [(_, quote)] = bill([Parcel("P1", "initech", "30100", 800)])
        self.assertEqual((quote.days, quote.price), (1, Decimal("5.00")))

    def test_a_customer_discount_is_applied(self):
        [(_, quote)] = bill([Parcel("P2", "acme", "10100", 2500)])
        self.assertEqual(quote.price, Decimal("9.45"))

    def test_heavier_parcels_cost_more(self):
        light, heavy = bill([Parcel("P3", "initech", "50100", 500), Parcel("P4", "initech", "50100", 4000)])
        self.assertLess(light[1].price, heavy[1].price)
