"""Reconcile a public readback with the intended atlas, including sparse prior batches."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys

from shapely.geometry import shape

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT/'bins/omnipotent-pack'), str(ROOT/'deploy/registry')]
from atlas_packs import build
from atlas_release import gaps, manifest
from map_extract import VERSION, atomic, canonical, coverage_bounds, digest
from publish import catalogue, require
from verify_public import proof


def load(path):
    return json.loads(path.read_bytes())


def check_archive(path, row, receipt):
    """Hash both the whole signed file and the verbatim PMTiles payload, in one pass."""
    prefix = row['bytes'] - receipt['native_bytes']
    require(prefix > 0 and path.stat().st_size == row['bytes'], f'bad length: {path}')
    full, native = hashlib.sha256(), hashlib.sha256()
    with path.open('rb') as stream:
        while block := stream.read(1024**2):
            full.update(block)
            native.update(memoryview(block)[prefix:])
            prefix = max(0, prefix-len(block))
    require(full.hexdigest() == row['sha256'] and native.hexdigest() == receipt['sha256'],
            f'signed object does not contain the verified archive: {path}')


def layer(feature, kind, names, groups, row, receipt):
    key = feature['id']+'-'+kind
    ident = receipt['identity']
    polygon = shape(feature['geometry'])
    source = load(ROOT/'docs/atlas-extraction'/(kind+'-source.json'))
    require(ident['transform_version'] == VERSION and ident['source'] == source and ident['id'] == key
            and ident['geometry'] == feature['geometry'], f'inconsistent source or geometry: {key}')
    measurement = receipt['measurement']
    expected = manifest(feature, names, groups, kind, measurement)
    summary = row['summary']
    require(row['id'] == expected.pop('id') == key and all(summary.get(k) == v for k, v in expected.items()),
            f'inconsistent catalogue metadata: {key}')
    limits = [round(n*1e7) for n in coverage_bounds(polygon)]
    capability, zoom = ('map.render', 15) if kind == 'map' else ('map.elevation', 12)
    require(summary['maps'] == [dict(bounds_e7=limits, min_zoom=0, max_zoom=zoom)]
            and capability in summary['capabilities'] and measurement['addressed_tiles'] > 0,
            f'inconsistent layer coverage: {key}')
    return dict(status='verified-public', generation=row['generation'], sha256=row['sha256'],
                bytes=row['bytes'], native_sha256=receipt['sha256'], native_bytes=receipt['native_bytes'],
                measurement=measurement, source_gaps=gaps(polygon, measurement),
                provenance=summary['provenance'], redistributable=row['proof']['redistributable'],
                input_sha256=ident['regions_sha256'])


def reconcile(areas, registry, readback, evidence, publisher, origin):
    raw = (registry/'index.json').read_bytes()
    sequence, releases, _ = catalogue(raw, publisher, lambda path: (registry/path).read_bytes())
    root = digest(raw)
    checked = set()
    for line in readback.read_bytes().splitlines():
        record = json.loads(line)
        require(record['origin'] == origin.rstrip('/')+'/' and record['root'] == root, 'wrong readback snapshot')
        checked.add((record['sha256'], record['bytes']))
    rows = {}
    for (issuer, key), row in releases.items():
        require(issuer == publisher and 'proof' in row, f'unexpected publisher or missing proof: {key}')
        proof(row, issuer)
        require((row['sha256'], row['bytes']) in checked, f'not read back: {key}')
        rows[key] = row
    ledger = load(areas/'coverage-ledger.json')
    parents = {r['id']: r for r in ledger['areas']}
    regions = load(areas/'regions.geojson')['features']
    names = {r['id']: r['properties']['name'] for r in regions}
    features = load(areas/'leaves.geojson')['features']
    packs = build(ledger, regions, features, publisher)
    missing, verified, selections = [], [], {}
    for feature in features:
        props, area = feature['properties'], feature['id']
        parent = parents[props.get('parent', area)]
        point = shape(feature['geometry']).representative_point()
        layers = {}
        for kind in ('map', 'terrain'):
            key = area+'-'+kind
            if key not in rows:
                missing.append(key)
                layers[kind] = dict(status='not-published')
                continue
            row = rows[key]
            sha = row['sha256']
            obj = next((d/'objects/sha256'/sha[:2]/sha for d in evidence
                        if (d/'objects/sha256'/sha[:2]/sha).is_file()), None)
            require(obj is not None, f'missing staged object: {key}')
            records = [load(d/(key+'.json')) for d in evidence if (d/(key+'.json')).is_file()]
            require(len(records) == 1, f'expected one native receipt: {key}')
            layers[kind] = layer(feature, kind, names, ledger['groups'], row, records[0])
            check_archive(obj, row, records[0])
        verified.append(dict(id=area, parent=parent['id'], source_ids=props['source_ids'],
                             geometry=feature['geometry'], representative_point=[point.x, point.y],
                             administrative_vintage=parent['administrative_vintage'],
                             parent_overlaps=parent['cross_border_overlaps'], boundary_gaps=parent['gaps'], layers=layers))
    for key, pack in packs.items():
        if key not in rows:
            missing.append(key)
            continue
        row = rows[key]
        require(row['summary']['kind'] == 'pack' and row['summary']['members'] == pack['members']
                and all(member['id'] in rows for member in pack['members']), f'inconsistent selection: {key}')
        selections[key] = dict(generation=row['generation'], sha256=row['sha256'], bytes=row['bytes'], members=pack['members'])
    return dict(sequence=sequence, publisher=publisher, root_sha256=root, areas=verified, packs=selections,
                missing=missing, boundaries_sha256=digest((areas/'leaves.geojson').read_bytes()))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('origin')
    for arg in ('areas', 'registry', 'readback', 'output'):
        parser.add_argument(arg, type=Path)
    parser.add_argument('evidence', type=Path, nargs='+', help='Native receipt directories and sparse registry roots')
    args = parser.parse_args()
    report = reconcile(args.areas, args.registry, args.readback, args.evidence, os.environ['REGISTRY_PUBLISHER'], args.origin)
    atomic(args.output, canonical(report))
    print('sequence', report['sequence'], 'packs', len(report['packs']), 'unpublished', len(report['missing']))
    if report['missing']:
        sys.exit(1)
