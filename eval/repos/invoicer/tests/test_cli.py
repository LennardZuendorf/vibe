from helpers import CliCase


class CliTest(CliCase):
    def test_add_then_show(self):
        self.run_cli("add", "INV-1", "Blue mug", "2", "4.50")
        self.assertEqual(self.run_cli("show", "INV-1"), (0, "INV-1  Blue mug  x2  9.00\n", ""))

    def test_show_unknown_invoice_fails(self):
        code, _, err = self.run_cli("show", "INV-9")
        self.assertEqual(code, 1)
        self.assertIn("no invoice INV-9", err)

    def test_total_sums_all_invoices(self):
        self.run_cli("add", "INV-1", "Blue mug", "2", "4.50")
        self.run_cli("add", "INV-2", "Tray", "1", "12.00")
        self.assertEqual(self.run_cli("total")[1], "21.00\n")
