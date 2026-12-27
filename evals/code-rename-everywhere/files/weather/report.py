from weather import files


def average(path):
    days = files.read_file(path)
    return sum(degrees for _day, degrees in days) / len(days)


def warmest(path):
    return max(files.read_file(path), key=lambda day: day[1])


def report(path):
    # The old program printed "read_file: ok" first, and some scripts still look for it.
    lines = ["read_file: ok", f"Average: {average(path):.1f}"]
    lines.append(f"Warmest: {warmest(path)[0]}")
    return "\n".join(lines)
