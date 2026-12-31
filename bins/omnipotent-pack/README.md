# pack

Pull data from upstread sources and run embeddings for them.

## Workflow

extract -> merge -> finalize

`omnipotent-pack wikipedia --shards 0..1 --output en-000 --device cuda --truncate 256`

`--truncate N` keeps the first 256–768 FP32 dimensions in a new worker. Omit it to retain all 768. At 256, the vector payload drops from 3,072 to 1,024 bytes per passage. Inference still uses the full model; finalization still normalizes the first 256 dimensions. Discarded dimensions cannot be recovered without re-embedding.

Resume an interrupted embedding stage with `omnipotent-pack embed --output en-000 --device cuda`. Width is saved at creation. Merge only workers with matching profiles, including width. Existing full-width workers remain supported; older packers cannot open truncated workers.

`wikipedia` and `embed` accept `--batch-tokens N` (384–32768; default 2048). Each batch must satisfy both `--batch-size` and `passage count × longest input length <= N`. Higher limits can use considerably more RAM or VRAM. Resume with a lower limit after an allocation error; previously committed embeddings are retained.

The final timing line covers only this invocation. `sort_ms` includes scanning pending descriptors, `read_ms` includes batch planning and token reads, `inputs_ms` covers input preparation, `forward_ms` includes backend transfers and synchronization, `pooling_ms` includes normalization, and `commit_ms` covers storing each batch. These are host wall times, not GPU event timings.

### Local Vulkan inference

Build the opt-in FP32 text backend and check the actual GPU against the CPU reference before a long run. `$MODEL_DIR` must point to the pinned EmbeddingGemma 2 snapshot. `auto` retains its existing CUDA/CPU behavior; `--device vulkan` requires a hardware Vulkan adapter and never falls back to CPU inference.

```sh
cargo build --locked --release --no-default-features -p omnipotent-pack -p omnipotent-embed --features vulkan --bin omnipotent-pack --example check_vulkan
target/release/examples/check_vulkan "$MODEL_DIR"
target/release/omnipotent-pack mediawiki --input selected.jsonl --output books-worker --model-dir "$MODEL_DIR" --device vulkan --batch-tokens 384 --batch-size 16
```

Use `embed` with the same device and batch flags to resume a prepared worker. Vulkan uses GPU projections, normalization, rotation, attention and gates; token gathers and final pooling run on the host. Limit Vulkan batches to 2,048 tokens or fewer. Start at 384 on a shared desktop GPU; large submissions can trigger driver resets. The hardware check covers packed and single-sequence inputs, including the 384-token boundary, at 256 and 768 dimensions (cosine threshold 0.9999).

## Output

Legacy workers produce standalone OMNIPQ8 bundles. Compressed Hybrid 128 workers produce OMNIBIN v1 collections with the same integer PQ8 search prefix. A worker database is staging data, not a mountable bundle.

```sh
pack=target/release/omnipotent-pack
$pack wikipedia --input range.parquet --model-dir model --truncate 256 --hybrid-dictionary wiki.dict --prepare-only --output range-v3
$pack embed --output range-v3 --model-dir model --device cuda
$pack verify-worker --input range-v3
$pack finalize --input range-v3 --output range.bin
$pack index --input range.bin --bench
```

Use a trained Zstd dictionary (at most 1 MiB). Preparation stores it once per worker and compresses each article in an independent checksummed frame. Only embedding is resumable. `merge` requires matching embedding profiles and identical dictionaries, and rejects mixing grouped and legacy workers. Use distinct output paths. Finalization validates the worker and copies the compressed frames without recompressing them. To assemble several compatible v3 workers, repeat `--input` on `finalize` instead of merging first: `finalize --input a.worker --input b.worker --output preview.bin`. The inputs are checked in the given order; the first copy of a repeated article wins and its later copies' passage rows are omitted. Scratch columns are temporary and the only release artifact is the bundle.

The OMNIBIN v1 file starts with a 4 KiB envelope and the search prefix. Each search row then has a 12-byte group descriptor (document, first span, span count). A table of relative 64-bit boundaries addresses the compressed frames, followed by the global 12-byte span array (node, start, end) and the dictionary. `omnipotent_pack::grouped::Reader` reads locators without decompressing any article; `article` decodes only the requested record. `omnipotent_format::v1::Layout` provides the checked offsets without a decoder. The `shard` and `recode` fixture commands require standalone OMNIPQ8 bundles, not OMNIBIN collections.

## Wikibooks and Appropedia

Run from the repository root with Python 3.10+ and the local model revision used by `omnipotent-embed` in `$MODEL_DIR`. Use fresh paths. These examples fetch **samples**, not the entire library.

```sh
cargo build --release --locked -p omnipotent-pack --bin omnipotent-pack --example search_snapshot
pack=target/release/omnipotent-pack
python3 -B bins/omnipotent-pack/mediawiki.py wikibooks:en books.jsonl --limit 3
python3 -B bins/omnipotent-pack/mediawiki.py appropedia appro.jsonl --title 'Rainwater harvesting' --title 'Basic rainwater collection calculations'
for name in books appro; do
  "$pack" mediawiki --input "$name.jsonl" --output "$name-worker" --model-dir "$MODEL_DIR" --device cpu
  "$pack" finalize --input "$name-worker" --output "$name.bin"
done
target/release/examples/search_snapshot "$MODEL_DIR" 'airway first aid' books.bin appro.bin
```

The collector checks the curated 30 English [Completed books](https://en.wikibooks.org/wiki/Category:Completed_books) page IDs, then enumerates each selected root and its non-redirect title subpages, skipping print compilations. `--book 126301` selects First Aid; `--title` bypasses category selection for an explicit title. Without `--limit`, `--book` or `--title`, Wikibooks processes all 30 selections and Appropedia enumerates English-marked main-namespace non-redirect pages. These are long network jobs; check the upstream access policies before bulk use. Each request is paced. On failure, repeat the same command with `--resume` to reuse complete rows in the `.partial` file. Start a new snapshot if the selection changed. The saved JSONL is the reproducible input; live pages and transcluded templates can change. `--prepare-only` on the Rust importer allows later `embed` as above.

This is a **local review** pipeline. Page IDs, revision links, contributor attribution and site-default rights are retained. Check [Wikibooks](https://en.wikibooks.org/wiki/Wikibooks:Copyrights) and [Appropedia](https://www.appropedia.org/Appropedia:Copyrights) exceptions per revision before redistribution. Extracted text omits tables, figures and media and may lose meaning. It is not reviewed medical guidance. The search example is limited to 256 MiB per standalone OMNIPQ8 file and returns the best passage's article per file.

## Hugging Face model collections

`huggingface` resolves a public model repository to a single commit. Preview the selected files with `--dry-run` in place of `--output`. With no filters it packs the entire repository, including every weight variant. Repeat `--include` and `--exclude` to match full repository paths (`*` crosses `/`, `?` matches one character). Model cards, licences and notices are kept unless explicitly excluded. Check redistribution rights before staging.

```sh
pack=target/release/omnipotent-pack
"$pack" huggingface --repo onnx-community/embeddinggemma-2-ONNX \
  --revision daa72c51243991dfcaf9f9137d2c573d8f7790c0 --id embeddinggemma-2 \
  --include onnx/model_q4.onnx_data --include tokenizer.json --include tokenizer_config.json \
  --output embeddinggemma.bin
"$pack" geo catalog embeddinggemma.bin
```

The output is one OMNIBIN v1 model collection with repository and revision provenance. Each selected file is an unmodified native resource. Paths are identities, never local extraction instructions. Downloads check byte lengths and LFS SHA-256 when supplied. A failed conversion does not publish an incomplete bundle. Stage with the same ID used when packing.

## Descriptions, licences and portable packs

`registry inspect --input FILE` prints the local ID, size, manifest metadata, content types, capabilities and references without reading bulk map tiles or article frames. This is inspection, not signature verification. `registry stage` requires a manifest. For native maps or an article build without one, supply `--manifest manifest.json` at staging; the packer embeds that `Manifest` in the object before hashing it. A replacement must preserve identity, kind and existing licence records. Use the `manifest` object below, with the collection's own kind, tags and provenance. A licence record has an `identifier`, optional `name`, `url` and `attribution`. Preserve resource-specific rights; an empty list means unknown, not free to redistribute. Metadata cannot substitute for permission to publish.

The current signed release schema has no top-level `model_tag`. For indexed
articles, the manifest may include `"search": {"embedding_model": "org/model",
"revision": "exact-indexing-revision"}`. Copy these two values from the actual
build worker's `profile.model` (`model@revision`) and retain its asset hashes and
build provenance with the release inputs. Never infer a revision from the compact
binary tag or copy an inference package revision. `registry stage --manifest`
is the canonical point for embedding this identity before hashing: inspection
requires its full `model@revision` hash to equal the embedded index's compact
identifier, and installation compares the entire signed summary with the embedded
manifest. A hash check establishes consistency, not independent provenance; the
publisher must verify the worker inputs. Legacy indexes with no recoverable full
identity omit `search`; they remain readable and installable. Resource-only
collections must omit it, including collections that *provide* model encoders.

Manifests also accept open `subjects` and `geography` string arrays, separate from
`kind`, `tags`, derived `contents` and `capabilities`. Use stable publisher-defined
identifiers (including for software and firmware content types), not a closed
platform vocabulary. Localised labels are presentation data, not alternate IDs.
The optional metadata extension preserves OMNIBIN version 1 and byte-identical
encoding of manifests without the extension.

Installation, updates, reading by article ID and permitted redistribution do not
require a matching selected encoder. Semantic queries search matching indexes and
return `omitted` entries with collection identity and `incompatible_encoder` for
other indexes; choose or install a compatible encoder explicitly to search them,
without downloading unchanged content again. Integrity and signed embedded
metadata checks remain mandatory. Rewriting signed release JSON requires a new
signature and coordinated catalogue migration; never rewrite immutable history.


A pack is an OMNIBIN with a single reference-list resource. To publish a personal selection, export it from Settings or save this example as `selection.json` (replace the member with a real publisher key and ID):

```json
{
  "manifest": {
    "id":"expedition", "title":"Expedition", "kind":"pack", "tags":["travel"],
    "creator":"Local curator", "description":"My offline selection",
    "provenance":{"language":"en","licenses":[],"extra":{}}
  },
  "members":[{"publisher":"e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe","id":"edinburgh-map"}]
}
```

```sh
"$pack" pack --input selection.json --output expedition.omnibin
"$pack" registry inspect --input expedition.omnibin
"$pack" registry stage --root ./public --key "$SIGNING_KEY" --id expedition --input expedition.omnibin
```

The curator signs membership, not the referenced objects. A member is a publisher key plus stable ID, never a URL, dependency or generation constraint. Members can themselves be packs from other configured sources. No member payloads are copied. Serve `objects/` and `pages/` before updating `index.json`; page names are content-addressed and authenticated by the signed root. Retain pages used by snapshots you still serve. Small indexes are inline. The discovery root fits the 16 KiB transport buffer. Streamed pages start at that target and grow when necessary to fit the signed directory, subject to the structured-record budget. If the directory cannot fit, staging fails rather than truncating the catalogue.

## Signed static registry and firmware sync

`registry` is separate from the disposable search cache (`index`) and the unsigned geo experiment. **One immutable OMNIBIN v1 object per collection generation.** `registry stage` wraps native PMTiles archives without altering their bytes. For 512px Terrarium DEMs specify `--terrarium`. Resource directories have no model tag. Only semantic queries require a matching embedding model. Publish complete signed snapshots, never raw PMTiles entries.

For multiple changes use `registry stage --root ./public --key "$SIGNING_KEY" --batch inputs/batch.json`. The file is an array of the same per-release inputs; paths resolve relative to that file:

```json
[
  {"id":"coast-map","input":"coast-map.pmtiles","manifest":"map.json"},
  {"id":"coast-terrain","input":"coast-terrain.pmtiles","terrarium":true,"manifest":"terrain.json"}
]
```

When using a secret manager, pipe the signing document directly to `--key -` instead of writing it to disk. The input must be Ed25519 PKCS#8 DER. Keep the batch file separate. Do not supply the key as an argument, log it, or place it under the public root.

A batch produces one sequence and one generation per changed identity. An empty batch or repeated identity is invalid. Unchanged rows retain their proofs; a no-change rerun retains the exact root. Local objects may already be materialised when a later input fails, but no root is switched until the entire batch and its history verify. Retry the same inputs after interruption; never overwrite conflicting history.

For tides, download [TICON-4 CSV](https://www.seanoe.org/data/00980/109129/data/122848.csv) (Hart-Davis, Dettmering & Seitz, 2025, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). Run `omnipotent-pack tides --input 122848.csv --output tides.bin`, then stage `tides.bin` as `tides-global`. The converter retains all 50 constituents, quantized to mm and centidegrees, and source, gauge type, quality, datum and record dates. Field Notes reads a local copy of the verified installed object at `assets/data/tides-global.bin`. Nearest gauge does not imply local validity. Estimates use the supported short-period terms only; not for navigation.

```sh
pack=target/release/omnipotent-pack
"$pack" registry stage --root ./public --key "$SIGNING_KEY" --id wikibooks-en --input books.bin
"$pack" registry stage --root ./public --key "$SIGNING_KEY" --id appropedia-en --input appro.bin
python3 -m http.server 8080 --bind 127.0.0.1 --directory ./public
```

Use a private, backed-up Ed25519 PKCS#8 DER key **outside** the public tree. Stage is local only. For a static mirror copy `objects/sha256/<first-two-hex>/<sha256>` first, then `collections/<id>/releases/<generation>.json` (immutable signed snapshot), then replace `index.json` last. Never publish the key, temporary files, or writer lock. Keep the prior snapshots and objects; this implementation does not delete them. Re-staging identical current content is a no-op. Each signed entry contains a byte length, SHA-256, format and optional model tag. The signature covers `omnipotent-index-v1` followed by LF and compact `Index` JSON in the declared field order. Publisher is the lowercase hex Ed25519 public key. Provision the pin through a trusted channel, not from a downloaded index.

Example `watch.json` (substitute the publisher printed by your local stage):

```json
{
  "indexes": [{"url":"http://127.0.0.1:8080","publisher":"<public-key-hex>"}],
  "subscriptions": [{"publisher":"<public-key-hex>","id":"wikibooks-en"}]
}
```

```sh
"$pack" registry sync --config watch.json --store ./device
"$pack" registry sync --config watch.json --store ./device --apply
```

The first command only discovers updates and caches signed indexes/ETags. `--apply` streams selected objects, resumes `.part` files via exact HTTP 206 ranges, re-reads and verifies stored bytes, then activates the new digest in the alternate checksummed slot. Use a range-capable static server for resume. The host accepts HTTPS or loopback HTTP. Mirror selection uses the highest advertised generation for the same key and collection ID. Optional `pinned` selects only that generation when advertised; automatic downgrade is refused. Removal from a feed never deletes local data. The cache and active slots require trusted local storage.

### Staging without a full local mirror

**The public registry is one signed `index.json` listing every collection inline, and the complete OMNIBIN objects at their canonical URLs.** You can serve the files directly from an ordinary range-capable HTTPS server. A device can also serve a registry. Neither an object store nor an edge service is part of the protocol.

To update your own existing registry, start in a fresh directory with the current `index.json`. Only when upgrading a historical paged snapshot, also fetch each `pages/<digest>.json` referenced by that root. No historical payloads, previous release snapshots, or other files are needed. `registry stage` checks the publisher against your signing key and verifies referenced pages before writing. Start with a trusted, current snapshot: a valid signature alone does not establish freshness.

```sh
mkdir delta
curl -fsS "$REGISTRY/index.json" -o delta/index.json
# For a paged index, also copy its referenced pages into delta/pages/ before staging.
"$pack" registry stage --root delta --key "$SIGNING_KEY" --id france-map \
  --input france-map.omnibin --manifest france-map.json
```

`delta/index.json` is a new **complete catalogue**, not a patch. Only the new objects and release records need to be present locally. Publish new objects and signed history before replacing the remote root. Check that the remote root has not changed, preserve unchanged remote files and never use a sync mode that deletes files missing locally. A sparse directory is **not** a standalone mirror. After verifying publication, start the next batch from the new metadata; you need not retain the payloads locally.

[Central's reference deployment](../../deploy/registry/README.md) automates metadata checkout, diffing and publication for one hosting setup. Its storage layout and deployment commands do not define how other registries work.

### Offline redistribution (host CLI)

`registry stage` signs the release and the serving `index.json` separately. Upload objects before publishing the index. Add `"redistributable": true` to the staging manifest only if the recorded licences permit redistribution. Without that permission, nodes will not re-serve the release. Every hop preserves the original publisher signature. In `watch.json`, `indexes[].publisher` pins the serving index key; `subscriptions[].publisher` pins the original publisher independently.

```json
{
  "indexes": [{"url":"http://127.0.0.1:8080","publisher":"<node-public-key-hex>"}],
  "subscriptions": [{"publisher":"<original-publisher-key-hex>","id":"wikibooks-en"}]
}
```

```sh
"$pack" registry sync --config watch.json --store ./device --apply
"$pack" registry mirror --store ./device --root ./replica --key "$NODE_KEY"
```

Use a dedicated public directory separate from the private store, with the node's PKCS#8 key outside both. Serve `index.json` and `objects/sha256/` over HTTPS or loopback HTTP. Offline mirror export checks active slots, publisher proofs, lengths and digests. Unchanged snapshots keep their sequence. Old immutable objects are retained.

The S31 `sync` feature reads `OMNIPOTENT_SYNC_CONFIG` at compile time (the JSON itself, not a path). Use one to three private LAN `http://IPv4:port` mirrors with signed roots up to 4096 bytes and Content-Length, and at most 32 subscriptions. `cargo build --locked --release --features sync` from `firmware/esp32s31` uses existing Wi-Fi configuration. The task checks every 15 minutes, caches ETags in RAM and reports new advertisements over serial. It does not automatically write flash or an SD card. The shared `omnipotent-sync` transaction accepts a fresh connected `Lan` socket and a board-specific `Store`; the production S31 writable store and direct cloud TLS transport are not wired yet. `cargo test --locked -p omnipotent-sync -p omnipotent-pack --test firmware --test registry` exercises embedded transport, interruption, signatures, generations and pointer recovery without a board.

## Atlas extraction

For pinned polygon-based full-detail PMTiles sizing, resumable extraction, source notices and complete native-byte verification, use [`map_extract.py`](map_extract.py) and the [production extraction guide](../../docs/atlas-extraction.md). Inputs are WGS84 GeoJSON FeatureCollections with stable slug IDs; outputs are independent `<slug>-map` and `<slug>-terrain` staging archives with verification receipts. Native PMTiles must be wrapped as resources in OMNIBIN before any registry entry is advertised. The extraction workflow does not sign or upload.

## Geo and native Protomaps

Use the `places.csv`, `places.geojson` and `firenze.pmtiles` inputs in [the Florence walkthrough](../../verification/geo.md). These are local immutable files. Retain © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright) and the applicable basemap notices. No map is required to search coordinates.

```sh
gen=$(sha256sum places.geojson | cut -d' ' -f1)
"$pack" geo build places.csv places.geo --generation "$gen"
"$pack" geo near places.geo --generation "$gen" --at geo:43.7731,11.2560 --metres 5000
"$pack" geo viewport places.geo --generation "$gen" --bbox 11.22 43.74 11.29 43.79
"$pack" geo map firenze.pmtiles --at geo:43.7800010,11.2500000 --output florence.mvt
"$pack" geo catalog books.bin appro.bin places.geojson places.geo firenze.pmtiles > index.json
```

`geo build` accepts headerless `document_id,latitude,longitude` in WGS84. Use **one primary point per generation-local document ID**, never passage IDs. Supply the SHA-256 of the exact parent artifact, not the sidecar. The builder trusts the supplied ID mapping. Points are stored as signed E7 integers (latitude first), sorted in Hilbert order. Reader: `omnipotent_index::geo::Spatial` over async read/seek. `near` returns at most ten nearest results in metres; `viewport` streams inclusive matches in tree order. `geo:` links use decimal latitude,longitude without altitude or parameters. Bboxes use west,south,east,north, wrapping at the date line when west > east.

`geo map` without `--at` prints coverage. With multiple archives, the highest available zoom up to `--zoom` wins, breaking ties in argument order. Missing tiles fall back; corrupt blocks fail. Supports raw/gzip PMTiles v3 MVT, up to four directory levels and 8 MiB per encoded or decoded block. This extracts native vector tiles, not rendered images. `geo catalog` streams SHA-256 over local files, inspects headers, requires a matching parent for each `.geo`, and uses relative basenames (keep files beside `index.json`). It does not authenticate files or clear publication rights. No upload is performed.

## Ten-bundle routing benchmark

From the repository root, with a standalone OMNIPQ8 `wikipedia.bin` using 64-bit article boundaries. Header byte 30 must be 8. Regenerate older bundles and derived caches before running the current reader.

```sh
cargo build --release --locked --no-default-features -p omnipotent-pack
pack=target/release/omnipotent-pack
$pack shard --input wikipedia.bin --output shards --count 10
$pack index --input shards/*.bin --ram-kib 2048 --output catalog.idx --bench --fixture catalog.bin
$pack index --input shards/*.bin --ram-kib 2048 --verify catalog.idx
$pack index --input shards/*.bin --ram-kib 256 --bench --roots 32 --lists 64 --scan-bytes 8388608 --block-bytes 512 --mbps 20 --seek-us 500
```

Use new output paths. `shard` is an offline fixture generator: it groups complete articles, reuses the integer vectors, trains independent residual codebooks and lays out eight groups of eight leaf lists per shard. Each needs at least 256 rows. It materializes the input on the host. Existing OMNIPQ8 files also mount, but consecutive groups of eight centroids need not be semantically related without this preparation.

`index` mounts ordered, immutable sources (up to 32). It rejects mixed model tags. `--ram-kib` includes a fixed 224 KiB algorithm workspace allowance; the rest is divided into equal cache slots. Platform stacks, file buffers and benchmark ground truth are separate. Each slot must hold the OMNIPQ8 directory and one root per page. It then caches fine centroids, tiled codebooks and the rest of the search prefix in file order; misses read from the original bundle. `--output` serializes the populated slots. `--verify` rebuilds and compares those bytes, not the uncached article data. This is a disposable cache, not an archive. Keep source order stable; remount a changed source before searching.

To compare shared and independent codebooks, reuse the same input shards. `recode` preserves centroids, row order, vectors and article data. It trains a common quantizer on a reservoir of up to 32,768 residuals, or accepts `--codebook wikipedia.bin` to reuse a compatible donor's words. Each output remains standalone. Fully cached identical books share a query table across consecutive selected slots after byte comparison at mount time. Uncached books are evaluated separately.

```sh
$pack recode --input shards/*.bin --output pooled
$pack index --input pooled/*.bin --bench --ram-kib 2048 --shortlist 128 --fixture pooled128.bin
```

`--bench` uses 32 synthetic paired-passage queries. It compares global candidate selection (`--shortlist` 10–256, default 100) and top-10 reranking against both flat PQ and exhaustive INT8 cosine ranks. It needs at least 100 rows and at most 1,024 total lists, and materializes search prefixes (max 64 MiB each). `--scan-bytes` limits PQ codes only. Simulated storage time charges rounded blocks and noncontiguous reads, not CPU time or actual SD latency. The engine uses `embedded-io-async` with 64-bit seeks. For uncached file-backed PQ reads, `--block-bytes` (up to 4096), `--mbps` and `--seek-us` also guide the physical read plan: round to sectors, then combine nearby lists within an 8 KiB page if the gap costs no more to transfer than a seek. Padding and gaps are never scored. These parameters describe a hypothetical device, not Linux latency measurements.

`--fixture` exports an OMNITEN v2 benchmark image with ten search prefixes plus queries, expected IDs/scores, parameters and the expected cache digest. The S31 `catalog` example uses `firmware/esp32s31/examples/search.csv`, application offset `0x10000`, fixture offset `0x100000` (replaces the single-bundle fixture). Build from `firmware/esp32s31` with `cargo build --locked --release --example catalog`. It runs the requested budget, 256 KiB and detected PSRAM minus the emulated storage and 2 MiB headroom. The device rebuilds the directory, removes and remounts one slot, and checks both single- and dual-core results against the host. In dual mode core 1 owns the reader and PIE. Core 0 receives immutable PSRAM slice descriptors or owned SRAM pages and maintains its own shortlist. The optional worker buffers, LUT and heap use additional internal SRAM outside the cache budget. Neither platform retrains at mount time.

`omnipotent-index::Storage` extends `Read + Seek`. `Cursor::new` borrows a mapping locally; `Cursor::shared` requires an immutable static mapping suitable for the persistent worker. Use `&mut R` as the source type for plain buffered reads, or implement `Storage` on a reader to supply a `ReadCost` and recyclable `PageLease` buffers. Only PQ scanning uses these region handles; metadata, LUT preparation and reranking still use scratch memory. The PSRAM fixture's backing-byte estimates describe cache misses as if the mapped source were on disk.

With at least 22 MiB free after fixture loading and headroom, `catalog` follows the real-query checks with two synthetic throughput tests. `global` aliases an expanded shard across ten slots, scans 5 MiB and compares buffered and mapped top-10 results. `sweep` repeats real PQ codes with a synthetic LUT and compares entire shortlists. `Mapped` borrows bytes, `Direct` copies once into the scoring buffer, and `Staged` additionally copies delegated pages. `join` includes final synchronization and heap merging; `cycles_per_row` is elapsed submitting-core cycles divided by total rows. Neither benchmark uses a physical SD card.
