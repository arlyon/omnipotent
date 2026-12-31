from contextlib import nullcontext
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat
from shapely.geometry import box, mapping

import atlas_publish as delivery
import atlas_ledger
import atlas_release
import map_extract as maps
import publish
import signing
from test_map_extract import archive
from test_publish import Bucket, PACK, stage


class OfflineReader:
    base = 'https://offline.invalid/'
    requests = received = 0

    def __init__(self, bucket):
        self.data = bucket.data

    def metadata(self, path):
        return self.data[path]

    def object(self, sha, size):
        descriptor = json.loads(self.data[f'objects/sha256/{sha[:2]}/{sha}.json'])
        body = b''.join(self.data['chunks/'+part] for part in descriptor['chunks'])
        if publish.digest(body) != sha or len(body) != size:
            raise ValueError('corrupt object')


class Delivery(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = work = Path(tmp.name)
        key = Ed25519PrivateKey.generate()
        self.pin = key.public_key().public_bytes_raw().hex()
        self.der = key.private_bytes(Encoding.DER, PrivateFormat.PKCS8, NoEncryption())
        self.enterContext(patch.dict(os.environ, REGISTRY_SIGNING_DOCUMENT='fixture',
                                     REGISTRY_SIGNING_VAULT='test', OP_ACCOUNT='test'))
        self.op = self.enterContext(patch.object(signing, 'op', return_value=self.der))
        root = work/'1/registry'
        root.parent.mkdir()
        (root.parent/'key.der').write_bytes(self.der)
        stage(root, 'seed', 1)
        self.bucket = Bucket()
        self.origin = publish.Origin('test', self.bucket)
        self.reader = OfflineReader(self.bucket)
        publish.run('push', root, self.pin, self.origin)
        pins = work/'docs/atlas-extraction'
        self.enterContext(patch.object(atlas_release, 'SOURCES', pins))
        self.enterContext(patch.object(atlas_ledger, 'ROOT', work))
        ids = ['east', 'west']
        features = [dict(id=name, properties=dict(name=name, country='test', continent='europe',
                         map_id=name+'-map', terrain_id=name+'-terrain', source_ids=[name]), geometry=mapping(box(x, 10, x+.001, 10.001)))
                    for name, x in zip(ids, [1, -1])]
        raw = maps.canonical(dict(features=features))
        for name in ['leaves', 'regions']:
            maps.atomic(work/(name+'.geojson'), raw)
        groups = {name: dict(name=name, members=ids, resolved_leaves=ids) for name in ['atlas', 'country-test']}
        maps.atomic(work/'coverage-ledger.json', maps.canonical(dict(groups=groups, areas=[
            dict(id=name, administrative_vintage='test', gaps=[], cross_border_overlaps=[]) for name in ids])))
        old = delivery.load(root/'index.json')['index']['collections'][0]
        self.queue = dict(sequence=1, root_sha256=maps.file_digest(root/'index.json'),
                          boundaries_sha256=maps.digest(raw), layers={}, withdrawals={'seed': old['sha256']})
        for kind in ('map', 'terrain'):
            source = maps.Source(archive(work/(kind+'.pmtiles'), kind), work/'cache', 0)
            head = source.header()
            maps.atomic(pins/(kind+'-source.json'), maps.canonical(source.manifest))
            measurements = {}
            for feature in features:
                name = feature['id']
                geom = maps.shape(feature['geometry'])
                spans = maps.plan.tile_ranges(geom, 0, head[101])
                receipt = maps.extract(source, head, geom, spans, maps.selected_rows(source, head, spans),
                                       name, maps.digest(raw), work/kind)
                measurements[name] = receipt['measurement']
                self.queue['layers'][name+'-'+kind] = dict(native_sha256=receipt['sha256'],
                                                           evidence='test only', redistributable=False)
            maps.atomic(work/(kind+'-plan.json'), maps.canonical(dict(source=source.manifest,
                        regions_sha256=maps.digest(raw), regions=measurements)))

    def deliver(self):
        delivery.deliver(self.work, self.queue, self.pin, PACK, self.reader,
                         lambda root: nullcontext(self.origin), [self.work/'map', self.work/'terrain'], 0)

    def test_one_snapshot_and_idempotent_restart(self):
        self.bucket.writes.clear()
        self.deliver()
        self.assertEqual(self.op.call_count, 1)
        self.assertFalse(delivery.load(self.work/'2/ledger.json')['missing'])
        self.assertEqual(self.bucket.writes.count('index.json'), 1)
        self.assertEqual(self.bucket.writes[-1], 'index.json')
        index = json.loads(self.reader.metadata('index.json'))['index']
        self.assertEqual(index['sequence'], 2)
        self.assertNotIn('pages', index)
        self.assertNotIn('seed', {x['id'] for x in index['collections']})
        self.assertIn('collections/seed/releases/1.json', self.bucket.data)
        writes = list(self.bucket.writes)
        self.deliver()
        self.assertEqual(self.op.call_count, 1)
        self.assertEqual(writes, self.bucket.writes)

    def test_interrupted_readback_does_not_resign_or_advance(self):
        with patch.object(self.reader, 'object', side_effect=ConnectionError('lost')):
            with self.assertRaises(ConnectionError):
                self.deliver()
        self.assertFalse((self.work/'2/verified.json').exists())
        self.assertFalse((self.work/'3').exists())
        self.deliver()
        self.assertEqual(self.op.call_count, 1)

    def test_replacing_a_country_preserves_history_and_never_advertises_subdivisions(self):
        root = self.work/'1/registry'
        stage(root, 'east-map', 8)
        publish.run('push', root, self.pin, self.origin)
        old = self.bucket.data['collections/east-map/releases/1.json']
        (self.work/'2').mkdir()
        (self.work/'2/registry').mkdir()
        (self.work/'2/registry/index.json').write_bytes(old)
        self.queue.update(sequence=2, root_sha256=maps.digest(old))
        self.bucket.writes.clear()
        self.deliver()
        raw = self.reader.metadata('index.json')
        self.assertEqual(self.bucket.writes.count('index.json'), 1)
        self.assertEqual(self.bucket.data['collections/east-map/releases/1.json'], old)
        self.assertEqual(self.bucket.data['collections/east-map/releases/2.json'], raw)
        self.assertEqual(json.loads(raw)['index']['sequence'], 3)

    def test_unreviewed_or_mismatched_withdrawal_cannot_sign(self):
        self.queue['withdrawals']['seed'] = '0'*64
        with self.assertRaisesRegex(ValueError, 'changed withdrawal'):
            self.deliver()
        self.queue['withdrawals'].clear()
        with self.assertRaisesRegex(ValueError, 'unreviewed prior atlas'):
            self.deliver()
        self.op.assert_not_called()

    def test_rejects_old_multi_batch_queue(self):
        self.queue['batches'] = [self.queue.pop('layers')]
        with self.assertRaisesRegex(ValueError, 'single reviewed atlas'):
            self.deliver()
        self.op.assert_not_called()

    def test_missing_country_layer_cannot_sign(self):
        del self.queue['layers']['west-terrain']
        with self.assertRaisesRegex(ValueError, 'both layers'):
            self.deliver()
        self.op.assert_not_called()

    def test_vault_discovery_rejects_ambiguous_accounts(self):
        accounts = b'[{"user_uuid":"one"},{"user_uuid":"two"}]'
        documents = b'[{"title":"fixture"}]'
        with patch.dict(os.environ, OP_ACCOUNT=''):
            self.op.side_effect = [accounts, documents, documents]
            with self.assertRaisesRegex(RuntimeError, 'OP_ACCOUNT'):
                signing.signer(self.pin)
            self.op.side_effect = [accounts, None, documents, self.der]
            self.assertEqual(signing.signer(self.pin), self.der)

    def test_only_transient_preview_failures_reopen_the_binding(self):
        with patch.object(delivery.time, 'sleep') as sleep:
            with self.assertRaises(delivery.PreviewInterrupted):
                delivery.transfer(self.work, b'new', b'old', self.pin,
                                  lambda root: self.fail_preview())
            self.assertEqual(sleep.call_count, 3)
            with self.assertRaisesRegex(ValueError, 'registry advanced'):
                delivery.transfer(self.work, b'new', b'old', self.pin, lambda root: nullcontext(self.origin))
            self.assertEqual(sleep.call_count, 3)

    def fail_preview(self):
        raise delivery.PreviewInterrupted('expired')

    def test_wrong_key_does_not_publish(self):
        self.op.return_value = Ed25519PrivateKey.generate().private_bytes(Encoding.DER, PrivateFormat.PKCS8, NoEncryption())
        with self.assertRaisesRegex(ValueError, 'pinned publisher'):
            self.deliver()
        self.assertEqual(publish.digest(self.reader.metadata('index.json')), self.queue['root_sha256'])

    def test_stale_approval_or_live_root_stops_before_signing(self):
        self.queue['layers']['east-map']['native_sha256'] = '0'*64
        with self.assertRaisesRegex(ValueError, 'stale rights'):
            self.deliver()
        self.bucket.data['index.json'] = b'changed'
        with self.assertRaisesRegex(ValueError, 'unexpected public index'):
            self.deliver()
        self.op.assert_not_called()
