"""Dissolve scoped source map units into indivisible national atlas downloads."""
import argparse
from collections import defaultdict
import json
from pathlib import Path

from shapely import union_all
from shapely.geometry import shape, mapping

from map_extract import atomic, canonical, digest


# Geographic packaging, not assertions about sovereignty. Natural Earth gives
# separate source IDs to the buffer zone, base and disputed Caribbean banks.
# Retain the source identities and label partial coverage in the catalogue.
GEOGRAPHIC_GROUPS = {
    'northern-cyprus': 'cyprus', 'cyprus-no-mans-area': 'cyprus',
    'us-naval-base-guantanamo-bay': 'cuba',
    'bajo-nuevo-bank-petrel-is': 'colombia', 'serranilla-bank': 'colombia',
    'united-kingdom': 'uk',  # preserve the published UK layer IDs
}
LABELS = {'uk': 'United Kingdom', 'colombia': 'Colombia · Bajo Nuevo and Serranilla banks only',
          'russia': 'Russia · European coverage', 'kazakhstan': 'Kazakhstan · European coverage',
          'republic-of-serbia': 'Serbia', 'bosnia-and-herzegovina': 'Bosnia and Herzegovina',
          'antigua-and-barbuda': 'Antigua and Barbuda', 'saint-kitts-and-nevis': 'Saint Kitts and Nevis',
          'saint-vincent-and-the-grenadines': 'Saint Vincent and the Grenadines',
          'trinidad-and-tobago': 'Trinidad and Tobago'}


def countries(units, ledger):
    records = {a['id']: a for a in ledger['areas']}
    by_country = defaultdict(list)
    owners = {}
    for unit in units:
        name = unit['id']
        if name in owners or name not in records:
            raise ValueError(f'Duplicate or unknown source unit: {name}')
        sovereign = unit['properties']['sovereign']
        key = GEOGRAPHIC_GROUPS.get(sovereign, sovereign)
        owners[name] = key
        by_country[key].append(unit)
    if not units or owners.keys() != records.keys():
        raise ValueError('Missing source units')
    groups = {}
    features, areas = [], []
    for key, parts in sorted(by_country.items()):
        geometry = union_all([shape(part['geometry']) for part in parts])
        if geometry.is_empty or not geometry.is_valid or geometry.geom_type not in ('Polygon', 'MultiPolygon'):
            raise ValueError(f'Invalid national boundary: {key}')
        label = LABELS.get(key, key.replace('-', ' ').title())
        members = sorted(part['id'] for part in parts)
        props = [part['properties'] for part in parts]
        continents = sorted({p['continent'] for p in props} & {'europe', 'north-america'})
        home = next((p['continent'] for p in props if p['country'] == p['sovereign'] and p['continent'] in continents), None)
        if not continents:
            raise ValueError(f'No scoped continent for {key}')
        ids = sorted({code for p in props for code in p['source_ids']})
        feature = dict(type='Feature', id=key, geometry=mapping(geometry), properties=dict(
            name=label, country=key, continent=home or continents[0], continents=continents,
            eu27=any(p['eu27'] for p in props), source_ids=ids, units=members,
            map_id=key+'-map', terrain_id=key+'-terrain'))
        features.append(feature)
        point = geometry.representative_point()
        overlaps = [overlap for name in members for overlap in records[name]['cross_border_overlaps']
                    if any(owners[other] != key for other in overlap['areas'])]
        areas.append(dict(id=key, administrative_vintage=records[members[0]]['administrative_vintage'],
                          source_ids=ids, units=members, geometry_sha256=digest(canonical(feature['geometry'])),
                          representative_point=[point.x, point.y], cross_border_overlaps=overlaps,
                          gaps=sorted({gap for name in members for gap in records[name]['gaps']})))
        groups['country-'+key] = dict(name=label, members=[key], resolved_leaves=[key], kind='jurisdiction')
    for key, label in [('europe', 'Europe'), ('north-america', 'North America'),
                       ('eu27', 'European Union'), ('atlas', 'Atlas')]:
        ids = [f['id'] for f in features if key == 'atlas' or key in f['properties']['continents']
               or (key == 'eu27' and f['properties']['eu27'])]
        if ids:
            groups[key] = dict(name=label, members=ids, resolved_leaves=ids, kind='coverage-selection')
    return dict(type='FeatureCollection', features=features), dict(areas=areas, groups=groups)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('source', type=Path, help='Pinned boundary inventory')
    cli.add_argument('output', type=Path, help='New country workspace')
    args = cli.parse_args()
    regions, ledger = countries(json.loads((args.source/'regions.geojson').read_bytes())['features'],
                                json.loads((args.source/'coverage-ledger.json').read_bytes()))
    args.output.mkdir(parents=True, exist_ok=False)
    for name in ('regions.geojson', 'leaves.geojson'):
        atomic(args.output/name, canonical(regions))
    atomic(args.output/'coverage-ledger.json', canonical(ledger))
    print(len(regions['features']), 'national downloads per layer')


if __name__ == '__main__':
    main()
