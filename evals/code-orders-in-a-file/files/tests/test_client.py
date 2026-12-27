import io
import unittest
from unittest import mock

from parcels import client


class ClientTest(unittest.TestCase):
    def test_where_is(self):
        answer = io.BytesIO(b'{"place": "Vigo"}')
        with mock.patch("urllib.request.urlopen", return_value=answer):
            self.assertEqual(client.where_is(12), "Vigo")
