import gzip
import json
import os
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
import shapely

import map_extract as extract
import map_plan as plan


def archive(path, kind='map'):
    """Real PMTiles directories with a minimal MVT or lossless WebP fixture."""
    if kind == 'terrain':
        data = b'\x2f'+(511 | (511 << 14)).to_bytes(4, 'little')
        body = b'WEBPVP8L'+struct.pack('<I', len(data))+data+b'\0'
        tile = b'RIFF'+struct.pack('<I', len(body))+body
    else:
        layer = b'\x0a\x07fixture\x78\x02\x28\x80\x20'
        tile = gzip.compress(b'\x1a'+bytes([len(layer)])+layer, mtime=0)
    rows = [(0, 1, 0, len(tile)), (1, 4, 0, len(tile)), (5, 16, len(tile), len(tile))]
    root, leaves = extract.layout(rows)
    metadata = gzip.compress(b'{"attribution":"fixture"}', mtime=0)
    base = 127+len(root)
    head = bytearray(127)
    head[:8] = b'PMTiles\x03'
    struct.pack_into('<11Q', head, 8, 127, len(root), base, len(metadata),
                     base+len(metadata), len(leaves), base+len(metadata)+len(leaves),
                     2*len(tile), 21, 3, 2)
    head[96:102] = bytes([0, 2, 1, 4, 0, 12] if kind == 'terrain' else [0, 2, 2, 1, 0, 15])
    path.write_bytes(head+root+metadata+leaves+tile+tile)
    return {'url': path.as_uri(), 'etag': '"fixture"', 'source_bytes': path.stat().st_size,
            'file_sha256': extract.file_digest(path), 'header_sha256': extract.digest(head),
            'kind': kind, 'attribution': 'fixture'}


class MapExtract(unittest.TestCase):
    def test_wrapped_header_matches_dateline_selection_not_greenwich(self):
        islands = shapely.union_all([shapely.box(170, 50, 179, 54), shapely.box(-179, 51, -161, 70)])
        self.assertEqual(extract.coverage_bounds(islands), (170, 50, -161, 70))
        continuous = shapely.box(-155, -30, 140, 40)
        self.assertEqual(extract.coverage_bounds(continuous), continuous.bounds)
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            source = extract.Source(manifest, tmp/'cache', 0)
            head = source.header()
            spans = plan.tile_ranges(islands, 0, 15)
            rows = extract.selected_rows(source, head, spans)
            receipt = extract.extract(source, head, islands, spans, rows, 'islands', 'boundary', tmp/'out')
            path = tmp/'out/islands-map.pmtiles'
            self.assertEqual(struct.unpack_from('<4i', path.read_bytes(), 102),
                             (1700000000, 500000000, -1610000000, 700000000))
            self.assertTrue(extract.verify(path, receipt))

    def test_extract_deduplicates_clips_verifies_and_resumes(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            source = extract.Source(manifest, tmp/'cache', 0)
            head = source.header()
            geometry = shapely.box(-20, 10, 20, 20)
            spans = plan.tile_ranges(geometry, 0, 15)
            rows = extract.selected_rows(source, head, spans)
            self.assertTrue(any(n < 16 for k, n, _, _ in rows if k >= 5))
            receipt = extract.extract(source, head, geometry, spans, rows, 'west', 'boundary', tmp/'out')
            output = tmp/'out/west-map.pmtiles'
            self.assertTrue(extract.verify(output, receipt))
            self.assertEqual(receipt['measurement']['contents'], 2)
            self.assertGreater(receipt['measurement']['missing_tiles'], 0)
            self.assertEqual(receipt['source_bytes_this_run'], 0)
            original = output.read_bytes()
            # A restart after output completion and before the final rename.
            output.replace(output.with_name(output.name+'.part'))
            resumed = extract.extract(source, head, geometry, spans, rows, 'west', 'boundary', tmp/'out')
            self.assertEqual(extract.canonical(receipt), extract.canonical(resumed))
            self.assertEqual(original, output.read_bytes())
            second = extract.extract(source, head, geometry, spans, rows, 'west', 'boundary', tmp/'second')
            self.assertEqual(second['sha256'], receipt['sha256'])
            with self.assertRaises(ValueError):
                extract.extract(source, head, geometry, spans, rows, 'west', 'changed', tmp/'out')
            with output.open('r+b') as stream:
                stream.seek(-1, 2)
                stream.write(b'x')
            with self.assertRaises(ValueError):
                extract.verify(output, receipt)

    def test_cached_corruption_is_refetched_and_changed_local_source_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            source = extract.Source(manifest, tmp/'cache', 0)
            head = source.header()
            (source.folder/'0-127').write_bytes(b'x'*127)
            self.assertEqual(source.header(), head)
            with (tmp/'source.pmtiles').open('r+b') as stream:
                stream.write(b'X')
            with self.assertRaises(ValueError):
                extract.Source(manifest, tmp/'cache', 0)

    def test_cache_loss_is_recoverable_without_syncing_every_range(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            source = extract.Source(archive(tmp/'source.pmtiles'), tmp/'cache', 0)
            with patch.object(extract.os, 'fsync') as sync:
                head = source.header()
                (source.folder/'0-127.sha256').unlink()
                self.assertEqual(source.header(), head)
                (source.folder/'0-127').unlink()
                self.assertEqual(source.header(), head)
                sync.assert_not_called()
                extract.atomic(tmp/'receipt.json', b'{}')
                sync.assert_called_once()

    def test_pinned_remote_budget_failure_resume_and_reused_ranges(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            manifest['url'] = 'https://example.invalid/source.pmtiles'
            source = extract.Source(manifest, tmp/'cache', 10)
            with patch.object(plan, 'read_range') as read:
                read.side_effect = [(b'123456', manifest['etag'], manifest['source_bytes']),
                                    (b'7890', manifest['etag'], manifest['source_bytes'])]
                self.assertEqual(source.read(0, 6), b'123456')
                with self.assertRaisesRegex(ValueError, 'budget'):
                    source.read(6, 5)
                resumed = extract.Source(manifest, tmp/'cache', 4)
                self.assertEqual(resumed.read(0, 6), b'123456')
                self.assertEqual(resumed.read(6, 4), b'7890')
                self.assertEqual(read.call_count, 2)
                self.assertEqual(resumed.transferred, 4)
                self.assertEqual(read.call_args.args[3:], (manifest['etag'], manifest['source_bytes']))

    def test_parallel_reads_preserve_order_budget_and_restart(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            manifest['url'] = 'https://example.invalid/source.pmtiles'
            ranges = [(i, i+2) for i in range(0, 20, 2)]
            def read(url, a, b, tag, size):
                return bytes(range(a, b)), tag, size
            with patch.object(plan, 'read_range', side_effect=read):
                partial = extract.Source(manifest, tmp/'cache', 9)
                with self.assertRaisesRegex(ValueError, 'budget'):
                    list(partial.payload(10, ranges))
                self.assertEqual(partial.transferred, 8)
                resume = extract.Source(manifest, tmp/'cache', 12)
                self.assertEqual(list(resume.payload(10, ranges)),
                                 [(a, b, bytes(range(10+a, 10+b))) for a, b in ranges])
                self.assertEqual(resume.transferred, 12)

    def test_country_ranges_reuse_verified_subranges_and_only_fetch_gaps(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            manifest['url'] = 'https://example.invalid/source.pmtiles'
            def read(url, a, b, tag, size):
                return bytes(range(a, b)), tag, size
            with patch.object(plan, 'read_range', side_effect=read) as remote:
                source = extract.Source(manifest, tmp/'cache', 20)
                for a, b in [(10, 15), (14, 19), (21, 28), (28, 31)]:
                    source.block(a, b)
                remote.reset_mock()
                (source.folder/'28-31').write_bytes(b'bad')
                country = extract.Source(manifest, tmp/'cache', 4)
                self.assertEqual(list(country.payload(10, [(2, 20)])), [(2, 20, bytes(range(12, 30)))])
                self.assertEqual([call.args[1:3] for call in remote.call_args_list], [(19, 21), (28, 30)])
                resumed = extract.Source(manifest, tmp/'cache', 0)
                self.assertEqual(list(resumed.payload(10, [(2, 20)])), [(2, 20, bytes(range(12, 30)))])

    def test_interrupted_transfer_retry_has_no_completed_cache_entry(self):
        import requests
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            manifest['url'] = 'https://example.invalid/source.pmtiles'
            source = extract.Source(manifest, tmp/'cache', 100)
            with patch.object(plan, 'read_range', side_effect=requests.ConnectionError), patch.object(extract.time, 'sleep'):
                with self.assertRaises(requests.ConnectionError):
                    source.read(0, 6)
            self.assertFalse((source.folder/'0-6').exists())
            self.assertEqual(source.transferred, 24)

    def test_bulk_restart_checks_completed_bytes_and_measurements(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = extract.Source(archive(root/'source.pmtiles'), root/'cache', 0)
            geometry = shapely.box(-20, 10, 20, 20)
            areas = {'west': geometry, 'east': geometry}
            raw = b'boundary'
            out = root/'out'
            spans = plan.tile_ranges(geometry, 0, 15)
            measurement = extract.stats(extract.selected_rows(source, source.header(), spans), spans)
            measured = dict(source=source.manifest, regions_sha256=extract.digest(raw),
                            regions=dict.fromkeys(areas, measurement))
            for order in ([], ['unknown'], ['west', 'west']):
                with self.assertRaisesRegex(ValueError, 'distinct area'):
                    extract.extract_batch(source, raw, areas, out, measured, order=order)
            with self.assertRaisesRegex(ValueError, 'workspace'):
                extract.extract_batch(source, raw, areas, out, measured, reserve=2**63)
            extract.extract_batch(source, raw, areas, out, measured, order=['west'])
            self.assertFalse((out/'east-map.pmtiles').exists())
            with patch.object(extract, 'selected_rows', wraps=extract.selected_rows) as select:
                extract.extract_batch(source, raw, areas, out, measured)
                select.assert_called_once()
            with self.assertRaisesRegex(ValueError, 'boundaries'):
                extract.extract_batch(source, b'changed', areas, out, measured)
            (out/'west-map.pmtiles').write_bytes(b'bad')
            with self.assertRaisesRegex(ValueError, 'Invalid completed'):
                extract.extract_batch(source, raw, areas, out, measured)

    def test_timeout_during_stream_retries_only_the_failed_range(self):
        import requests
        from urllib3.exceptions import ReadTimeoutError
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = archive(root/'source.pmtiles')
            manifest['url'] = 'https://example.invalid/map.pmtiles'
            source = extract.Source(manifest, root/'cache', 12)
            with patch.object(plan.session(), 'get') as get, patch.object(extract.time, 'sleep') as delay:
                response = requests.Response()
                response.status_code = 206
                response.headers.update({'Content-Range': f"bytes 0-5/{manifest['source_bytes']}",
                                         'ETag': manifest['etag']})
                response.raw = unittest.mock.Mock()
                response.raw.stream.side_effect = [ReadTimeoutError(None, None, 'timeout'), [b'abc', b'def']]
                get.return_value.__enter__.return_value = response
                self.assertEqual(source.read(0, 6), b'abcdef')
                self.assertEqual(source.transferred, 12)
                delay.assert_called_once()
                self.assertEqual(get.call_count, 2)

    def test_exact_missing_intervals(self):
        spans = np.array([[0, 10], [20, 30]])
        rows = [(0, 2, 0, 1), (4, 4, 1, 1), (21, 8, 2, 1)]
        self.assertEqual(extract.missing_ranges(rows, spans), [[2, 4], [8, 10], [20, 21], [29, 30]])
        self.assertEqual(extract.stats(rows, spans)['missing_tiles'], 6)

    def test_interrupted_output_rebuilds_from_cached_ranges(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            source = extract.Source(manifest, tmp/'cache', 0)
            head = source.header()
            geometry = shapely.box(-20, 10, 20, 20)
            spans = plan.tile_ranges(geometry, 0, 15)
            rows = extract.selected_rows(source, head, spans)
            with patch.object(extract, 'check_tile', side_effect=RuntimeError('interrupted')):
                with self.assertRaisesRegex(RuntimeError, 'interrupted'):
                    extract.extract(source, head, geometry, spans, rows, 'west', 'boundary', tmp/'out')
            self.assertTrue((tmp/'out/west-map.pmtiles.part').exists())
            self.assertFalse((tmp/'out/west-map.json').exists())
            receipt = extract.extract(source, head, geometry, spans, rows, 'west', 'boundary', tmp/'out')
            self.assertTrue(extract.verify(tmp/'out/west-map.pmtiles', receipt))

    def test_range_coalescing_is_bounded(self):
        extents = [(0, 10), (20, 10), (extract.BLOCK-5, 10)]
        self.assertEqual(extract.payload_ranges(extents), [(0, 30), (extract.BLOCK-5, extract.BLOCK+5)])
        with self.assertRaises(ValueError):
            extract.payload_ranges([(0, extract.BLOCK+1)])

    def test_invalid_regions(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'regions.json'
            feature = {'type': 'Feature', 'id': 'ok', 'properties': {},
                       'geometry': shapely.geometry.mapping(shapely.box(-1, 50, 0, 51))}
            for features in ([dict(feature, id='../bad')], [feature, feature], []):
                path.write_text(json.dumps({'type': 'FeatureCollection', 'features': features}))
                with self.assertRaises(ValueError):
                    extract.regions(path)

    def test_lossless_terrain_and_mvt_checks(self):
        vp8l = b'\x2f'+(511 | (511 << 14)).to_bytes(4, 'little')
        body = b'WEBPVP8L'+struct.pack('<I', len(vp8l))+vp8l+b'\0'
        tile = b'RIFF'+struct.pack('<I', len(body))+body
        extract.check_tile(tile, 'terrain')
        with self.assertRaises(ValueError):
            extract.check_tile(tile[:-1], 'terrain')
        for invalid in (b'not MVT', b'\x1a\x00', b'\x1a\xff\xff', b'\x00'):
            with self.assertRaises(ValueError):
                extract.check_tile(gzip.compress(invalid), 'map')

    def test_invalid_directory_offsets_and_overlapping_runs(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            manifest = archive(tmp/'source.pmtiles')
            source = extract.Source(manifest, tmp/'cache', 0)
            head = source.header()
            with patch.object(extract, 'decode', return_value=[(0, 10, 0, 1), (2, 1, 0, 1)]):
                with self.assertRaises(ValueError):
                    extract.selected_rows(source, head, np.array([[0, 21]]))


@unittest.skipUnless(os.environ.get('MAP_UK_CONTROL'), 'set MAP_UK_CONTROL to the read-only UK cache')
class RealUKControls(unittest.TestCase):
    @unittest.skipUnless(os.environ.get('MAP_SOURCE_DIRECTORY_CACHE'), 'set MAP_SOURCE_DIRECTORY_CACHE to the read-only historical directory cache')
    def test_original_snapshot_directories_match_controls(self):
        # This adapter is a test-only reference reader for the historical cache
        # layout, not a second production range/cache implementation.
        home = Path(os.environ['MAP_UK_CONTROL']).resolve()
        cache = Path(os.environ['MAP_SOURCE_DIRECTORY_CACHE']).resolve()
        geometry = shapely.Polygon([tuple(map(float, line.split())) for line in
                                   (home/'united-kingdom.poly').read_text().splitlines() if len(line.split()) == 2])
        for kind, filename, expected in [('map', '20261225.pmtiles', 2641755724),
                                         ('terrain', 'planet.pmtiles', 734211638)]:
            manifest = json.loads((Path(__file__).resolve().parents[2]/'docs/atlas-extraction'/f'{kind}-source.json').read_bytes())
            header = (home/filename).read_bytes()
            self.assertEqual(extract.digest(header[:127]), manifest['header_sha256'])
            folder = cache/extract.digest(f"{manifest['url']}\n{manifest['etag']}".encode())
            blocks = sorted((int(p.name.split('-')[0]), int(p.name.split('-')[1]), p) for p in folder.iterdir())
            class HistoricalDirectories:
                def read(self, start, length):
                    if start+length <= len(header):
                        return header[start:start+length]
                    end = start+length
                    data = bytearray()
                    for a, b, path in blocks:
                        if a <= start < b:
                            stop = min(end, b)
                            with path.open('rb') as stream:
                                stream.seek(start-a)
                                data.extend(stream.read(stop-start))
                            start = stop
                        if start == end:
                            return bytes(data)
                    raise ValueError('Missing historical directory cache range')
            spans = plan.tile_ranges(geometry, header[100], header[101])
            rows = extract.selected_rows(HistoricalDirectories(), header[:127], spans)
            measurement = extract.stats(rows, spans)
            self.assertEqual(measurement['tile_bytes'], expected)
            self.assertEqual(measurement['missing_tiles'], 4070 if kind == 'terrain' else 0)
            print('ORIGINAL SNAPSHOT CONTROL', kind, measurement['tile_bytes'], measurement['missing_tiles'], flush=True)

    def test_controls_and_adjacent_real_fixtures(self):
        home = Path(os.environ['MAP_UK_CONTROL']).resolve()
        output = Path(os.environ.get('MAP_FIXTURE_OUTPUT', 'target/maps-extraction')).resolve()
        output.mkdir(parents=True, exist_ok=True)
        geometry = shapely.Polygon([tuple(map(float, line.split())) for line in
                                   (home/'united-kingdom.poly').read_text().splitlines() if len(line.split()) == 2])
        controls = {'map': 2641755724, 'terrain': 734211638}
        features = []
        for slug, west, east in [('carlisle-west', -2.95, -2.94), ('carlisle-east', -2.94, -2.93)]:
            features.append({'type': 'Feature', 'id': slug, 'properties': {},
                             'geometry': shapely.geometry.mapping(shapely.box(west, 54.89, east, 54.90))})
        raw = extract.canonical({'type': 'FeatureCollection', 'features': features})
        (output/'adjacent.geojson').write_bytes(raw)
        for kind, expected in controls.items():
            local = home/f'uk-{kind}.pmtiles'
            with local.open('rb') as stream:
                head = stream.read(127)
                meta, ml = struct.unpack_from('<2Q', head, 24)
                stream.seek(meta)
                info = json.loads(gzip.decompress(stream.read(ml)))
            notices = {key: info[key] for key in ('attribution', 'credits', 'encoding', 'tile_size') if key in info}
            self.assertTrue(notices)
            manifest = {'url': local.as_uri(), 'etag': '"local-sha256"', 'file_sha256': extract.file_digest(local),
                        'source_bytes': local.stat().st_size, 'kind': kind,
                        'header_sha256': extract.digest(head), 'attribution': notices}
            source = extract.Source(manifest, output/'cache', 0)
            head = source.header()
            spans = plan.tile_ranges(geometry, head[100], head[101])
            rows = extract.selected_rows(source, head, spans)
            measurement = extract.stats(rows, spans)
            self.assertEqual(measurement['tile_bytes'], expected)
            self.assertEqual(measurement['missing_tiles'], 4070 if kind == 'terrain' else 0)
            (output/f'uk-{kind}-control.json').write_bytes(extract.canonical(measurement))
            for feature in features:
                area = shapely.geometry.shape(feature['geometry'])
                spans = plan.tile_ranges(area, head[100], head[101])
                rows = extract.selected_rows(source, head, spans)
                receipt = extract.extract(source, head, area, spans, rows, feature['id'], extract.digest(raw), output)
                self.assertEqual(receipt['measurement']['missing_tiles'], 0)
                self.assertTrue(extract.verify(output/(feature['id']+'-'+kind+'.pmtiles'), receipt))
                print(feature['id'], kind, receipt['native_bytes'], receipt['sha256'], flush=True)
