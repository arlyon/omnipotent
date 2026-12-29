# Continuous offline map viewer

## Using installed maps

The Map page renders installed OMNIBIN map resources together. Pan, zoom or enter
coordinates to cross a boundary; **Go to installed coverage** is a camera shortcut,
not a source switch. Crossing a boundary keeps the existing map, selected pin,
bearing and tilt. Fit map changes the camera but does not discard the selection.
Coordinates and copied `geo:` links use latitude, longitude. Search still searches
only places in loaded vector tiles, not a full-region gazetteer. This does not add
routing or live conditions.

Terrain is independent of vector coverage. With no terrain, vector maps and
building extrusions still work. With terrain only, hillshade and the tilted mesh
work, but there are no streets or named places; the page explicitly explains
this. Uninstalled vector gaps are blank. Uninstalled DEM gaps use neutral sea
level. Coverage messages describe header bounding boxes, **not** polygon-complete
coverage or proof that a sparse archive contains every tile.

## Tile resolution and authoring constraints

`web/library/src/map-tiles.ts` is the canonical resolver used by both the standalone
and embedded viewer. It fetches only device-local `/tiles/…` through `deviceFetch`.
Native archives remain resource payloads inside OMNIBIN, not registry entries.

- Candidates intersect the requested **tile footprint**, not just its centre, so
  small islands and edge tiles remain eligible. Wrapped world copies normalize
  their tile x coordinate. Bounds and camera fitting support west > east across
  the antimeridian.
- Overlap order is highest maximum detail, newest generation, then lexically
  smallest resource ID. Generation is a deterministic tie-breaker, not a claim
  that different publishers' generations are chronologically comparable.
- Only HTTP 404 means an absent tile and permits another candidate. Integrity,
  authorization, I/O and cancellation failures do not fall back. A rendering
  error remains an explicit alert. The backend already distinguishes absent
  tiles from directory/terrain corruption; no backend change was needed.
- Vector sources are grouped by native maximum zoom. Each tier uses MapLibre's
  native overzoom. Coarse geometry is painted underneath fine geometry, while
  finer labels are ordered first and collide across sources. **Trade-off:**
  coarse geometry is retained in overlaps, costing tile managers, requests and
  some overdraw. This avoids inventing vector coordinates or suppressing coarse
  data based on a bounding box when fine coverage is sparse. Higher-detail fill
  can cover lower-detail features, while transparent fine content can leave
  coarser geometry visible. Do not suppress a coarse tile without proving actual
  fine tile availability throughout its visible footprint. Different snapshots
  can still produce visual differences in overlap; real source-pair review is
  required.
- Terrain has a single logical source, with separate mesh and hillshade managers.
  If its best available leaf has less detail, the resolver fetches the ancestor,
  crops and nearest-neighbour resamples the Terrarium image without blending
  encoded RGB height channels. Decoded bitmaps are closed. There is no separate
  unbounded application tile cache; MapLibre owns its normal tile caches.
- Source credits stay visible, without a disclosure/accordion. Existing OSM and
  Mapterhorn provider credits appear when their corresponding installed bounds
  intersect the viewport. `/maps` currently exposes no resource-specific licence
  or attribution fields. These inherited provider credits are **not sufficient
  evidence** for arbitrary new publishers or source-specific notice requirements.
  Final metadata integration must expose and preserve authoritative resource
  credits; viewport intersection intentionally over-credits sparse bounds rather
  than claiming polygon precision.

## Local verification

Use existing dependencies only, for example:

```sh
cp -a --reflink=auto ../studio-storage/web/library/node_modules web/library/
(cd web/library && mise exec node@24 -- npm run check && mise exec node@24 -- npm test)
# The coordinator owns normal integration asset builds. A disposable production build:
(cd web/library && mise exec node@24 -- npm run kernel && \
  mise exec node@24 -- npx --no-install vite build --outDir /tmp/atlas-viewer-dist)
export PLAYWRIGHT_PATH=$(echo ~/.local/share/mise/installs/npm-playwright/1.66.0/v11/2*/node_modules/playwright)
export CHROMIUM_PATH=/usr/bin/chromium-browser MAP_DIST=/tmp/atlas-viewer-dist
systemd-run --user --scope -p MemoryMax=1536M -p MemorySwapMax=0 \
  mise exec node@24 -- node tests/maps.browser.cjs
```

`map-tiles.test.ts` covers adjacent countries/subdivisions, small islands, gaps,
sparse overlap, deterministic order, corruption/transport/cancellation failures,
±180°/world copies, independent terrain bounds, ancestor coordinates and crop,
neutral gaps, style ordering, native overzoom and 1,000 installed leaves.
`tests/maps.browser.cjs` exercises the production library bundle with synthetic
local API/tile fixtures: 1,005 leaves, sparse overlap, differing vector detail,
independent sloped DEM, coordinate navigation, pin, bearing and tilt retention, the same
canvas across ±180°, explicit integrity alerts, visible credits and no horizontal
overflow at 1280px desktop and 390px touch. A third case tests terrain-only at
390px. It creates isolated browser contexts with service workers blocked and
rejects external network requests. The fixture is a valid minimal MVT polygon
and locally encoded PNG DEM, **not** real neighbouring OMNIBIN coverage.

Recorded successful final sloped-fixture run, including bearing retention and
always-visible credits: 68 / 46 / 10 tile requests, 73,510 / 72,910 / 71,990
synthetic tile bytes, 43.3 / 11.2 / 2.9 seconds per full scripted journey.
Chromium software WebGL, not hardware rendering. Aggregate cgroup peak was
656,809,984 bytes under a 1,610,612,736-byte hard cap;
`memory.swap.max=0`, `memory.swap.peak=0`, no OOM/high/max events. Per-page sampled
JS heaps were 32,423,157 / 34,883,513 / 31,671,981 bytes. These are synthetic
interaction-journey measurements, **not** real archive rendering throughput,
frame-time measurements or device RAM requirements. Screenshots and detailed
run logs are disposable `/tmp/atlas-viewer-*` artifacts, not source assets.

## Integration and recovery gates

Before claiming M11 completion, provide real adjacent OMNIBIN vector/terrain
pairs and authoritative coverage polygons/credits, including mixed detail,
sparse edges, coastal islands and an antimeridian case. Verify label collisions,
source notice fidelity, hillshade/elevation seams, corrupt payload responses and
cold offline restart on the actual backend. Exercise the embedded workbench
transport and navigation as well as standalone; this unit/browser fixture suite
does not prove firmware or embedded-host integration. Measure real decoded tile
memory, frame time, CPU and many-leaf interaction cost on target hardware.

Rebuilding the UI changes no installed collection bytes or signed catalogue.
Recover a UI regression by reverting the scoped viewer change and rebuilding;
there is no catalogue migration, signing, publication or remote cleanup step.
The coordinator owns asset integration, publication and those remaining gates.
