#!/usr/bin/env python3
"""Adds floors from the Kontikimaps database to houses whose height OpenStreetMap does not tell.

Usage: python3 -I scripts/add_floors.py BUILDINGS.json DATABASE.gpkg OUTPUT.json
       python3 -I scripts/add_floors.py --check
"""

import json
import math
import os
import sqlite3
import struct
import sys
import urllib.request

TABLE = "all_cities_181123"
# The database has typos such as 5484 floors.
MOST_FLOORS = 45
EARTH_RADIUS = 6378137.0


def positive(text):
    """The same values that the map importer accepts, see crates/map_import/src/tags.rs."""
    try:
        number = float(text)
    except ValueError:
        return False
    # Python reads "1_0" as a number, the importer does not.
    return "_" not in text and math.isfinite(number) and number > 0


def has_height(tags):
    height = tags.get("height", "").strip()
    return positive(height.removesuffix("m").rstrip()) or positive(
        tags.get("building:levels", "").strip()
    )


def join(lines):
    """Closed rings from the pieces of a relation. Pieces that never close are dropped."""
    lines = [line for line in lines if len(line) > 1]
    rings = []
    while lines:
        chain = lines.pop()
        while chain[0] != chain[-1]:
            for i, line in enumerate(lines):
                if chain[-1] in (line[0], line[-1]):
                    lines.pop(i)
                    chain += (line if line[0] == chain[-1] else line[::-1])[1:]
                    break
                if chain[0] in (line[0], line[-1]):
                    lines.pop(i)
                    chain = (line if line[-1] == chain[0] else line[::-1])[:-1] + chain
                    break
            else:
                break
        if len(chain) > 3 and chain[0] == chain[-1]:
            rings.append(chain[:-1])
    return rings


def edges(ring):
    return zip(ring, ring[1:] + ring[:1])


def inside(point, rings):
    """Even-odd rule over all rings, so that holes are outside."""
    x, y = point
    result = False
    for ring in rings:
        for (x1, y1), (x2, y2) in edges(ring):
            if (y1 > y) != (y2 > y) and x < (x2 - x1) * (y - y1) / (y2 - y1) + x1:
                result = not result
    return result


def area_and_centroid(ring):
    x0, y0 = ring[0]
    area = cx = cy = 0.0
    for (x1, y1), (x2, y2) in edges([(x - x0, y - y0) for x, y in ring]):
        cross = x1 * y2 - x2 * y1
        area += cross
        cx += (x1 + x2) * cross
        cy += (y1 + y2) * cross
    if area == 0:
        return 0.0, ring[0]
    return abs(area / 2), (x0 + cx / (3 * area), y0 + cy / (3 * area))


def inner_point(outline, holes):
    """The centroid, or for houses shaped like a letter U another point that is inside."""
    rings = [outline] + holes
    centroid = area_and_centroid(outline)[1]
    if inside(centroid, rings):
        return centroid
    heights = sorted({y for _, y in outline})
    spans = []
    for low, high in zip(heights, heights[1:]):
        y = (low + high) / 2
        xs = sorted(
            (x2 - x1) * (y - y1) / (y2 - y1) + x1
            for ring in rings
            for (x1, y1), (x2, y2) in edges(ring)
            if (y1 > y) != (y2 > y)
        )
        spans += [(b - a, (a + b) / 2, y) for a, b in zip(xs[::2], xs[1::2])]
    return max(spans)[1:] if spans else None


def house_points(element):
    """A point inside every part of the house, the largest part first."""

    def line(geometry):
        return [(p["lon"], p["lat"]) for p in geometry or [] if p]

    def members(role):
        return join(
            [
                line(member.get("geometry"))
                for member in element.get("members", [])
                if member["type"] == "way" and member.get("role") == role
            ]
        )

    if element["type"] == "way":
        outlines, holes = join([line(element.get("geometry"))]), []
    else:
        outlines, holes = members("outer"), members("inner")
    outlines.sort(key=lambda ring: area_and_centroid(ring)[0], reverse=True)
    return [p for p in (inner_point(ring, holes) for ring in outlines) if p]


def mercator(point):
    lon, lat = point
    return (
        math.radians(lon) * EARTH_RADIUS,
        math.log(math.tan(math.pi / 4 + math.radians(lat) / 2)) * EARTH_RADIUS,
    )


def polygons(blob):
    """The polygons of a GeoPackage geometry, each as a list of rings."""

    def polygon(at):
        order = "<" if blob[at] else ">"
        kind, count = struct.unpack_from(order + "2I", blob, at + 1)
        at += 9
        if kind % 1000 == 6:
            parts = []
            for _ in range(count):
                part, at = polygon(at)
                parts += part
            return parts, at
        if kind % 1000 != 3:
            return [], at
        size = (2, 3, 3, 4)[kind // 1000]
        rings = []
        for _ in range(count):
            (length,) = struct.unpack_from(order + "I", blob, at)
            numbers = struct.unpack_from(f"{order}{length * size}d", blob, at + 4)
            at += 4 + 8 * length * size
            rings.append(list(zip(numbers[::size], numbers[1::size])))
        return [rings], at

    envelope = (0, 32, 48, 48, 64)[(blob[3] >> 1) & 7]
    return polygon(8 + envelope)[0]


def open_database(path):
    # The database is downloaded data: never write to it and never trust what its schema calls.
    url = "file:" + urllib.request.pathname2url(os.path.abspath(path))
    database = sqlite3.connect(url + "?mode=ro&immutable=1", uri=True)
    database.execute("pragma trusted_schema=off")
    return database


def floors_at(database, point):
    """Floors of the smallest house of the database around the point, or None."""
    x, y = mercator(point)
    rows = database.execute(
        f"select t.geom, t.r_floors from rtree_{TABLE}_geom r join {TABLE} t on t.fid = r.id "
        "where r.minx <= ? and r.maxx >= ? and r.miny <= ? and r.maxy >= ?",
        (x, x, y, y),
    )
    found = [
        (area_and_centroid(rings[0])[0], floors)
        for blob, floors in rows
        if blob and isinstance(floors, (int, float)) and 0 < floors <= MOST_FLOORS
        for rings in polygons(blob)
        if rings and inside((x, y), rings)
    ]
    return min(found)[1] if found else None


def add_floors(elements, database):
    filled = left = 0
    for element in elements:
        tags = element.get("tags", {})
        if tags.get("building", "no") == "no" or has_height(tags):
            continue
        floors = next(
            filter(None, (floors_at(database, p) for p in house_points(element))), None
        )
        if floors is None:
            left += 1
        else:
            tags["building:levels"] = f"{floors:g}"
            filled += 1
    return filled, left


def check():
    u_shape = [(0, 0), (6, 0), (6, 6), (4, 6), (4, 1), (2, 1), (2, 6), (0, 6)]
    point = inner_point(u_shape, [])
    assert not inside(area_and_centroid(u_shape)[1], [u_shape]) and inside(point, [u_shape])
    square = [(0, 0), (4, 0), (4, 4), (0, 4)]
    hole = [(1, 1), (3, 1), (3, 3), (1, 3)]
    assert not inside(inner_point(square, [hole]), [hole])
    assert len(join([[(0, 0), (1, 0)], [(1, 1), (1, 0)], [(1, 1), (0, 0)]])) == 1
    assert not join([[(0, 0), (1, 0), (1, 1)]])
    assert has_height({"height": "12 m"}) and has_height({"building:levels": " 5 "})
    assert not has_height({"height": "tall", "building:levels": "0"})
    header = b"GP\x00\x01" + bytes(4)
    wkb = struct.pack("<BIIBIII8d", 1, 6, 1, 1, 3, 1, 4, *(c for p in square for c in p))
    assert polygons(header + wkb) == [[square]]
    print("check passed")


def main(arguments):
    if arguments == ["--check"]:
        return check()
    if len(arguments) != 3:
        sys.exit(__doc__)
    buildings, gpkg, output = arguments
    for path in (buildings, gpkg):
        if not os.path.isfile(path):
            sys.exit(f"add_floors: no such file: {path}")
    with open(buildings, encoding="utf-8") as file:
        document = json.load(file)
    filled, left = add_floors(document["elements"], open_database(gpkg))
    with open(output, "w", encoding="utf-8") as file:
        json.dump(document, file, ensure_ascii=False, separators=(",", ":"))
    print(f"houses without height: {filled + left}, filled {filled}, left {left}")


if __name__ == "__main__":
    main(sys.argv[1:])
