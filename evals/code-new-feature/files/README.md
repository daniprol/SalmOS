# Ledger

A small household ledger. It keeps what was spent in one JSON file.

```bash
python3 -m ledger add 2026-03-02 12.50 food "Market"
python3 -m ledger month 2026-03
```

- `ledger/entries.py`: one entry, and checks for it
- `ledger/store.py`: reads and writes the file
- `ledger/report.py`: the sums of a month
- `ledger/__main__.py`: the command line

Plans are in `docs/`. The tests run with `python3 -m unittest`.
