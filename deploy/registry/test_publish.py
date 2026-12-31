import hashlib
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from botocore.exceptions import ClientError
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat

import publish
from r2_publish import Binding

PACK = os.getenv('PACK', 'target/debug/omnipotent-pack')


class Bucket:
    """Exercise the real Origin against conditional single-part S3 operations."""
    def __init__(self):
        self.data = {}
        self.writes = []
        self.interrupt = None

    def head_object(self, Key, **kwargs):
        if Key not in self.data:
            raise ClientError({'Error': {'Code': 'NoSuchKey'},
                               'ResponseMetadata': {'HTTPStatusCode': 404}}, 'HeadObject')
        data = self.data[Key]
        return {'ETag': '"' + hashlib.md5(data).hexdigest() + '"', 'ContentLength': len(data)}

    def get_object(self, Key, **kwargs):
        if Key.startswith('chunks/'):
            raise AssertionError('publisher downloaded a payload')
        return {**self.head_object(Key), 'Body': io.BytesIO(self.data[Key])}

    def put_object(self, Key, Body, **kwargs):
        if self.interrupt == Key:
            raise ConnectionError(Key)
        if Key in self.data:
            if kwargs.get('IfMatch') != self.head_object(Key)['ETag']:
                raise ClientError({'Error': {'Code': 'PreconditionFailed'},
                                   'ResponseMetadata': {'HTTPStatusCode': 412}}, 'PutObject')
        else:
            assert kwargs['IfNoneMatch'] == '*'
        data = Body.read()
        assert kwargs['ContentMD5'] == publish.base64.b64encode(hashlib.md5(data).digest()).decode()
        self.writes.append(Key)
        self.data[Key] = data


def stage(root, name, fill):
    native = bytearray(512)
    native[:8] = b'PMTiles\x03'
    struct.pack_into('<8Q', native, 8, 127, 5, 132, 2, 134, 0, 134, 378)
    native[97:102] = bytes([1, 1, 1, 0, 1])
    native[127:134] = bytes([1, 0, 1, 1, 1]) + b'{}'
    native[134:] = bytes([fill])*378
    source = root.parent / 'test.pmtiles'
    source.write_bytes(native)
    subprocess.run([PACK, 'registry', 'stage', '--root', root, '--id', name,
                    '--key', root.parent/'key.der', '--input', source],
                   check=True, stdout=subprocess.DEVNULL)


class Staging(unittest.TestCase):
    def test_retry_rewinds_private_slot_before_single_promotion(self):
        binding = Binding('http://localhost/', 'test', 'staging/test', ['wrangler'])
        reads = []
        def upload(cmd, stdin, stderr):
            reads.append(stdin.read())
            return subprocess.CompletedProcess(cmd, int(len(reads) == 1), stderr=b'fetch failed')
        with patch('subprocess.run', side_effect=upload), patch('time.sleep'), patch.object(binding, 'call') as commit:
            binding.put_object('bucket', 'chunks/test', io.BytesIO(b'payload'), None, IfNoneMatch='*')
            self.assertEqual(reads, [b'payload', b'payload'])
            commit.assert_called_once_with('POST', 'chunks/test')

    def test_permanent_failure_never_promotes(self):
        binding = Binding('http://localhost/', 'test', 'staging/test', ['wrangler'])
        denied = subprocess.CompletedProcess([], 1, stderr=b'access denied')
        with patch('subprocess.run', return_value=denied) as upload, patch.object(binding, 'call') as commit:
            with self.assertRaisesRegex(RuntimeError, 'staging upload failed'):
                binding.put_object('bucket', 'chunks/test', io.BytesIO(b'payload'), None, IfNoneMatch='*')
            upload.assert_called_once()
            commit.assert_not_called()


class Publication(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        self.root = self.base / 'public'
        key = self.key = Ed25519PrivateKey.generate()
        self.pin = key.public_key().public_bytes_raw().hex()
        (self.base/'key.der').write_bytes(key.private_bytes(Encoding.DER, PrivateFormat.PKCS8, NoEncryption()))
        self.bucket = Bucket()
        with patch.object(publish.boto3, 'client', return_value=self.bucket):
            self.origin = publish.Origin('test')
        self.enterContext(patch.object(publish, 'CHUNK', 1024))
        self.enterContext(patch('builtins.print'))

    def deploy(self, command='push'):
        publish.run(command, self.root, self.pin, self.origin)

    def test_inline_sparse_checkout_diff_and_noop(self):
        for i in range(40):
            stage(self.root, f'c{i}', i)
        self.deploy()
        self.root = self.base / 'sparse'
        self.root.mkdir()
        self.deploy('pull')
        root = (self.root/'index.json').read_bytes()
        self.assertGreater(len(root), 16384)
        self.assertNotIn('pages', json.loads(root)['index'])
        self.assertEqual(len(json.loads(root)['index']['collections']), 40)
        self.assertFalse((self.root/'pages').exists())
        self.assertFalse((self.root/'objects').exists())
        stage(self.root, 'c0', 123)
        self.bucket.writes.clear()
        self.deploy('diff')
        self.assertEqual(self.bucket.writes, [])
        self.deploy()
        self.assertEqual(self.bucket.writes[-1], 'index.json')
        self.assertEqual(sum(k.startswith('objects/') for k in self.bucket.writes), 1)
        self.assertIn('collections/c0/releases/2.json', self.bucket.writes)
        self.bucket.writes.clear()
        self.deploy()
        self.assertEqual(self.bucket.writes, [])
        with self.assertRaises(ValueError):
            self.deploy('pull')

    def test_only_index_then_stage_and_resume(self):
        stage(self.root, 'first', 1)
        self.deploy()
        before = self.bucket.data['index.json']
        self.root = self.base / 'delta'
        self.root.mkdir()
        (self.root/'index.json').write_bytes(before)
        stage(self.root, 'second', 2)
        stage(self.root, 'second', 3)
        self.bucket.interrupt = 'collections/second/releases/2.json'
        with self.assertRaises(ConnectionError):
            self.deploy()
        self.assertEqual(before, self.bucket.data['index.json'])
        self.bucket.interrupt = None
        self.bucket.writes.clear()
        self.deploy()
        self.assertEqual(self.bucket.writes, ['collections/second/releases/2.json', 'index.json'])
        for path in self.root.glob('objects/sha256/*/*'):
            manifest = json.loads(self.bucket.data[f'{path.relative_to(self.root)}.json'])
            data = b''.join(self.bucket.data[f'chunks/{part}'] for part in manifest['chunks'])
            self.assertEqual(data, path.read_bytes())

    def test_bad_signature_or_missing_payload_does_not_publish(self):
        stage(self.root, 'city', 1)
        index = self.root/'index.json'
        signed = index.read_bytes()
        index.write_bytes(signed.replace(b'"sequence":1', b'"sequence":2'))
        with self.assertRaises(InvalidSignature):
            self.deploy()
        index.write_bytes(signed)
        obj = next(self.root.glob('objects/sha256/*/*'))
        obj.rename(self.base/'removed')
        with self.assertRaises(FileNotFoundError):
            self.deploy()
        self.assertEqual(self.bucket.writes, [])

    def test_stale_writer_and_corruption(self):
        stage(self.root, 'first', 1)
        self.deploy()
        before = self.bucket.data['index.json']
        stage(self.root, 'first', 2)
        stage(self.base/'other', 'other', 3)
        with self.assertRaises(ValueError):
            publish.run('push', self.base/'other', self.pin, self.origin)
        row = json.loads((self.root/'index.json').read_bytes())['index']['collections'][0]
        sha = row['sha256']
        obj = self.root/'objects'/'sha256'/sha[:2]/sha
        obj.write_bytes(bytes(row['bytes']))
        with self.assertRaisesRegex(ValueError, 'bad object'):
            self.deploy()
        self.assertEqual(before, self.bucket.data['index.json'])
        with self.assertRaises(ClientError):
            self.origin.put('index.json', io.BytesIO(b'bad'), 'stale-etag')
        self.assertEqual(before, self.bucket.data['index.json'])

    def test_atomic_multi_release_snapshot_and_missing_history(self):
        for i in range(8):
            stage(self.root, f'c{i}', i)
        self.deploy()
        old = self.bucket.data['index.json']
        for i in range(8):
            stage(self.root, f'c{i}', i+20)
        index = json.loads((self.root/'index.json').read_bytes())['index']
        index['sequence'] = 9
        raw = publish.compact({'index': index, 'signature': self.key.sign(
            b'omnipotent-index-v1\n'+publish.compact(index)).hex()})
        (self.root/'index.json').write_bytes(raw)
        for i in range(8):
            (self.root/f'collections/c{i}/releases/2.json').write_bytes(raw)
        missing = self.root/'collections/c7/releases/2.json'
        missing.unlink()
        self.bucket.writes.clear()
        with self.assertRaises(FileNotFoundError):
            self.deploy()
        self.assertEqual(self.bucket.writes, [])
        missing.write_bytes(old)
        with self.assertRaisesRegex(ValueError, 'history|diverged'):
            self.deploy()
        self.assertEqual(self.bucket.writes, [])
        missing.write_bytes(raw)
        self.bucket.interrupt = 'collections/c7/releases/2.json'
        with self.assertRaises(ConnectionError):
            self.deploy()
        self.assertEqual(self.bucket.data['index.json'], old)
        self.bucket.interrupt = None
        self.bucket.writes.clear()
        self.deploy()
        self.assertEqual(self.bucket.writes, ['collections/c7/releases/2.json', 'index.json'])
        self.assertEqual(self.bucket.data['index.json'], raw)
        self.deploy('diff')

    def test_chunk_interruption_resume_and_tampering(self):
        stage(self.root, 'city', 5)
        row = json.loads((self.root/'index.json').read_bytes())['index']['collections'][0]
        sha = row['sha256']
        data = (self.root/f'objects/sha256/{sha[:2]}/{sha}').read_bytes()
        chunks = [f'chunks/{publish.digest(data[i:i+publish.CHUNK])}'
                  for i in range(0, len(data), publish.CHUNK)]
        self.assertGreater(len(chunks), 1)
        self.bucket.interrupt = chunks[1]
        with self.assertRaises(ConnectionError):
            self.deploy()
        self.assertNotIn('index.json', self.bucket.data)
        self.bucket.interrupt = None
        first = self.bucket.data[chunks[0]]
        self.bucket.data[chunks[0]] = bytes(len(first))
        with self.assertRaisesRegex(ValueError, 'bad chunks/'):
            self.deploy()
        self.assertNotIn('index.json', self.bucket.data)
        self.bucket.data[chunks[0]] = first
        self.bucket.writes.clear()
        self.deploy()
        self.assertNotIn(chunks[0], self.bucket.writes)
        self.assertEqual(self.bucket.writes[-1], 'index.json')

    def test_conditional_create_and_immutable_conflict(self):
        self.origin.immutable('pages/test.json', io.BytesIO(b'original'))
        self.origin.immutable('pages/test.json', io.BytesIO(b'original'))
        with self.assertRaisesRegex(ValueError, 'conflicting immutable'):
            self.origin.immutable('pages/test.json', io.BytesIO(b'changed'))
        with self.assertRaises(ClientError):
            self.origin.put('pages/test.json', io.BytesIO(b'changed'))
        self.assertEqual(self.bucket.data['pages/test.json'], b'original')
