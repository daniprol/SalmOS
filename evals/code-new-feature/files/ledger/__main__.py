"""The command line."""

import argparse
import sys

from ledger.entries import new_entry
from ledger.errors import LedgerError
from ledger.report import month_report
from ledger.store import load, save


def main(arguments=None):
    parser = argparse.ArgumentParser(prog="ledger")
    parser.add_argument("--file", default="ledger.json")
    commands = parser.add_subparsers(dest="command", required=True)
    add = commands.add_parser("add")
    for name in ("day", "amount", "category", "text"):
        add.add_argument(name)
    month = commands.add_parser("month")
    month.add_argument("month")
    options = parser.parse_args(arguments)

    try:
        ledger = load(options.file)
        if options.command == "add":
            ledger.add(new_entry(options.day, options.amount, options.category, options.text))
            save(ledger, options.file)
        else:
            print(month_report(ledger, options.month))
    except LedgerError as error:
        print(f"ledger: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
