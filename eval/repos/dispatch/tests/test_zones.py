import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from dispatch.zones import UnknownPostcode, zone_of  # noqa: E402


class ZonesTest(unittest.TestCase):
    def test_first_digit_decides(self):
        self.assertEqual(zone_of("40000"), "centre")

    def test_unknown_postcode_is_refused(self):
        with self.assertRaises(UnknownPostcode):
            zone_of("90000")
