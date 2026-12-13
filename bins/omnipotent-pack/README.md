# pack

Pull data from upstread sources and run embeddings for them.

## Workflow

extract -> merge -> finalize

## Output

A single bin file with IVF-PQ vectors for search embedded

## Ten-bundle routing benchmark

From the repository root, with a finalized v2 `wikipedia.bin`:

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

`--bench` uses 32 synthetic paired-passage queries. It compares global top-100 selection and top-10 reranking against both flat PQ and exhaustive INT8 cosine ranks. It needs at least 100 rows and at most 1,024 total lists, and materializes search prefixes (max 64 MiB each). `--scan-bytes` limits PQ codes only. Simulated storage time charges rounded blocks and noncontiguous reads, not CPU time or actual SD latency. The engine uses `embedded-io-async` with 64-bit seeks.

`--fixture` exports ten search prefixes plus queries, expected IDs/scores, parameters and the expected cache digest. The S31 `catalog` example uses `firmware/esp32s31/examples/search.csv`, application offset `0x10000`, fixture offset `0x100000` (replaces the single-bundle fixture). Build from `firmware/esp32s31` with `cargo build --locked --release --example catalog`. It runs the requested budget, 256 KiB and detected PSRAM minus the emulated storage and 2 MiB headroom. The device rebuilds the directory, removes and remounts one slot, and checks all results against the host. Neither platform retrains at mount time.
