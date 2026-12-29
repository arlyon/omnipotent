# M11 boundary preparation and coverage ledger

This is the canonical reproducible boundary-preparation path. It replaces the
ignored `maps-vertical/target/maps/areas.py` preparation, **not** the directory
measurement/extraction tool. No tile payloads, credentials, signing, cloud
writes or publication are involved. Nothing emitted is a registry entry.
Every eventual `<slug>-map` and `<slug>-terrain`, including nested packs, must
be an OMNIBIN; PMTiles are resource payloads inside those containers.

## Reproduce

From the checkout root, using Python and an isolated environment with the pinned
`requirements.txt` (do not install into the system environment):

```sh
python3 -m venv target/atlas-boundaries-venv
target/atlas-boundaries-venv/bin/pip install -r bins/omnipotent-pack/atlas_boundaries/requirements.txt
# Only the first run needs --fetch: 54,253,290 bytes of public boundary inputs.
target/atlas-boundaries-venv/bin/python bins/omnipotent-pack/atlas_boundaries.py --fetch
python3 -B -m unittest discover -s bins/omnipotent-pack -p test_atlas_boundaries.py -v
```

Run tests with the same environment as generation. `--inputs PATH` and
`--output PATH` relocate the input cache and outputs. Without `--fetch` generation
is strictly offline and fails if an input is absent or changed. Fetch retrieves
only missing boundary files, verifies SHA-256 before caching, and never silently
replaces a changed file. Input URLs use the exact git revision in
`provenance.json`; hashes are enforced in `atlas_boundaries.py`. The historical
planning inputs were checked byte-for-byte against these raw files. They were
read only; no worktree-local planning file is a runtime dependency.

The reference run used Python 3.15.2, Shapely 2.2.0, GEOS 3.15.0. The ledger
records geometry library versions. Pin the GEOS build as well when comparing
byte-identical geometry transformations across hosts; a different GEOS release
can change union ordering. Geometry hashes bind the exact emitted polygons.

## Outputs and contract

All outputs default to ignored `target/atlas-boundaries/`:

- `regions.geojson`: real WGS84/CRS84 longitude-latitude GeoJSON FeatureCollection,
  string lowercase hyphenated IDs, `properties.name`, `map_id`, `terrain_id`,
  administrative jurisdiction (`country`), separate `sovereign`, continent
  selection, EU membership, source-unit IDs and boundary policy.
  Antimeridian components stay split; no ring can jump over 180 degrees.
  Holes, islands and source coordinate detail are preserved, with invalid
  topology repaired through Shapely `make_valid` before polygonal unions.
- `coverage-ledger.json`: exact per-area geometry digest, interior representative
  point, administrative revision, rights provenance, positive-area overlaps,
  full admin0/admin1 discrepancy geometries for US/Canada/Mexico, and explicit
  unverified source coverage, sizes, object hashes and unpublished status.
  Overlap units are **square degrees**, not physical area or tile bytes.
- `partition-candidates.geojson`: named admin1 polygons intersected with each
  physical parent, with parent/source identities. These are proposals, **not**
  additional published leaves. Candidate unions can have seams and omissions;
  the ledger explicitly requires reconciliation before freezing them.
- `historical-storage-report.json`: the 208 prior polygon measurements, the
  reproducible 15 oversized pairs / 9 oversized individual layers control,
  and a labelled conservative storage simulation. Priority plans link all 15
  historical oversized parents to exact candidate IDs, or explicitly mark missing
  finer regional inputs. It never assigns these bytes
  to the new boundaries or estimates sizes from area fractions.

`groups` contains administrative-jurisdiction (`country-*`), Europe, North
America, EU27 and atlas membership. `sovereign-*` groups are emitted only when
their scoped membership differs from the corresponding jurisdiction selection;
for example Greenland is its own jurisdiction, not a Danish subdivision, while
its separate sovereign association is Denmark. These groups explicitly do not
claim worldwide dependency completeness. Country groups contain the same physical leaves, not country-wide duplicates.
Continent/EU groups nest a country only when all its leaves belong; otherwise
members reference the applicable leaves directly. `resolved_leaves`,
`map_members` and `terrain_members` give deduplicated actual IDs for consumers.
Atlas additionally references the associated overseas leaves outside its two
main continents. Group keys use `country-` to avoid collision with physical
area slugs. A group is a selection specification, not an already-built pack.
Changing boundaries/leaf identities after extraction requires a deliberate
freeze/reconciliation step; candidates are not final installation promises.

## Geographic policy

- EU27 includes all 27 states, Åland and the covered outermost regions, including
  French Guiana, Réunion, Mayotte, Martinique, Guadeloupe and Saint-Martin.
  The Azores, Madeira and Canaries complete the [nine outermost regions](https://www.europarl.europa.eu/factsheets/en/sheet/100/outermost-regions-ors-).
  Sint Maarten, Saint Barthélemy, Netherlands OCTs
  and Greenland are not EU territory. Northern Cyprus and the UN buffer retain
  separate source polygons and are included geographically in EU territory;
  the acquis is suspended in the north. UK sovereign bases are separate and
  outside EU27. This does not claim common governance or service availability.
- Geographical Europe includes the UK with Northern Ireland as a distinct leaf,
  Ireland, EFTA, the Balkans, Eastern Europe, microstates, Svalbard, Jan Mayen,
  Faroe Islands, Channel Islands, Isle of Man, Azores and Madeira. Spain's full
  administrative envelope includes the Canaries and North African enclaves;
  Portugal includes its Atlantic islands. Dependencies are not sovereign states.
- **No longitude cuts**: European Russia uses the explicit named admin1 set in
  `RUSSIA_EUROPE`. This inclusive envelope covers western units plus units
  straddling the Ural Mountains and polar Urals (including Sverdlovsk,
  Chelyabinsk, Kurgan, Khanty-Mansi and Yamalo-Nenets). European Kazakhstan
  uses West Kazakhstan, Atyrau and Aktobe along the Ural River. These envelopes
  intentionally include Asian land, not an invented exact continental divide.
  Turkey, Georgia (including Ajaria), Armenia and Azerbaijan are included whole
  and labelled inclusive transcontinental envelopes. Their continental
  membership is a catalogue inclusion policy, not a physical watershed claim.
- Crimea/Sevastopol are an explicit disputed leaf under the Ukraine selection,
  with the source's de facto RUS administration recorded. They are not dropped
  because the input admin1 records have UA codes within RUS. Other contested
  areas retain Natural Earth's map units; Kosovo and Northern Cyprus are
  separately named, without implying sovereignty recognition. The source
  dataset is generalised and not an authoritative boundary adjudication.
- North America includes 50 US states plus DC; all 13 Canadian subdivisions;
  all 32 Mexican entities (Mexico City named explicitly); Greenland; mainland
  Central America; the Caribbean; Bermuda and offshore map units. Haiti and
  the Dominican Republic are independent leaves and probe tests. Mexico's
  extra `MX-X01~` record is an **offshore minor-islands leaf, not a 33rd state**.
  Puerto Rico, US Virgin Islands and all source US Minor Outlying Islands are
  included, alongside the associated Pacific territories Guam, American Samoa
  and Northern Mariana Islands (not mislabelled geographically North America).
  Alaska/Aleutians preserve both sides of the dateline; Hawaii remains a state.
  `continent` is explicitly a coverage-selection label, not a physical continental
  assertion: Hawaii is administratively in the North America atlas selection
  despite its physical location in Oceania. Likewise Europe selection envelopes
  include whole transcontinental units and Spain's African territories.
- Source map-unit continent labels for remote oceanic islands are retained as
  explicit associated-overseas membership, not silently assigned to Europe.
  Unrelated worldwide overseas dependencies (e.g. Falklands, Bouvet) are outside
  this Europe/North America scope. Generalised coastline omissions, offshore
  rocks and atolls absent from Natural Earth remain **known coverage gaps**.

## Coverage and storage acceptance

`validate` checks geometry hashes, interior points, slug uniqueness and recursive
membership (including unknown references and cycles). `audit_coverage` accepts
an **actual source tile footprint** and explicit probe points, returns exact
missing geometry and per-probe results, and rejects probes outside the boundary.
It cannot infer source availability from a provider name, archive bounds or
bounding box, nor attest to payload integrity. The generated ledger deliberately
has `coverage_complete: false`: no source tile footprints have been supplied.
Extraction must audit layers/zooms independently and attach pinned snapshot,
tile integrity, attribution and final byte evidence before publication.

`storage_fit` takes actual free extents, existing selected partial bytes,
allocation unit, packaging reservation and replacement/update reservation.
It separately reports total-free and conservative contiguous-workspace fit;
fragmentation does not become a format limit. Free extents exclude already
stored partials. The historical simulation uses a 3 GiB empty device, 4 KiB
allocation, 16 MiB illustrative packaging, and space to replace the larger
layer. These are explicit assumptions, **not measured final packaging**. The
3 GiB constraint belongs to the simulated device, not OMNIBIN or PMTiles.

Named country candidates provide useful smaller administrative units in France,
Germany, Spain, Italy, Poland, Norway, Sweden and the Russian envelope; Greenland
also has source admin1 candidates. No candidate is claimed to fit without new
directory measurements using its exact geometry. Alaska and the oversized
Canadian provinces/territories need finer named regional boundary inputs; this
is an explicit remaining blocker, not a hidden grid or proportional byte guess.
Use the extraction owner's directory-only measurement tool against these
GeoJSON files, then reconcile candidate seams/overlap tiles and final wrapped
sizes before replacing the physical leaves. Do not download duplicate continent
archives or publish redundant country archives.

## Local evidence

The initial verified run produced **230 physical boundary areas, 2,219 named
partition candidates, 75 Europe-selection leaves, 140 North-America-selection
leaves, 39 EU27 leaves and 117 selection groups**. Eight positive-area cross-leaf numerical
source overlaps were recorded; the ledger retains them instead of hiding
small discrepancies behind a tolerance. US/Canada/Mexico source admin0 versus
admin1 differences are tiny but nonzero and emitted as exact geometries.

Targeted tests exercise actual pinned geometry, subdivisions, separate Haiti /
Dominican Republic probes, Crimea, Irish border coverage, European Russia /
Kazakhstan, Greenland, the Aleutians across the dateline, holes, changed-source
rejection, geometry digests, memberships, missing-island coverage and storage
fragmentation. Full-source tests skip explicitly if pinned local inputs are
absent; fetch inputs before acceptance. No publication, offline viewer or tile
coverage completion is asserted by this tooling.
