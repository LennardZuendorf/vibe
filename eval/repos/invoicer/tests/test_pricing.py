import sys
import unittest
from decimal import Decimal
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from invoicer.pricing import line_total  # noqa: E402


class PricingTest(unittest.TestCase):
    def test_small_order_pays_full_price(self):
        self.assertEqual(line_total(2, Decimal("4.50")), Decimal("9.00"))

    def test_large_order_gets_bulk_discount(self):
        self.assertEqual(line_total(20, Decimal("1.00")), Decimal("19.00"))
