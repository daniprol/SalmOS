import unittest

from shop.cart import Cart


def cart(*lines):
    result = Cart()
    for line in lines:
        result.add(*line)
    return result


class CartTest(unittest.TestCase):
    def test_a_few(self):
        self.assertEqual(cart(("tea", 4.50, 2)).total(), 15.90)

    def test_many(self):
        self.assertEqual(cart(("tea", 4.50, 12)).goods(), 51.30)

    def test_exactly_ten(self):
        self.assertEqual(cart(("tea", 4.50, 10)).goods(), 42.75)

    def test_exactly_fifty(self):
        self.assertEqual(cart(("tea", 2, 50)).goods(), 88)

    def test_free_shipping(self):
        self.assertEqual(cart(("chair", 200, 1)).total(), 200)
