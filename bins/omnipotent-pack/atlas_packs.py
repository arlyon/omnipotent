"""Compile national downloads into metadata-only selections. No subnational releases."""
import argparse
import json
from pathlib import Path
import re


def build(ledger, regions, leaves, pin):
    if not re.fullmatch('[0-9a-f]{64}', pin):
        raise ValueError('Expected publisher public key')
    countries = {f['id'] for f in regions}
    if (len(countries) != len(regions) or len(leaves) != len(countries)
            or {f['id'] for f in leaves} != countries or {a['id'] for a in ledger['areas']} != countries
            or any('parent' in f['properties'] for f in leaves)):
        raise ValueError('Expected exactly one leaf per country')
    if set(ledger['groups']['atlas']['members']) != countries:
        raise ValueError('Missing country coverage')
    packs = {}
    for key, group in sorted(ledger['groups'].items()):
        if group.get('kind') == 'jurisdiction':
            continue
        ids = sorted(group['members'])
        if (not ids or len(ids) != len(set(ids)) or not set(ids) <= countries
                or ids != sorted(group['resolved_leaves'])):
            raise ValueError(f'Invalid country membership: {key}')
        if len(ids) == 1:
            continue
        for suffix, label, kinds in [('maps-only', 'Maps', ['map']), ('terrain-only', 'Terrain', ['terrain']),
                                     ('combined', 'Maps and terrain', ['map', 'terrain'])]:
            name = f'{key}-{suffix}'
            if not re.fullmatch('[a-z][a-z0-9-]{0,63}', name):
                raise ValueError(f'Invalid pack ID: {name}')
            members = [dict(id=f'{country}-{kind}', publisher=pin) for country in ids for kind in kinds]
            manifest = dict(id=name, kind='pack', title=f"{group['name']} · {label}",
                            creator='Omnipotent Central', geography=[group['name']],
                            description=f'{label} for {len(ids)} countries. Includes associated territories and scoped transcontinental coverage.',
                            tags=[suffix], subjects=['Geography'],
                            provenance=dict(origin_uri='https://registry.omnipotent.arlyon.dev/index.json',
                                            language='en', revision=None, extra={}, licenses=[]))
            packs[name] = dict(manifest=manifest, members=members)
    return packs


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('directory', type=Path)
    cli.add_argument('publisher')
    args = cli.parse_args()
    base = args.directory
    packs = build(json.loads((base/'coverage-ledger.json').read_bytes()),
                  json.loads((base/'regions.geojson').read_bytes())['features'],
                  json.loads((base/'leaves.geojson').read_bytes())['features'], args.publisher)
    output = base / 'packs'
    output.mkdir(exist_ok=True)
    for name, pack in packs.items():
        (output/f'{name}.json').write_text(json.dumps(pack, ensure_ascii=False)+'\n')
    print(f'{len(packs)} country selections')


if __name__ == '__main__':
    main()
