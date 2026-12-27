# Plan: what comes back every month

Rent, the phone and the gym come back every month. Nobody wants to type them each time.

1. A **recurring** entry has an amount, a category, a text, a `day` from 1 to 31, a month in which it starts (`2026-01`), and a month in
   which it ends, or none. Both months count.
2. It belongs to the ledger once, and `month` shows it in each month in which it is active, like a normal entry with a date.
3. When a month is shorter, it falls on the last day of that month: day 31 is the 28th in February 2026.
4. Reports count it like every other entry. The list of a month is sorted by date. On the same day, normal entries come first.
5. The file gets `"version": 2` and a list `recurring`. Files of version 1 have only `entries`. They still open, and the next save makes
   them version 2. A file of a version that we don't know is an error, `LedgerError`.
6. On the command line: `python3 -m ledger recurring 2026-01 850 home "Rent" --day 3 --until 2026-12`. `--day` is 1 when it is
   missing. Amounts and categories follow the same rules as for normal entries, and an end before the start is a `LedgerError`.
