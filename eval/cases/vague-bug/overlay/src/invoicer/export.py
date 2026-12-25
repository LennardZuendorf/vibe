"""CSV export for the accountant."""
import csv
import io

from invoicer import store


def as_csv() -> str:
    out = io.StringIO()
    writer = csv.writer(out)
    writer.writerow(["number", "item", "quantity", "total"])
    for invoice in store.load():
        writer.writerow([invoice.number, invoice.item, invoice.quantity, invoice.total])
    return out.getvalue()
