import unittest

from cart import shipping, total


class Cart(unittest.TestCase):
    def test_total(self):
        self.assertEqual(total([{"price": 10, "count": 2}]), 20)

    def test_gift_card_never_below_zero(self):
        self.assertEqual(total([{"price": 10, "count": 1}], gift_card=25), 0)

    def test_free_shipping_from_50(self):
        self.assertEqual(shipping(50), 0)


if __name__ == "__main__":
    unittest.main()
