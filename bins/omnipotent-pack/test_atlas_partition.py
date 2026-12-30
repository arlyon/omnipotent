import unittest

import shapely as geo
from atlas_partition import partition


def feature(key, shape):
    return {'id': key, 'geometry': geo.geometry.mapping(shape), 'properties': {'name': key}}


class PartitionTest(unittest.TestCase):
    def verify(self, key, region, parts):
        leaves = list(partition(feature(key, region), parts))
        shapes = [geo.geometry.shape(f['geometry']) for f in leaves]
        self.assertTrue(geo.union_all(shapes).equals(region))
        self.assertAlmostEqual(sum(s.area for s in shapes), region.area)
        self.assertTrue(all(f['properties']['parent'] == key for f in leaves))
        self.assertEqual(len(set(f['id'] for f in leaves)), len(leaves))
        return shapes

    def test_reconciles_overlap_and_missing_islet(self):
        region = geo.box(0, 0, 2, 1).union(geo.box(2.1, 0, 2.2, 0.1))
        claims = [feature('west', geo.box(-1, 0, 1.1, 2)), feature('east', geo.box(1, 0, 2, 1))]
        a = self.verify('coast', region, claims)
        b = self.verify('coast', region, list(reversed(claims)))
        self.assertEqual(a, b)
        self.assertTrue(a[0].contains(geo.Point(2.15, 0.05)))

    def test_aleutians_stay_together(self):
        region = geo.box(-180, 51, -130, 61).union(geo.box(175, 51, 180, 53))
        shapes = self.verify('united-states-us-ak', region, [])
        self.assertTrue(any(s.contains(geo.Point(178, 52)) and s.contains(geo.Point(-178, 52))
                            for s in shapes))

    def test_nested_bands_keep_origin_without_duplicate_parent(self):
        parent = 'russia-european-envelope'
        region = geo.box(40, 63, 47, 78)
        claim = feature(parent + '-rus-2354', region)
        claim['properties'].update(source_id='RUS-2354', name='Arkhangelsk')
        self.verify(parent, region, [claim])
        leaves = list(partition(feature(parent, region), [claim]))
        self.assertEqual(len(leaves), 3)
        for leaf in leaves:
            self.assertNotEqual(leaf['id'], claim['id'])
            self.assertEqual(leaf['properties']['source_ids'], ['RUS-2354'])
            self.assertTrue(leaf['properties']['name'].startswith('Arkhangelsk · '))

    def test_no_implicit_omissions(self):
        with self.assertRaises(ValueError):
            self.verify('unknown', geo.box(1, 1, 2, 2), [])
