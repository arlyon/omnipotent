import json
from pathlib import Path
import tempfile
import unittest

from shapely.geometry import box, mapping

import atlas_release as release
import map_plan


class ReleaseAudit(unittest.TestCase):
    def test_inverse_address_matches_forward_hilbert_intersection(self):
        for z in range(5):
            for key in range((4**z-1)//3, (4**(z+1)-1)//3):
                (level, x, y), polygon = release.tile_bounds(key)
                self.assertEqual(level, z)
                self.assertTrue(0 <= x < 2**z and 0 <= y < 2**z)
                spans = map_plan.tile_ranges(polygon.centroid.buffer(.0001), z, z)
                self.assertEqual(spans.tolist(), [[key, key+1]])

    def test_rockall_gap_is_not_a_scotland_wide_absence(self):
        island = box(-13.691314, 57.59626, -13.68765, 57.59781)
        record = dict(missing_tile_ranges=[[8069835, 8069836]], missing_tiles=1,
                      addressed_tiles=123, intersecting_tiles=124)
        gap, = release.gaps(island, record)
        self.assertEqual(gap['zxy'], (12, 1892, 1242))
        self.assertTrue(release.shape(gap['intersection']).equals(island))
        with self.assertRaises(ValueError):
            release.gaps(box(-3, 55, -2, 56), record)
        with self.assertRaises(ValueError):
            release.gaps(island, dict(record, missing_tiles=0))

    def test_plan_cannot_be_reused_for_a_different_geometry_or_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            feature = dict(id='local', geometry=mapping(box(0, 0, 1, 1)),
                           properties=dict(name='Local', country='test', continent='europe', map_id='local-map'))
            raw = release.canonical(dict(features=[feature]))
            (root/'leaves.geojson').write_bytes(raw)
            (root/'regions.geojson').write_bytes(raw)
            ledger = dict(groups={'country-test': dict(name='Test')},
                          areas=[dict(id='local', administrative_vintage='test')])
            (root/'coverage-ledger.json').write_text(json.dumps(ledger))
            plan = dict(source=json.loads((release.SOURCES/'map-source.json').read_bytes()),
                        regions_sha256=release.digest(raw), regions={'local': dict(addressed_tiles=1,
                        intersecting_tiles=1, missing_tile_ranges=[], missing_tiles=0)})
            path = root/'plan.json'
            path.write_text(json.dumps(plan))
            release.prepare(root, path, root/'out', root/'native')
            self.assertEqual(json.loads((root/'out/map-batch.json').read_bytes()), [])
            self.assertEqual(json.loads((root/'out/map-ledger.json').read_bytes())['leaves'][0]['status'], 'directory-only')
            (root/'leaves.geojson').write_bytes(raw+b'\n')
            with self.assertRaisesRegex(ValueError, 'boundaries'):
                release.prepare(root, path, root/'out')
            plan['source']['etag'] = 'changed'
            path.write_text(json.dumps(plan))
            with self.assertRaisesRegex(ValueError, 'source'):
                release.prepare(root, path, root/'out')
