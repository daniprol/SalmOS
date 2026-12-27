"""Makes land.bin and cities.txt from Natural Earth (public domain). Needs Pillow.

    python3 make.py ne_50m_land.geojson ne_10m_populated_places.geojson

Both files are in https://github.com/nvkelso/natural-earth-vector/tree/master/geojson
"""

import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw

WIDTH, HEIGHT = 1440, 720
# The land is drawn larger and then made smaller, so that a coast is not off by a pixel.
FINER = 4
SMALLEST_CITY = 100_000

here = Path(__file__).parent


def land(path):
    """One bit for each quarter of a degree, from the north and the date line."""
    picture = Image.new("L", (WIDTH * FINER, HEIGHT * FINER))
    draw = ImageDraw.Draw(picture)
    for feature in json.load(open(path))["features"]:
        shape = feature["geometry"]
        parts = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        for outside, *lakes in parts:
            for ring, color in [(outside, 255), *((lake, 0) for lake in lakes)]:
                points = [((x + 180) * 4 * FINER, (90 - y) * 4 * FINER) for x, y in ring]
                draw.polygon(points, fill=color)
    small = picture.resize((WIDTH, HEIGHT), Image.Resampling.BOX)
    bits = small.point(lambda grey: 255 if grey > 127 else 0).convert("1")
    (here / "land.bin").write_bytes(bits.tobytes())


def cities(path):
    """Name, country, latitude, longitude, thousands of people and time zone, the largest first."""
    lines = {}
    for feature in json.load(open(path))["features"]:
        city = feature["properties"]
        people = city["POP_MAX"] or 0
        is_large = people >= SMALLEST_CITY or city["FEATURECLA"].startswith("Admin-0 capital")
        if is_large and city["TIMEZONE"]:
            name = f"{city['NAME']}\t{city['ADM0NAME']}"
            x, y = feature["geometry"]["coordinates"][:2]
            line = f"{name}\t{y:.2f}\t{x:.2f}\t{people // 1000}\t{city['TIMEZONE']}"
            lines[name] = max(lines.get(name, (0, "")), (people, line))
    ordered = sorted(lines.values(), key=lambda it: (-it[0], it[1]))
    (here / "cities.txt").write_text("".join(line + "\n" for _, line in ordered))


land(sys.argv[1])
cities(sys.argv[2])
