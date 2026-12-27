import sys

from weather import read_file
from weather.report import report

path = sys.argv[1] if len(sys.argv) > 1 else "week.txt"
for day, degrees in read_file(path):
    print(day, degrees)
print(report(path))
