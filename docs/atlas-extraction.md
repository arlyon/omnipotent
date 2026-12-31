# Pinned atlas PMTiles extraction (M11)

`bins/omnipotent-pack/map_extract.py` is the production entry point for **pin → plan → extract → verify**. `map_plan.py` supplies shared Hilbert-intersection, directory and extent primitives; there is no separate unpinned planner path. It uses the already-available Python `requests`, NumPy and Shapely 2 packages. No new dependency installation is required. The checked environment was Python 3.15.2, NumPy 2.5.4, Shapely 2.2.0. Transformation version is recorded in every archive and receipt; retain this source revision and interpreter/compression environment for byte-for-byte rebuilds.

These commands produce native staging archives, **not catalogue entries**. Every advertised collection must subsequently wrap its native PMTiles resource in OMNIBIN using the packer. This workflow does not sign, upload, deploy, choose final partitions or confer redistribution rights.

## Source snapshots and rights

Committed manifests are `docs/atlas-extraction/map-source.json` and `terrain-source.json`. They contain the captured notices (including the complete Mapterhorn credits catalogue), source identity and the first 127 bytes' SHA-256. They were captured from the historical UK source/notice material and revalidated against live, pinned HTTP ranges. Neither a mutable URL nor a filename alone pins a source.

| Layer | Source URL | Strong ETag | Source length |
|---|---|---|---:|
| Map | `https://build.protomaps.com/20261225.pmtiles` | `"0fbab8c6e15461e192b647c6e85b067e-524"` | 140,569,829,230 |
| Terrain | `https://download.mapterhorn.com/planet.pmtiles` | `"fa356a37f6efbb757fe00d1767bddf01-2650"` | 355,579,263,191 |

Header SHA-256:

- Map: `9ed15cef588ef18578a559344deb311c422233d99c14bca5883d630e0494ecbe`
- Terrain: `5f9c616d6eecc5f2a8f2316f8b765439d3eab1fc1128cc188ee9d55e82fd5e38`

Map notices retain © OpenStreetMap contributors, ODbL 1.0, the OSM copyright URL and Protomaps attribution. Terrain retains the Mapterhorn attribution link, Terrarium encoding, 512-pixel tile size and individual source credits, licences and source links. Retain the full notices when wrapping. A source-catalogue credit is evidence, not a substitute for the publisher's rights audit. New snapshots require newly captured authoritative notices and a new manifest; never silently replace an old manifest on resume. The historical notices were supplied locally; this work did not crawl external licence documents.

For a deliberately approved new source, supply its known ETag and length rather than discovering a moving snapshot during extraction:

```sh
python3 -B bins/omnipotent-pack/map_extract.py pin \
  https://build.protomaps.com/20261225.pmtiles map \
  '"0fbab8c6e15461e192b647c6e85b067e-524"' 140569829230 \
  captured-map-notices.json new-map-source.json
```

`captured-map-notices.json` is an object containing the source's `attribution` and applicable additional rights/encoding fields, as in the committed manifest. `pin` makes one 127-byte request. It will not overwrite an existing manifest. Local fixture sources use `file:///absolute/path`, a full-file SHA-256 and the same header checks; source files are read-only.

## Boundary contract and production launch

Input is a WGS84 GeoJSON `FeatureCollection`, without a CRS override. Each `Feature.id` is its stable lowercase hyphenated slug, directly matching the approved final boundary contract. Geometries are valid, nonempty Polygon/MultiPolygon in longitude/latitude. IDs must be unique. Properties and exact source JSON bytes are bound by the boundary input digest; preserve the original GeoJSON alongside it. The exact polygon is embedded in each output's provenance. Keep the boundary input, its vintage/licence ledger and source manifests beside the build records.

For ±180° coverage use a MultiPolygon split at the antimeridian; an unsplit edge from +179 to -179 means a long edge across the world. Holes and disconnected islands are respected. Intersection selects whole boundary tiles, not clipped geometries or rendered pixel masks. Shared tiles are expected in adjacent archives. GeoJSON bounds alone are never treated as coverage.

From the repository root, after boundary ownership and resource budget approval:

```sh
extract=bins/omnipotent-pack/map_extract.py
regions=/absolute/path/to/approved/regions.geojson
cache=/absolute/path/to/shared/source-cache
out=/absolute/path/to/native-batch

python3 -B "$extract" plan docs/atlas-extraction/map-source.json \
  "$regions" "$cache" map-plan.json
python3 -B "$extract" plan docs/atlas-extraction/terrain-source.json \
  "$regions" "$cache" terrain-plan.json

python3 -B "$extract" extract docs/atlas-extraction/map-source.json \
  "$regions" "$cache" "$out"
python3 -B "$extract" extract docs/atlas-extraction/terrain-source.json \
  "$regions" "$cache" "$out"

python3 -B "$extract" verify "$out/SLUG-map.pmtiles" "$out/SLUG-map.json"
python3 -B "$extract" verify "$out/SLUG-terrain.pmtiles" "$out/SLUG-terrain.json"
```

There is **no default transfer ceiling** in production. Use `--max-upstream-bytes N` for an explicitly approved per-process budget; it includes attempted range response bodies and retries, not HTTP/TLS overhead. A zero budget proves cache-only operation. `pin`'s one 127-byte request is separate. Plan reads only the header and necessary directories; extraction also reads source metadata and selected tile payloads. Even planning a continent can require substantial directory traffic: do not mistake it for a free operation.

For continental runs, keep the same complete `leaves.geojson` used by `plan`. `extract` handles both individual areas and batches. Use separate output directories for concurrent layers; each source-specific cache and output directory is locked against another extraction writer. Outputs are `<slug>-map.pmtiles` / `<slug>-terrain.pmtiles`, plus JSON verification receipts. Run only with approved pins, rights and transfer budgets.

```sh
python3 -Bu bins/omnipotent-pack/map_extract.py extract \
  docs/atlas-extraction/map-source.json "$areas/leaves.geojson" "$cache" "$out/map" \
  --plan "$areas/map-plan.json" --order "$areas/order.json" \
  --max-upstream-bytes "$remaining" --reserve-bytes "$reserve"
```

`--plan` checks the exact source, boundary digest, inventory and selected measurements. Without `--order`, a measured batch starts with smaller transfers. An order file is a JSON array of distinct IDs to process, e.g. `["haiti","dominican-republic"]`. It does not change the geometry digest. The reserve is an operator's free-space requirement, not an archive limit. Budget for concurrent jobs separately. Use `terrain-source.json`, the terrain plan and a separate output for elevation.

On restart, completed files must match their receipt, source, geometry, transform, planned measurement, length and SHA-256 before reuse. A fresh publication audit must still run the full verifier. Each attempted area appends its transfer delta and elapsed run time to `attempts.jsonl`; subtract previous attempts from the approved allowance before restarting. Include any in-flight bytes not recorded after an abrupt process loss. Stream timeouts, interrupted reads, DNS failures and transient HTTP errors back off for 5, 20 and 80 seconds (or longer for a numeric Retry-After). Exhaustion stops the run with the cache intact. A changed ETag, TLS verification failure or malformed response is not permission to change the pin.

## Partition and selection inputs

Generate the Natural Earth input units and ledger as described in [the boundary instructions](../bins/omnipotent-pack/atlas_boundaries/README.md). Before planning or extracting, dissolve the map units into a **new** country workspace:

```sh
python3 -B bins/omnipotent-pack/atlas_partition.py "$source_units" "$areas"
python3 -B bins/omnipotent-pack/atlas_packs.py "$areas" "$REGISTRY_PUBLISHER"
```

The 230 scoped source units produce 75 country groupings, each with one map and one terrain archive. No administrative divisions or size-based bands are published. Country scope includes associated islands and territories. The Cyprus buffer zone and northern part are grouped geographically with Cyprus, Guantánamo Bay with Cuba, and the two disputed Caribbean banks under explicitly partial Colombian coverage. Russia and Kazakhstan retain the documented European envelopes. These packaging choices do not determine sovereignty. Continental and EU packs include whole countries, so installing a pack can include territory outside the named area. Packs hold references only.

Use `atlas_notices.provenance(kind)` for the matching pinned map or terrain source. These source notices include required adapted-data attribution and Copernicus liability language, not a blanket relicence. All upstream terrain credits remain in the archive. The [Mapterhorn FAQ](https://mapterhorn.com/faq) permits offline storage and self-hosting subject to source terms. The audit retrieved the 151 listed source licences (55 distinct PDF hashes) from [this upstream revision](https://github.com/mapterhorn/mapterhorn/tree/75407544002f63586da54dcd9fc29f38228b62ad/source-catalog); compare the applicable source grants before signing a new release. An absent or ambiguous grant must not be treated as permission.

## Audit the batch before signing

`atlas_release.py` checks the pinned source, exact GeoJSON input digest and full leaf inventory against `map_extract.py plan` output. Use the *same* `leaves.geojson` for plan and extract; if using a regional batch, keep that feature subset alongside the full `regions.geojson` and `coverage-ledger.json`. An editorial label change also changes the input digest: rerun with the same cache and `--max-upstream-bytes 0` to prove reuse.

```sh
python3 -B bins/omnipotent-pack/atlas_release.py "$areas" "$plan" "$audit" --native "$out"
# Review the native hashes, notices, source gaps and rights before supplying decisions.
python3 -B bins/omnipotent-pack/atlas_release.py "$areas" "$plan" "$audit" \
  --native "$out" --rights "$decisions"
```

Measure installation and replacement space using the final national archives, not sums of previously overlapping administrative regions. A country may require larger storage than a particular appliance offers.

The first run lists directory-only leaves and independently verifies complete native outputs. Each missing tile is resolved to its zoom, column, row and intersecting polygon. For example, the pinned terrain directory has eight missing positions among 2,404,872 across 642 leaves, all at Rockall (Scotland) z5–12. This is a source gap, not permission to fill it with invented elevations. Directory presence alone is not evidence of a successful installation or publication.

The decisions file maps each reviewed collection ID to `{"native_sha256":"…","evidence":"…","redistributable":false}`. Include an entry only if publication itself is authorised. The boolean separately controls permission to relay. A missing decision produces no stage input; a stale hash fails. Inspect the resulting `<layer>-ledger.json` and `<layer>-batch.json` before using `registry stage --batch`. Keep the native archive paths and manifests private to the staging process; the registry contains only OMNIBINs. Archive the exact signed index, immutable history, payload digests and public readback evidence separately. Never label the native receipt as live verification.

## Sizing, detail and coverage

The plan and extraction use the same selection and sizing path. Source directory runs are clipped to exact polygon-intersecting Hilbert intervals. Distinct tile IDs referencing one source byte extent are stored once per output. Reused extents are deduplicated across leaf directories, not just inside each batch. The payload bytes themselves are copied unchanged: gzip MVT z0–15 and lossless WebP terrain z0–12, without resampling, simplification or optional detail modes.

Each region reports:

- `tile_bytes`, `contents`, `largest_tile`, `entries` and `addressed_tiles`;
- `intersecting_tiles`, `missing_tiles` and exact half-open `missing_tile_ranges` in PMTiles tile-ID order;
- `transfer_bytes`: source-order tile ranges, coalescing gaps ≤48,000 bytes while bounding each request to 6 MiB.

The missing intervals describe absent source tile IDs, not administrative land-area completeness. An ocean omission can be legitimate; it is still reported rather than hidden. Conversely an existing tile is not proof that every feature or every terrain pixel inside it is populated. Use the boundary owner's representative-point/land and seam audits alongside these exact directory measurements.

`tile_bytes` excludes all directories, metadata, OMNIBIN overhead and transport overhead. Sum per-leaf payloads to budget independent installations; do not confuse a union with independent leaf bytes. `transfer_bytes` excludes metadata, directories, retries and cross-leaf partial-range duplication. The extractor rehashes cached blocks and stitches matching slices to satisfy differently coalesced requests, downloading only uncovered gaps. The receipt records actual source response-body bytes for that process up to the leaf's completion; it is a cumulative run counter, not a per-leaf delta or an invoice.

A conservative scratch forecast is retained range-cache bytes (including fetched gaps and directory/metadata ranges) + completed native archives + the current output partial. Payload prefetch uses up to 12 concurrent requests (72 MiB of payload plus HTTP buffers and temporary copies). The ordered readback hashes every tile and uses up to four processes to validate vector framing. Each worker reuses its own HTTPS session. Results are written in source order, and all retries share the same locked byte counter. Wrapping, retained generations, publication verification and update-space reservations are additional. Per-range payload buffering is bounded; directory/selected-row memory scales with the chosen leaf. The native PMTiles directory increases fanout to fit its 16 KiB bootstrap and the reader's directory workspace. These are native format constraints, not catalogue pagination.

## National UK control and capacity measurements

The 2026-12-31 UK country benchmark used the pinned Protomaps source, two independent initially empty range caches, full z0–15 coverage and the same country geometry. The original extractor took 867.57 seconds; ordered 12-request prefetch and parallel independent tile verification took 481.89 seconds. Each requested 2,668,102,343 source bytes. The exact ordered tile payload SHA-256 was `a7a5d411a7aec9237887778b0754f2739ef9fcda36eca60d6cd8f4a3a2118d5f` for both. The surrounding native archives differ because the production receipt pins the complete country inventory rather than the single-country control. These are elapsed extraction measurements, not raw bandwidth or publication time. To repeat, use the measured national plan and a JSON order file containing `["uk"]`, a new output directory and an empty cache.

The 75-country plan (boundary SHA-256 `006c8bf7fe4f7e0eb13d158a9c1c4a8451de6f5a48a78603feb328ef0cc077e7`) measured 88,776,059,741 vector and 114,973,764,442 terrain payload bytes, before directories and wrappers. The largest terrain payload is Canada at 35,288,240,362 bytes. No requested vector tile was missing. The eight absent UK terrain tiles are at Rockall, z5–12. Directory plans are not publication evidence.

## Restart, verification and publication handoff

Every remote range sends `If-Match`, `Range` and identity content encoding. Only an exact `206` Content-Range, unchanged strong ETag, unchanged full source length and exact body length are accepted. Ranges never exceed 6 MiB. Transient connection/timeout failures are retried a bounded number of times; any source change fails rather than repinning. The source header is checked against the manifest. Source sections, root/leaf offsets, ordering, runs and storage extents are checked before use.

Disposable cache blocks and their SHA-256 receipts are closed and atomically renamed without forcing two filesystem commits per range. A power loss can cost a refetch. Native outputs and completion receipts still use fsync. Every cache hit is rehashed. A truncated, missing or corrupt cache block is fetched again under the same pin. Preserve these blocks on interruption; rerun the identical command. Extraction rebuilds an unfinished native partial using verified cached ranges; it does not redownload a whole planet or assume a partial output is complete.

Output header bounds/centre are derived from the polygon, not inherited from the planet or a hardcoded UK rectangle. Internal/source compression and full zoom ranges are checked. The independent verifier reads and hashes the entire native file, verifies directory boundaries and counts, checks exact output extent layout and polygon membership, recomputes source-gap intervals, validates gzip/protobuf MVT framing and named/versioned layers or lossless 512px WebP RIFF framing, and verifies embedded attribution and provenance against the receipt. It does not render tiles, numerically decode elevation pixels or prove MVT feature semantics. No integrity error is treated as a missing tile.

The verified completion receipt is persisted before promoting the final archive. A restart on either side of this rename verifies and reuses the completed archive. Existing output with another source/boundary identity is rejected; use a new output directory. A final archive without a completion receipt is not adopted automatically: preserve it for investigation and use another directory. Cache/output directories require a single writer. Atomic rename/fsync protects process interruption; full power-loss durability across every filesystem is not claimed.

Receipts include exact geometry, boundary digest, complete source manifest/notices, transformation version, payload and native SHA-256, native length, sizes, exact gaps and `publication_status: native-unwrapped`. This is an extraction ledger, not a signed publication ledger. The coordinator owns OMNIBIN wrapping, signed release identity/generation, upload resumption and the post-upload/pre-cleanup recovery proof. Do not remove source caches, output partials or native intermediates until publication verification and cleanup are separately approved. No credentials are needed here.

## Reproduced controls and real adjacent fixtures

The final remote fixture archives and current verification receipts are in this worktree's ignored `target/maps-extraction-verified/`; their boundary input is `target/maps-extraction-controls/adjacent.geojson`, and the shared cache is `target/maps-extraction-remote-cache/`. Generated archives/caches are deliberately not committed. The final 17-test real-control run passed in 125.70 s wall, 39.16 s user CPU and 12.66 s system CPU, peak RSS 316,904 KiB, zero swaps; this included checking the original planet directories as well as the historical UK native archives.

Read-only inputs were `.wt/maps-vertical`'s planner/directory caches and `.cache/geo/uk.PZjoEf`'s historical source headers, polygon, notices and UK archives. These paths are verification fixtures, **not permanent production dependencies**; the committed CLI, source manifests and an approved GeoJSON are sufficient for a new build.

The historical UK polygon is used only as a control, never as a product rule:

| Layer | Distinct payload bytes | Requested tile IDs | Present tile IDs | Missing tile IDs |
|---|---:|---:|---:|---:|
| Map | 2,641,755,724 | 1,919,744 | 1,919,744 | 0 |
| Terrain | 734,211,638 | 30,910 | 26,840 | 4,070 |

The terrain source's 4,070 absent IDs are recorded explicitly; their geographic/land-vs-ocean meaning needs the boundary/coverage audit. This is not a claim of complete UK terrain coverage.

Two adjacent **real-source** Carlisle polygons are west `[-2.95,54.89,-2.94,54.90]` and east `[-2.94,54.89,-2.93,54.90]`. All requested IDs exist in these four fixtures. Native remote-source results:

| Output | Native bytes | SHA-256 |
|---|---:|---|
| carlisle-west-map | 952,908 | `a9188b32aa527e4946d8f3fb75d95debc03857a81fe74a9beecd4d758c8a2267` |
| carlisle-east-map | 902,526 | `c70eece5fcdc14004b26477657cba57fcc38749163f78147c673bed0fcd39636` |
| carlisle-west-terrain | 1,154,333 | `11d7022ff86e1a281c2cf58ccf728a5692b540d86a43e8943aefecdb5e0102e2` |
| carlisle-east-terrain | 1,154,332 | `dcd567121319a58c8b84b300ba1e093e7294b2fd76e841b6c8ab6be54b41055f` |

The terrain pair references the same actual tile payloads at these extents/zoom, but has distinct polygon/identity metadata. Payload digests also match the independently extracted local historical UK tiles. Rebuilding all four remote outputs from the verified cache with a zero-byte network budget produced byte-identical archives. Plan and extracted measurements agree. The local fixture provenance includes a `file://` source and therefore intentionally has different native archive hashes.

Initial upstream responses totalled **3,147,269 bytes**: 254 pin bytes + 1,933,174 map + 1,213,841 terrain, below the explicit 200 MB test allowance. No continental payload download occurred. Map remote run: 82.91 s wall, 1.72 s user CPU, 0.25 s system CPU, peak RSS 105,076 KiB. Terrain: 94.66 s wall, 0.78 s user CPU, 0.17 s system CPU, peak RSS 74,728 KiB. Both recorded zero swaps. Native fixtures occupy about 4.2 MiB and their retained range cache about 3.3 MiB (filesystem allocation). These tiny fixtures are not bulk performance evidence.

Reproduce unit/failure checks and the optional read-only real controls from the repository root:

```sh
python3 -B -m unittest discover -s bins/omnipotent-pack -p 'test_map*.py' -v
MAP_UK_CONTROL=/absolute/path/to/.cache/geo/uk.PZjoEf \
MAP_SOURCE_DIRECTORY_CACHE=/absolute/path/to/.wt/maps-vertical/target/maps/cache \
MAP_FIXTURE_OUTPUT=target/maps-extraction-controls \
  python3 -B -m unittest discover -s bins/omnipotent-pack -p 'test_map*.py' -v
```

The optional original-snapshot test reads the legacy directory cache through a test-only reference adapter; production never depends on that cache format. Unit checks cover interrupted ranges, explicit budget exhaustion/resume, cache corruption, changed source, output interruption, post-completion rename restart, deterministic reconstruction, reused content, clipped runs, exact missing intervals, geometry validation, malformed directories and malformed tile encodings. Browser/rendering/seam checks and native OMNIBIN integration remain downstream checks, not claims made by these tests.
