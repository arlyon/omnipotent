"""Reproducible M11 boundary preparation; never reads tile payloads or publishes."""
import argparse
import csv
import hashlib
import json
import re
import unicodedata
import urllib.request
from pathlib import Path

import shapely
from shapely.geometry import mapping, shape, box
from shapely.ops import unary_union
from shapely.geometry.polygon import orient

REVISION = 'ca96624a56bd078437bca8184e78163e5039ad19'
SOURCES = {
    'admin_0_map_units': '57da82be755f4afccd8f3b14251bb2752f5df1395f47d2d86f817470c4a48862',
    'admin_1_states_provinces': '22d0e3ad85eb3e27f17cabf8ba2d50e554fbc27a87796ff891d958185da62fb5',
}
EU27 = set('AUT BEL BGR HRV CYP CZE DNK EST FIN FRA DEU GRC HUN IRL ITA LVA LTU LUX MLT NLD POL PRT ROU SVK SVN ESP SWE'.split())
COUNTRIES = {'USA': 'united-states', 'CAN': 'canada', 'MEX': 'mexico', 'RUS': 'russia', 'KAZ': 'kazakhstan'}
# Inclusive administrative envelope of the Urals/Ural River divide: not a meridian cut.
# Eastern-edge units straddle the divide and deliberately include Asian land.
RUSSIA_EUROPE = set('PSK KDA KC KB SE IN CE DA MUR KR LEN KGD SMO BRY KRS BEL VOR ROS ORE SAR AST VGG NEN SPE ARK KL BA CHE SVE KGN KHM YAN LIP TAM TA ULY PNZ ORL MO KLU KOS YAR VLA RYA IVA NIZ TUL CU VLG NGR TVE MOW MOS ME KIR UD KO PER SAM STA AD'.split())
KAZAKHSTAN_EUROPE = {'KZ-ZAP', 'KZ-ATY', 'KZ-AKT'}
EXTRA_UNITS = set('PAZ PMD CYP CYN ESB WSB CNM GUF REU MYT CLP GUM ASM MNP'.split())
# Saint-Martin is a French outermost region with its own ADM0_A3; the
# Canaries are part of the Spain map unit. Other Caribbean OCTs are not EU.
EU_OVERSEAS = {'GUF', 'GLP', 'MTQ', 'REU', 'MYT', 'MAF', 'PAZ', 'PMD'}


# Editorial labels for the pinned source, not identifier or membership rules.
# GBR-2108 has Wirral's GB-WRL code and shape but repeats Halton's name;
# Moscow and Kyiv share translated names with their surrounding regions.
LABELS = {
    'GBR-2108': 'Wirral', 'USA-3556': 'District of Columbia',
    'RUS-2364': 'Moscow Oblast', 'RUS-2365': 'Moscow City',
    'UKR-321': 'Kyiv Oblast', 'UKR-4826': 'Kyiv City',
}


def subdivision_name(props):
    return LABELS.get(props['adm1_code']) or props['name_en'] or props['name'] or props['adm1_code']


def digest(data):
    return hashlib.sha256(data).hexdigest()


def slug(text):
    text = unicodedata.normalize('NFKD', text).encode('ascii', 'ignore').decode().lower()
    return re.sub('[^a-z0-9]+', '-', text).strip('-')


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode() + b'\n'


def polygon(geometry):
    """Keep valid polygonal components; preserve holes and split dateline islands."""
    g = shapely.make_valid(geometry)
    if g.geom_type == 'GeometryCollection':
        g = unary_union([p for p in g.geoms if p.geom_type in ('Polygon', 'MultiPolygon')])
    if g.is_empty or g.geom_type not in ('Polygon', 'MultiPolygon'):
        raise ValueError('Expected nonempty polygon geometry')
    parts = [g] if g.geom_type == 'Polygon' else list(g.geoms)
    g = unary_union([orient(p, sign=1) for p in parts])
    if not box(-180, -90, 180, 90).covers(g):
        raise ValueError('Coordinates outside WGS84')
    for p in ([g] if g.geom_type == 'Polygon' else g.geoms):
        for ring in [p.exterior, *p.interiors]:
            if any(abs(a[0] - b[0]) > 180 for a, b in zip(ring.coords, list(ring.coords)[1:])):
                raise ValueError('Unsplit antimeridian edge')
    return g


def audit_coverage(boundary, source_footprint, representative_points):
    """Compare actual source tile footprints, not their bounding box, to a region.

    The caller must build source_footprint from verified tile availability at the
    claimed layer/zoom. This geometric check cannot attest to tile integrity.
    """
    from shapely.geometry import Point
    boundary = polygon(boundary)
    if not source_footprint.is_valid:
        raise ValueError('Invalid source footprint')
    missing = boundary.difference(source_footprint)
    points = [boundary.representative_point(), *(Point(p) for p in representative_points)]
    if not all(boundary.covers(p) for p in points):
        raise ValueError('Coverage probe outside region')
    checks = [{'point': [p.x, p.y], 'covered': source_footprint.covers(p)} for p in points]
    return {'geometry_covered': missing.is_empty, 'missing_geometry': mapping(missing),
            'missing_square_degrees': missing.area, 'probes': checks,
            'tile_integrity_verified': False}


def source_url(name):
    return f'https://raw.githubusercontent.com/nvkelso/natural-earth-vector/{REVISION}/geojson/ne_10m_{name}.geojson'


def load_sources(directory, fetch=False):
    result = {}
    for name, expected in SOURCES.items():
        path = directory / f'ne_10m_{name}.geojson'
        if not path.exists() and fetch:
            directory.mkdir(parents=True, exist_ok=True)
            with urllib.request.urlopen(source_url(name), timeout=90) as response:
                data = response.read()
            if digest(data) != expected:
                raise ValueError(f'Changed boundary source: {name}')
            path.write_bytes(data)
        data = path.read_bytes()
        if digest(data) != expected:
            raise ValueError(f'Changed boundary source: {name}')
        result[name] = json.loads(data)['features']
    return result


def storage_fit(layer_bytes, *, capacity, free_extents, partial_bytes, update_bytes,
                packaging_bytes, allocation_unit):
    """Conservative whole-object reservation; partials already occupy free-space budget.

    free_extents describes currently allocatable bytes, excluding stored partials.
    A resumable partial belongs to the selected objects and reduces new allocation.
    """
    values = [capacity, partial_bytes, update_bytes, packaging_bytes, *layer_bytes, *free_extents]
    if any(v < 0 for v in values) or allocation_unit <= 0 or partial_bytes > sum(layer_bytes):
        raise ValueError('Invalid storage inputs')
    if sum(free_extents) > capacity:
        raise ValueError('Free extents exceed capacity')
    objects = [((v + allocation_unit - 1) // allocation_unit) * allocation_unit for v in layer_bytes]
    # No assumption that a partially downloaded object frees its remaining allocation.
    reserve = max(0, sum(objects) - (partial_bytes // allocation_unit) * allocation_unit)
    reserve += ((packaging_bytes + update_bytes + allocation_unit - 1) // allocation_unit) * allocation_unit
    return {'required_new_bytes': reserve, 'free_bytes': sum(free_extents),
            'fits_total_free': reserve <= sum(free_extents),
            'fits_contiguous_workspace': reserve <= max(free_extents, default=0),
            'capacity_bytes': capacity}


def generate(sources):
    admin0 = sources['admin_0_map_units']
    admin1 = sources['admin_1_states_provinces']
    leaves, candidates, countries, groups = [], [], {}, {}
    geometries = {}

    def add(identifier, name, geometry, country, continent, source_ids, kind='area', eu=False):
        g = polygon(geometry)
        if identifier in geometries:
            raise ValueError(f'Duplicate slug: {identifier}')
        geometries[identifier] = g
        f = {'type': 'Feature', 'id': identifier, 'properties': {
            'name': name, 'country': country, 'sovereign': country, 'continent': continent, 'eu27': eu,
            'kind': kind, 'source_ids': sorted(source_ids),
            'continent_semantics': 'atlas-coverage-selection-not-exact-continental-geometry',
            'map_id': identifier + '-map', 'terrain_id': identifier + '-terrain',
            'boundary_policy': 'inclusive-admin-envelope' if country in ('russia', 'kazakhstan', 'turkey', 'georgia', 'armenia', 'azerbaijan') else 'source-map-unit',
        }, 'geometry': mapping(g)}
        leaves.append(f)
        countries.setdefault(country, []).append(identifier)
        return f

    country_names = {}
    for f in admin0:
        p = f['properties']
        country_names[p['ADM0_A3']] = p['ADMIN']
    for code in ('USA', 'CAN', 'MEX'):
        for f in admin1:
            p = f['properties']
            if p['adm0_a3'] != code:
                continue
            iso = p['iso_3166_2']
            minor = code == 'MEX' and iso == 'MX-X01~'
            name = 'Mexico offshore minor islands' if minor else ('Mexico City' if iso == 'MX-DIF' else subdivision_name(p))
            identifier = COUNTRIES[code] + '-' + ('offshore-minor-islands' if minor else slug(iso))
            add(identifier, name, shape(f['geometry']), COUNTRIES[code], 'north-america', [p['adm1_code']], 'offshore-islands' if minor else 'subdivision')

    selected = {}
    for f in admin0:
        p = f['properties']; code = p['ADM0_A3']; unit = p['GU_A3']
        if code in ('USA', 'CAN', 'MEX', 'RUS', 'KAZ'):
            continue
        if p['CONTINENT'] not in ('Europe', 'North America') and unit not in EXTRA_UNITS and code not in ('TUR', 'GEO', 'ARM', 'AZE', 'UMI'):
            continue
        # Source map units retain Northern Ireland, dependencies, islands and enclaves.
        sovereign = {'US1': 'united-states', 'GB1': 'united-kingdom', 'FR1': 'france',
                     'NL1': 'netherlands', 'DN1': 'denmark', 'FI1': 'finland'}.get(p['SOV_A3'])
        country = slug(country_names[code])
        name = p['GEOUNIT']
        identifier = slug(name)
        continent = 'europe' if p['CONTINENT'] == 'Europe' or code in ('TUR', 'GEO', 'ARM', 'AZE', 'CYP', 'CYN', 'ESB', 'WSB', 'CNM') or unit in ('PAZ', 'PMD') else slug(p['CONTINENT'])
        eu = unit in EU_OVERSEAS or unit in ('ALD', 'CYN', 'CNM') or code in EU27 and (p['CONTINENT'] == 'Europe' or unit == 'CYP')
        added = add(identifier, name, shape(f['geometry']), country, continent, [unit], eu=eu)
        added['properties']['sovereign'] = sovereign or country
        added['properties']['source_sovereign_code'] = p['SOV_A3']
        selected[unit] = identifier

    crimea = [f for f in admin1 if f['properties']['iso_3166_2'] in ('UA-43', 'UA-40')]
    if len(crimea) != 2:
        raise ValueError('Missing Crimea/Sevastopol source units')
    disputed = add('crimea-and-sevastopol', 'Crimea and Sevastopol (disputed)',
        unary_union([polygon(shape(f['geometry'])) for f in crimea]), 'ukraine', 'europe',
        [f['properties']['adm1_code'] for f in crimea])
    disputed['properties']['boundary_policy'] = 'disputed-source-admin1-envelope'
    disputed['properties']['source_de_facto_admin'] = 'RUS'

    for code, chosen in [('RUS', RUSSIA_EUROPE), ('KAZ', KAZAKHSTAN_EUROPE)]:
        fs = [f for f in admin1 if f['properties']['adm0_a3'] == code and
              (f['properties']['iso_3166_2'].removeprefix('RU-') if code == 'RUS' else f['properties']['iso_3166_2']) in chosen]
        found = {f['properties']['iso_3166_2'].removeprefix('RU-') if code == 'RUS' else f['properties']['iso_3166_2'] for f in fs}
        if found != chosen:
            raise ValueError(f'Missing transcontinental units: {chosen - found}')
        add(COUNTRIES[code] + '-european-envelope', country_names[code] + ' (European administrative envelope)',
            unary_union([polygon(shape(f['geometry'])) for f in fs]), COUNTRIES[code], 'europe',
            [f['properties']['adm1_code'] for f in fs])

    # Candidate polygons are named administrative regions, never equal-area grids.
    # They are proposals, not additional physical leaves or unmeasured fit claims.
    unit_codes = {f['properties']['GU_A3']: f['properties']['ADM0_A3'] for f in admin0}
    candidate_parents = {}
    for leaf in leaves:
        code = next((unit_codes[u] for u in leaf['properties']['source_ids'] if u in unit_codes), None)
        if leaf['properties']['country'] in ('russia', 'kazakhstan'):
            code = next(k for k, v in COUNTRIES.items() if v == leaf['properties']['country'])
        if code and code not in ('USA', 'CAN', 'MEX'):
            candidate_parents.setdefault(code, []).append(leaf)
    for f in admin1:
        p = f['properties']; code = p['adm0_a3']
        if code not in candidate_parents:
            continue
        g = polygon(shape(f['geometry']))
        for leaf in candidate_parents[code]:
            intersection = g.intersection(geometries[leaf['id']])
            if intersection.is_empty or intersection.area == 0:
                continue
            name = subdivision_name(p)
            candidates.append({'type': 'Feature', 'id': leaf['id'] + '-' + slug(p['adm1_code']),
                'properties': {'name': name, 'parent': leaf['id'], 'source_id': p['adm1_code'],
                               'status': 'needs-directory-measurement', 'map_id': leaf['id'] + '-' + slug(p['adm1_code']) + '-map',
                               'terrain_id': leaf['id'] + '-' + slug(p['adm1_code']) + '-terrain'},
                'geometry': mapping(polygon(intersection))})

    for country, ids in sorted(countries.items()):
        groups['country-' + country] = {'name': country.replace('-', ' ').title(), 'kind': 'jurisdiction', 'members': sorted(ids)}
    sovereigns = {}
    for f in leaves:
        sovereigns.setdefault(f['properties']['sovereign'], []).append(f['id'])
    for sovereign, members in sorted(sovereigns.items()):
        if set(members) != set(countries.get(sovereign, [])):
            groups['sovereign-' + sovereign] = {
                'name': sovereign.replace('-', ' ').title() + ' (sovereign-associated coverage)',
                'kind': 'sovereign-association', 'members': sorted(members),
                'coverage_caveat': 'Only scoped atlas jurisdictions, not a claim of worldwide dependency completeness'}
    for continent in ('europe', 'north-america'):
        ids = sorted(f['id'] for f in leaves if f['properties']['continent'] == continent)
        groups[continent] = {'name': continent.replace('-', ' ').title(), 'kind': 'coverage-selection',
            'coverage_caveat': 'Inclusive administrative envelopes; not exact physical continental geometry', 'members': ids}
    eu_ids = sorted(f['id'] for f in leaves if f['properties']['eu27'])
    groups['eu27'] = {'name': 'European Union (27 member states)', 'members': eu_ids,
                      'member_state_codes': sorted(EU27), 'kind': 'eu-territorial-selection',
                      'coverage_caveat': 'Covered EU territory including outermost regions; not all sovereign-associated territories'}
    # Nest whole-country groups only when that does not pull overseas leaves
    # into the wrong continent or imply OCTs are EU territory.
    for key in ('europe', 'north-america', 'eu27'):
        desired = set(groups[key]['members'])
        nested = []
        for country, members in sorted(countries.items()):
            if set(members) <= desired:
                nested.append('country-' + country)
                desired.difference_update(members)
        groups[key]['members'] = sorted(nested + list(desired))
    groups['atlas'] = {'name': 'Atlas', 'members': ['europe', 'north-america'] + sorted(f['id'] for f in leaves if f['properties']['continent'] not in ('europe', 'north-america'))}
    records = []
    for f in sorted(leaves, key=lambda f: f['id']):
        g = geometries[f['id']]; point = g.representative_point()
        records.append({'id': f['id'], 'geometry_sha256': digest(canonical(f['geometry'])),
            'representative_point': [point.x, point.y], 'administrative_vintage': 'Natural Earth git ' + REVISION,
            'source_ids': f['properties']['source_ids'], 'coverage_status': 'boundary-prepared-not-source-verified',
            'source_coverage': {'map': None, 'terrain': None}, 'measured_bytes': {'map': None, 'terrain': None},
            'object_digests': {'map': None, 'terrain': None}, 'publication_status': 'not-published',
            'licence': 'Natural Earth public domain (boundaries only); tile rights require separate verification',
            'gaps': ['Source coastline generalisation and small-island omissions not resolved by this boundary dataset'],
            'cross_border_overlaps': []})
    overlaps = []
    for i, a in enumerate(leaves):
        for b in leaves[i + 1:]:
            ga, gb = geometries[a['id']], geometries[b['id']]
            if ga.intersects(gb):
                area = ga.intersection(gb).area
                if area > 0:
                    overlaps.append({'areas': [a['id'], b['id']], 'square_degrees': area})
    by_id = {r['id']: r for r in records}
    for o in overlaps:
        for identifier in o['areas']:
            by_id[identifier]['cross_border_overlaps'].append(o)
    reconciliations = []
    for code in ('USA', 'CAN', 'MEX'):
        reference = unary_union([polygon(shape(f['geometry'])) for f in admin0 if f['properties']['ADM0_A3'] == code])
        actual = unary_union([geometries[i] for i in countries[COUNTRIES[code]]])
        reconciliations.append({'country': COUNTRIES[code], 'missing_geometry': mapping(reference.difference(actual)),
            'outside_geometry': mapping(actual.difference(reference)), 'missing_square_degrees': reference.difference(actual).area,
            'outside_square_degrees': actual.difference(reference).area,
            'status': 'source-admin0-admin1-reconciliation-not-coverage-proof'})
    ledger = {'schema': 1, 'crs': 'OGC:CRS84', 'generator': 'atlas_boundaries.py',
        'shapely_version': shapely.__version__, 'geos_version': shapely.geos_version_string, 'sources': [{ 'url': source_url(k), 'sha256': v, 'licence': 'public-domain'} for k, v in SOURCES.items()],
        'groups': groups, 'areas': records, 'overlaps': overlaps, 'source_reconciliations': reconciliations,
        'coverage_complete': False, 'partition_candidates_frozen': False,
        'remaining_gaps': ['No tile source coverage or final directory measurements yet',
            'Natural Earth is generalised, not authoritative cadastral or coastline data',
            'Oversized Canadian subdivisions and Alaska require finer named regional inputs',
            'Candidate partition unions and overlaps must be reconciled before leaf freeze',
            'Transcontinental envelopes include Asian land; do not describe them as an exact continental divide',
            'Disputed boundaries follow source de facto map units, not a sovereignty determination']}
    return ({'type': 'FeatureCollection', 'features': sorted(leaves, key=lambda f: f['id'])},
            ledger, {'type': 'FeatureCollection', 'features': sorted(candidates, key=lambda f: f['id'])})


def validate(collection, ledger):
    ids = set()
    for f in collection['features']:
        identifier = f['id']
        if not re.fullmatch('[a-z0-9]+(?:-[a-z0-9]+)*', identifier) or identifier in ids:
            raise ValueError('Invalid or duplicate area id')
        ids.add(identifier)
        g = polygon(shape(f['geometry']))
        r = next(r for r in ledger['areas'] if r['id'] == identifier)
        if r['geometry_sha256'] != digest(canonical(f['geometry'])):
            raise ValueError('Geometry digest mismatch')
        from shapely.geometry import Point
        if not g.covers(Point(r['representative_point'])):
            raise ValueError('Representative point outside polygon')
    if ids != {r['id'] for r in ledger['areas']}:
        raise ValueError('Ledger area mismatch')
    def resolve(identifier, active):
        if identifier in ids:
            return {identifier}
        if identifier in active:
            raise ValueError('Membership cycle')
        if identifier not in ledger['groups']:
            raise ValueError('Unknown member')
        return set().union(*(resolve(i, active | {identifier}) for i in ledger['groups'][identifier]['members']))
    for key, group in ledger['groups'].items():
        group['resolved_leaves'] = sorted(resolve(key, set()))
        group['map_members'] = [i + '-map' for i in group['resolved_leaves']]
        group['terrain_members'] = [i + '-terrain' for i in group['resolved_leaves']]
    for continent in ('europe', 'north-america'):
        expected = {f['id'] for f in collection['features'] if f['properties']['continent'] == continent}
        if set(ledger['groups'][continent]['resolved_leaves']) != expected:
            raise ValueError('Continent membership mismatch')
    expected_eu = {f['id'] for f in collection['features'] if f['properties']['eu27']}
    if set(ledger['groups']['eu27']['resolved_leaves']) != expected_eu:
        raise ValueError('EU27 membership mismatch')
    return ledger


def historical_storage_report(path, regions=None, candidates=None):
    """Historical controls only: the old polygons differ from current boundaries."""
    rows = []
    capacity = 3 * 2**30
    for row in csv.DictReader(path.read_text().splitlines()):
        layers = [int(row['vector_tile_bytes']), int(row['terrain_tile_bytes'])]
        rows.append({'planning_id': row['planning_area'], 'name': row['name'],
            'tile_bytes': dict(zip(('map', 'terrain'), layers)),
            'bare_pair_over_capacity': sum(layers) > capacity,
            'bare_layer_over_capacity': max(layers) > capacity,
            'combined_simulation': storage_fit(layers, capacity=capacity,
                free_extents=[capacity], partial_bytes=0, update_bytes=max(layers),
                packaging_bytes=16 * 2**20, allocation_unit=4096),
            'status': 'historical-only-remeasure-final-polygons'})
    plans = []
    if regions is not None and candidates is not None:
        for row in rows:
            if not row['bare_pair_over_capacity']:
                continue
            key = row['planning_id'].split('/')[-1]
            if key.startswith('CA-'):
                parent_ids = ['canada-' + key.lower()]
            elif key.startswith('US-'):
                parent_ids = ['united-states-' + key.lower()]
            elif key == 'RUS':
                parent_ids = ['russia-european-envelope']
            else:
                unit = 'FXX' if key == 'FRA' else key
                parent_ids = [f['id'] for f in regions['features'] if unit in f['properties']['source_ids']]
            proposal_ids = []
            for f in candidates['features']:
                if f['properties']['parent'] in parent_ids:
                    f['properties']['storage_priority'] = 'historically-oversized-parent'
                    proposal_ids.append(f['id'])
            plans.append({'historical_planning_id': row['planning_id'], 'parent_ids': parent_ids,
                'candidate_ids': proposal_ids, 'measured_candidate_bytes': None,
                'status': 'needs-directory-measurement-and-seam-reconciliation' if proposal_ids else 'blocked-needs-finer-named-regional-inputs'})
    return {'source_sha256': digest(path.read_bytes()), 'priority_partition_plans': plans,
        'old_regions_sha256': 'bf1cd3ab3bcf97415678a2b5f40a25e82fb3ad6ad271cc5b83feb823d4f9e15a',
        'rows': rows, 'bare_pair_over_capacity_count': sum(r['bare_pair_over_capacity'] for r in rows),
        'bare_layer_over_capacity_count': sum(r['bare_layer_over_capacity'] for r in rows),
        'simulation': {'capacity_bytes': capacity, 'free_extents': [capacity],
            'partial_bytes': 0, 'allocation_unit': 4096,
            'packaging_bytes': 16 * 2**20, 'update_policy': 'reserve largest replacement layer',
            'warning': 'Illustrative device, not measured packaging or final source coverage. No area-ratio estimates.'}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--inputs', type=Path, default=Path('target/atlas-boundaries/inputs'))
    parser.add_argument('--output', type=Path, default=Path('target/atlas-boundaries'))
    parser.add_argument('--fetch', action='store_true', help='Fetch only missing pinned public boundary inputs (54 MB); never tiles')
    args = parser.parse_args()
    regions, ledger, candidates = generate(load_sources(args.inputs, args.fetch))
    validate(regions, ledger)
    historical = historical_storage_report(Path(__file__).with_name('atlas_boundaries') / 'historical-sizes.csv', regions, candidates)
    args.output.mkdir(parents=True, exist_ok=True)
    for name, value in [('regions.geojson', regions), ('coverage-ledger.json', ledger), ('partition-candidates.geojson', candidates), ('historical-storage-report.json', historical)]:
        (args.output / name).write_bytes(canonical(value))
    print(json.dumps({'output': str(args.output.resolve()), 'areas': len(regions['features']),
                      'candidates': len(candidates['features']), 'coverage_complete': False}))


if __name__ == '__main__':
    main()
