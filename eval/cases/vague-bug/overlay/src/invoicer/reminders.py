"""Payment reminders."""
from invoicer import store
from invoicer.money import euros


def reminder(number: str) -> str:
    invoice = store.find(number)
    return f"Invoice {invoice.number} over {euros(invoice.total)} is open."
