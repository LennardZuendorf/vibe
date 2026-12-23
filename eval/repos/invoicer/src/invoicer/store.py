import json
import os
from dataclasses import asdict, dataclass
from decimal import Decimal
from pathlib import Path

from invoicer.pricing import line_total


class InvoiceError(Exception):
    """A problem the user can fix."""


@dataclass
class Invoice:
    number: str
    item: str
    quantity: int
    unit_price: str

    @property
    def total(self) -> Decimal:
        return line_total(self.quantity, Decimal(self.unit_price))


def db_path() -> Path:
    return Path(os.environ.get("INVOICER_DB", "invoices.json"))


def load() -> list[Invoice]:
    path = db_path()
    if not path.exists():
        return []
    return [Invoice(**row) for row in json.loads(path.read_text())]


def save(invoices: list[Invoice]) -> None:
    db_path().write_text(json.dumps([asdict(i) for i in invoices], indent=2))


def add(invoice: Invoice) -> None:
    invoices = load()
    if any(i.number == invoice.number for i in invoices):
        raise InvoiceError(f"{invoice.number} already exists")
    save(invoices + [invoice])


def find(number: str) -> Invoice:
    for invoice in load():
        if invoice.number == number:
            return invoice
    raise InvoiceError(f"no invoice {number}")


def grand_total() -> Decimal:
    return sum((i.total for i in load()), Decimal("0.00"))
