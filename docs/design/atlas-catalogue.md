# Geographic catalogue and pack navigation

## User journey

Open **Settings → Collections → Browse → Places & packs**. Find a place using publisher-provided geography, then explore country, continent or cross-border packs through their ordinary nested membership. Geography strings are facets, not an inferred administrative hierarchy. No country list or ID naming convention is embedded in the UI.

Choose maps plus terrain, maps only or terrain only. Select individual records or review a whole pack. The device's existing installation planner resolves trusted members, deduplicates overlapping packs and computes incremental transfer and storage. A layer-specific selection is replanned using those resolved leaves; it never introduces publisher trust or installs an encoder. Missing or blocked members remain visible. Layer filtering waits until sources are resolved, or the user explicitly reviews available members only. Impossible plans cannot be enqueued.

Installed, queued, partial-download and available records remain discoverable even when ordinary Browse omits them. Pack status aggregates unique member leaves and distinguishes incomplete installations and missing/cyclic membership. Archive extent diagrams are not polygon coverage claims. Zoom ranges are reported as supplied; unknown dates and rights remain explicitly unknown. Terrain alone is not advertised as a basemap.

Navigation, selection, layer and pagination remain mounted when changing catalogue destinations or visiting other Settings sections. Geography results use 24-record pages to bound rendered cards without limiting catalogue size. The existing Downloads surface remains responsible for pinned queue entries, pause, retry, cancel, reorder and restart persistence.

## Integration contract

- No generated APIs or MapView code are changed.
- M9's optional `summary.geography` and `summary.subjects` string arrays are consumed through a small structural summary type until the schema owner regenerates the API. Subjects remain independent from geography. Ordinary subject filtering currently uses the existing `tag` search request field; confirm its mapping to subjects when integrating M9.
- Both vector and terrain leaves have kind `map`. Layer selection uses payload-derived `map.render` and `map.elevation` capabilities, not collection IDs. This follows the metadata owner's agreed contract. Pack kind remains `pack`.
- Country, continent and cross-border hierarchy requires actual published nested packs and their trusted leaf sources. This UI does not generate a parallel map catalogue, synthesize missing leaves or infer exact geographic coverage from bounds.
- Source dates, licences, actual archive bytes, zoom ranges and bounds come from catalogue summaries. Polygon verification, atlas publication, and M9 signed migration are separate integration gates.

## Local validation evidence

Worktree: `.wt/atlas-catalogue`, baseline `74ee9bc`; initial status clean. No publication, cloud writes, production signing or deployment performed. Dependencies were copied with `cp -a --reflink=auto` from the approved sibling; no package installation.

- `npm run check`: zero errors and warnings.
- `npm test`: 68 tests passed, including six coverage projection tests.
- `npm run build`: passed. Static manifest dependency accounting retains existing journey ceilings; ordinary Catalogue measures 55.18 KiB gzip, Places 59.76 KiB. The explicit lazy geographic journey adds approximately 4.58 KiB and has an approved 64 KiB ceiling. Existing 56 KiB ceilings are unchanged. Caller Settings dependencies are charged even when the child has no static import of Settings.
- `npm run build:workbench`: passed. Generated tracked/untracked Workbench outputs were restored/removed, not committed.
- `tests/collections.browser.cjs`: passed desktop and touch/reduced-motion with a 1,000-record deterministic catalogue, optional M9 geography/subjects fixtures, 24 rendered cards, layer filtering, preserved pagination, and rejection of an impossible allocation. Final isolated rerun passed.
- `tests/catalogue.browser.cjs`: passed desktop and touch during implementation using real disposable signed cross-publisher map leaves and nested packs. Exercises pack drilldown, layer review, exported OMNIBIN, queue reorder/reboot and verified installation. Two leaf object requests, not continent-sized downloads. Final post-resume rerun timed out after 70 seconds with an HTTP broken-pipe message; it is not claimed as a fresh pass. Uses approved sibling `download-queue/target` binaries because the main checkout's older packer lacks `--manifest`.
- `tests/device.browser.cjs`: passed local WASM/signed install, power loss, reboot, reload and USB supply in the earlier combined run.
- `studies/sections/device/next/device.browser.cjs`: earlier combined invocation exceeded its 300-second tool limit before a pass result. Outstanding integration validation; no success claim.

All browser invocations used Playwright's isolated temporary profiles/contexts inside a systemd scope with `MemoryMax=1800M` (1,887,436,800 bytes) and `MemorySwapMax=0`. Measured isolated catalogue peak on the passing run: 494,067,712 bytes; swap peak zero. Measured 1,000-record collections run: 455,446,528 bytes; swap peak zero. Final timed-out catalogue rerun: 563,552,256 bytes; swap peak zero. The earlier combined integration scope reached approximately 1.03 GB, swap zero. These are fixture/browser workload measurements, not full atlas capacity or physical hardware evidence.

Screenshots were inspected on desktop and touch; local evidence is in `/tmp/atlas-catalogue-evidence/` (not committed). Fixture extents have zero-size bounds and unknown dates, correctly shown without invented data. Production Europe/North America geography, adjacent real archives, signed M9 metadata and physical constrained-device storage remain integration work.
