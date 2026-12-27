"""The file with the ledger. Amounts are texts in it, so that no cent gets lost."""

import json
import os

from ledger.entries import new_entry


class Ledger:
    def __init__(self, entries=()):
        self.entries = list(entries)

    def add(self, entry):
        self.entries.append(entry)

    def month(self, month):
        """The entries of a month such as `2026-03`, by date."""
        return sorted(
            (entry for entry in self.entries if entry.day.isoformat().startswith(month)),
            key=lambda entry: entry.day,
        )


def load(path):
    if not os.path.exists(path):
        return Ledger()
    with open(path, encoding="utf-8") as file:
        data = json.load(file)
    return Ledger(new_entry(**entry) for entry in data["entries"])


def save(ledger, path):
    entries = [
        {"day": entry.day.isoformat(), "amount": str(entry.amount), "category": entry.category, "text": entry.text}
        for entry in ledger.entries
    ]
    with open(path, "w", encoding="utf-8") as file:
        json.dump({"version": 1, "entries": entries}, file, indent=2)
