# pack

Pull data from upstread sources and run embeddings for them.

## Workflow

extract -> merge -> finalize

`omnipotent-pack wikipedia --shards 0..1 --output en-000 --device cuda --truncate 256`

`--truncate N` keeps the first 256–768 FP32 dimensions in a new worker. Omit it to retain all 768. At 256, the vector payload drops from 3,072 to 1,024 bytes per passage. Inference still uses the full model; finalization still normalizes the first 256 dimensions. Discarded dimensions cannot be recovered without re-embedding.

Resume an interrupted embedding stage with `omnipotent-pack embed --output en-000 --device cuda`. Width is saved at creation. Merge only workers with matching profiles, including width. Existing full-width workers remain supported; older packers cannot open truncated workers.

`wikipedia` and `embed` accept `--batch-tokens N` (384–32768; default 2048). Each batch must satisfy both `--batch-size` and `passage count × longest input length <= N`. Higher limits can use considerably more RAM or VRAM. Resume with a lower limit after an allocation error; previously committed embeddings are retained.

The final timing line covers only this invocation. `sort_ms` includes scanning pending descriptors, `read_ms` includes batch planning and token reads, `inputs_ms` covers input preparation, `forward_ms` includes backend transfers and synchronization, `pooling_ms` includes normalization, and `commit_ms` covers storing each batch. These are host wall times, not GPU event timings.

## Output

Legacy workers produce OMNIBIN v2. Compressed Hybrid 128 workers produce OMNIBIN v3, using the same integer PQ8 search prefix. A worker database is staging data, not a mountable bundle.

```sh
pack=target/release/omnipotent-pack
$pack wikipedia --input range.parquet --model-dir model --truncate 256 --hybrid-dictionary wiki.dict --prepare-only --output range-v3
$pack embed --output range-v3 --model-dir model --device cuda
$pack verify-worker --input range-v3
$pack finalize --input range-v3 --output range.bin
$pack index --input range.bin --bench
```

Use a trained Zstd dictionary (at most 1 MiB). Preparation stores it once per worker and compresses each article in an independent checksummed frame. Only embedding is resumable. `merge` requires matching embedding profiles and identical dictionaries, and rejects mixing grouped and legacy workers. Use distinct output paths. Finalization validates the worker and copies the compressed frames without recompressing them.

The v3 file starts with a 4 KiB envelope and the search prefix. Each search row then has a 12-byte group descriptor (document, first span, span count). A table of relative 64-bit boundaries addresses the compressed frames, followed by the global 12-byte span array (node, start, end) and the dictionary. `omnipotent_pack::grouped::Reader` reads locators without decompressing any article; `article` decodes only the requested record. `omnipotent_format::v3::Layout` provides the checked offsets without a decoder. The v2-only `shard` and `recode` fixture commands do not support v3.

## Ten-bundle routing benchmark

From the repository root, with a finalized v2 `wikipedia.bin` using 64-bit article boundaries. Header byte 30 must be 8. Regenerate older bundles and derived caches before running the current reader.

```sh
cargo build --release --locked --no-default-features -p omnipotent-pack
pack=target/release/omnipotent-pack
$pack shard --input wikipedia.bin --output shards --count 10
$pack index --input shards/*.bin --ram-kib 2048 --output catalog.idx --bench --fixture catalog.bin
$pack index --input shards/*.bin --ram-kib 2048 --verify catalog.idx
$pack index --input shards/*.bin --ram-kib 256 --bench --roots 32 --lists 64 --scan-bytes 8388608 --block-bytes 512 --mbps 20 --seek-us 500
```

Use new output paths. `shard` is an offline fixture generator: it groups complete articles, reuses the integer vectors, trains independent residual codebooks and lays out eight groups of eight leaf lists per shard. Each needs at least 256 rows. It materializes the input on the host. Existing v2 files also mount, but consecutive groups of eight centroids need not be semantically related without this preparation.

`index` mounts ordered, immutable sources (up to 32). It rejects mixed model tags. `--ram-kib` includes a fixed 224 KiB algorithm workspace allowance; the rest is divided into equal cache slots. Platform stacks, file buffers and benchmark ground truth are separate. Each slot must hold the v2 directory and one root per page. It then caches fine centroids, tiled codebooks and the rest of the search prefix in file order; misses read from the original bundle. `--output` serializes the populated slots. `--verify` rebuilds and compares those bytes, not the uncached article data. This is a disposable cache, not an archive. Keep source order stable; remount a changed source before searching.

To compare shared and independent codebooks, reuse the same input shards. `recode` preserves centroids, row order, vectors and article data. It trains a common quantizer on a reservoir of up to 32,768 residuals, or accepts `--codebook wikipedia.bin` to reuse a compatible donor's words. Each output remains standalone. Fully cached identical books share a query table across consecutive selected slots after byte comparison at mount time. Uncached books are evaluated separately.

```sh
$pack recode --input shards/*.bin --output pooled
$pack index --input pooled/*.bin --bench --ram-kib 2048 --shortlist 128 --fixture pooled128.bin
```

`--bench` uses 32 synthetic paired-passage queries. It compares global candidate selection (`--shortlist` 10–256, default 100) and top-10 reranking against both flat PQ and exhaustive INT8 cosine ranks. It needs at least 100 rows and at most 1,024 total lists, and materializes search prefixes (max 64 MiB each). `--scan-bytes` limits PQ codes only. Simulated storage time charges rounded blocks and noncontiguous reads, not CPU time or actual SD latency. The engine uses `embedded-io-async` with 64-bit seeks. For uncached file-backed PQ reads, `--block-bytes` (up to 4096), `--mbps` and `--seek-us` also guide the physical read plan: round to sectors, then combine nearby lists within an 8 KiB page if the gap costs no more to transfer than a seek. Padding and gaps are never scored. These parameters describe a hypothetical device, not Linux latency measurements.

`--fixture` exports an OMNITEN v2 benchmark image with ten search prefixes plus queries, expected IDs/scores, parameters and the expected cache digest. The S31 `catalog` example uses `firmware/esp32s31/examples/search.csv`, application offset `0x10000`, fixture offset `0x100000` (replaces the single-bundle fixture). Build from `firmware/esp32s31` with `cargo build --locked --release --example catalog`. It runs the requested budget, 256 KiB and detected PSRAM minus the emulated storage and 2 MiB headroom. The device rebuilds the directory, removes and remounts one slot, and checks both single- and dual-core results against the host. In dual mode core 1 owns the reader and PIE. Core 0 receives immutable PSRAM slice descriptors or owned SRAM pages and maintains its own shortlist. The optional worker buffers, LUT and heap use additional internal SRAM outside the cache budget. Neither platform retrains at mount time.

`omnipotent-index::Storage` extends `Read + Seek`. `Cursor::new` borrows a mapping locally; `Cursor::shared` requires an immutable static mapping suitable for the persistent worker. Use `&mut R` as the source type for plain buffered reads, or implement `Storage` on a reader to supply a `ReadCost` and recyclable `PageLease` buffers. Only PQ scanning uses these region handles; metadata, LUT preparation and reranking still use scratch memory. The PSRAM fixture's backing-byte estimates describe cache misses as if the mapped source were on disk.

With at least 22 MiB free after fixture loading and headroom, `catalog` follows the real-query checks with two synthetic throughput tests. `global` aliases an expanded shard across ten slots, scans 5 MiB and compares buffered and mapped top-10 results. `sweep` repeats real PQ codes with a synthetic LUT and compares entire shortlists. `Mapped` borrows bytes, `Direct` copies once into the scoring buffer, and `Staged` additionally copies delegated pages. `join` includes final synchronization and heap merging; `cycles_per_row` is elapsed submitting-core cycles divided by total rows. Neither benchmark uses a physical SD card.
