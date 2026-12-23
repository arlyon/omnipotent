import io
import random
import struct
import unittest

from geo import CAPACITY, FAN, Index, Point, build
from protomaps import Archive, directory, resolve

GEN = bytes(range(32))


def sidecar(rows, tree=True):
    f = io.BytesIO()
    build(f, GEN, rows, tree)
    return Index(f, GEN)


class SpatialTests(unittest.TestCase):
    def test_reference(self):
        self.assertEqual(Point.parse('geo:43.7731,11.2560'), Point(43.7731, 11.256))
        for uri in ['geo:91,0', 'geo:0,-181', 'geo:NaN,0', 'geo:1,2,3', 'geo:1,2;u=4']:
            with self.assertRaises(ValueError):
                Point.parse(uri)
        self.assertAlmostEqual(Point(0, 0).distance(Point(0, 1)), 111195.08, places=2)

    def test_generation_and_size(self):
        index = sidecar([(1, Point(1, 1))])
        with self.assertRaises(ValueError):
            Index(index.file, bytes(32))
        with self.assertRaises(ValueError):
            Index(io.BytesIO(index.file.getvalue()[:-1]), GEN)
        with self.assertRaises(ValueError):
            sidecar([(1, Point(1, 1))] * 2)
        self.assertEqual(sidecar([]).nearest(Point(0, 0), 10), [])

    def test_edges(self):
        idx = sidecar([(2, Point(0, 180)), (1, Point(0, -180)), (3, Point(90, 10)), (4, Point(0, 0))])
        self.assertEqual(idx.nearest(Point(0, -180), 2, 0), [(0, 1), (0, 2)])
        self.assertEqual(idx.nearest(Point(90, -10), 1, 0), [(0, 3)])
        self.assertEqual({d for d, _ in idx.viewport(170, -1, -170, 1)}, {1, 2})
        self.assertEqual({d for d, _ in idx.viewport(180, 0, 180, 0)}, {1, 2})
        self.assertEqual(idx.nearest(Point(0, 1), 1, 5), [])
        with self.assertRaises(ValueError):
            idx.nearest(Point(0, 0), 0)
        with self.assertRaises(ValueError):
            list(idx.viewport(0, 45, 1, -45))

    def test_multilevel_against_exhaustive(self):
        rng = random.Random(756)
        rows = [(i, Point(rng.randrange(-9000, 9001) / 100, rng.randrange(-18000, 18001) / 100))
                for i in range(FAN * CAPACITY + 1)]
        indexes = [sidecar(rows, tree) for tree in (True, False)]
        for center in (Point(0, 179.99), Point(-89.98, 0), Point(44, 13)):
            truth = sorted((center.distance(p), i) for i, p in rows)
            for idx in indexes:
                self.assertEqual(idx.nearest(center, 10), truth[:10])
                radius = truth[4][0]
                self.assertEqual(idx.nearest(center, 10, radius), [v for v in truth[:10] if v[0] <= radius])
        for idx in indexes:
            self.assertEqual(set(idx.viewport(11, 40, 14, 46)),
                             {(i, p) for i, p in rows if 11 <= p.lon <= 14 and 40 <= p.lat <= 46})


def archive(tile_id, payload, leaf=False):
    entry = bytes([1, tile_id, 1, len(payload), 1])
    root = bytes([1, tile_id, 0, len(entry), 1]) if leaf else entry
    leaves = entry if leaf else b''
    header = bytearray(127)
    header[:8] = b'PMTiles\x03'
    struct.pack_into('<8Q', header, 8, 127, len(root), 132, 2, 134, len(leaves), 134 + len(leaves), len(payload))
    struct.pack_into('<6B4i', header, 96, 1, 1, 1, 1, 0, 1, -1800000000, -850000000, 1800000000, 850000000)
    return Archive(io.BytesIO(header + root + b'{}' + leaves + payload))


class ArchiveTests(unittest.TestCase):
    def test_tile_fallback_and_preference(self):
        world = archive(0, b'overview')
        regional = archive(3, b'detail', True)
        maps = {'world': world, 'region': regional}
        self.assertEqual(resolve(maps, Point(-10, 10)), ('region', (1, 1, 1), b'detail'))
        self.assertEqual(resolve(maps, Point(10, 10)), ('world', (0, 0, 0), b'overview'))
        self.assertIsNone(resolve(maps, Point(90, 0)))
        self.assertEqual(resolve(maps, Point(-10, 10), 0), ('world', (0, 0, 0), b'overview'))

    def test_offsets_runs_and_corruption(self):
        entries = bytes([2, 1, 4, 2, 3, 7, 5, 1, 0])
        self.assertEqual(directory(entries, 7), (True, 7, 5))
        self.assertIsNone(directory(entries, 4))
        for bad in (b'', b'\x80' * 12, entries[:-1], entries + b'x'):
            with self.assertRaises(ValueError):
                directory(bad, 1)
        with self.assertRaises(ValueError):
            Archive(io.BytesIO(b'PMTiles\x03'))
        with self.assertRaises(ValueError):
            Archive(io.BytesIO(archive(0, b'x').file.getvalue()[:-1]))
