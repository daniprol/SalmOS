import json
import os
import subprocess
import sys
import tempfile
import unittest
from decimal import Decimal

from ledger.entries import new_entry
from ledger.errors import LedgerError
from ledger.report import by_category
from ledger.store import Ledger, load, save


class LedgerTest(unittest.TestCase):
    def test_a_month_is_sorted(self):
        ledger = Ledger([new_entry("2026-03-09", 5, "food"), new_entry("2026-03-02", 7, "home")])
        self.assertEqual([entry.day.day for entry in ledger.month("2026-03")], [2, 9])

    def test_sums(self):
        ledger = Ledger([new_entry("2026-03-09", "0.10", "food"), new_entry("2026-03-02", "0.20", "food")])
        self.assertEqual(by_category(ledger.month("2026-03")), {"food": Decimal("0.30")})

    def test_wrong_words(self):
        for wrong in [("2026-02-30", 1, "food"), ("2026-02-01", "x", "food"), ("2026-02-01", 1, "fun")]:
            with self.assertRaises(LedgerError):
                new_entry(*wrong)


class FileTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = os.path.join(folder.name, "ledger.json")

    def test_a_file_comes_back(self):
        save(Ledger([new_entry("2026-03-09", "5.10", "food", "Market")]), self.path)
        self.assertEqual(load(self.path).entries, [new_entry("2026-03-09", "5.10", "food", "Market")])

    def run_it(self, *words):
        command = [sys.executable, "-m", "ledger", "--file", self.path, *words]
        return subprocess.run(command, capture_output=True, text=True)

    def test_the_command_line(self):
        self.assertEqual(self.run_it("add", "2026-03-02", "12.5", "food", "Market").returncode, 0)
        self.assertIn("12.50", self.run_it("month", "2026-03").stdout)
        self.assertEqual(self.run_it("add", "2026-03-02", "0", "food", "Market").returncode, 1)
        with open(self.path, encoding="utf-8") as file:
            self.assertEqual(len(json.load(file)["entries"]), 1)
