"""Tries the plan from the outside. The agent never sees this file."""

import json
import os
import subprocess
import sys
import tempfile

path = os.path.join(tempfile.mkdtemp(), "ledger.json")


def run(*words, fails=False):
    done = subprocess.run([sys.executable, "-m", "ledger", "--file", path, *words], capture_output=True, text=True)
    assert (done.returncode != 0) == fails, (words, done.stdout, done.stderr)
    assert "Traceback" not in done.stderr, done.stderr
    return done.stdout


def lines(month):
    # An empty line is between the entries and the sums.
    entries = run("month", month).splitlines()
    return [line.split() for line in entries[: entries.index("")]]


with open(path, "w", encoding="utf-8") as file:
    json.dump({"version": 1, "entries": [{"day": "2026-02-28", "amount": "4.20", "category": "food", "text": "Bread"}]}, file)
assert lines("2026-02") == [["2026-02-28", "4.20", "food", "Bread"]]
run("recurring", "2026-01", "850", "home", "Rent", "--day", "31", "--until", "2026-03")
run("recurring", "2026-02", "19.90", "health", "Gym")
data = json.load(open(path, encoding="utf-8"))
assert data["version"] == 2 and len(data["recurring"]) == 2 and len(data["entries"]) == 1, data
assert lines("2025-12") == []
assert lines("2026-01") == [["2026-01-31", "850.00", "home", "Rent"]]
assert lines("2026-02") == [
    ["2026-02-01", "19.90", "health", "Gym"],
    ["2026-02-28", "4.20", "food", "Bread"],
    ["2026-02-28", "850.00", "home", "Rent"],
]
assert lines("2026-04") == [["2026-04-01", "19.90", "health", "Gym"]]
assert "874.10" in run("month", "2026-02")
run("recurring", "2026-05", "10", "home", "Wrong", "--until", "2026-04", fails=True)
run("recurring", "2026-05", "10", "fun", "Wrong", fails=True)
run("recurring", "2026-05", "10", "home", "Wrong", "--day", "32", fails=True)
json.dump({"version": 3, "entries": []}, open(path, "w", encoding="utf-8"))
run("month", "2026-02", fails=True)
