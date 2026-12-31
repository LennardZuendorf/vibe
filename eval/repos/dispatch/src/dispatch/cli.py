import argparse
import sys

from .manifest import bill, read


def main(argv=None):
    parser = argparse.ArgumentParser(prog="dispatch")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("manifest").add_argument("path")
    args = parser.parse_args(argv)
    try:
        lines = bill(read(args.path))
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    for parcel, price in lines:
        print(f"{parcel.ref}  {price.courier}  {price.days}d  {price.price:.2f}")
    print(f"total  {sum(price.price for _, price in lines):.2f}")
    return 0
