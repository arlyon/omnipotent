"""Read-only, bounded-memory audit of a Central snapshot over its public HTTP interface."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import time
from urllib.parse import urlsplit

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
import requests

from publish import CHUNK, ROOT, catalogue, compact, digest, require


def proof(row, issuer):
    claim = row.get('proof')
    if claim is None:
        # A direct root can authenticate a release, but never permission to relay it.
        return
    require(type(claim['redistributable']) is bool, 'invalid permission')
    unsigned = {k: v for k, v in row.items() if k != 'proof'}
    message = (b'omnipotent-release-v1\n' + bytes.fromhex(issuer) + bytes([claim['redistributable']])
               + compact(unsigned))
    Ed25519PublicKey.from_public_bytes(bytes.fromhex(issuer)).verify(bytes.fromhex(claim['signature']), message)


class Reader:
    def __init__(self, origin):
        parsed = urlsplit(origin)
        require(parsed.scheme == 'https' and parsed.hostname and not parsed.username and not parsed.password
                and not parsed.query and not parsed.fragment, 'expected public HTTPS registry')
        self.base = origin.rstrip('/')+'/'
        self.http = requests.Session()
        self.http.trust_env = False
        self.http.headers.update({'Accept-Encoding': 'identity', 'Origin': 'https://omnipotent.arlyon.dev'})
        self.requests = self.received = 0

    def open(self, key, method='GET', headers=None):
        self.requests += 1
        return self.http.request(method, self.base+key, stream=True, allow_redirects=False,
                                 timeout=(15, 60), headers=headers)

    def metadata(self, key):
        with self.open(key) as response:
            require(response.status_code == 200 and response.headers.get('Access-Control-Allow-Origin') == '*', key)
            body = response.content
            self.received += len(body)
            require(int(response.headers['Content-Length']) == len(body), 'metadata length mismatch')
            return body

    def object(self, sha, size):
        key = f'objects/sha256/{sha[:2]}/{sha}'
        tag = f'"{sha}"'
        with self.open(key, 'HEAD') as response:
            require(response.status_code == 200 and response.headers.get('ETag') == tag
                    and response.headers.get('Accept-Ranges') == 'bytes'
                    and response.headers.get('Access-Control-Allow-Origin') == '*'
                    and int(response.headers['Content-Length']) == size, f'HEAD mismatch: {key}')
        check = hashlib.sha256()
        offset = 0
        # Capture the seam directly from the sequential read. An independent
        # partial request must return the same bytes, not just a plausible 206.
        seam = min(size-1, CHUNK)
        lo, hi = max(0, seam-16), min(size, seam+16)
        expected = bytearray()
        stalls = 0
        while offset < size:
            before = offset
            headers = {'If-Range': tag, 'Range': f'bytes={offset}-'} if offset else {}
            try:
                with self.open(key, headers=headers) as response:
                    require(response.status_code == (206 if offset else 200)
                            and response.headers.get('ETag') == tag
                            and int(response.headers['Content-Length']) == size-offset
                            and response.headers.get('Content-Encoding', 'identity') == 'identity'
                            and (not offset or response.headers.get('Content-Range') == f'bytes {offset}-{size-1}/{size}'),
                            f'invalid response at {offset}: {key}')
                    for block in response.iter_content(1024*1024):
                        end = offset+len(block)
                        require(end <= size, f'excess data: {key}')
                        if offset < hi and end > lo:
                            expected.extend(block[max(0, lo-offset):hi-offset])
                        check.update(block)
                        offset = end
                        self.received += len(block)
            except (requests.ConnectionError, requests.Timeout, requests.exceptions.ChunkedEncodingError):
                if offset == size:
                    raise
            stalls = stalls+1 if before == offset else 0
            require(stalls < 4, f'stalled at {offset}: {key}')
            if stalls:
                time.sleep(2**(stalls-1))
        require(check.hexdigest() == sha and len(expected) == hi-lo, f'bad digest: {key}')
        with self.open(key, headers={'Range': f'bytes={lo}-{hi-1}', 'If-Range': tag}) as response:
            require(response.status_code == 206 and response.headers.get('ETag') == tag
                    and response.headers.get('Content-Range') == f'bytes {lo}-{hi-1}/{size}'
                    and response.headers.get('Access-Control-Allow-Origin') == '*'
                    and int(response.headers['Content-Length']) == hi-lo and response.content == expected,
                    f'bad partial read: {key}')
            self.received += len(expected)
        with self.open(key, headers={'Range': f'bytes={size}-'}) as response:
            require(response.status_code == 416 and response.headers.get('Content-Range') == f'bytes */{size}',
                    f'bad invalid-range response: {key}')


def audit(reader, expected, pin, receipt):
    raw = reader.metadata(ROOT)
    require(raw == expected, 'unexpected public snapshot')
    sequence, releases, pages = catalogue(raw, pin, reader.metadata)
    objects = {}
    proofs = 0
    for (issuer, name), row in releases.items():
        proof(row, issuer)
        proofs += int('proof' in row)
        require(issuer == pin or row['proof']['redistributable'], f'unlicensed relay: {name}')
        sha = row['sha256']
        require(objects.setdefault(sha, row['bytes']) == row['bytes'], f'inconsistent lengths for {name}')
    snapshot = digest(raw)
    # Resume only from this private audit log, scoped to the exact snapshot and
    # origin. Use a fresh log for an independent verification run.
    complete = set()
    if receipt.exists():
        for line in receipt.read_bytes().splitlines():
            record = json.loads(line)
            require(record['origin'] == reader.base and record['root'] == snapshot
                    and record['bytes'] == objects.get(record['sha256']), 'incompatible audit receipt')
            complete.add(record['sha256'])
    with receipt.open('ab') as stream:
        for sha, size in sorted(objects.items(), key=lambda p: p[1]):
            if sha in complete:
                continue
            start = time.monotonic()
            reader.object(sha, size)
            record = dict(origin=reader.base, root=snapshot, sha256=sha, bytes=size, verified_at=int(time.time()),
                          seconds=round(time.monotonic()-start, 3))
            stream.write(compact(record)+b'\n')
            stream.flush()
            os.fsync(stream.fileno())
            print('verified', sha, size, flush=True)
    require(reader.metadata(ROOT) == raw, 'public index changed during audit')
    print(f'sequence={sequence} pages={len(pages)} releases={len(releases)} proofs={proofs} objects={len(objects)} '
          f'payload={sum(objects.values())} requests_this_run={reader.requests} body_bytes_this_run={reader.received}')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('origin')
    cli.add_argument('index', type=Path)
    cli.add_argument('receipt', type=Path)
    args = cli.parse_args()
    audit(Reader(args.origin), args.index.read_bytes(), os.environ['REGISTRY_PUBLISHER'], args.receipt)
