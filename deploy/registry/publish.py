"""Deploy the delta between a staged OMNIBIN registry and an S3 origin."""
import argparse
import base64
import fcntl
import hashlib
import io
from itertools import groupby
import json
import os
from pathlib import Path
import re
import tempfile

import boto3
from botocore.exceptions import ClientError
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

# Well below the 512 MB CDN object ceiling. Only the writer chooses the
# geometry: readers use the size in each object's storage descriptor.
CHUNK = 256 * 1024**2
ROOT = 'index.json'
IMMUTABLE = 'public, max-age=31536000, immutable'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def compact(value):
    return json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()


def catalogue(raw, pin, read):
    # Verify the packer's exact compact representation, including number
    # formatting. Never round-trip signed metadata through a JSON serializer.
    envelope = json.loads(raw)
    index = envelope['index']
    signature = envelope['signature']
    prefix, suffix = b'{"index":', b',"signature":' + compact(signature) + b'}'
    wire = raw.strip()
    require(wire.startswith(prefix) and wire.endswith(suffix), 'expected canonical registry stage output')
    require(index['publisher'] == pin and index['version'] == 1, 'unexpected publisher or version')
    Ed25519PublicKey.from_public_bytes(bytes.fromhex(pin)).verify(
        bytes.fromhex(signature), b'omnipotent-index-v1\n' + wire[len(prefix):-len(suffix)])
    rows = list(index['collections'])
    pages = {}
    for page in index.get('pages', []):
        sha = page['digest']
        require(re.fullmatch('[a-f0-9]{64}', sha), 'invalid page digest')
        key = f'pages/{sha}.json'
        data = read(key)
        require(len(data) == page['bytes'] and digest(data) == sha, f'bad {key}')
        pages[key] = data
        rows.extend(json.loads(data))
    releases = {}
    for row in rows:
        name = row['id']
        require(re.fullmatch('[a-z][a-z0-9-]{0,63}', name) and row['format'] == 'omnibin'
                and re.fullmatch('[a-f0-9]{64}', row['sha256']) and row['bytes'] > 0
                and type(row['generation']) is int and row['generation'] > 0, 'invalid release')
        identity = ((row.get('proof') or {}).get('publisher', pin), name)
        require(identity not in releases, f'duplicate release {name}')
        releases[identity] = row
    return index['sequence'], releases, pages


class Origin:
    def __init__(self, bucket, client=None):
        self.s3 = boto3.client('s3') if client is None else client
        self.bucket = bucket

    def get(self, key):
        try:
            result = self.s3.get_object(Bucket=self.bucket, Key=key)
        except ClientError as e:
            if key == ROOT and e.response['Error']['Code'] == 'NoSuchKey':
                return None, None
            raise
        with result['Body'] as body:
            return body.read(), result['ETag']

    def put(self, key, body, etag=None, md5=None):
        # Conditional writes are mandatory. Never fall back to an unconditional
        # root replacement on providers that reject the precondition.
        condition = {'IfMatch': etag} if etag else {'IfNoneMatch': '*'}
        if md5 is None:
            md5 = hashlib.md5(body.getvalue(), usedforsecurity=False).digest()
        body.seek(0)
        self.s3.put_object(Bucket=self.bucket, Key=key, Body=body,
                           ContentMD5=base64.b64encode(md5).decode(),
                           ContentType='application/json' if key.endswith('.json') else 'application/octet-stream',
                           CacheControl='no-store' if key == ROOT else IMMUTABLE, **condition)

    def immutable(self, key, body):
        try:
            self.put(key, body)
        except ClientError as e:
            if e.response['ResponseMetadata']['HTTPStatusCode'] != 412:
                raise
        # The caller only uses this method for small JSON metadata.
        require(self.get(key)[0] == body.getvalue(), f'conflicting immutable {key}')

    def chunk(self, key, file, size, md5, apply):
        def exists():
            try:
                head = self.s3.head_object(Bucket=self.bucket, Key=key)
            except ClientError as e:
                if e.response['ResponseMetadata']['HTTPStatusCode'] == 404:
                    return False
                raise
            # Single-part, non-encrypted S3 PUT: require a content MD5 ETag.
            require(head['ContentLength'] == size and head['ETag'] == f'"{md5}"', f'bad {key}')
            return True
        if exists():
            return False
        if apply:
            try:
                self.put(key, file, md5=bytes.fromhex(md5))
            except ClientError as e:
                if e.response['ResponseMetadata']['HTTPStatusCode'] != 412:
                    raise
            require(exists(), f'upload missing: {key}')
        return True


def send_object(path, row, origin, apply, seen):
    sha = row['sha256']
    parts = []
    upload = 0
    with path.open('rb') as source:
        require(os.fstat(source.fileno()).st_size == row['bytes'], f'bad object {path}')
        if apply:
            require(hashlib.file_digest(source, 'sha256').hexdigest() == sha, f'bad object {path}')
            source.seek(0)
        check = hashlib.sha256()
        for start in range(0, row['bytes'], CHUNK):
            length = min(CHUNK, row['bytes']-start)
            part = hashlib.sha256()
            md5 = hashlib.md5(usedforsecurity=False)
            # Bound both memory and disk. boto3 can seek back for retries
            # without reading into the next part or copying the entire object.
            with (tempfile.TemporaryFile(dir=path.parent) if apply else open(os.devnull, 'wb')) as file:
                remaining = length
                while remaining:
                    data = source.read(min(remaining, 1024**2))
                    require(data, f'short read: {path}')
                    check.update(data)
                    part.update(data)
                    md5.update(data)
                    file.write(data)
                    remaining -= len(data)
                chunk = part.hexdigest()
                if chunk not in seen:
                    if origin.chunk(f'chunks/{chunk}', file, length, md5.hexdigest(), apply):
                        upload += length
                    seen.add(chunk)
                parts.append(chunk)
        require(check.hexdigest() == sha, f'object changed: {path}')
    if apply:
        descriptor = compact({'bytes': row['bytes'], 'chunkBytes': CHUNK, 'chunks': parts})
        origin.immutable(f'objects/sha256/{sha[:2]}/{sha}.json', io.BytesIO(descriptor))
    return upload


def run(command, root, pin, origin, *, withdrawals=None):
    def path_for(key):
        path = root / key
        require(path.resolve().is_relative_to(root.resolve()), f'path escapes registry: {key}')
        return path

    def local(key):
        return path_for(key).read_bytes()

    old, etag = origin.get(ROOT)
    seq, previous, pages = (0, {}, {}) if old is None else catalogue(old, pin, lambda k: origin.get(k)[0])
    if command == 'pull':
        require(old is not None, 'no published registry')
        require(all(p.name == '.writer.lock' for p in root.iterdir()), 'pull into a fresh directory')
        for key, data in pages.items():
            path = path_for(key)
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(data)
        with tempfile.NamedTemporaryFile(dir=root) as temp:
            temp.write(old)
            temp.flush()
            os.link(temp.name, root / ROOT)
        print(f'sequence {seq}: {len(pages)} pages, no objects')
        return

    new = local(ROOT)
    version, current, _ = catalogue(new, pin, local)
    if new == old:
        print(f'sequence {seq}: unchanged')
        return False
    removed = previous.keys() - current.keys()
    if withdrawals:
        require(version == seq + 1 and removed == {(pin, name) for name in withdrawals}
                and all(previous[pin, name]['sha256'] == sha for name, sha in withdrawals.items()),
                'withdrawals do not match the reviewed snapshot')
        for identity in removed:
            del previous[identity]
    require(version > seq and previous.keys() <= current.keys(), 'stale or incomplete index')
    # Every stage writes one signed snapshot. Replay only new generations,
    # including intermediate revisions when several were staged in one batch.
    changes = []
    for identity, row in current.items():
        before = previous.get(identity)
        if row == before:
            continue
        first = before['generation']+1 if before else 1
        require(identity[0] == pin and first <= row['generation'], 'conflicting release; pull and restage')
        for generation in range(first, row['generation']+1):
            key = f"collections/{row['id']}/releases/{generation}.json"
            # Only the ordering hint is read here; authenticate below. Holding
            # every expanded snapshot would multiply catalogue RAM by batch size.
            changes.append((json.loads(local(key))['index']['sequence'], identity, generation, key))
    require(changes, 'missing or divergent history; pull and restage')
    metadata = {}
    objects = {}
    for number, group in groupby(sorted(changes), key=lambda change: change[0]):
        # One signed root may advance several releases atomically. Each changed
        # generation must retain that exact snapshot as its immutable history.
        batch = list(group)
        raw = local(batch[0][3])
        snapshot, rows, refs = catalogue(raw, pin, local)
        seq += 1
        require(snapshot == number == seq, 'missing or divergent history; pull and restage')
        metadata.update((k, v) for k, v in refs.items() if k not in pages)
        for _, identity, generation, key in batch:
            require(local(key) == raw, f'diverged at {key}; pull and restage')
            row = rows[identity]
            before = previous.get(identity)
            require(row['generation'] == generation == (before['generation']+1 if before else 1),
                    f'wrong generation in {key}')
            previous[identity] = row
            metadata[key] = raw
            objects[row['sha256']] = row
            print(f"{number}: {row['id']} generation {row['generation']} ({row['bytes']} bytes)")
        require(rows == previous, f'diverged at sequence {number}; pull and restage')
    require(previous == current and raw == new, 'staged index does not match history')
    apply = command == 'push'
    total = 0
    seen = set()
    for sha, row in objects.items():
        path = path_for(f'objects/sha256/{sha[:2]}/{sha}')
        total += send_object(path, row, origin, apply, seen)
    print(f'{total} new chunk bytes; {len(metadata)} metadata files; sequence {version}')
    if apply:
        for key, data in metadata.items():
            origin.immutable(key, io.BytesIO(data))
        origin.put(ROOT, io.BytesIO(new), etag)
        require(origin.get(ROOT)[0] == new, 'index changed after publication; check origin')
        print('published')
    return True


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=['pull', 'diff', 'push'])
    parser.add_argument('root', type=Path)
    args = parser.parse_args()
    args.root.mkdir(parents=True, exist_ok=True)
    with (args.root / '.writer.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        run(args.command, args.root, os.environ['REGISTRY_PUBLISHER'], Origin(os.environ['REGISTRY_BUCKET']))
