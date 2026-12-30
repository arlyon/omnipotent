"""Compile the coverage ledger to ordinary nested `pack --input` selections."""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import re


# Editorial selections of whole administrative areas. Never represent these as
# exact mountain outlines, nor introduce geographic policy in the client.
REGIONS = {
    'saint-martin-island': ('Saint Martin · both sides', ['saint-martin', 'sint-maarten']),
    'scandinavia': ('Scandinavia', ['denmark', 'norway', 'sweden']),
    'central-america': ('Central America', ['belize', 'guatemala', 'honduras', 'el-salvador',
                                             'costa-rica', 'nicaragua', 'panama']),
    'iberia': ('Iberian countries and Gibraltar', ['spain', 'portugal', 'andorra', 'gibraltar']),
    'britain-ireland': ('Britain and Ireland', ['scotland', 'wales', 'england', 'northern-ireland', 'ireland']),
    'baltic-states': ('Baltic states', ['latvia', 'lithuania', 'estonia']),
    'alpine-countries': ('Alpine countries', ['austria', 'france', 'germany', 'italy', 'liechtenstein',
                                              'monaco', 'slovenia', 'switzerland']),
    'caribbean': ('Caribbean islands and banks', [
        'anguilla', 'antigua', 'aruba', 'bajo-nuevo-bank-petrel-is', 'barbados', 'barbuda',
        'british-virgin-islands', 'caribbean-netherlands', 'cayman-islands', 'cuba', 'curacao',
        'dominica', 'dominican-republic', 'grenada', 'guadeloupe', 'haiti', 'jamaica', 'martinique',
        'montserrat', 'navassa-island', 'puerto-rico', 'saint-barthelemy', 'saint-kitts-and-nevis',
        'saint-lucia', 'saint-martin', 'saint-vincent-and-the-grenadines', 'serranilla-bank',
        'sint-maarten', 'the-bahamas', 'trinidad-and-tobago', 'turks-and-caicos-islands',
        'united-states-virgin-islands', 'us-naval-base-guantanamo-bay']),
}


def build(ledger, regions, leaves, pin):
    if not re.fullmatch('[0-9a-f]{64}', pin):
        raise ValueError('Expected publisher public key')
    names = {row['id']: row['properties']['name'] for row in regions}
    if len(names) != len(regions) or names.keys() != {row['id'] for row in ledger['areas']}:
        raise ValueError('Boundary inventory and ledger disagree')
    groups = {k: (v['name'], v['members']) for k, v in ledger['groups'].items()}
    if not groups.keys().isdisjoint(REGIONS):
        raise ValueError('Regional selection shadows ledger group')
    groups.update(REGIONS)
    children = defaultdict(list)
    physical = set()
    for f in leaves:
        key = f['id']
        area = f['properties'].get('parent', key)
        if area not in names or key in physical or key in groups:
            raise ValueError(f'Invalid or ambiguous leaf {key}')
        children[area].append(key)
        physical.add(key)
    if names.keys() != children.keys():
        raise ValueError('Missing leaf coverage')
    for area, ids in children.items():
        if ids != [area]:
            if area in physical or area in groups:
                raise ValueError(f'Conflicting partition {area}')
            groups[area] = (names[area], sorted(ids))
    packs = {}
    resolved = {}
    active = set()

    def visit(area):
        if area in physical:
            return {area}
        if area in resolved:
            return resolved[area]
        if area in active or area not in groups:
            raise ValueError(f'Cyclic or unknown group: {area}')
        active.add(area)
        name, members = groups[area]
        if not members or len(set(members)) != len(members):
            raise ValueError(f'Empty or repeated group members in {area}')
        expected = set()
        for child in members:
            expected.update(visit(child))
        if area in ledger['groups']:
            original = ledger['groups'][area]['resolved_leaves']
            if expected != {k for parent in original for k in children[parent]}:
                raise ValueError(f'Membership expansion changed coverage of {area}')
        active.remove(area)
        resolved[area] = expected
        return expected

    def add(area, label, flavor, members):
        pack_id = f'{area}-{flavor}'
        if len(set(members)) != len(members):
            raise ValueError(f'Duplicate layer selection: {pack_id}')
        if pack_id in packs or not re.fullmatch('[a-z][a-z0-9-]{0,63}', pack_id):
            raise ValueError(f'Invalid or repeated pack ID: {pack_id}')
        count = len(resolved[area])
        scope = '1 area' if count == 1 else f'{count} areas'
        manifest = dict(id=pack_id, kind='pack', title=f'{groups[area][0]} · {label}',
                        creator='Omnipotent Central', geography=[groups[area][0]],
                        description=f'{label} for {scope}. Includes whole regions; check coverage before downloading.',
                        tags=[flavor], subjects=['Geography'],
                        provenance=dict(origin_uri='https://registry.omnipotent.arlyon.dev/index.json',
                                        language='en', revision=None, extra={}, licenses=[]))
        packs[pack_id] = dict(manifest=manifest, members=[dict(id=m, publisher=pin) for m in members])

    if visit('atlas') != physical:
        raise ValueError('Unreachable geographic leaves')
    for group in sorted(groups):
        visit(group)
    # Postorder permits incremental publication. A one-area jurisdiction is
    # already served by its two leaves; do not create one-member layer aliases.
    def layer_id(area, layer):
        if area in physical:
            return f'{area}-{layer}'
        members = groups[area][1]
        if len(members) == 1:
            return layer_id(members[0], layer)
        return f'{area}-maps-only' if layer == 'map' else f'{area}-terrain-only'

    for area in resolved:
        members = groups[area][1]
        if len(members) > 1:
            add(area, 'Maps', 'maps-only', [layer_id(m, 'map') for m in members])
            add(area, 'Terrain', 'terrain-only', [layer_id(m, 'terrain') for m in members])
        add(area, 'Maps and terrain', 'combined', [layer_id(area, k) for k in ('map', 'terrain')])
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
    (base/'pack-order.json').write_text(json.dumps(list(packs))+'\n')
    print(f'{len(packs)} pack inputs, in dependency order')


if __name__ == '__main__':
    main()
