"""Pinned, resumable PMTiles v3 extraction. Native outputs must be wrapped in OMNIBIN."""
import argparse
from bisect import bisect_right
from collections import deque
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from threading import Lock
import fcntl
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import time
from urllib.parse import urlparse, unquote

import numpy as np
import requests
import shapely
from shapely.geometry import shape

import map_plan as plan

VERSION = 2
BLOCK = 6 << 20
# Bound outstanding response bodies to 72 MiB; overlap range latency without
# buffering a country's entire payload or changing deterministic write order.
PREFETCH = (72 << 20) // BLOCK


def digest(data):
    return hashlib.sha256(data).hexdigest()


def file_digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode()


def atomic(path, data, *, durable=True):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + '.part')
    with temporary.open('wb') as stream:
        stream.write(data)
        if durable:
            stream.flush()
            os.fsync(stream.fileno())
    temporary.replace(path)


class Source:
    """Exact pinned ranges; cache hits are rehashed, not trusted by length alone.

    The budget counts attempted response bytes, including retries. One writer per
    cache is required. No request can exceed BLOCK, including metadata/directories.
    """
    def __init__(self, manifest, cache, budget):
        self.manifest = manifest
        self.url = manifest['url']
        self.size = manifest['source_bytes']
        self.etag = manifest['etag']
        if not isinstance(self.size, int) or self.size < 127:
            raise ValueError('Invalid source length')
        if not self.etag or self.etag.startswith('W/'):
            raise ValueError('A strong source ETag is required')
        self.folder = Path(cache) / digest(canonical(manifest))
        self.folder.mkdir(parents=True, exist_ok=True)
        self.budget = budget
        self.transferred = 0
        self.cached_ranges = None
        self.accounting = Lock()
        self.local = None
        if self.url.startswith('file://'):
            self.local = Path(unquote(urlparse(self.url).path))
            if self.local.stat().st_size != self.size or file_digest(self.local) != manifest['file_sha256']:
                raise ValueError('Changed local source')
        elif not self.url.startswith('https://'):
            raise ValueError('Expected HTTPS or a pinned local file URL')

    def read(self, start, length):
        if start < 0 or length < 0 or start + length > self.size:
            raise ValueError('Range outside source')
        return b''.join(self.block(a, min(start+length, a+BLOCK))
                        for a in range(start, start+length, BLOCK))

    def cached(self, start, end):
        path = self.folder / f'{start}-{end}'
        receipt = path.with_name(path.name + '.sha256')
        if path.is_file() and receipt.is_file() and path.stat().st_size == end-start:
            data = path.read_bytes()
            if len(data) == end-start and digest(data) == receipt.read_text():
                return data
        return None

    def block(self, start, end):
        data = self.cached(start, end)
        if data is not None:
            return data
        path = self.folder / f'{start}-{end}'
        receipt = path.with_name(path.name + '.sha256')
        for attempt in range(4):
            if self.local:
                with self.local.open('rb') as stream:
                    stream.seek(start)
                    data = stream.read(end-start)
            else:
                with self.accounting:
                    if self.budget is not None and self.transferred + end-start > self.budget:
                        raise ValueError('Upstream byte budget exhausted; resume with an approved budget')
                    self.transferred += end-start
                try:
                    data, _, _ = plan.read_range(self.url, start, end, self.etag, self.size)
                except requests.exceptions.SSLError:
                    raise
                except (requests.Timeout, requests.ConnectionError, requests.exceptions.ChunkedEncodingError,
                        requests.HTTPError) as error:
                    if isinstance(error, requests.HTTPError) and (error.response is None or
                            error.response.status_code not in (408, 429, 500, 502, 503, 504)):
                        raise
                    # Ride out resolver outages rather than exhausting all retries
                    # within seven seconds. Never retry a rejected snapshot pin.
                    if attempt == 3:
                        raise
                    delay = 5 * 4**attempt
                    if error.response is not None:
                        retry = error.response.headers.get('Retry-After', '')
                        if retry.isdecimal():
                            delay = max(delay, int(retry))
                    print(f'{type(error).__name__} at {start}:{end}; retrying in {delay}s', flush=True)
                    time.sleep(delay)
                    continue
            if len(data) != end-start:
                raise ValueError('Truncated source')
            # Cache hits are validated against their digests before every use.
            # A lost cache write only costs a refetch; forcing two filesystem
            # commits per range stalls every worker on a busy scratch volume.
            atomic(path, data, durable=False)
            atomic(receipt, digest(data).encode(), durable=False)
            return data
        raise RuntimeError('Unreachable retry state')

    def payload_block(self, start, end):
        # Country unions change the boundaries of coalesced requests. Reuse
        # overlapping blocks from this exact snapshot, never unverified slices.
        if not self.cached_ranges:
            return self.block(start, end)
        exact = self.cached(start, end)
        if exact is not None:
            return exact
        cursor = start
        pieces = []
        for i in range(bisect_right(self.cached_ranges, (start-BLOCK, self.size)), len(self.cached_ranges)):
            a, b = self.cached_ranges[i]
            if a >= end:
                break
            if b <= cursor:
                continue
            data = self.cached(a, b)
            if data is None:
                continue
            if cursor < a:
                pieces.append(self.block(cursor, a))
                cursor = a
            pieces.append(data[cursor-a:min(b, end)-a])
            cursor = min(b, end)
            if cursor == end:
                break
        if cursor < end:
            pieces.append(self.block(cursor, end))
        return b''.join(pieces)

    def payload(self, base, ranges):
        if self.cached_ranges is None:
            self.cached_ranges = sorted((a, b) for name in os.listdir(self.folder)
                                        if re.fullmatch(r'[0-9]+-[0-9]+', name)
                                        for a, b in [tuple(map(int, name.split('-')))]
                                        if base <= a < b <= self.size and b-a <= BLOCK)
        pending = deque()
        with ThreadPoolExecutor(max_workers=PREFETCH) as pool:
            for start, end in ranges:
                if not 0 <= start < end <= self.size-base or end-start > BLOCK:
                    raise ValueError('Invalid payload range')
                pending.append((start, end, pool.submit(self.payload_block, base+start, base+end)))
                if len(pending) == PREFETCH:
                    a, b, task = pending.popleft()
                    yield a, b, task.result()
            for a, b, task in pending:
                yield a, b, task.result()

    def header(self):
        head = self.read(0, 127)
        if digest(head) != self.manifest['header_sha256']:
            raise ValueError('Header does not match pinned snapshot')
        validate_header(head, self.size, self.manifest['kind'])
        return head


def validate_header(head, size, kind):
    if head[:8] != b'PMTiles\x03' or head[97] != 2:
        raise ValueError('Expected PMTiles v3 gzip directories')
    if (head[98], head[99], head[100], head[101]) != ((2, 1, 0, 15) if kind == 'map' else (1, 4, 0, 12)):
        raise ValueError('Expected full-detail gzip MVT z0-15 or WebP z0-12')
    sections = list(zip(*[iter(struct.unpack_from('<8Q', head, 8))]*2))
    occupied = sorted((a, a+b) for a, b in sections if b)
    if any(a < 127 or b > size for a, b in occupied) or any(b > c for (_, b), (c, _) in zip(occupied, occupied[1:])):
        raise ValueError('Invalid or overlapping sections')
    if not sections[0][1] or not sections[1][1]:
        raise ValueError('Missing root or metadata')


def regions(path):
    raw = Path(path).read_bytes()
    collection = json.loads(raw)
    if collection.get('type') != 'FeatureCollection' or 'crs' in collection:
        raise ValueError('Expected WGS84 FeatureCollection without a CRS override')
    result = {}
    for feature in collection['features']:
        slug = feature.get('id')
        if (feature.get('type') != 'Feature' or not isinstance(slug, str) or
                not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*', slug) or slug in result):
            raise ValueError('Feature IDs must be unique stable lowercase slugs')
        geometry = shape(feature['geometry'])
        # Validate geometry with the canonical intersection implementation.
        plan.tile_ranges(geometry, 0, 0)
        result[slug] = geometry
    if not result:
        raise ValueError('No regions')
    return raw, result


def clip(rows, spans):
    ends = spans[:, 1].tolist()
    selected = []
    for key, run, offset, length in rows:
        i = bisect_right(ends, key)
        while i < len(spans) and spans[i, 0] < key+run:
            a, b = max(key, int(spans[i, 0])), min(key+run, int(spans[i, 1]))
            if a < b:
                selected.append((a, b-a, offset, length))
            i += 1
    return selected


def decode(data):
    return [tuple(int(v) for v in row) for row in zip(*plan.directory(data))]


def selected_rows(source, head, spans):
    root, length, _, _, leaf, leaves, tile, payload = struct.unpack_from('<8Q', head, 8)
    roots = decode(source.read(root, length))
    result = []
    previous_end = -1
    limit = (4**(head[101]+1)-1)//3
    ends = spans[:, 1].tolist()
    for j, (key, run, offset, length) in enumerate(roots):
        if run:
            rows = [(key, run, offset, length)]
        else:
            end = roots[j+1][0] if j+1 < len(roots) else limit
            first = bisect_right(ends, key)
            if first == len(spans) or spans[first, 0] >= end:
                continue
            if offset+length > leaves:
                raise ValueError('Leaf outside directory section')
            ids, runs, offsets, lengths = plan.directory(source.read(leaf+offset, length))
            # Validate the entire leaf, but materialise only rows that overlap a
            # requested interval. A small island may touch many large leaves.
            if (ids[0] != key or ids[0] < previous_end or (runs <= 0).any()
                    or (runs[:-1] > np.diff(ids)).any() or runs[-1] > end-int(ids[-1])
                    or (offsets < 0).any() or (lengths > payload-offsets).any()):
                raise ValueError('Invalid tile run or extent in leaf')
            previous_end = int(ids[-1])+int(runs[-1])
            starts = np.searchsorted(spans[:, 0], ids+runs, side='left')
            stops = np.searchsorted(spans[:, 1], ids, side='right')
            overlap = starts > stops
            rows = zip(*(column[overlap].tolist() for column in (ids, runs, offsets, lengths)))
            result.extend(clip(rows, spans))
            continue
        for k, n, a, size in rows:
            if not n or k < previous_end or k+n > limit or a+size > payload:
                raise ValueError('Invalid or overlapping tile run')
            previous_end = k+n
        result.extend(clip(rows, spans))
    # Check shared extents globally, not only within each decoded leaf.
    extents = sorted(set((a, size) for _, _, a, size in result))
    if any(a+size > b for (a, size), (b, _) in zip(extents, extents[1:])):
        raise ValueError('Overlapping tile extents')
    return result


def encode(rows):
    def varint(n):
        if n < 0:
            raise ValueError('Negative directory value')
        while n >= 128:
            yield (n & 127) | 128
            n >>= 7
        yield n
    values = [len(rows)]
    previous = 0
    for key, _, _, _ in rows:
        values.append(key-previous)
        previous = key
    values.extend(n for _, n, _, _ in rows)
    values.extend(size for _, _, _, size in rows)
    previous = -1
    for _, _, offset, size in rows:
        values.append(0 if offset == previous else offset+1)
        previous = offset+size
    return gzip.compress(bytes(b for n in values for b in varint(n)), mtime=0)


def layout(rows):
    # Grow directory fanout, not the number of collections. The root must fit
    # PMTiles' first 16 KiB, and each directory the reader's 256 KiB workspace.
    width = 4096
    while True:
        leaves = bytearray()
        roots = []
        for i in range(0, len(rows), width):
            part = encode(rows[i:i+width])
            if max(len(part), int.from_bytes(part[-4:], 'little')) > 256 * 1024:
                raise ValueError('PMTiles leaf exceeds reader directory workspace')
            roots.append((rows[i][0], 0, len(leaves), len(part)))
            leaves.extend(part)
        root = encode(roots)
        if len(root)+127 <= 16384 and int.from_bytes(root[-4:], 'little') <= 256 * 1024:
            return root, leaves
        if len(roots) <= 1:
            raise ValueError('PMTiles root exceeds first-page budget')
        width *= 2


def payload_ranges(extents):
    """Source-order coalescing, bounded independently of tile sizes."""
    result = []
    for a, length in extents:
        end = a+length
        if length > BLOCK:
            raise ValueError('Tile exceeds bounded extraction block')
        if result and a-result[-1][1] <= 48000 and end-result[-1][0] <= BLOCK:
            result[-1] = (result[-1][0], end)
        else:
            result.append((a, end))
    return result


def protobuf_fields(data):
    """Validate protobuf framing without reserializing upstream MVT payloads."""
    position = 0
    def varint():
        nonlocal position
        value = 0
        for shift in range(0, 70, 7):
            if position == len(data):
                break
            byte = data[position]
            position += 1
            value |= (byte & 127) << shift
            if byte < 128:
                if value >= 1 << 64:
                    break
                return value
        raise ValueError('Invalid protobuf varint')
    while position < len(data):
        tag = varint()
        field, wire = tag >> 3, tag & 7
        if not field:
            raise ValueError('Invalid protobuf field')
        if wire == 0:
            value = varint()
        else:
            length = varint() if wire == 2 else {1: 8, 5: 4}.get(wire)
            if length is None or position+length > len(data):
                raise ValueError('Invalid protobuf field length or wire type')
            value = data[position:position+length]
            position += length
        yield field, wire, value


def check_tile(data, kind):
    if kind == 'map':
        # Tile.layers is repeated: a zero-layer protobuf is a valid empty tile.
        for field, wire, layer in protobuf_fields(gzip.decompress(data)):
            if field != 3 or wire != 2:
                raise ValueError('Expected MVT layers')
            fields = list(protobuf_fields(layer))
            names = [value for key, form, value in fields if key == 1 and form == 2]
            versions = [value for key, form, value in fields if key == 15 and form == 0]
            if len(names) != 1 or not names[0] or len(versions) != 1 or versions[0] not in (1, 2):
                raise ValueError('MVT layer requires a name and supported version')
            names[0].decode('utf-8')
            for key, form, value in fields:
                if key in (2, 4) and form == 2:
                    list(protobuf_fields(value))  # Feature and value message framing.
                if key == 5 and (form != 0 or not value):
                    raise ValueError('Invalid MVT extent')
    else:
        if (data[:4] != b'RIFF' or data[8:12] != b'WEBP' or
                struct.unpack_from('<I', data, 4)[0]+8 != len(data)):
            raise ValueError('Invalid WebP tile')
        pos = 12
        found = False
        while pos+8 <= len(data):
            tag, length = data[pos:pos+4], struct.unpack_from('<I', data, pos+4)[0]
            if pos+8+length > len(data):
                raise ValueError('Truncated WebP chunk')
            if tag == b'VP8L':
                bits = int.from_bytes(data[pos+9:pos+13], 'little')
                if length < 5 or data[pos+8] != 0x2f or (bits >> 29) or (bits & 16383)+1 != 512 or ((bits >> 14) & 16383)+1 != 512:
                    raise ValueError('Expected lossless 512px terrain')
                found = True
            if tag == b'VP8 ':
                raise ValueError('Lossy terrain tile')
            pos += 8+length+(length & 1)
        if not found or pos != len(data):
            raise ValueError('Missing lossless terrain payload')


def missing_ranges(rows, spans):
    """Exact absent tile-ID intervals, relative to polygon intersection requests."""
    missing = []
    index = 0
    for start, end in spans:
        cursor, end = int(start), int(end)
        while index < len(rows) and rows[index][0]+rows[index][1] <= cursor:
            index += 1
        while index < len(rows) and rows[index][0] < end:
            key, run, _, _ = rows[index]
            if cursor < key:
                missing.append([cursor, key])
            cursor = min(end, key+run)
            if key+run <= end:
                index += 1
            else:
                break
        if cursor < end:
            missing.append([cursor, end])
    return missing


def stats(rows, spans):
    extents = sorted(set((a, length) for _, _, a, length in rows))
    addressed = sum(n for _, n, _, _ in rows)
    requested = int((spans[:, 1]-spans[:, 0]).sum())
    measured = plan.sizes([(np.array([a for a, _ in extents], dtype=np.int64),
                            np.array([n for _, n in extents], dtype=np.int64))]) if extents else plan.sizes([])
    measured['transfer_bytes'] = sum(b-a for a, b in payload_ranges(extents))
    return {**measured, 'entries': len(rows), 'addressed_tiles': addressed,
            'intersecting_tiles': requested, 'missing_tiles': requested-addressed,
            'missing_tile_ranges': missing_ranges(rows, spans)}


def coverage_bounds(geometry):
    """Exclude the largest empty longitude arc, not the antimeridian by default.

    Input rings are already split at the dateline. Keep each polygon's full
    longitude interval; looking only at vertices would cut through wide land.
    """
    west, south, east, north = geometry.bounds
    if east-west <= 180 or geometry.geom_type == 'Polygon':
        return geometry.bounds
    intervals = sorted((part.bounds[0], part.bounds[2]) for part in geometry.geoms)
    gap = 360-east+west
    end = intervals[0][1]
    for left, right in intervals[1:]:
        if left-end > gap:
            gap, west, east = left-end, left, end
        end = max(end, right)
    return west, south, east, north


def extract(source, head, geometry, spans, rows, slug, boundary_hash, output):
    if not rows:
        raise ValueError('Region has no source tiles')
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    name = slug+'-'+source.manifest['kind']
    path = output / (name+'.pmtiles')
    receipt_path = output / (name+'.json')
    identity = {'transform_version': VERSION, 'source': source.manifest,
                'regions_sha256': boundary_hash, 'id': name,
                'geometry': shapely.geometry.mapping(geometry)}
    if receipt_path.exists():
        receipt = json.loads(receipt_path.read_bytes())
        if canonical(receipt['identity']) != canonical(identity):
            raise ValueError('Output identity changed; use a new output directory')
        if not path.exists():
            pending = path.with_name(path.name+'.part')
            verify(pending, receipt)
            pending.replace(path)
        verify(path, receipt)
        return receipt
    if path.exists():
        raise ValueError('Output exists without receipt; preserve it and use a new directory')
    meta, ml = struct.unpack_from('<2Q', head, 24)
    info = json.loads(gzip.decompress(source.read(meta, ml)))
    notices = source.manifest['attribution']
    if isinstance(notices, dict):
        info.update(notices)
    else:
        info['attribution'] = notices
    info.update(name=name, source=source.manifest['url'],
                coverage='Tiles intersecting the exact provenance polygon; source gaps are recorded in the receipt',
                omnipotent_provenance=identity)
    metadata = gzip.compress(canonical(info), mtime=0)
    extents = sorted(set((a, length) for _, _, a, length in rows))
    offsets = {}
    total = 0
    for a, length in extents:
        offsets[a, length] = total
        total += length
    rewritten = [(k, n, offsets[a, length], length) for k, n, a, length in rows]
    del offsets
    root, leaves = layout(rewritten)
    del rewritten
    base = 127+len(root)
    tile = base+len(metadata)+len(leaves)
    header = bytearray(head)
    struct.pack_into('<11Q', header, 8, 127, len(root), base, len(metadata),
                     base+len(metadata), len(leaves), tile, total,
                     sum(n for _, n, _, _ in rows), len(rows), len(extents))
    header[96] = 0  # Reused contents need not be Hilbert-clustered.
    bounds = coverage_bounds(geometry)
    struct.pack_into('<4i', header, 102, *(round(x*1e7) for x in bounds))
    point = geometry.representative_point()
    struct.pack_into('<B2i', header, 118, min(6, head[101]), round(point.x*1e7), round(point.y*1e7))
    if shutil.disk_usage(output).free < tile+total+BLOCK:
        raise ValueError('Insufficient workspace for native output plus one block')
    temporary = path.with_name(path.name+'.part')
    hashes = hashlib.sha256()
    source_tile = struct.unpack_from('<Q', head, 56)[0]
    index = 0
    with temporary.open('wb') as stream:
        stream.writelines((header, root, metadata, leaves))
        del leaves
        for a, b, block in source.payload(source_tile, payload_ranges(extents)):
            while index < len(extents) and extents[index][0] < b:
                offset, length = extents[index]
                data = block[offset-a:offset-a+length]
                # The durable readback checks every tile before publishing a receipt.
                stream.write(data)
                hashes.update(data)
                index += 1
        stream.flush()
        os.fsync(stream.fileno())
    del extents
    receipt = {'identity': identity, 'measurement': stats(rows, spans),
               'native_bytes': temporary.stat().st_size, 'sha256': file_digest(temporary),
               'payload_sha256': hashes.hexdigest(), 'publication_status': 'native-unwrapped',
               'source_bytes_this_run': source.transferred}
    verify(temporary, receipt)
    # Persist the verified completion record first so a crash on either side of
    # the final rename resumes without throwing away a completed archive.
    atomic(receipt_path, canonical(receipt))
    temporary.replace(path)
    return receipt


def check_batch(tiles):
    for data in tiles:
        check_tile(data, 'map')


def verify_payload(read, tile, extents, kind):
    hashes = hashlib.sha256()
    if kind != 'map' or extents[-1][0] < BLOCK:
        for a, n in extents:
            data = read(tile+a, n)
            check_tile(data, kind)
            hashes.update(data)
        return hashes.hexdigest()
    # Python protobuf parsing is CPU-bound. Hash in file order, then send
    # bounded groups to independent interpreters. Never enqueue a whole country.
    workers = min(4, os.cpu_count() or 1)
    pending = deque()
    with ProcessPoolExecutor(max_workers=workers) as pool:
        tiles, buffered = [], 0
        for a, n in extents:
            data = read(tile+a, n)
            hashes.update(data)
            tiles.append(data)
            buffered += n
            if buffered >= BLOCK:
                pending.append(pool.submit(check_batch, tiles))
                tiles, buffered = [], 0
                if len(pending) >= workers+1:
                    pending.popleft().result()
        check_batch(tiles)
        for task in pending:
            task.result()
    return hashes.hexdigest()


def verify(path, receipt):
    """Read the complete output, validate directories/counts/encoding and hashes."""
    path = Path(path)
    if receipt['identity']['transform_version'] != VERSION:
        raise ValueError('Different extraction transform; rebuild from pinned ranges in a new directory')
    if path.stat().st_size != receipt['native_bytes'] or file_digest(path) != receipt['sha256']:
        raise ValueError('Output length or digest mismatch')
    kind = receipt['identity']['source']['kind']
    with path.open('rb') as stream:
        head = stream.read(127)
        validate_header(head, path.stat().st_size, kind)
        def read(a, n):
            stream.seek(a)
            data = stream.read(n)
            if len(data) != n:
                raise ValueError('Truncated archive')
            return data
        root, rl, meta, ml, leaf, ll, tile, tl, addressed, count, contents = struct.unpack_from('<11Q', head, 8)
        info = json.loads(gzip.decompress(read(meta, ml)))
        notices = receipt['identity']['source']['attribution']
        expected_notices = notices if isinstance(notices, dict) else {'attribution': notices}
        if (canonical(info['omnipotent_provenance']) != canonical(receipt['identity']) or
                any(info.get(key) != value for key, value in expected_notices.items())):
            raise ValueError('Provenance or attribution mismatch')
        geometry = shape(receipt['identity']['geometry'])
        if struct.unpack_from('<4i', head, 102) != tuple(round(x*1e7) for x in coverage_bounds(geometry)):
            raise ValueError('Incorrect output bounds')
        spans = plan.tile_ranges(geometry, head[100], head[101])
        rows = []
        for key, run, offset, length in decode(read(root, rl)):
            if run or offset+length > ll:
                raise ValueError('Invalid output leaf pointer')
            part = decode(read(leaf+offset, length))
            if part[0][0] != key:
                raise ValueError('Wrong leaf key')
            rows.extend(part)
        if any(not n or a+length > tl for _, n, a, length in rows) or any(k+n > q for (k, n, _, _), (q, _, _, _) in zip(rows, rows[1:])):
            raise ValueError('Invalid output tile entries')
        if clip(rows, spans) != rows:
            raise ValueError('Output tile outside polygon intersection')
        if missing_ranges(rows, spans) != receipt['measurement']['missing_tile_ranges']:
            raise ValueError('Incorrect recorded source gaps')
        extents = sorted(set((a, n) for _, _, a, n in rows))
        if not extents or extents[0][0] != 0 or any(a+n != b for (a, n), (b, _) in zip(extents, extents[1:])) or sum(n for _, n in extents) != tl:
            raise ValueError('Invalid or unused output tile bytes')
        if (sum(n for _, n, _, _ in rows), len(rows), len(extents)) != (addressed, count, contents):
            raise ValueError('Wrong PMTiles counts')
        measured = receipt['measurement']
        requested = int((spans[:, 1]-spans[:, 0]).sum())
        if (measured['intersecting_tiles'] != requested or measured['missing_tiles'] != requested-addressed or
                measured['largest_tile'] != max(n for _, n in extents)):
            raise ValueError('Wrong coverage or largest-tile measurement')
        if (tl, addressed, count, contents) != (measured['tile_bytes'], measured['addressed_tiles'], measured['entries'], measured['contents']):
            raise ValueError('Wrong measured counts')
        if verify_payload(read, tile, extents, kind) != receipt['payload_sha256']:
            raise ValueError('Payload digest mismatch')
    return True


def extract_batch(source, raw, areas, output, measured=None, reserve=0, order=None):
    """One writer per source cache and output. The work order never changes the geometry pin."""
    boundary = digest(raw)
    kind = source.manifest['kind']
    if measured is not None and (measured['source'] != source.manifest or measured['regions_sha256'] != boundary
                                 or measured['regions'].keys() != areas.keys()):
        raise ValueError('Source or boundaries differ from the extraction plan')
    if reserve < 0:
        raise ValueError('Negative workspace reserve')
    if order is None:
        order = sorted(areas, key=lambda k: measured['regions'][k]['transfer_bytes']) if measured else list(areas)
    if not isinstance(order, list) or not order or len(set(order)) != len(order) or not set(order) <= areas.keys():
        raise ValueError('Expected distinct area IDs present in the boundary inventory')
    output.mkdir(parents=True, exist_ok=True)
    with (output/'lock').open('a') as lock, (source.folder/'.writer.lock').open('a') as cache_lock:
        for handle in (lock, cache_lock):
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        started = time.monotonic()
        head = None
        for slug in order:
            name = slug+'-'+kind
            archive = output/(name+'.pmtiles')
            receipt = output/(name+'.json')
            geometry = areas[slug]
            expected = measured['regions'][slug] if measured else None
            if archive.exists() and receipt.exists():
                record = json.loads(receipt.read_bytes())
                identity = dict(transform_version=VERSION, source=source.manifest, regions_sha256=boundary,
                                id=name, geometry=shapely.geometry.mapping(geometry))
                if (canonical(record['identity']) != canonical(identity) or
                        (expected is not None and record['measurement'] != expected) or
                        archive.stat().st_size != record['native_bytes'] or file_digest(archive) != record['sha256']):
                    raise ValueError(f'Invalid completed archive or receipt: {name}')
                print('reused', name, record['sha256'], flush=True)
                continue
            before = source.transferred
            try:
                if head is None:
                    head = source.header()
                spans = plan.tile_ranges(geometry, head[100], head[101])
                rows = selected_rows(source, head, spans)
                measurement = stats(rows, spans)
                if expected is not None and expected != measurement:
                    raise ValueError(f'Changed source measurement: {name}')
                needed = reserve + measurement['tile_bytes'] + measurement['transfer_bytes'] + BLOCK
                if shutil.disk_usage(output).free < needed:
                    raise ValueError(f'Insufficient workspace for cache, archive and reserve: {name}')
                print('begin', name, measurement['transfer_bytes'], flush=True)
                record = extract(source, head, geometry, spans, rows, slug, boundary, output)
                print('verified', name, record['native_bytes'], record['sha256'], flush=True)
                del rows, spans
            finally:
                event = dict(id=name, attempted=source.transferred-before, elapsed=time.monotonic()-started)
                with (output/'attempts.jsonl').open('ab') as journal:
                    journal.write(canonical(event)+b'\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    pin = commands.add_parser('pin', help='Capture a source header with an explicitly approved strong ETag and size')
    pin.add_argument('url')
    pin.add_argument('kind', choices=['map', 'terrain'])
    pin.add_argument('etag')
    pin.add_argument('source_bytes', type=int)
    pin.add_argument('attribution', type=Path, help='JSON rights/source notices captured from authoritative inputs')
    pin.add_argument('output', type=Path)
    for command in ('plan', 'extract'):
        item = commands.add_parser(command)
        item.add_argument('manifest', type=Path)
        item.add_argument('regions', type=Path)
        item.add_argument('cache', type=Path)
        item.add_argument('output', type=Path)
        item.add_argument('--max-upstream-bytes', type=int, help='Optional explicit per-run transfer budget, including retries')
        if command == 'extract':
            item.add_argument('--plan', type=Path, help='Check source, boundary digest and every selected measurement')
            item.add_argument('--order', type=Path, help='JSON array of pending area IDs in work order')
            item.add_argument('--reserve-bytes', type=int, default=0, help='Free scratch space to leave untouched')
    check = commands.add_parser('verify')
    check.add_argument('archive', type=Path)
    check.add_argument('receipt', type=Path)
    args = parser.parse_args()
    if args.command == 'verify':
        verify(args.archive, json.loads(args.receipt.read_bytes()))
        print('Verified complete archive, directories, payload, coverage intersection and attribution')
        return
    if args.command == 'pin':
        if args.output.exists():
            raise ValueError('Do not overwrite a snapshot pin')
        attribution = json.loads(args.attribution.read_bytes())
        if not attribution:
            raise ValueError('Attribution is required')
        local_hash = None
        if args.url.startswith('file://'):
            local = Path(unquote(urlparse(args.url).path))
            if local.stat().st_size != args.source_bytes:
                raise ValueError('Wrong local size')
            local_hash = file_digest(local)
            with local.open('rb') as stream:
                head = stream.read(127)
        else:
            if not args.url.startswith('https://'):
                raise ValueError('Expected HTTPS')
            head, _, _ = plan.read_range(args.url, 0, 127, args.etag, args.source_bytes)
        validate_header(head, args.source_bytes, args.kind)
        manifest = {'url': args.url, 'kind': args.kind, 'etag': args.etag,
                    'source_bytes': args.source_bytes, 'header_sha256': digest(head),
                    'attribution': attribution, 'attribution_sha256': digest(args.attribution.read_bytes())}
        if local_hash:
            manifest['file_sha256'] = local_hash
        atomic(args.output, canonical(manifest))
        print(json.dumps(manifest, indent=2))
        return
    manifest = json.loads(args.manifest.read_bytes())
    if manifest.get('kind') not in ('map', 'terrain') or not manifest.get('attribution'):
        raise ValueError('Missing kind or attribution')
    source = Source(manifest, args.cache, args.max_upstream_bytes)
    raw, areas = regions(args.regions)
    if args.command == 'extract':
        extract_batch(source, raw, areas, args.output, json.loads(args.plan.read_bytes()) if args.plan else None,
                      args.reserve_bytes, json.loads(args.order.read_bytes()) if args.order else None)
        print('source_bytes_this_run', source.transferred)
        return
    head = source.header()
    result = {'source': manifest, 'regions_sha256': digest(raw), 'regions': {}}
    for slug, geometry in areas.items():
        spans = plan.tile_ranges(geometry, head[100], head[101])
        rows = selected_rows(source, head, spans)
        result['regions'][slug] = stats(rows, spans)
    result['source_bytes_this_run'] = source.transferred
    atomic(args.output, canonical(result))
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
