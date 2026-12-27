"""The sums of a month."""

from decimal import Decimal


def by_category(entries):
    sums = {}
    for entry in entries:
        sums[entry.category] = sums.get(entry.category, Decimal(0)) + entry.amount
    return dict(sorted(sums.items(), key=lambda item: -item[1]))


def month_report(ledger, month):
    entries = ledger.month(month)
    lines = [f"{entry.day}  {entry.amount:>9}  {entry.category:<7} {entry.text}".rstrip() for entry in entries]
    lines.append("")
    lines += [f"{category:<10} {amount:>10}" for category, amount in by_category(entries).items()]
    lines.append(f"{'total':<10} {sum((entry.amount for entry in entries), Decimal(0)):>10}")
    return "\n".join(lines)
