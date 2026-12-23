"""Resolve a geo: link to a local PMTiles v3 vector tile. No network or renderer."""
import argparse
import gzip
import io
import json
import math
import struct
from contextlib import ExitStack
from pathlib import Path

from geo import Point, hilbert

MAX_BLOCK = 8 << 20


def directory(data, target):
    """Read the four columnar varint streams, retaining only the matching entry."""
    stream = iter(data)

    def number():
        value = 0
        for shift in range(0, 64, 7):
            byte = next(stream, None)
            if byte is None or (shift == 63 and byte > 1):
                raise ValueError('bad directory varint')
            value |= (byte & 127) << shift
            if byte < 128:
                return value
        raise ValueError('directory overflow')

    count = number()
    if not 0 < count <= min(131072, len(data) // 4):
        raise ValueError('bad directory size')
    tile = start = 0
    match = -1
    for i in range(count):
        delta = number()
        if i and not delta:
            raise ValueError('unordered directory')
        tile += delta
        if tile <= target:
            match, start = i, tile
    runs = [number() for _ in range(count)]
    lengths = [number() for _ in range(count)]
    end = 0
    result = None
    for i, length in enumerate(lengths):
        encoded = number()
        if not length or (not i and not encoded):
            raise ValueError('bad directory entry')
        offset = encoded - 1 if encoded else end
        end = offset + length
        if i == match and (not runs[i] or target < start + runs[i]):
            result = (bool(runs[i]), offset, length)
    if next(stream, None) is not None:
        raise ValueError('trailing directory bytes')
    return result


class Archive:
    def __init__(self, file):
        self.file = file
        size = file.seek(0, 2)
        file.seek(0)
        header = file.read(127)
        if len(header) != 127 or header[:8] != b'PMTiles\x03':
            raise ValueError('expected PMTiles v3')
        self.root, metadata, self.leaves, self.tiles = struct.iter_unpack('<QQ', header[8:72])
        sections = sorted((a, a + n) for a, n in (self.root, metadata, self.leaves, self.tiles) if n)
        prev = 127
        for a, end in sections:
            if a < prev or end > size:
                raise ValueError('invalid section bounds')
            prev = end
        self.internal, self.compression, kind, self.low, self.high = header[97:102]
        if (kind != 1 or self.internal not in (1, 2) or self.compression not in (1, 2)
                or not self.low <= self.high <= 31 or sum(self.root) > 16384
                or not self.root[1] or not self.tiles[1]):
            raise ValueError('unsupported or invalid vector archive')
        self.bounds = [x / 1e7 for x in struct.unpack_from('<4i', header, 102)]
        west, south, east, north = self.bounds
        Point(south, west)
        Point(north, east)
        if south > north:
            raise ValueError('invalid map bounds')

    def manifest(self):
        return {'format': 'pmtiles', 'version': 3, 'tile_type': 'mvt', 'bbox': self.bounds,
                'min_zoom': self.low, 'max_zoom': self.high, 'bytes': self.file.seek(0, 2)}

    def block(self, section, offset, length, compression):
        if offset + length > section[1] or length > MAX_BLOCK:
            raise ValueError('out-of-bounds PMTiles block')
        self.file.seek(section[0] + offset)
        raw = self.file.read(length)
        if len(raw) != length:
            raise ValueError('short PMTiles block')
        if compression == 2:
            with gzip.GzipFile(fileobj=io.BytesIO(raw)) as stream:
                raw = stream.read(MAX_BLOCK + 1)
        if not 0 < len(raw) <= MAX_BLOCK:
            raise ValueError('invalid decoded block length')
        return raw

    def lookup(self, point, zoom):
        west, south, east, north = self.bounds
        if not self.low <= zoom <= self.high or not south <= point.lat <= north:
            return None
        inside = west <= point.lon <= east if west <= east else point.lon >= west or point.lon <= east
        if not inside or abs(point.lat) > math.degrees(math.atan(math.sinh(math.pi))):
            return None
        n = 1 << zoom
        x = min(n - 1, int((point.lon + 180) / 360 * n))
        y = min(n - 1, max(0, int((1 - math.asinh(math.tan(math.radians(point.lat))) / math.pi) * n / 2)))
        target = (n * n - 1) // 3 + hilbert(x, y, zoom)
        section, offset, length = self.root, 0, self.root[1]
        for _ in range(4):
            entry = directory(self.block(section, offset, length, self.internal), target)
            if entry is None:
                return None
            tile, offset, length = entry
            if tile:
                return (zoom, x, y), self.block(self.tiles, offset, length, self.compression)
            section = self.leaves
        raise ValueError('too many PMTiles directory levels')


def resolve(archives, point, zoom=31):
    if not 0 <= zoom <= 31:
        raise ValueError('invalid zoom')
    for z in range(zoom, -1, -1):
        for name, archive in archives.items():
            hit = archive.lookup(point, z)
            if hit is not None:
                return name, *hit
    return None


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('maps', type=Path, nargs='+', help='preferred archive first')
    parser.add_argument('--at', type=Point.parse, metavar='geo:LAT,LON')
    parser.add_argument('--zoom', type=int, default=31)
    parser.add_argument('--out', type=Path, help='create an uncompressed MVT file')
    args = parser.parse_args()
    with ExitStack() as files:
        maps = {p: Archive(files.enter_context(p.open('rb'))) for p in args.maps}
        if args.at:
            result = resolve(maps, args.at, args.zoom)
            if result is None:
                raise SystemExit('No installed tile covers this location')
            path, xyz, data = result
            print(json.dumps({'archive': str(path), 'zxy': xyz, 'bytes': len(data)}))
            if args.out:
                with args.out.open('xb') as dest:
                    dest.write(data)
        else:
            print(json.dumps({str(p): m.manifest() for p, m in maps.items()}, indent=2))
