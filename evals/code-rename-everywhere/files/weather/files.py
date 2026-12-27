"""Reads measurements from text files, one day per line."""


def read_file(path):
    """A list of (day, degrees)."""
    with open(path, encoding="utf-8") as file:
        return [parse(line) for line in file if line.strip()]


def read_files(paths):
    """The measurements of several files, one after the other."""
    return [day for path in paths for day in read_file(path)]


def parse(line):
    day, degrees = line.split()
    return day, float(degrees)
