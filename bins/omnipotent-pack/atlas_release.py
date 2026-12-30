"""Join exact source plans to leaf geometry and prepare verified registry stage inputs."""
import argparse
import json
import math
from pathlib import Path

from shapely.geometry import box, shape, mapping

from atlas_notices import SOURCES, provenance
from map_extract import atomic, canonical, digest, verify


def tile_bounds(key):
    """Inverse PMTiles tile ID: identify the land actually affected by a source gap."""
    if key < 0:
        raise ValueError('Invalid tile ID')
    z = ((3*key+1).bit_length()-1)//2
    d = key-(4**z-1)//3
    n = 1 << z
    x = y = 0
    scale = 1
    while scale < n:
        rx, ry = (d >> 1) & 1, (d ^ (d >> 1)) & 1
        if not ry:
            if rx:
                x, y = scale-1-x, scale-1-y
            x, y = y, x
        x += scale*rx
        y += scale*ry
        d >>= 2
        scale *= 2

    def latitude(row):
        return math.degrees(math.atan(math.sinh(math.pi*(1-2*row/n))))
    return (z, x, y), box(360*x/n-180, latitude(y+1), 360*(x+1)/n-180, latitude(y))


def gaps(polygon, measurement):
    missing = []
    for start, end in measurement['missing_tile_ranges']:
        for key in range(start, end):
            address, tile = tile_bounds(key)
            overlap = polygon.intersection(tile)
            if overlap.is_empty:
                raise ValueError('Reported missing tile outside intended coverage')
            missing.append(dict(zxy=address, intersection=mapping(overlap)))
    if len(missing) != measurement['missing_tiles'] or len(missing)+measurement['addressed_tiles'] != measurement['intersecting_tiles']:
        raise ValueError('Inconsistent coverage measurement')
    return missing


def manifest(feature, names, groups, kind, measurement):
    props = feature['properties']
    country = groups['country-'+props['country']]['name']
    path = [props['continent'].replace('-', ' ').title(), country]
    if 'parent' in props:
        path.append(names[props['parent']])
    path.append(props['name'])
    title = ' · '.join(dict.fromkeys(path[2:]))
    layer = 'Terrain' if kind == 'terrain' else 'Map'
    text = 'Elevation for hillshading and 3D terrain' if kind == 'terrain' else 'Street map with roads, buildings, water and place names'
    text += f' in {title}. Boundary tiles extend beyond the area.'
    if measurement['missing_tiles']:
        absent = gaps(shape(feature['geometry']), measurement)
        coordinates = {tuple(round(n, 4) for n in shape(m['intersection']).representative_point().coords[0]) for m in absent}
        locations = ', '.join(f'{y}°, {x}°' for x, y in sorted(coordinates))
        text += f" Source gaps: {len(absent)} missing tiles near {locations}."
    return dict(id=props[kind+'_id'], title=title+' · '+layer, kind='map', description=text,
                creator='Mapterhorn' if kind == 'terrain' else 'Protomaps',
                tags=['pmtiles-v3-terrarium' if kind == 'terrain' else 'pmtiles-v3'],
                geography=list(dict.fromkeys(path)), subjects=['Geography'], provenance=provenance(kind))


def prepare(areas, plan_path, output, native=None, rights=None, *, selected=None):
    plan = json.loads(plan_path.read_bytes())
    kind = plan['source']['kind']
    if kind not in ('map', 'terrain') or plan['source'] != json.loads((SOURCES/(kind+'-source.json')).read_bytes()):
        raise ValueError('Plan source differs from pinned source')
    raw = (areas/'leaves.geojson').read_bytes()
    if digest(raw) != plan['regions_sha256']:
        raise ValueError('Rerun plan for these exact boundaries')
    features = json.loads(raw)['features']
    if len(features) != len(plan['regions']) or {f['id'] for f in features} != plan['regions'].keys():
        raise ValueError('Plan does not cover the exact leaf inventory')
    names = {r['id']: r['properties']['name'] for r in json.loads((areas/'regions.geojson').read_bytes())['features']}
    ledger = json.loads((areas/'coverage-ledger.json').read_bytes())
    parents = {r['id']: r for r in ledger['areas']}
    records = []
    batch = []
    for feature in features:
        area = feature['id']
        if selected is not None and area+'-'+kind not in selected:
            continue
        props = feature['properties']
        parent = parents[props.get('parent', area)]
        polygon = shape(feature['geometry'])
        measurement = plan['regions'][area]
        info = manifest(feature, names, ledger['groups'], kind, measurement)
        name = info['id']
        if name != area+'-'+kind or not measurement['addressed_tiles']:
            raise ValueError(f'Invalid identity or empty source coverage: {area}')
        record = dict(id=name, parent=parent['id'], administrative_vintage=parent['administrative_vintage'],
                      geometry_sha256=digest(canonical(feature['geometry'])), representative_point=mapping(polygon.representative_point()),
                      source_gaps=gaps(polygon, measurement), measurement=measurement,
                      provenance=info['provenance'], status='directory-only')
        records.append(record)
        if native is None:
            continue
        archive = native/(name+'.pmtiles')
        receipt_path = native/(name+'.json')
        if not receipt_path.exists() and not archive.exists():
            continue
        receipt = json.loads(receipt_path.read_bytes())
        ident = receipt['identity']
        if (ident['id'] != name or ident['source'] != plan['source'] or ident['geometry'] != feature['geometry']
                or ident['regions_sha256'] != plan['regions_sha256'] or receipt['measurement'] != measurement):
            raise ValueError(f'Archive does not match source plan: {name}')
        verify(archive, receipt)
        record.update(status='verified-native', native_bytes=receipt['native_bytes'], native_sha256=receipt['sha256'])
        # Publishing and authorising subsequent redistribution are separate decisions.
        decision = (rights or {}).get(name)
        if not decision:
            continue
        if (decision.get('native_sha256') != receipt['sha256'] or not decision.get('evidence') or
                not isinstance(decision.get('redistributable'), bool)):
            raise ValueError(f'Invalid or stale rights decision: {name}')
        info['redistributable'] = decision['redistributable']
        record['rights'] = decision
        atomic(output/'manifests'/(name+'.json'), canonical(info))
        batch.append(dict(id=name, input=str(archive.resolve()), terrarium=kind == 'terrain', manifest='manifests/'+name+'.json'))
    if selected is not None and {item['id'] for item in batch} != set(selected):
        raise ValueError('Selected layers missing a verified archive or rights decision')
    atomic(output/(kind+'-ledger.json'), canonical(dict(regions_sha256=plan['regions_sha256'], leaves=records)))
    if native is not None:
        atomic(output/(kind+'-batch.json'), canonical(batch))
    print(kind, len(records), 'leaves;', sum(len(r['source_gaps']) for r in records), 'missing source tiles;', len(batch), 'approved inputs')
    return batch


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('areas', type=Path)
    cli.add_argument('plan', type=Path)
    cli.add_argument('output', type=Path)
    cli.add_argument('--native', type=Path)
    cli.add_argument('--rights', type=Path)
    args = cli.parse_args()
    prepare(args.areas, args.plan, args.output, args.native, json.loads(args.rights.read_bytes()) if args.rights else None)
