# Geographic retrieval pilot

Host-only, standard-library Python 3.10+. The files below are local experiments, not a stable format or a firmware dependency. No Wikipedia rebuild is necessary.

## Reproduce the Florence example

From the repository root, use a fresh directory for `data`. These are small public samples: [Natural Earth populated places](https://www.naturalearthdata.com/downloads/10m-cultural-vectors/10m-populated-places/) and the [Protomaps Florence example](https://pmtiles.io/protomaps(vector)ODbL_firenze.pmtiles) (© [OpenStreetMap contributors](https://www.openstreetmap.org/copyright)). Do not redistribute a basemap without its attribution and applicable licenses.

```sh
data=.cache/geo
mkdir -p "$data"
curl -fL --no-clobber -o "$data/places.geojson" https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_populated_places_simple.geojson
curl -fL --no-clobber -o "$data/firenze.pmtiles" 'https://pmtiles.io/protomaps(vector)ODbL_firenze.pmtiles'
```

The following steps work offline. Use a GeoJSON feature's zero-based position **only within this exact snapshot**. An Omnipotent exporter would instead emit the finalized generation's document IDs, not Wikipedia page IDs or passage offsets. The build input is headerless CSV: `document_id,latitude,longitude` with one primary subject location per document. Supply a known digest of the parent generation, not a digest copied from the sidecar.

```sh
python3 -B - "$data" <<'PY'
import csv, json, pathlib, sys
p = pathlib.Path(sys.argv[1])
features = json.loads((p/'places.geojson').read_bytes())['features']
with (p/'places.csv').open('x', newline='') as f:
    csv.writer(f).writerows((i, *reversed(row['geometry']['coordinates'])) for i, row in enumerate(features))
PY
gen=$(sha256sum "$data/places.geojson" | cut -d' ' -f1)
python3 -B verification/geo.py "$data/places.geo" "$gen" --build "$data/places.csv"
python3 -B verification/geo.py "$data/places.geo" "$gen" --near geo:43.7731,11.2560 --metres 5000 -k 1
python3 -B verification/geo.py "$data/places.geo" "$gen" --bbox 11.22 43.74 11.29 43.79
python3 -B verification/protomaps.py "$data/firenze.pmtiles"
python3 -B verification/protomaps.py "$data/firenze.pmtiles" --at geo:43.7800010,11.2500000 --out "$data/florence.mvt"
python3 -B -m unittest discover -s verification -p test_geo.py
```

On Natural Earth SHA-256 `fd3fa867a320cbd5c5b6bb5bc550afeec2939fb2cef688e508007282a55ac42f`, the nearest record is 6497 (Florence), 906 m away. Its location resolves to tile 15/17408/11942 on archive SHA-256 `7190f3d807a62f4f012b574007c96b809f6842f45a6b0c508639331fc68fd30a`. Upstream snapshots can change.

## Contract under test

- Use WGS84 `geo:latitude,longitude` (bare decimal subset of [RFC 5870](https://www.rfc-editor.org/rfc/rfc5870)). Bounding boxes use west, south, east, north. West > east crosses the date line. Window and radius boundaries are inclusive. Distances use a mean-radius sphere, not ellipsoidal or routing distance. Top-k is limited to 256 and ties prefer smaller document IDs.
- `OMNIGEO1`: little-endian 45-byte header (magic, 32-byte generation SHA-256, u8 layout, u32 count), then 4096-byte logical pages, zero-padded. Points are `(lat_e7:i32, lon_e7:i32, doc:u32)`; boxes are four i32 E7 bounds. Layout 1 stores Hilbert-ordered leaves, then bottom-up groups of 256 child bounds ending at one root page. Layout 0 is a Morton-ordered baseline with a flat leaf directory. Child positions are implicit. Builds sort in host memory. Queries retain one page per active level plus the result heap, not the whole index. The generation check prevents accidental mismatches; it does not authenticate file contents. Only use trusted local fixtures.
- [PMTiles v3](https://github.com/protomaps/PMTiles/blob/main/spec/v3/spec.md) stays native. Supply several files in preference order. Resolution searches highest zoom at or below the requested zoom first, verifies actual directory membership and falls back on absent tiles, not corruption. Supports raw/gzip directories and vector tiles only, up to 8 MiB per block and 131072 entries per directory. Extracts MVT, not rendered pixels. Header inspection is not a release manifest or a full archive integrity check.

## Compare layouts

After building the CSV above, run this from the repository root. `reads` counts logical pages after opening, not sectors, latency or measured device RAM. The real fixture fits in a single directory level, so the comparison mainly measures spatial ordering. The unit tests also exercise a multi-level tree.

```sh
PYTHONPATH=verification python3 -B - "$data" <<'PY'
import csv, hashlib, io, pathlib, statistics, sys
from geo import Index, Point, build
p = pathlib.Path(sys.argv[1])
gen = hashlib.sha256((p/'places.geojson').read_bytes()).digest()
with (p/'places.csv').open() as f:
    rows = [(int(i), Point(float(y), float(x))) for i,y,x in csv.reader(f)]
quantized = [(i, Point(round(a.lat*1e7)/1e7, round(a.lon*1e7)/1e7)) for i,a in rows]
for tree in (True, False):
    f = io.BytesIO()
    build(f, gen, rows, tree)
    idx = Index(f, gen)
    reads = []
    for _, center in rows[::80]:
        idx.reads = 0
        hits = idx.nearest(center, 10, 100000)
        reads.append(idx.reads)
        truth = sorted((center.distance(a), i) for i,a in quantized)
        assert hits == [v for v in truth[:10] if v[0] <= 100000]
    print('Hilbert' if tree else 'Morton', len(f.getvalue()), len(reads), statistics.mean(reads), max(reads))
PY
```
