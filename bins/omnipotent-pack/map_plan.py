"""Shared PMTiles directory, Hilbert-intersection and extent sizing primitives.

Use map_extract.py plan/extract for the canonical pinned-source workflow.
"""
import gzip
import threading

import numpy as np
import requests
import shapely


_connections = threading.local()


def session():
    # Keep range connections warm, without sharing mutable requests state across workers.
    if not hasattr(_connections, 'http'):
        _connections.http = requests.Session()
    return _connections.http


def read_range(url, start, end, etag=None, size=None):
    headers = {'Range': f'bytes={start}-{end-1}', 'Accept-Encoding': 'identity'}
    if etag:
        headers['If-Match'] = etag
    with session().get(url, headers=headers, stream=True, timeout=(15, 90)) as response:
        response.raise_for_status()
        tag = response.headers.get('ETag')
        span = response.headers.get('Content-Range', '')
        total = int(span.split('/')[-1]) if '/' in span else 0
        if (response.status_code != 206 or not tag or tag.startswith('W/') or
                response.headers.get('Content-Encoding', 'identity') != 'identity' or
                span != f'bytes {start}-{end-1}/{total}' or end > total or
                (etag and (tag != etag or size != total))):
            raise ValueError(f'Invalid or changed range for {url}: {span}')
        # iter_content translates urllib3 socket timeouts and interrupted reads
        # into requests exceptions. A raw.read() timeout bypassed our retries.
        data = bytearray()
        for block in response.iter_content(chunk_size=min(end-start+1, 256*1024)):
            if len(data)+len(block) > end-start:
                raise ValueError(f'Wrong length for {span}')
            data.extend(block)
        if len(data) != end-start:
            raise ValueError(f'Wrong length for {span}')
        return bytes(data), tag, total


def tile_ranges(geometry, low, high):
    """Collapse covered quadtree subtrees into contiguous Hilbert intervals."""
    if (geometry.geom_type not in ('Polygon', 'MultiPolygon') or geometry.is_empty
            or not geometry.is_valid or not shapely.box(-180, -90, 180, 90).covers(geometry)):
        raise ValueError('Expected a nonempty valid WGS84 region')
    shapely.prepare(geometry)
    ranges = []
    # Hilbert orientation: each row lists (x, y, next orientation) in path order.
    order = np.array([[(0,0,1),(0,1,0),(1,1,0),(1,0,3)],
                      [(0,0,0),(1,0,1),(1,1,1),(0,1,2)],
                      [(1,1,3),(1,0,2),(0,0,2),(0,1,1)],
                      [(1,1,2),(0,1,3),(0,0,3),(1,0,0)]])
    x = y = state = index = np.zeros(1, dtype=np.int64)
    for z in range(high+1):
        n = 1 << z
        def latitude(row):
            return np.degrees(np.arctan(np.sinh(np.pi*(1-2*row/n))))
        boxes = shapely.box(360*x/n-180, latitude(y+1), 360*(x+1)/n-180, latitude(y))
        hits = shapely.intersects(geometry, boxes)
        interior = shapely.contains_properly(geometry, boxes)
        for k in range(max(low, z), high+1):
            scale = 4**(k-z)
            starts = (4**k-1)//3 + index[hits if k == z else interior]*scale
            ranges.append(np.column_stack((starts, starts+scale)))
        boundary = hits & ~interior
        if z == high or not boundary.any():
            break
        dx, dy, state = order[state[boundary]].reshape(-1, 3).T
        x = np.repeat(x[boundary]*2, 4)+dx
        y = np.repeat(y[boundary]*2, 4)+dy
        index = (index[boundary, None]*4 + np.arange(4)).ravel()
    return merge(np.concatenate(ranges))


def merge(ranges):
    if not len(ranges):
        return ranges
    starts, ends = ranges[ranges[:, 0].argsort()].T
    ends = np.maximum.accumulate(ends)
    split = starts[1:] > ends[:-1]
    return np.column_stack((starts[np.r_[True, split]], ends[np.r_[split, True]]))


def directory(data):
    """Decode PMTiles' four varint columns in batches, including implicit offsets."""
    raw = np.frombuffer(gzip.decompress(data), dtype=np.uint8)
    end = np.flatnonzero(raw < 128)
    if not len(end) or end[-1]+1 != len(raw):
        raise ValueError('Truncated varint')
    start = np.r_[0, end[:-1]+1]
    widths = end-start+1
    if max(widths) > 9:
        raise ValueError('Directory value outside signed 64-bit range')
    values = (raw[start] & 127).astype(np.int64)
    for i in range(1, widths.max()):
        mask = widths > i
        values[mask] |= (raw[start[mask]+i].astype(np.int64) & 127) << (7*i)
    if not values[0] or values[0]*4 != len(values)-1:
        raise ValueError('Invalid entry count')
    ids, runs, lengths, offsets = values[1:].reshape(4, -1)
    ids = ids.cumsum()
    if not offsets[0] or not lengths.all() or (np.diff(ids) <= 0).any():
        raise ValueError('Invalid PMTiles entries')
    previous = np.maximum.accumulate(np.where(offsets, np.arange(len(ids)), 0))
    prefix = lengths.cumsum()-lengths
    offsets = offsets[previous]-1 + (prefix-prefix[previous])
    return ids, runs, offsets, lengths


def sizes(chunks):
    if not chunks:
        return {'tile_bytes': 0, 'largest_tile': 0, 'contents': 0}
    offsets = np.concatenate([chunk[0] for chunk in chunks])
    lengths = np.concatenate([chunk[1] for chunk in chunks])
    chunks.clear()
    # Distinct tile IDs and even different zooms can reference identical bytes.
    # Deduplicate by storage location across leaf boundaries, not by run count.
    order = offsets.argsort()
    positions = offsets[order]
    unique = np.r_[True, positions[1:] != positions[:-1]]
    ordered = lengths[order]
    if ((ordered[1:] != ordered[:-1]) & ~unique[1:]).any():
        raise ValueError('Inconsistent tile lengths at one offset')
    gaps = np.diff(positions) - ordered[:-1]
    if (gaps[unique[1:]] < 0).any():
        raise ValueError('Overlapping tile contents')
    payload = int(ordered.sum(where=unique))
    return {'tile_bytes': payload, 'largest_tile': int(ordered.max()),
            'contents': int(unique.sum())}
