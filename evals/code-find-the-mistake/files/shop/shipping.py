"""What it costs to send an order."""

FREE_FROM = 200
PRICE = 6.90


def shipping_for(goods):
    return 0 if goods >= FREE_FROM else PRICE
