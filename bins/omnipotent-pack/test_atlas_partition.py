import unittest
from shapely.geometry import box, mapping, shape
from atlas_partition import countries


def unit(key, sovereign, west, continent='europe'):
    return dict(id=key, geometry=mapping(box(west, 10, west+1, 11)), properties=dict(
        name=key, country=key, sovereign=sovereign, continent=continent, source_ids=[key], eu27=False))


def ledger(parts):
    return dict(areas=[dict(id=f['id'], administrative_vintage='fixture', gaps=[], cross_border_overlaps=[])
                       for f in parts])


class CountryTest(unittest.TestCase):
    def test_islands_and_mainland_are_one_download(self):
        parts = [unit('england', 'united-kingdom', 0), unit('wales', 'united-kingdom', -1),
                 unit('bermuda', 'united-kingdom', -65, 'north-america')]
        result, record = countries(parts, ledger(parts))
        country, = result['features']
        self.assertEqual(country['id'], 'uk')
        self.assertEqual(country['properties']['map_id'], 'uk-map')
        self.assertEqual(country['properties']['terrain_id'], 'uk-terrain')
        self.assertEqual(shape(country['geometry']).area, 3)
        self.assertEqual(record['groups']['atlas']['members'], ['uk'])
        self.assertEqual(record['groups']['north-america']['members'], ['uk'])

    def test_aleutians_not_split_at_dateline(self):
        parts = [unit('a', 'united-states', -179, 'north-america'),
                 unit('b', 'united-states', 178, 'north-america')]
        result, _ = countries(parts, ledger(parts))
        country, = result['features']
        self.assertEqual(len(shape(country['geometry']).geoms), 2)

    def test_omissions_and_duplicates_rejected(self):
        parts = [unit('a', 'x', 0), unit('b', 'x', 1)]
        for invalid in [parts[:1], parts+parts]:
            with self.assertRaises(ValueError):
                countries(invalid, ledger(parts))
