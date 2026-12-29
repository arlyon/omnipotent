"""Materialise the atlas leaf polygons. This is Central editorial policy, not a format limit."""
import argparse
import json
from collections import defaultdict
from pathlib import Path

import shapely as geo


# Cuts in WGS84 for areas without adequate administrative subdivisions. Keep
# the adjacent faces closed: each side must work without its neighbour.
# Longitude strips avoid the rapidly increasing cost per degree of latitude
# near the pole. Include the eastern side of 180 in the western Aleutians.
CUTS = {
    'canada-ca-bc': ('lat', [51, 55]),
    'canada-ca-on': ('lon', [-83]),
    'canada-ca-qc': ('lat', [48, 53, 57]),
    'canada-ca-nt': ('lon', [-126, -118, -111]),
    'canada-ca-nu': ('lon', [-110, -101, -95, -90, -85, -80, -75, -70]),
    'greenland': ('lon', [-55, -49, -44, -39, -34, -29, -24, -19]),
    'united-states-us-ak': ('lon', [-161, -153, -146, -139]),
}


def polygons(shape):
    if shape.is_empty:
        return []
    if shape.geom_type == 'Polygon':
        return [shape]
    return [part for child in getattr(shape, 'geoms', ()) for part in polygons(child)]


def bands(parent, shape):
    axis, cuts = CUTS[parent]
    limit = 90 if axis == 'lat' else 180
    for a, b in zip([-limit, *cuts], [*cuts, limit]):
        box = geo.box(-180, a, 180, b) if axis == 'lat' else geo.box(a, -90, b, 90)
        if parent == 'united-states-us-ak':
            if a == -180:
                box = box.union(geo.box(0, -90, 180, 90))
            elif b == 180:
                box = geo.box(a, -90, 0, 90)
        section = shape.intersection(box)
        if not section.area:
            continue
        def mark(x):
            letters = ('S', 'N') if axis == 'lat' else ('W', 'E')
            return f'{abs(x)}{letters[x >= 0]}'
        if a == -limit:
            label = ('South' if axis == 'lat' else 'West') + ' of ' + mark(b)
        elif b == limit:
            label = ('North' if axis == 'lat' else 'East') + ' of ' + mark(a)
        else:
            label = f'{mark(a)} to {mark(b)}'
        yield parent+'-'+label.lower().replace(' ', '-'), label, section


def partition(feature, candidates):
    parent = feature['id']
    shape = geo.geometry.shape(feature['geometry'])
    if parent in CUTS:
        parts = list(bands(parent, shape))
    else:
        parts = [(f['id'], f['properties']['name'], geo.geometry.shape(f['geometry'])) for f in candidates]
    if not parts:
        raise ValueError(f'{parent} has no partition policy')
    # Reconcile the admin-1 outlines against the parent. Resolve overlapping
    # claims in stable source order and attach residual offshore islets to the
    # nearest division, not whichever record happened to be read last.
    remaining = shape
    owned = {}
    names = {}
    for key, name, part in sorted(parts):
        if not remaining.intersects(part):
            continue
        area = geo.union_all(polygons(remaining.intersection(part)))
        if area.is_empty:
            continue
        owned[key] = area
        names[key] = name
        remaining = remaining.difference(area)
    if not owned:
        raise ValueError(f'{parent}: no intersecting partitions')
    remnants = defaultdict(list)
    for piece in polygons(remaining):
        key = min(owned, key=lambda k: owned[k].distance(piece.representative_point()))
        remnants[key].append(piece)
    for key, additions in remnants.items():
        owned[key] = geo.union_all([owned[key], *additions])
    union = geo.union_all(list(owned.values()))
    # Overlay can create sub-coordinate floating-point slivers. Compare at
    # Natural Earth's actual six-decimal source precision.
    if not geo.symmetric_difference(union, shape, grid_size=1e-6).is_empty:
        raise ValueError(f'{parent}: subdivision changed coverage')
    for key, part in owned.items():
        if not part.is_valid or not names[key]:
            raise ValueError(f'Invalid subdivision: {key}')
        props = dict(feature['properties'], parent=parent, name=names[key],
                     map_id=key+'-map', terrain_id=key+'-terrain')
        yield dict(type='Feature', id=key, properties=props, geometry=geo.geometry.mapping(part))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('directory', type=Path)
    cli.add_argument('output', type=Path)
    cli.add_argument('parents', nargs='+', help='Measured oversized parent IDs')
    args = cli.parse_args()
    def features(name):
        return json.loads((args.directory/name).read_bytes())['features']
    candidates = defaultdict(list)
    for item in features('partition-candidates.geojson'):
        candidates[item['properties']['parent']].append(item)
    todo = set(args.parents)
    out = []
    for feature in features('regions.geojson'):
        key = feature['id']
        if key not in todo:
            out.append(feature)
            continue
        todo.remove(key)
        out.extend(partition(feature, candidates[key]))
    if todo or len({f['id'] for f in out}) != len(out):
        raise ValueError(f'Missing parents {todo} or duplicate IDs')
    args.output.write_text(json.dumps(dict(type='FeatureCollection', features=out),
                                     sort_keys=True, separators=(',', ':'))+'\n')
    print(f'{len(out)} independent leaf areas')


if __name__ == '__main__':
    main()
