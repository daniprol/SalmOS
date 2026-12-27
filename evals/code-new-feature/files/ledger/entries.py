"""One entry of the ledger, and the rules for it."""

from dataclasses import dataclass
from datetime import date
from decimal import Decimal, InvalidOperation

from ledger.errors import LedgerError

CATEGORIES = ("food", "home", "travel", "health", "other")


@dataclass(frozen=True)
class Entry:
    day: date
    amount: Decimal
    category: str
    text: str = ""


def new_entry(day, amount, category, text=""):
    """Makes an entry of what somebody typed."""
    return Entry(read_day(day), read_amount(amount), read_category(category), text)


def read_day(text):
    try:
        return date.fromisoformat(text)
    except ValueError:
        raise LedgerError(f"not a day: {text}") from None


def read_amount(text):
    try:
        amount = Decimal(str(text)).quantize(Decimal("0.01"))
    except InvalidOperation:
        raise LedgerError(f"not an amount: {text}") from None
    if amount <= 0:
        raise LedgerError("an amount has to be more than 0")
    return amount


def read_category(text):
    if text not in CATEGORIES:
        raise LedgerError(f"no such category: {text}. There are {', '.join(CATEGORIES)}")
    return text
