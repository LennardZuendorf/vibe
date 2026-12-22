import argparse
import sys

from invoicer import store


def format_row(invoice: store.Invoice) -> str:
    return f"{invoice.number}  {invoice.item}  x{invoice.quantity}  {invoice.total}"


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="invoicer")
    commands = parser.add_subparsers(dest="command", required=True)

    add = commands.add_parser("add", help="add an invoice")
    add.add_argument("number")
    add.add_argument("item")
    add.add_argument("quantity", type=int)
    add.add_argument("unit_price")

    show = commands.add_parser("show", help="show one invoice")
    show.add_argument("number")

    commands.add_parser("list", help="list all invoices")
    commands.add_parser("total", help="sum of all invoices")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.command == "add":
            store.add(store.Invoice(args.number, args.item, args.quantity, args.unit_price))
            print(f"added {args.number}")
        elif args.command == "show":
            print(format_row(store.find(args.number)))
        elif args.command == "list":
            for invoice in store.load():
                print(format_row(invoice))
        elif args.command == "total":
            print(store.grand_total())
    except store.InvoiceError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0
