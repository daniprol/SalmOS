"""Discounts for many of the same thing."""

# From how many on, and how much. The largest one comes first.
STEPS = [(50, 0.12), (10, 0.05)]


def discount_for(count):
    """The part of the price that is taken off: 0.05 for 5 %."""
    for step, discount in STEPS:
        if count > step:
            return discount
    return 0
