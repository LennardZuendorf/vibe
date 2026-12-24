import unittest
from decimal import Decimal

from invoicer.money import euros


class MoneyTest(unittest.TestCase):
    def test_euros(self):
        self.assertEqual(euros(Decimal("3")), "3.00 EUR")
