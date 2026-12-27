"""The stock of the shop."""

LOW = 5
FILE = "stock.txt"


def read(path=FILE):
    stock = {}
    with open(path, encoding="utf-8") as file:
        for line in file:
            name, count = line.rsplit(" ", 1)
            stock[name] = int(count)
    return stock


def write(stock, path=FILE):
    with open(path, "w", encoding="utf-8") as file:
        for name, count in sorted(stock.items()):
            file.write(f"{name} {count}\n")


def take(stock, name, count=1):
    if stock.get(name, 0) < count:
        raise ValueError(f"not enough {name}")
    stock[name] -= count


def add(stock, name, count=1):
    stock[name] = stock.get(name, 0) + count


def to_order(stock):
    return sorted(name for name, count in stock.items() if count < LOW)
