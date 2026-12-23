"""Host pilot: generation-bound point sidecars, independent of map availability."""
import argparse
import csv
import heapq
import math
import re
import struct
from dataclasses import dataclass

E7 = 10_000_000
EARTH = 6_371_008.8  # mean sphere, metres
PAGE = 4096
HEADER = struct.Struct('<8s32sBI')
POINT = struct.Struct('<iiI')
BOX = struct.Struct('<iiii')
FAN = PAGE // BOX.size
CAPACITY = PAGE // POINT.size


@dataclass(frozen=True)
class Point:
    lat: float
    lon: float

    def __post_init__(self):
        if not (-90 <= self.lat <= 90 and -180 <= self.lon <= 180):
            raise ValueError('invalid WGS84 coordinates')

    @classmethod
    def parse(cls, uri):
        # Deliberately only the bare two-coordinate subset of RFC 5870.
        match = re.fullmatch(r'geo:(-?[0-9]{1,2}(?:\.[0-9]+)?),(-?[0-9]{1,3}(?:\.[0-9]+)?)', uri, re.I)
        if not match:
            raise ValueError('expected geo:latitude,longitude')
        return cls(*map(float, match.groups()))

    def distance(self, other):
        lat, dest = map(math.radians, (self.lat, other.lat))
        delta = abs(self.lon - other.lon)
        lon = math.radians(min(delta, 360 - delta))
        a = math.sin((lat - dest) / 2)**2
        if abs(self.lat) != 90 and abs(other.lat) != 90:
            a += math.cos(lat) * math.cos(dest) * math.sin(lon / 2)**2
        return 2 * EARTH * math.asin(math.sqrt(min(1, a)))


def hilbert(x, y, bits):
    index = 0
    for bit in reversed(range(bits)):
        s = 1 << bit
        rx, ry = int(bool(x & s)), int(bool(y & s))
        index += s * s * ((3 * rx) ^ ry)
        if not ry:
            if rx:
                x, y = s - 1 - x, s - 1 - y
            x, y = y, x
    return index


def morton(x, y, bits):
    index = 0
    for bit in reversed(range(bits)):
        index = index * 4 + ((x >> bit) & 1) + 2 * ((y >> bit) & 1)
    return index


def levels(count, tree):
    # Bottom up: packed point pages followed by implicit groups of child bounds.
    offset = HEADER.size
    sizes = []
    while True:
        sizes.append((offset, count))
        offset += count * PAGE
        if not tree or count <= 1:
            return sizes, offset
        count = (count + FAN - 1) // FAN


def build(file, generation, rows, tree=True):
    """rows: (document ID, Point); one primary location per document."""
    if len(generation) != 32:
        raise ValueError('expected a SHA-256 generation digest')
    curve = hilbert if tree else morton
    records = []
    seen = set()
    for doc, point in rows:
        if doc in seen or not 0 <= doc < 2**32:
            raise ValueError('duplicate or invalid document ID')
        seen.add(doc)
        lat, lon = round(point.lat * E7), round(point.lon * E7)
        key = curve((lon + 180 * E7) >> 16, (lat + 90 * E7) >> 15, 16)
        records.append((key, doc, lat, lon))
    records.sort()
    file.write(HEADER.pack(b'OMNIGEO1', generation, tree, len(records)))
    boxes = []
    for start in range(0, len(records), CAPACITY):
        chunk = records[start:start + CAPACITY]
        data = b''.join(POINT.pack(lat, lon, doc) for _, doc, lat, lon in chunk)
        file.write(data.ljust(PAGE, b'\0'))
        boxes.append(union([(x, y, x, y) for _, _, y, x in chunk]))
    # Morton baseline uses a flat bounding-box directory, not a tree.
    while len(boxes) > 1 or (boxes and not tree):
        parents = []
        for start in range(0, len(boxes), FAN):
            group = boxes[start:start + FAN]
            file.write(b''.join(BOX.pack(*b) for b in group).ljust(PAGE, b'\0'))
            parents.append(union(group))
        if not tree:
            break
        boxes = parents


def union(boxes):
    return tuple(fn(col) for fn, col in zip((min, min, max, max), zip(*boxes, strict=True), strict=True))


def intersects(a, b):
    w, s, e, n = a
    left, low, right, high = b
    if low > n or high < s:
        return False
    if w > e:
        return right >= w or left <= e
    return (left <= e and right >= w) or (w == -180 * E7 and right == 180 * E7) or (
        e == 180 * E7 and left == -180 * E7)


def cap(center, radius):
    # Conservative envelope; do not reject a page on rounding at the boundary.
    delta = math.degrees(radius / EARTH) + 1e-7
    south, north = center.lat - delta, center.lat + delta
    west, east = -180, 180
    if south > -90 and north < 90:
        ratio = math.sin(math.radians(delta)) / math.cos(math.radians(center.lat))
        span = math.degrees(math.asin(min(1, ratio)))
        west, east = ((x + 180) % 360 - 180 for x in (center.lon - span, center.lon + span))
    return (math.floor(west * E7), math.floor(south * E7), math.ceil(east * E7), math.ceil(north * E7))


class Index:
    def __init__(self, file, generation):
        self.file = file
        file.seek(0)
        raw = file.read(HEADER.size)
        if len(raw) != HEADER.size:
            raise ValueError('short spatial header')
        magic, digest, tree, self.count = HEADER.unpack(raw)
        if magic != b'OMNIGEO1' or digest != generation or tree > 1:
            raise ValueError('incompatible spatial sidecar')
        leaves = (self.count + CAPACITY - 1) // CAPACITY
        self.layout, end = levels(leaves, tree)
        if not tree and leaves:
            pages = (leaves + FAN - 1) // FAN
            self.layout.append((end, pages))
            end += pages * PAGE
        if file.seek(0, 2) != end:
            raise ValueError('wrong spatial file size')
        self.reads = 0

    def _scan(self, bounds):
        def walk(level, page):
            self.file.seek(self.layout[level][0] + page * PAGE)
            block = self.file.read(PAGE)
            self.reads += 1
            if len(block) != PAGE:
                raise ValueError('short spatial page')
            if level:
                first = page * FAN
                for i in range(min(FAN, self.layout[level - 1][1] - first)):
                    if intersects(bounds(), BOX.unpack_from(block, i * BOX.size)):
                        yield from walk(level - 1, first + i)
            else:
                for i in range(min(CAPACITY, self.count - page * CAPACITY)):
                    y, x, doc = POINT.unpack_from(block, i * POINT.size)
                    if intersects(bounds(), (x, y, x, y)):
                        yield doc, Point(y / E7, x / E7)
        for root in range(self.layout[-1][1]):
            yield from walk(len(self.layout) - 1, root)

    def viewport(self, west, south, east, north):
        Point(south, west)
        Point(north, east)
        if south > north:
            raise ValueError('inverted latitude bounds')
        box = (math.ceil(west * E7 - 1e-6), math.ceil(south * E7 - 1e-6),
               math.floor(east * E7 + 1e-6), math.floor(north * E7 + 1e-6))
        if west <= east and box[0] > box[2]:
            return iter(())
        return self._scan(lambda: box)

    def nearest(self, center, k, radius=math.pi * EARTH):
        if not 1 <= k <= 256 or not math.isfinite(radius) or radius < 0:
            raise ValueError('expected 1..256 results and nonnegative finite metres')
        heap = []
        box = cap(center, min(radius, math.pi * EARTH))
        def current_bounds():
            return box

        for doc, point in self._scan(current_bounds):
            d = center.distance(point)
            if d <= radius:
                heapq.heappush(heap, (-d, -doc))
                if len(heap) > k:
                    heapq.heappop(heap)
                if len(heap) == k:
                    box = cap(center, -heap[0][0])
        return sorted((-distance, -doc) for distance, doc in heap)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('sidecar')
    parser.add_argument('generation', type=bytes.fromhex, help='bundle SHA-256 hex')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--build', metavar='CSV', help='headerless document_id,latitude,longitude')
    mode.add_argument('--near', type=Point.parse, metavar='geo:LAT,LON')
    mode.add_argument('--bbox', type=float, nargs=4, metavar=('W', 'S', 'E', 'N'))
    parser.add_argument('--metres', type=float, default=math.pi * EARTH)
    parser.add_argument('-k', type=int, default=10)
    args = parser.parse_args()
    try:
        if args.build:
            with open(args.build, newline='') as source, open(args.sidecar, 'xb') as out:
                build(out, args.generation, ((int(i), Point(float(y), float(x))) for i, y, x in csv.reader(source)))
        else:
            with open(args.sidecar, 'rb') as source:
                idx = Index(source, args.generation)
                if args.near:
                    for distance, doc in idx.nearest(args.near, args.k, args.metres):
                        print(doc, f'{distance:.3f} m')
                else:
                    for doc, point in idx.viewport(*args.bbox):
                        print(doc, f'geo:{point.lat:.7f},{point.lon:.7f}')
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))
