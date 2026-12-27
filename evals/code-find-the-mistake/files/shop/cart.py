"""A cart, and what it costs."""

from shop.discounts import discount_for
from shop.shipping import shipping_for


class Cart:
    def __init__(self):
        self.lines = []

    def add(self, name, price, count=1):
        self.lines.append((name, price, count))

    def goods(self):
        """What all lines cost, with their discounts."""
        total = 0
        for _name, price, count in self.lines:
            line = price * count
            total += line - line * discount_for(count)
        return round(total, 2)

    def total(self):
        return round(self.goods() + shipping_for(self.goods()), 2)
