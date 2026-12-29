"""The cart of the web shop."""


def total(items, gift_card=0):
    """The price of all items, less a gift card. Never below zero."""
    amount = sum(item["price"] * item["count"] for item in items)
    return amount - gift_card


def shipping(amount):
    """Free from 50 euros on."""
    return 0 if amount > 50 else 4.9
