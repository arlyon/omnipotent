"""Boundary contracts; real-source checks run when the pinned local inputs exist."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

from shapely.geometry import Point, Polygon, box, mapping
import atlas_boundaries as atlas


class AtlasBoundariesTests(unittest.TestCase):
    def test_stable_lowercase_slug(self):
        self.assertEqual(atlas.slug('Île-de-France / Åland'), 'ile-de-france-aland')

    def test_holes_and_representative_points(self):
        g = Polygon([(0, 0), (4, 0), (4, 4), (0, 4)],
                    holes=[[(1, 1), (1, 3), (3, 3), (3, 1)]])
        actual = atlas.polygon(g)
        self.assertFalse(actual.covers(Point(2, 2)))
        self.assertTrue(actual.covers(actual.representative_point()))
        self.assertEqual(actual.area, 12)

    def test_rejects_unsplit_antimeridian_and_non_wgs84(self):
        for g in (box(-179, 10, 179, 20), box(180, 0, 181, 1)):
            with self.assertRaises(ValueError):
                atlas.polygon(g)

    def test_storage_partials_allocation_and_fragmentation(self):
        result = atlas.storage_fit([4097, 4096], capacity=20000,
            free_extents=[8000, 8000], partial_bytes=4096, update_bytes=4096,
            packaging_bytes=1, allocation_unit=4096)
        self.assertEqual(result['required_new_bytes'], 16384)
        self.assertFalse(result['fits_total_free'])
        result = atlas.storage_fit([5000], capacity=10000,
            free_extents=[4096, 4096], partial_bytes=0, update_bytes=0,
            packaging_bytes=0, allocation_unit=4096)
        self.assertTrue(result['fits_total_free'])
        self.assertFalse(result['fits_contiguous_workspace'])
        with self.assertRaises(ValueError):
            atlas.storage_fit([10], capacity=10, free_extents=[11], partial_bytes=0,
                update_bytes=0, packaging_bytes=0, allocation_unit=1)

    def test_historical_controls_not_current_size_claims(self):
        result = atlas.historical_storage_report(Path(atlas.__file__).with_name('atlas_boundaries') / 'historical-sizes.csv')
        self.assertEqual(len(result['rows']), 208)
        self.assertEqual(result['bare_pair_over_capacity_count'], 15)
        self.assertEqual(result['bare_layer_over_capacity_count'], 9)
        self.assertTrue(all(r['status'].startswith('historical-only') for r in result['rows']))

    def test_coverage_rejects_bbox_false_positive_and_missing_island(self):
        from shapely.geometry import MultiPolygon
        region = MultiPolygon([box(0, 0, 1, 1), box(3, 0, 4, 1)])
        footprint = box(0, 0, 1, 1)
        result = atlas.audit_coverage(region, footprint, [(3.5, 0.5)])
        self.assertFalse(result['geometry_covered'])
        self.assertEqual(result['missing_square_degrees'], 1)
        self.assertFalse(result['probes'][-1]['covered'])
        self.assertTrue(atlas.audit_coverage(region, region, [])['geometry_covered'])
        with self.assertRaisesRegex(ValueError, 'outside'):
            atlas.audit_coverage(region, footprint, [(2, 0.5)])

    def test_changed_source_rejected_without_network(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / 'ne_10m_admin_0_map_units.geojson').write_text('{}')
            with self.assertRaisesRegex(ValueError, 'Changed boundary source'):
                atlas.load_sources(Path(d))

    def test_ledger_geometry_digest_membership_and_cycles(self):
        geometry = mapping(box(0, 0, 1, 1))
        features = {'type': 'FeatureCollection', 'features': [
            {'id': 'test-area', 'geometry': geometry, 'properties': {'continent': 'europe', 'eu27': False}}]}
        ledger = {'areas': [{'id': 'test-area', 'geometry_sha256': atlas.digest(atlas.canonical(geometry)),
                             'representative_point': [0.5, 0.5]}],
                  'groups': {'europe': {'members': ['test-area']}, 'north-america': {'members': []},
                             'eu27': {'members': []}}}
        self.assertEqual(atlas.validate(features, ledger)['groups']['europe']['resolved_leaves'], ['test-area'])
        broken = copy.deepcopy(ledger)
        broken['groups']['europe']['members'] = ['europe']
        with self.assertRaisesRegex(ValueError, 'cycle'):
            atlas.validate(features, broken)
        broken = copy.deepcopy(ledger)
        broken['groups']['europe']['members'] = ['unknown']
        with self.assertRaisesRegex(ValueError, 'Unknown member'):
            atlas.validate(features, broken)
        broken = copy.deepcopy(ledger)
        broken['areas'][0]['geometry_sha256'] = 'bad'
        with self.assertRaisesRegex(ValueError, 'digest'):
            atlas.validate(features, broken)


@unittest.skipUnless(Path('target/atlas-boundaries/inputs/ne_10m_admin_1_states_provinces.geojson').exists(),
                     'Run documented pinned boundary preparation for full-source integration checks')
class AtlasBoundariesSourceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.regions, cls.ledger, cls.candidates = atlas.generate(atlas.load_sources(Path('target/atlas-boundaries/inputs')))
        atlas.validate(cls.regions, cls.ledger)
        cls.features = {f['id']: f for f in cls.regions['features']}

    def test_counts_and_mexico_islands_not_a_33rd_entity(self):
        for country, count in [('united-states', 51), ('canada', 13), ('mexico', 32)]:
            actual = [f for f in self.features.values() if f['properties']['country'] == country and f['properties']['kind'] == 'subdivision']
            self.assertEqual(len(actual), count)
        self.assertEqual(self.features['mexico-offshore-minor-islands']['properties']['kind'], 'offshore-islands')
        self.assertEqual(len(atlas.EU27), 27)
        self.assertEqual(len(self.ledger['groups']['eu27']['member_state_codes']), 27)

    def test_ambiguous_admin_labels_distinguish_districts_and_regions(self):
        self.assertEqual(self.features['united-states-us-dc']['properties']['name'], 'District of Columbia')
        names = {r['properties']['source_id']: r['properties']['name'] for r in self.candidates['features']}
        self.assertEqual(names['GBR-2108'], 'Wirral')
        self.assertEqual(names['GBR-5708'], 'Halton')
        self.assertNotEqual(names['RUS-2364'], names['RUS-2365'])
        self.assertNotEqual(names['UKR-321'], names['UKR-4826'])

    def test_actual_islands_borders_and_antimeridian(self):
        for identifier, coordinates in [('united-states-us-ak', (172.9, 52.9)),
                ('crimea-and-sevastopol', (34.1, 44.95)), ('haiti', (-72.34, 18.54)), ('dominican-republic', (-69.93, 18.48)),
                ('northern-ireland', (-5.93, 54.60)), ('ireland', (-6.26, 53.35)),
                ('greenland', (-45, 70)), ('russia-european-envelope', (37.62, 55.75)),
                ('kazakhstan-european-envelope', (51.37, 51.23))]:
            with self.subTest(identifier=identifier):
                g = atlas.shape(self.features[identifier]['geometry'])
                self.assertTrue(g.covers(Point(coordinates)))
        alaska = atlas.shape(self.features['united-states-us-ak']['geometry'])
        self.assertLess(alaska.bounds[0], -179)
        self.assertGreater(alaska.bounds[2], 179)
        self.assertFalse(alaska.covers(Point(0, 60)))

    def test_no_unverified_coverage_or_sizes(self):
        self.assertFalse(self.ledger['coverage_complete'])
        self.assertTrue(all(r['source_coverage'] == {'map': None, 'terrain': None} for r in self.ledger['areas']))
        self.assertTrue(all(f['properties']['status'] == 'needs-directory-measurement' for f in self.candidates['features']))
        self.assertIn('country-germany', self.ledger['groups']['europe']['members'])
        self.assertNotIn('country-france', self.ledger['groups']['europe']['members'])
        eu = set(self.ledger['groups']['eu27']['resolved_leaves'])
        self.assertTrue({'french-guiana', 'guadeloupe', 'martinique', 'reunion', 'mayotte',
                         'saint-martin', 'azores', 'madeira', 'spain'} <= eu)
        self.assertTrue(eu.isdisjoint({'greenland', 'sint-maarten', 'saint-barthelemy'}))
        self.assertNotIn('caribbean-netherlands', self.ledger['groups']['eu27']['resolved_leaves'])
        self.assertEqual(self.features['greenland']['properties']['country'], 'greenland')
        self.assertEqual(self.features['greenland']['properties']['sovereign'], 'denmark')
        self.assertNotIn('greenland', self.ledger['groups']['country-denmark']['resolved_leaves'])
        self.assertIn('greenland', self.ledger['groups']['sovereign-denmark']['resolved_leaves'])
        self.assertNotIn('sovereign-canada', self.ledger['groups'])
        self.assertEqual(self.features['puerto-rico']['properties']['country'], 'puerto-rico')
        self.assertIn('puerto-rico', self.ledger['groups']['sovereign-united-states']['resolved_leaves'])

    def test_candidate_polygons_stay_inside_parent(self):
        for f in self.candidates['features']:
            parent = atlas.shape(self.features[f['properties']['parent']]['geometry'])
            outside = atlas.shape(f['geometry']).difference(parent).area
            self.assertLess(outside, 1e-10, f['id'])


if __name__ == '__main__':
    unittest.main()
