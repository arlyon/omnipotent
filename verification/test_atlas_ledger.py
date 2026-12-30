import hashlib
import tempfile
import unittest
from pathlib import Path

from atlas_ledger import check_archive, layer, load, manifest, ROOT, VERSION


class AtlasLedger(unittest.TestCase):
    def test_signed_file_and_native_tail_are_both_checked(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'collection'
            data = b'header' + b'01234567' * (2**18)
            path.write_bytes(data)
            row = dict(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
            receipt = dict(native_bytes=len(data)-6, sha256=hashlib.sha256(data[6:]).hexdigest())
            check_archive(path, row, receipt)
            with self.assertRaisesRegex(ValueError, 'verified archive'):
                check_archive(path, row, dict(receipt, native_bytes=len(data)-7))
            path.write_bytes(b'HEADER'+data[6:])
            with self.assertRaisesRegex(ValueError, 'verified archive'):
                check_archive(path, row, receipt)

    def test_wrong_bounds_or_changed_geometry_fail_even_with_matching_name(self):
        polygon = dict(type='Polygon', coordinates=[[[0, 0], [1, 0], [1, 1], [0, 1], [0, 0]]])
        feature = dict(id='demo', geometry=polygon, properties=dict(name='Demo', continent='europe',
                       country='demo', map_id='demo-map'))
        source = load(ROOT/'docs/atlas-extraction/map-source.json')
        identity = dict(source=source, geometry=polygon, transform_version=VERSION, id='demo-map', regions_sha256='b'*64)
        measurement = dict(addressed_tiles=1, intersecting_tiles=1, missing_tiles=0, missing_tile_ranges=[])
        receipt = dict(identity=identity, measurement=measurement, sha256='c'*64, native_bytes=300)
        groups = {'country-demo': dict(name='Demo')}
        summary = manifest(feature, {}, groups, 'map', measurement)
        summary.update(maps=[dict(bounds_e7=[0, 0, 10000000, 10000000], min_zoom=0, max_zoom=15)], capabilities=['map.render'])
        row = dict(id=summary.pop('id'), summary=summary, generation=1, bytes=5000, sha256='a'*64,
                   proof=dict(redistributable=False))
        result = layer(feature, 'map', {}, groups, row, receipt)
        self.assertFalse(result['redistributable'])
        summary['maps'][0]['max_zoom'] = 14
        with self.assertRaisesRegex(ValueError, 'layer coverage'):
            layer(feature, 'map', {}, groups, row, receipt)
        identity['geometry'] = {}
        with self.assertRaisesRegex(ValueError, 'source or geometry'):
            layer(feature, 'map', {}, groups, row, receipt)
