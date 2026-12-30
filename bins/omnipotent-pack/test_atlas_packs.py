import unittest
from unittest.mock import patch

import atlas_packs
from atlas_notices import provenance


class AtlasPacks(unittest.TestCase):
    def setUp(self):
        self.pin = 'ab'*32
        self.regions = [dict(id=k, properties=dict(name=k)) for k in ['a', 'b']]
        self.leaves = [dict(id='a-west', properties=dict(parent='a')),
                       dict(id='a-east', properties=dict(parent='a')), self.regions[1]]
        self.ledger = dict(areas=self.regions, groups={
            'country': dict(name='Country', members=['a'], resolved_leaves=['a']),
            'atlas': dict(name='Atlas', members=['country', 'b'], resolved_leaves=['a', 'b'])})

    def build(self):
        with patch.dict(atlas_packs.REGIONS, {}, clear=True):
            return atlas_packs.build(self.ledger, self.regions, self.leaves, self.pin)

    def test_nested_archive_free_postorder(self):
        expanded = {f"{f['id']}-{kind}": {f"{f['id']}-{kind}"}
                    for f in self.leaves for kind in ('map', 'terrain')}
        leaves = set(expanded)
        for key, pack in self.build().items():
            self.assertEqual(pack['manifest']['id'], key)
            self.assertEqual({m['publisher'] for m in pack['members']}, {self.pin})
            expanded[key] = set.union(*(expanded[m['id']] for m in pack['members']))
        self.assertEqual(expanded['atlas-combined'], leaves)
        self.assertEqual(expanded['atlas-maps-only'], {k for k in leaves if k.endswith('-map')})
        self.assertEqual(expanded['atlas-terrain-only'], leaves-expanded['atlas-maps-only'])
        self.assertEqual(expanded['country-combined'], expanded['a-combined'])
        self.assertNotIn('country-maps-only', expanded)

    def test_single_area_selection_description(self):
        self.ledger['groups']['island'] = dict(name='Island', members=['b'], resolved_leaves=['b'])
        packs = self.build()
        self.assertIn('for 1 area.', packs['island-combined']['manifest']['description'])
        self.assertIn('for 3 areas.', packs['atlas-combined']['manifest']['description'])

    def test_rejects_omissions_cycles_and_conflicting_claims(self):
        removed = self.leaves.pop()
        with self.assertRaisesRegex(ValueError, 'Missing leaf'):
            self.build()
        self.leaves.append(removed)
        self.ledger['groups']['country']['members'] = ['atlas']
        with self.assertRaisesRegex(ValueError, 'Cyclic'):
            self.build()
        self.ledger['groups']['country']['members'] = ['b']
        with self.assertRaisesRegex(ValueError, 'changed coverage'):
            self.build()

    def test_retains_rights_and_conditions(self):
        vector = provenance('map')['licenses'][0]
        self.assertIn('OpenStreetMap contributors', vector['attribution'])
        self.assertEqual(vector['identifier'], 'ODbL-1.0')
        notice = provenance('terrain')['licenses'][0]['attribution']
        for phrase in ('produced using Copernicus WorldDEM-30', 'do not incur any liability',
                       'Open Government Licence v3.0', 'Subsequent users', 'Umhvørvisstovan'):
            self.assertIn(phrase, notice)
        with self.assertRaises(ValueError):
            provenance('imagery')
