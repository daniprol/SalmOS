import unittest

import weather
from weather.report import report


class WeatherTest(unittest.TestCase):
    def test_one_file(self):
        self.assertEqual(weather.read_file("week.txt")[0], ("Mon", 11.5))

    def test_two_files(self):
        self.assertEqual(len(weather.read_files(["week.txt", "week.txt"])), 8)

    def test_report(self):
        self.assertEqual(report("week.txt"), "read_file: ok\nAverage: 11.0\nWarmest: Tue")
