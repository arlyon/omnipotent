# Omnipotent — shared TODO

[File formats and readers](#file-formats-and-readers) · [Sources and collections](#sources-and-collections) · [Access and transfer](#access-and-transfer) · [Atlas](#current-priority-complete-the-offline-atlas) · [Apps and emulation](#after-verified-atlas-delivery)

This is the whole-project backlog. The atlas is the current delivery priority, not the scope of this list. Add new requests by name when they arrive, even if implementation is deferred. Update at each release, handoff or blocker change. Keep per-object evidence in the coverage ledger.

## File formats and readers

Five content families: **articles, publications, maps, media, and data/downloadable assets**. A collection may mix them. Every registry entry is OMNIBIN; that does not mean rewriting every original as an article.

For each format record **import**, **original-byte download**, **offline reading/playback**, **text or metadata search**, **semantic search**, and **redistribution rights** separately. A MIME mapping, sample download or upstream parser is not end-to-end support. Check off only the stated capability, with a real fixture and test. See the [current capability matrix](web/docs/content/formats.mdx) and [full Xberg inventory](assets/data/xberg-formats.json).

### 1. Articles and reference archives

- [x] Structured Wikipedia Parquet and MediaWiki JSONL → OMNIBIN article records. These importers require their specific schemas.
- [ ] Kiwix / OpenZIM (`.zim`): inventory reusable titles; compare preserving the archive for a compatible reader with extracting searchable records. Do not make ZIM the universal container.
- [ ] Offline HTML/XHTML and wiki exports: preserve illustrations, attachments, citations, internal links, redirects, stable source IDs, revisions and cross-collection references. Separate reading from executing active content.
- [ ] Uniform search across formats: batch host-side extraction with Xberg/Kreuzberg, chunking, lexical indexes and embeddings; connect results to the original page, passage, figure or timestamp. Keep originals usable without an encoder.

### 2. Publications, books and research

- [ ] EPUB: real bookshelf, cover, author, chapters, navigation, search and export. Go beyond the sample OPDS feed. Test transfer to a phone and compatible e-reader and reading with the appliance off.
- [ ] PDF: books, journals, technical manuals, datasheets, diagrams and scanned field guides. Preserve pagination, searchable text/OCR, page-linked results and original downloads.
- [ ] Comics and illustrated books: page ordering, spreads, covers and offline reading. Evaluate CBZ/CBR separately from EPUB and PDF; these are candidate containers, not confirmed support.
- [ ] FictionBook (`.fb2`), plain-text books and HTML editions: retain structure and metadata. Verify actual Kindle transfer options rather than promising universal EPUB support.
- [ ] Papers: JATS/NXML, DocBook, LaTeX and Typst with figures, references and links to source PDFs. Track citation import/export separately.

### 3. Maps, overlays, routes and transport

- [x] PMTiles v3 inside OMNIBIN: vector MVT and lossless WebP Terrarium DEM, independently selectable. Continental coverage is tracked below.
- [ ] MBTiles, raster tiles and imagery: distinguish native download, conversion and in-browser rendering. Satellite imagery is not supplied by the current vector or elevation layers.
- [ ] GPX 1.1 tracks, routes and waypoints; KML; GeoJSON and GeoJSON sequences. Import, overlay, search and export to compatible devices.
- [ ] OSM source ingestion: `.osm.pbf`, OSM XML, O5M, OPL, Overpass JSON/XML. Assess history and incremental changes separately (`.osh.pbf`, `.osc`, `.osc.gz`, `.osc.pbf`, `.o5c`).
- [ ] GIS interchange: GeoPackage, Shapefile and sidecars, GeoParquet, spatial SQLite, GeoTIFF and elevation/bathymetry rasters. Evaluate PostGIS as a preparation source, not a device requirement.
- [ ] Transport: GTFS Schedule, GTFS Realtime and GBFS. Preserve validity dates and distinguish snapshots from live information.
- [ ] Routing and external navigation: evaluate OsmAnd OBF, Mapsforge `.map` and OSRM graph products. A rendered map is not a routing engine.
- [x] TICON-4 CSV → named-constituent tide station records and offline Field Notes. No fixed constituent count or name ceiling.

### 4. Audio, video and images

- [ ] Music, audiobooks, podcasts and spoken lessons: MP3, M4A/AAC, WAV and Ogg. Evaluate Opus, FLAC and chaptered M4B. Test metadata, artwork, seeking, resume, download and offline playback.
- [ ] Instructional videos, lectures and films: MP4/M4V, WebM and MPEG. Test container/codec combinations, range seeking, captions, transcripts and original-file fallback.
- [ ] WebVTT captions and candidate SRT import: search transcript text and jump to the matching time. Audio transcription is not video-frame indexing.
- [ ] Photographs, scans, illustrations and SVG diagrams: thumbnails, full-resolution view, OCR where applicable, attribution and attachment to articles, books and manuals.

### 5. Data, downloadable assets and software

- [ ] Personal file collections: preserve names, MIME types, folders, byte hashes and originals. Test private import, offline browsing, download and export without implicit redistribution.
- [ ] Fabrication library: STL, STEP and 3MF for printable parts; GLB and glTF with textures and external buffers. Track preview, dimensions, assembly instructions, BOM and original CAD download separately.
- [ ] Tables and datasets: CSV, TSV, JSON, JSONL/NDJSON, Parquet, SQLite and dBASE. Test schema-aware browsing, filtering, provenance and export beyond the existing specialised importers.
- [ ] Educational packages: Kolibri channels, lessons, exercises and supporting media. Decide what to preserve, convert or hand off; track learner progress privately.
- [x] Selected ONNX and GGUF model collections are published. Safetensors is a host-side weight input, not evidence of browser inference.
- [ ] Model resources: retain external ONNX data, tokenizers, configurations, model cards and notices. Document compatible exports and hardware requirements per runtime.
- [ ] HTML/CSS/JS/WASM apps, native software downloads, game cores, ROMs, BIOS and save files: see S1/S2 below for execution and privacy gates.
- [ ] Software and firmware update files: package, target, sign and verify independently from activation. M14 requires separate authority, consent, A/B slots, boot confirmation and rollback recovery.

### Preparation inventory — all 107 Xberg entries, not a support claim

The [pinned machine-readable catalogue](assets/data/xberg-formats.json) contains the MIME types, aliases, extensions and **371 code/configuration grammars**. These are candidates for the host preparation pipeline, not a promise to build 107 viewers. For each group, test the enabled build, original preservation, extraction quality, search and unsupported-file behaviour. Record individual exceptions in this list rather than marking an entire family supported.

- [ ] **Text and markup (19):** TXT, AsciiDoc, WebVTT captions (.vtt), Markdown, CommonMark, GitHub Flavored Markdown, Markdown Extra, MultiMarkdown, Pandoc Markdown, Quarto, R Markdown, MDX, Djot, Docling DocTags, HTML, XHTML, XML, reStructuredText, Org Mode.
- [ ] **Documents (12):** PDF, DOCX, DOCM, DOTX, DOTM, DOC/DOT, ODT, HWP, HWPX, WordPerfect (WPD/WP/WP5/WP6), RTF, Apple Pages. Never execute embedded macros.
- [ ] **Spreadsheets and slides (18):** ODP, PPTX, PPSX, PPTM, POTX, POTM, PPT/POT/PPS, XLSX, XLTX, XLS/XLT/XLA, XLSM, XLSB, XLAM, XLTM, ODS, FODG, Apple Numbers and Apple Keynote (.key).
- [ ] **Data and geography (11):** DBF, SQLite/SQLite3/DB, GeoPackage (GPKG/GPKX), CSV, TSV, JSON, GeoJSON, JSONL/NDJSON, YAML/YML, TOML, KML.
- [ ] **Images and scans (20):** BMP, GIF, JPEG, PNG, TIFF, WebP, JPEG 2000 containers (JP2/JPG2) and codestreams (J2C/J2K/JPC), JBIG2, HEIC, HEICS, HEIF/HIF, HEIFS, AVIF, AVCS, PNM, PBM, PGM, PPM, SVG.
- [ ] **Books and research (13):** CSL JSON citations, EPUB, BibTeX / BibLaTeX (.bib), RIS, PubMed/MEDLINE NBIB, EndNote XML, FictionBook, OPML, DocBook, JATS, Jupyter notebooks, LaTeX, Typst. Treat notebook code as data.
- [ ] **Mail (3):** EML, MSG and PST. Preserve threads and attachments; private by default.
- [ ] **Archives (4):** ZIP, TAR, Gzip/GZ/TGZ and 7-Zip. Distinguish preserving an archive from safely indexing its contents.
- [ ] **Audio and video (6):** MP3/MPGA, M4A/AAC, WAV, WebM, MP4/MPG4/MP4V/M4V, MPEG/MPG/MPE/M1V/M2V.
- [ ] **Code and configuration (1):** source code extraction. Track the 371 language entries in the linked registry individually by grammar ID; verify which grammars are actually enabled.

## Sources and collections

These are separate from file types. Work one vertical through acquisition, rights, packaging, search, offline use and updates before expanding. Named examples from the Prepper Disk comparison are evaluation targets, not licences or commitments to copy a catalogue.

- [ ] **M12 Wikipedia:** 20 disjoint shards, Critical and Rest for each of ten subjects. Preserve identifiers, attribution, images and crosslinks; publish subject, Critical and Complete packs by reference. Test cross-shard search and incremental updates.
- [ ] **Field essentials and routes:** water, sanitation, shelters, huts, campsites, first aid, defibrillators, accessibility, national park maps, hiking, cycling, climbing, ski and paddling routes.
- [ ] **Gazetteers and infrastructure:** GeoNames, Overture, OpenAddresses, postcodes, multilingual names, POIs, public facilities, survey points, power, charging and communications.
- [ ] **Transport and maritime:** stops, services, timetables, rail, ferries, OurAirports, harbours, seamarks, lighthouses, tides and coastal references.
- [ ] **Practical knowledge:** Appropedia, selected completed Wikibooks, iFixit, repair and service manuals, engineering references, Stack Exchange, how-to and survival guides, emergency preparedness and food production.
- [ ] **Medicine and science:** medical wikis, first aid, MedlinePlus, DailyMed, PubMed Central, Europe PMC, arXiv, OpenAlex and open-access journal collections. Preserve review dates and distinguish references from medical advice.
- [ ] **Environment and specialist atlases:** rivers, watersheds, climate, soils, geology, hazards, ecology, natural history, species, protected areas, astronomy and night sky. Later geographic expansion: Oceania, Asia, Africa and world selections.
- [ ] **Books and education:** Project Gutenberg, Standard Ebooks, Open Library, fiction, nonfiction, comics, children's books, Kolibri, classroom lessons, talks and instructional media.
- [ ] **Communications and utilities:** amateur radio repeater directories, Morse tools and multilingual emergency phrasebooks. Check dataset terms and offline functionality independently.
- [ ] **Personal and fabrication collections:** private manuals, family archives, reference designs, printable replacement parts, electronics and repair kits.

## Access and transfer

- [ ] **Reader catalogues:** replace the hardcoded OPDS 2.0 sample with acquisition feeds from installed publications. Evaluate OPDS 1.2 compatibility separately. Test real reader clients and the download-then-power-off journey.
- [ ] **Native file delivery:** HTTP GET/HEAD, validators and byte ranges for originals and seeking, read-only WebDAV, microSD loading and user-provided USB storage. Verify each separately from registry downloads.
- [ ] **Source updates:** RSS, Atom and OAI-PMH harvesting where supported; source-specific snapshots and deltas. Preserve licences, versions and stable source identity.
- [ ] **Local access:** distinguish Wi-Fi HTTP/HTTPS, Bluetooth LE GATT for small requests, LoRa messaging and optional mDNS/DNS-SD discovery. Automatic nearby discovery stays deferred.
- [ ] **Discovery across formats:** expose actual read, download, play, search, map and execution capabilities in Settings, CLI, MCP and OpenAPI. Keep content type, subject, geography, source and transport separate.

## Current priority: complete the offline atlas

## Current priority: complete the offline atlas

**Checkpoint: 2026-12-31 · [Central sequence 14](https://registry.omnipotent.arlyon.dev/index.json)**

**One public change only: 14 → 15.** The current subdivision catalogue stays live until its complete replacement is ready. Do not publish the earlier signed subdivision candidate or resume its queues. Preserve the existing non-map releases and immutable history. The replacement uses one inline `index.json` with no pagination, two layers for each of 75 national coverage groups and 12 metadata-only selections. No state, department, island subdivision or size-based split.

### Decisions and access

- [x] **Central signing:** sequence 13 signed and validated with Central’s original key, independent from Studio. Use the existing 1Password document for later batches.
- [x] **Git signing:** normal signing restored. Keep signing enabled.
- [x] **Scratch storage:** only disposable local range-cache blocks may be removed after their corresponding releases pass public verification, under the cache lock. Preserve native archives, signed objects, receipts, source pins and all remote history.

### In progress and next

- [x] Move `target/bulk.py` orchestration into `map_extract.py extract` (`71dad98`): checked plans, work order, receipt reuse, storage reserve, transfer journal and bounded retries for interrupted streams and DNS outages.
- [ ] Benchmark cold UK extraction, then extract the 75 national map and terrain pairs. Reuse verified pinned source ranges, not the superseded subdivision outputs. Preserve the Rockall gap disclosure at z5–12.
- [ ] Verify rights, attribution, hashes and coverage for every national archive. Wrap payloads in OMNIBIN and review digest-pinned withdrawals. Require a single conditional index write; never publish partial selections or duplicate aggregate archives.
- [x] Verify local signed Alaska antimeridian and Haiti–Dominican Republic extracts against native tiles on desktop and touch. These tests do not establish public availability.
- [ ] Test Canada → North America incremental planning. Check dense, rural, island and large-country installs, fragmented storage and updates against production releases.
- [ ] Verify desktop, touch and Studio at full catalogue scale, including many installed layers, queue control, offline reboot, signatures and peer-only transfer. Distinguish emulator evidence from physical hardware.
- [ ] Run final checks and deployment: signed commits, push, CI, Vercel, registry Worker and both domains. Reconcile every public object and coverage claim; require zero missing releases. Report measured cost, performance, limitations and recovery steps.

### Verified milestones

- [x] M9: migrate eight existing releases to sequence 10 under the original publisher; verify all eight objects and proofs and historical-client upgrade.
- [x] M10: prove sparse 256 MiB R2 publication, interruption/resume, stale-writer protection and index-last switching. Exercise the 2,158-release local control and 1,898-entry durable queue.
- [x] Studio: separate 1Password demo identity, three unchanged guides, signature checks and persistent installation.
- [x] M11 pilot: sequence 11, Saint Martin and Sint Maarten, offline cross-border rendering and two-hop peer transfer.
- [x] Sequence 12: verify all 172 public objects and proofs. Coverage ledger matched 124 atlas layers and 40 packs.
- [x] Sequence 13: verify all 357 objects and proofs, and an empty repeat diff. The ledger matched 302 atlas layers and 47 packs; 1,809 atlas releases still missing at that checkpoint. Studio installed Malta, London and Islington and rebooted offline.

- [x] Sequence 14: all 919 objects and proofs, 64 pages and 15,594,849,825 payload bytes verified; repeat diff empty. Ledger matched 428 pairs and 55 packs; **1,247 atlas releases still missing**.

[Extraction and partitioning](docs/atlas-extraction.md) · [Operations and recovery](docs/atlas-operations.md) · [Viewer](docs/atlas-viewer.md)

## After verified atlas delivery

- [ ] S1: agree the application security design before implementation. Then deliver isolated offline tools, generic downloads, launcher, private state and licensed examples.
- [ ] S2: after S1 infrastructure and separate rights review, deliver RetroArch downloads, browser emulation, controls and persistent saves. Keep personal ROMs, BIOS and saves private.

Report each stretch separately. The format and source backlogs above remain visible while deferred. IDrive migration is also deferred.
