# OMNIPQ8 search bundle correctness contract

**What must not change during optimization:**

1. For quantized data satisfying `V2.Valid`, successful serialization produces exactly `V2.encode`. On representable slices the full parser accepts precisely these encodings, returning the same fields. Directory success alone promises only a valid prefix. Article contents and stored norms are data, not assertions of semantic correctness.
2. For the same library, query and limits, successful traces satisfying `Execution.end_to_end` must return `Catalog.search`: keep the globally best roots (groups of eight), then the best nonempty children. Scan the relevance-order prefix of whole 32-byte codes, rank by rounded Q14 PQ, rerank the shortlist by full dot product times stored norm, and return at most ten. Higher scores win; ties prefer lower slot then lower ID. Cache, placement and worker assignment cannot change this result. Global recall is measured separately.
3. The proof is conditional on the primitive and execution contracts in FV-06–08. A successful benchmark is not evidence that a missing premise was proved. Never relax a conclusion, add a premise, widen a trusted adapter or delete a workload to make an optimization pass.

`Contracts.lean` fingerprints the elaborated types of the audited declarations and recursively includes referenced Omnipotent definitions and constructors. `check.sh` also pins the external model files. `mise run verify` rejects drift against `contracts.sha256` even if Lean accepts the proofs. Proof bodies and extracted Rust implementations are not frozen. This is a conservative change detector, not a logical implication checker. Review changes to the specification, extractor, guard and baseline independently; only update the affected hashes from the reported diff after explicit human approval. The baseline is never refreshed by the verifier.

On Linux x86-64, from the repository root:

```sh
mise -C verification install
mise -C verification exec -- rustup component add rustc-dev rust-src llvm-tools
mise run verify
```

The root task delegates to `verification/mise.toml` so Charon's nightly does not replace the normal workspace compiler. The first run downloads a checksum-pinned Aeneas release with Charon and precompiled Lean models into `.cache/verify`, then fetches the release's locked Lean dependencies. Lake may also use its user cache.

Each run extracts the current Rust into a fresh directory. `check.sh` requires a successful Lean check and audits the public theorems for the standard Lean axioms `propext`, `Classical.choice`, and `Quot.sound` only. No proof code is linked into production.

## Lexical search

`Lexical.lean` proves a model of the `microbm25` counter fold. For any partition and permutation of a corpus, accurate segment counts yield the same global sum or the same `u64` overflow. Instantiate the per-document contribution with one for document count, token length for total length, or a term-presence indicator for document frequency. The latter is bounded by the document count. The reader checks each segment frequency against its document count before using it.

`varint_roundtrip` proves the base-128 model for any `u32` and arbitrary trailing bytes. `semantics.rs` is extracted from the production reader: `next_doc_spec` and `gap_roundtrip` cover absolute first IDs, increasing gaps, bounds and overflow. `combine_spec` checks nonzero mask membership for AND, OR and anchored NOT. `pruning_spec` proves that one Boolean step preserves conservative block eligibility given conservative operands. `align_spec` checks each phrase cursor decision, including forward progress and the interval excluded on restart.

These are not proofs of the Rust byte stream, parser, complete phrase loop, floating-point BM25 or ranking. Reordering segments can change the slot-based tie-break. `crates/omnipotent-index/tests/lexical.rs` tests the production reader separately. The new theorems are axiom-audited pending fingerprint review.

## Sans-I/O route delegation

`Delegation.lean` checks the extracted `omnipotent-core/src/delegate.rs` matcher and first-match traversal. Given ordered rules and a query-free raw path, `select_spec` proves ownership at an exact or slash boundary and the offset to preserve or strip. `unhandled_inert` proves that if no rule owns the path, a driver interpreting `None` as no operation leaves arbitrary host state unchanged. These additional results are axiom-audited separately pending baseline review.

The host must use the same raw path for delegation and authorization, and only fall through on `Outcome::Unhandled`, never on an owned 404 or an error. Route construction, UTF-8 slicing, Nanofish parsing, decoding and response I/O are outside the theorem. `crates/omnipotent-nanofish/tests/http.rs` exercises the adapter with partial reads and writes, including a fallback that consumes the original request body.

## Cooperative job cancellation

`Cancellation.lean` verifies the packed 32-bit transitions extracted from `crates/omnipotent-core/src/lifecycle.rs`. `reserve_spec` checks admission and generation exhaustion; `transition_spec` covers every event, including stale identities. `cancellation_spec` excludes starting, running or accepting a completed result for a revoked generation across arbitrary subsequent slot histories. `workspace_spec` prevents reuse of a busy slot without a matching worker acknowledgement. These four results are audited separately pending contract baseline review.

`jobs.rs` applies those transitions with atomic compare-and-exchange. The proofs cover linearized slot histories, not the Rust memory model, destructor execution, hardware or scheduler progress. Adapters must drop the request on abandonment, check the token at bounded intervals, stop using the workspace before finishing or dropping the worker, and notify waiters after acknowledgement. A queue must drain stale tickets and completions even when a client disappears. `cancel_and_wait` accepts a latched wakeup or a timer future; a lossy edge alone can leave the caller waiting forever.

## Performance lab

Run from the repository root on Linux. No board is needed for the host suite. Use a quiet machine and the same allowed logical CPU, compiler and power settings on repeat runs. The driver pins its own process and children, not the system. The default is the first permitted CPU.

```sh
mise run verify
cargo test --locked -p omnipotent-index --all-targets
python3 -B -m unittest discover -s verification -p test_lab.py
python3 verification/lab.py record .cache/lab/before.json --cpu 2
python3 verification/lab.py record .cache/lab/after.json --cpu 2
python3 verification/lab.py compare .cache/lab/before.json .cache/lab/after.json
```

The Rust example runs **two independent checks** outside the timed interval. It reads v2 search prefixes, recomputes grouped roots, global leaf selection, integer PQ rounding, the whole-row budget and reranking with full sorts. Every timed query must match the resulting ordered `(score, slot, row)` tuples and logical byte count. It separately scores every stored full vector using its stored norm to measure recall@10. It does not call engine scoring, parsing or routing helpers for either oracle. Fixture hits must match the oracle before timing. Synthetic codes and vectors are intentionally independent: their recall is a stress-test diagnostic, not a quality estimate for a trained index.

`record` never overwrites a history file. Each JSON contains toolchain and source fingerprints, the contract and harness hashes, input identity, raw samples, nearest-rank p50/p95/p99, max, serial query throughput, phase costs and scan counters. Each host case warms up on entire query sets for at least 250 ms, then runs 32 queries for five rounds (`--rounds` overrides this). Mount is measured separately. The six deterministic cases cover 1–32 slots, 10K–100K rows, ties, skew, sparse clusters, shared books, mapped, buffered and resident inputs. `--large` adds 1M and 10M rows; allow several GiB of RAM for the inputs and exhaustive sorts. All sources are in memory, not measured SD-card I/O.

`compare` rejects incompatible workloads, hardware metadata, harnesses, contracts and quality changes. It uses the median over repeats for each query, then a one-sided exact paired sign test against a 5% slowdown (`--threshold 0.05`), Bonferroni-corrected across workloads at family-wise 0.05. It also tests cycles/row across the 21 paired sweep cases per movement/core mode. Exit 1 flags regressions, 2 indicates invalid input. The test screens for broad slowdowns, not isolated tail spikes; inspect raw tails and replicate flagged changes. Queries share a machine and cache, so correlated noise can invalidate the independence assumption. The four single-sample global cases are informational only.

### ESP32-S31

Use an `omnipotent-pack index --fixture` ten-slot file for retrieval quality, or `python3 verification/lab.py fixture .cache/lab/synthetic.bin` for a deterministic replay file with oracle-generated answers. Use a trusted fixture; the example and host benchmark are not hostile-input validators. Build `cargo build --offline --locked --release --example catalog` in `firmware/esp32s31`. For this board's existing 32 MiB layout, `espflash -S save-image --chip esp32s31 --flash-size 32mb target/riscv32imafc-unknown-none-elf/release/examples/catalog app.bin` creates the application image. After checking the board, backup and partition layout, provision the application at `0x10000` and the fixture at `0x100000` without overwriting the bootloader. The fixture must end before 16 MiB. The lab never flashes the board.

```sh
python3 verification/lab.py record .cache/lab/device.json --fixture "$FIXTURE" --image "$APP" --port "$PORT"
```

`--port` resets the specified device and records a serial log using pyserial. `--log PATH` imports one existing capture instead. Use the image actually flashed (its hash records provenance, not remote attestation). `--fixture-only` omits the synthetic host matrix. The importer checks the mount digest, logical scan size, all six catalog configurations, four global cases, 126 sweep cases and both PASS markers. Each board configuration measures one 32-query sequence, including the first query, not five host rounds. `backing_bytes` is modeled transfer traffic. `phases_us` totals route, book preparation, scan and rerank, in that order. The board uses PSRAM and a worker core, not a live storage card.

### S31 full-bundle flash benchmark

The same `catalog` image detects a standalone `OMNIPQ8` bundle at `0x100000` instead of the ten-slot control. Use a trusted 16–31 MiB bundle with article starts above the 16 MiB flash boundary. Generate a new manifest from the control's 32 query vectors, then provision the manifest at `0xf0000` and the **complete bundle** at `0x100000` using the checked layout above. Do not provision the control file as well.

```sh
cargo run --release --locked -p omnipotent-index --example lab -- flash "$BUNDLE" "$FIXTURE" queries.bin
# After separately provisioning the board:
python3 verification/lab.py record .cache/lab/flash.json --flash "$BUNDLE" --fixture "$FIXTURE" --image "$APP" --port "$PORT"
```

The single-slot workload uses two roots, eight lists, a 128 KiB scan and 128 rerank candidates. Recall is not directly comparable to the control. The board checks the boundary, bundle and each article against host checksums before measuring 44 raw transfer cases and 18 search configurations. The dual-output MSPI1 DOUT4 path is specific to this board; it measures neither maximum NOR bandwidth nor SD performance. The raw log also reports PSRAM copy cycles and three 5 MiB single-core scoring passes per mode. Mapped scalar, PIE gather and staged scans must agree on ranks and heap updates. The SRAM control repeats just one page, so its hit distribution differs. Single-core flash searches reuse the LUT builder's 32 KiB scratch for signed word gathers, align the cached prefix and preload complete PSRAM cache lines. The gather only supplies a row sum; the same Rust loop handles cutoffs, ties and heap updates. `Page.scan_with_spec` requires exact agreement with `lookup_sum`; the scalar proof discharges this by definition. The PIE instructions and ROM preload controller are not formally verified. Before timing, the board checks each steady-state row and 256 additional codes covering every lookup entry against scalar scoring. To benchmark for speed without changing the size-focused firmware defaults, prefix the catalog build with `CARGO_PROFILE_RELEASE_OPT_LEVEL=3`. Search RAM includes work and prefix cache, not the manifest. Mount is separate. Single mode delegates no scoring but does not power down the worker. `compare` tests paired search times; raw transfers are informational.

### Host replay without a board

```sh
python3 verification/lab.py record .cache/lab/host-bundle.json --host-bundle "$BUNDLE" --fixture "$FIXTURE" --cpu 2 --rounds 21
```

This uses the same 32 queries, search budget and nine RAM budgets as the flash benchmark. It parses the complete bundle, then reads its search prefix through a buffered in-memory cursor on one pinned host CPU. `backing_bytes` estimates block traffic, not elapsed hardware I/O. The single-slot hits are recomputed from the independent oracle, not copied from the ten-slot fixture. Both input hashes identify a replay. Use `RUSTFLAGS='-C target-cpu=native'` for a separate host-native series; `compare` deliberately rejects mixed compiler flags.

### Host routing and storage frontier

```sh
python3 -B -m unittest discover -s verification -p 'test_*.py'
OPENBLAS_NUM_THREADS=1 taskset -c 2 python3 -B verification/frontier.py "$FIXTURE" .cache/lab/frontier-run --opq "$MODEL" "$REFERENCE"
```

This NumPy experiment targets the trusted 640-leaf, ten-slot, shared-book Wikipedia control (center/book bits 8/9, 512-byte sectors). Omit `--opq` for PQ8 only. For the existing OPQ experiment use `ten-1.npz` (signed rotation `mat`, `frac`, `book`, `shift`, unpacked `codes` in slot/row order) and `ten-int8-1.npz` (`queries`, `shorts`) from the same training run. These are lab inputs, not OMNIBIN extensions. Use a new output directory. First the control must match Rust on hits and scores, logical scan bytes, sector bytes and seeks. OPQ must reproduce all 32 control shortlists of 256 rows.

Development uses 256 deterministic pairs of stored vectors, validation another 1,024; neither is a human relevance judgement. Ground truth is the exhaustive stored dot-times-norm top ten, ordered by slot and row on ties. `truth.npz` includes 32 leading controls in development only; those are excluded from metrics. Six routers vary centroid selection, not the row assignments: exhaustive leaves, groups of eight, mass-balanced groups, a third level above the groups, best-first search of a 12-neighbor centroid graph, and confidence-based root widening. Probe counts are caps. All policies use the same reference layouts and the fixture scan cap. The simulator scores all rows offline for reuse; centroid and candidate counts describe the simulated operations, not host elapsed time.

`dev/finalists.json` records the lowest mean sector traffic per router/codec meeting 95% and 95.5% development recall (best recall if infeasible), plus fixed comparisons. `frontier.json` lists non-dominated labels by traffic and recall; validation covers finalists only. Labels are `codec/router/list-cap/shortlist`. `summary.json` includes query-bootstrap intervals on validation (not adjusted for model selection); percentile arrays are nearest-rank P50/P95/P99. Each `metrics.npy` row contains hit count, centroids evaluated, rows scanned, then sector bytes and seek counts by phase (PQ, vectors, norms). Validation `trace.npz` contains `reads` rows `(query, phase, slot, byte offset, length)` with zero-based IDs. Input hashes, seeds and storage profiles are in `inputs.json`.

Outside the controls, only routing and books are cached, even though the fixture could fit in RAM. `resident_bytes` estimates index payload plus workspace, not peak platform RAM. OPQ uses the same 32-byte row addresses as PQ8 to isolate ranking effects; SIMD block padding is not modeled. Direct requests use the Rust one-sector accounting policy. `read_ahead_4096` separately models streaming through gaps up to 4 KiB in a single phase and slot. Profiles charge a constant per non-contiguous seek plus serialized transfer time. They exclude compute, overlap, filesystem effects, article reads and actual card variability.

### Compressed routing experiment

```sh
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 taskset -c 2 python3 -B verification/centroids.py "$FIXTURE" "$MODEL" .cache/lab/frontier-run .cache/lab/centroid-run
```

Use the same ten-by-64 fixture and OPQ passage model as the frontier run. This host experiment checks their hashes, recomputes exhaustive truth, and replays the `opq4/flat/48/192` reference counts and traffic. It trains on the 640 centroids, not query labels. It reuses the validation queries; these are exploratory comparisons, not another unseen test set. Passage OPQ codes stay fixed. `pq64` and `opq32` denote **bytes per routing centroid**, with 64 groups of four dimensions and respectively 256 and 16 possible words per group. INT4 uses signed nibbles plus a peak byte. Codebook and rotation entries are INT8; the host uses wide lookup sums and floating scale factors. This does not benchmark embedded kernels.

Each label is `flat|grouped/codec/refinement`. Grouped first retains 32 of 80 INT8 roots. Overlap compares the selected 48 leaves against INT8 within that same pool; the ceiling is the fraction of the exhaustive top ten present in those leaves. All recall deltas use flat INT8 as baseline. `0` uses resident data alone, including for the passage bias. `48`, `96`, and `144` fetch those many original INT8 centers, reselect the best 48 and use exact bias. `inline` models moving each original center to the head of its list, without changing the end of the PQ arena. It restores bias only after selection; it neither implements a new format nor assumes an extra resident INT8 copy.

`summary.json` reports averages across three training seeds and paired query bootstrap intervals. Timings are storage-only estimates at 20 MB/s and 500 µs per seek, with and without 4 KiB read-ahead. Per-seed `.npy` columns: overlap count, covered truth count, reranked hit count, rows scanned, separate centroid bytes/seeks, total bytes/seeks, total read-ahead bytes/seeks. Inline centroid traffic is included in total bytes, not separate fetches.

## FV-01: decoded format and reader contracts

`Layout.lean` checks the extracted Rust after wire decoding. `Header::from_tag` and `regroup` preserve the supplied counts, tag and precision; construction is **not** validation. The `validate` proof covers success and both error categories, and `validated_scales` discharges the Q14 precision preconditions. The model tag hash is outside the proof.

For a directory with at most 256 clusters and a `u32` row count, the proofs check alignment, padding, section starts, offset-pair addressing, checked absolute ranges and narrowing to slice indices. These assumptions matter because `Directory` fields are public. Header, book and passage widths are compile-time checked in Rust. `boundaries_spec` assumes numeric comparisons and zero defaults for the little-endian types. It checks nonempty tables starting at zero, allowing repeated cluster boundaries but requiring strictly increasing article boundaries.

`table_pair` derives the streaming preconditions from a valid full table with the right length and sentinel. `reader_agreement` proves equality of the selected bytes given the same decoded pair, a valid local range and the correct arena suffix. A prefix and a single offset pair alone cannot validate neighbouring offsets. `Wire.lean` checks the production `section` splitter used by both readers: the byte count is the mathematical product of width and count, the two slices reconstruct the input, and overflow or truncation yields `Size`. `array_roundtrip` proves that the splitter recovers exactly the bytes of a sequence of fixed-width records and preserves the following suffix. It does not verify the conversion of that byte slice into Rust elements.

`View` specifies the trusted `zerocopy` contract for unaligned, fixed-width types where all bit patterns are valid. `header_spec` composes a model of `read_from_prefix` with the extracted Rust validator, conditional on the explicit 32-byte `headerBytes` field order. A valid directory prefix is not a valid full bundle.

## FV-02: integer arithmetic

`Dot.lean` and `Arithmetic.lean` establish these contracts on the translated Rust:

| Rust operation | Contract |
|---|---|
| `dot`, `dot_array` | Exact sum for 256 and 8 signed bytes, respectively. After `i` terms the accumulator's magnitude is at most `16384 * i`. |
| `Header::bias`, `Header::step` | For the relevant bit count at most 14, signed shift equals exact multiplication by the Q14 factor, without truncation. |
| `inverse_norm` | Integer square root of `floor(2^60 / squared_norm)`; zero input returns zero (Lean natural division by zero is zero). The result fits `u32`. |
| `lut_step` | For a peak in `[0, 131072]`, the step is in `[1, 1033]` and 127 steps cover the peak. |
| `normalized_score` | Exact `i32` by `u32` product in `i64`, strictly above `i64::MIN`, hence safe to negate. |
| `candidate_score`, `negative_score` | Exact positive-sign and negated formulas for a bias of magnitude at most 68,719,476,736, step in `[1, 16924672]`, and sum of magnitude at most 4096. |
| `cutoff_delta` | Exact arithmetic shift of the difference for a bounded previous score and bias and a shift below 64. |

`LutStep` and `ValidParams` capture the shared invariants. `scaled_bounds` derives the Q14 parameters from the projection and unscaled step. It retains the factorization of the scaled step, not just its maximum. `lut_sum_bound` covers any sequence of at most 32 signed bytes, and `lut_entry_bounds` bounds the rounding numerator and quotient.

## Integer LUT contract

`Lut.lean` proves `prepare_lut_spec` for the scalar Rust implementation, for arbitrary query bytes, codebooks, initial LUT and scratch buffers. All 8,192 scratch entries equal their eight-term dot products with the corresponding query block. The returned step `s` is the smallest positive integer satisfying `|v| ≤ 127s` for every exact entry `v`. Every output code `x` has `|x| ≤ 127` and `-s ≤ 2(v - sx) < s`. This half-open interval forces nearest rounding with ties toward positive infinity, including negative ties.

`ValidLut.score_error` bounds the difference between the sum of any 32 selected exact entries (one per row) and the reconstructed sum by `16s`. This bounds LUT rounding only, not embedding quantization, codebook approximation or search recall.

## Composed scoring and cutoff contracts

`Scoring.lean` composes the extracted functions rather than assuming bounds on their outputs. `scoring_spec` starts with an arbitrary decoded header, query, centroid, codebooks and work buffers. On successful validation, for every 32-byte code, the extracted interleaved `lookup_sum` computes the exact mathematical sum without overflow. The two scoring functions return opposite signs, and the positive-sign formula differs from the reference Q14 score by at most `16 * scaled_step`. The reference uses exact integer subvector products before LUT rounding, not the original document vector. `unscaled_spec` checks `Batch::unscaled` separately.

`Cutoff.lean` shows that removing all trailing zero bits from a valid step leaves a divisor in `[1, 1033]`. For a bounded previous score and a sum of up to 32 signed bytes, the clamped, divided cutoff accepts exactly the scores that strictly improve on the previous score. Equal scores do not pass. `parts_spec` and `cutoff_spec` cover the extracted `cutoff_parts` and `threshold`, including the disabled cutoff for a partially filled heap. `IndexExternal.lean` models the standard library trailing-zero primitive by `BitVec.ctz` and shares the format's positive-divisor Euclidean division model.

## FV-04: ranking and shortlist selection

`TopK.lean` checks the extracted `Rank::cmp` against lexicographic (negative score, slot, row, projection). `cutoff_rank_spec` relates the score-only cutoff to that comparator for a later `(slot, row)`. This order matters: an earlier candidate arriving during a worker merge can win a tie, so merging must compare full ranks. `ranking_stable` guarantees that LUT rounding preserves an exact Q14 gap greater than `16 * (stepA + stepB)`. This is a sufficient condition, not a prediction of recall.

`Shortlist.top` sorts the entire input and takes the first `k`. The model of incremental insertion and replacement matches it for arbitrary input lists, including duplicates. The same holds for merging worker shortlists in arbitrary heap iteration order, provided each worker retains its own top `k` under the same ordering. The model treats heap contents as a sorted view, not as a particular memory layout.

`Page.lean` checks `scan_page`, the production loop called by `Candidates::score`. Starting from the top k of earlier, bounded ranks, the extracted loop preserves the full-sort result after each page, including the cutoff refresh after each acceptance. Row IDs must fit `u32` and the page must follow earlier `(slot,row)` keys. `Page.catalog_page` relates these ranks to `Catalog.pqScore` given a matching validated LUT, slot, centroid bias and step. The caller still has to establish those inputs and supply the right codes and starting row.

`Page.Queue.heap` proves the `Frontier` contract for the extracted `scan_bounded` adapter: the cutoff stays disabled before capacity and acceptance switches from insertion to replacing the maximum. Heap iteration order follows from the multiset representation rather than a separate merge premise. Primitive `heapless` operations, `reset`, `merge`, counters and firmware queues are not extracted. `scan_and_worker_merges_match_full_sort` tests the Rust implementation against an independent i128 full-sort oracle; `page_refreshes_cutoff_at_capacity_and_after_replacement` covers cutoff changes, empty pages and the maximum row ID.

`Rerank.lean` uses the extracted scalar dot and normalized score to establish signed arithmetic safety. `two_pass` checks the top ten **within the retained shortlist** after a physical reordering and separate vector and norm passes. The model assumes each fetch returns the matching row's data. It does not prove global nearest-neighbour recall, norm provenance, or the async implementation of the two passes.

## FV-05: physical reads and logical coverage

`Storage.lean` checks the extracted `trim`, `address`, `direct`, `plan` and `chunk` operations. The planner requires nonempty ordered spans with a valid first row, a positive block size of at most 4,096 bytes, and the FV-01 directory bounds. It returns a sector-aligned start, covers the entire first row and stays inside both the 8,192-byte page and searchable extent. Each chunk advances the cursor, consuming only complete rows inside its span. Sector padding and physical gaps are not part of the logical scan budget.

`budget` models the relevance-order fold over `trim`. `Scan` models completed executions using extracted `dispatch_chunk` calls with valid windows. `dispatch_spec` proves one submission per chunk with the original slot, first row, bias, scale and exact byte range. A window can be reused only on completion of a span and when the caller reports the next span fits. `Delivery` requires a successful callback to enqueue its arguments once to one destination, which may be the local scorer. `scan_spec` derives the row identities and `u32` bounds from the emitted ranges. `coverage` proves that, after any permutation of the budgeted spans, the dispatched rows are a permutation of the first `floor(scan_bytes / 32)` requested rows (or all available rows if fewer). Multiplicity is preserved: disjoint input spans imply exactly-once coverage. This is conditional on the caller supplying ordered, valid spans for planning, matching immutable storage, correct window selection and successful I/O. It does not prove async scheduling, device behaviour, or the optimality of the seek-cost heuristic. `paged_scan_matches_selected_rows_and_full_vector_rerank` checks the real scan trace and reranked hits across budgets, cache sizes and block sizes.

## Logical catalog and reference search

`Catalog.lean` specifies the intended result independently of the physical layout. A library is a list of optional bundle slots. Logical cluster order determines groups of eight and the flattened row IDs within a slot. Removing a slot leaves a hole. `route` ranks roots globally, then ranks nonempty children of the retained roots globally. `shortlist` takes a whole-row prefix in relevance order before ranking by rounded Q14 PQ score. `search` reranks only those candidates with their full vectors and stored norms and returns at most ten rank keys (negative score, slot, row, zero). RAM size, block size, worker count and physical offsets never enter the reference search. These are definitions for successful queries, not proofs of Rust caller equivalence or input validation.

`Snapshot` reconstructs each file from an ordered list of whole-block extents and a logical byte length. `Represents` requires exclusive ownership between slots, matching model tags and a format-specific bytes-to-bundle relation. `V2.represents` supplies that relation for the v2 model. `isolation` proves that retaining a slot's mapping, length and owned bytes preserves its file even if other mappings change. `other_owner` specializes this to writes confined to another slot. Neither proves atomic publication, crash recovery or corruption detection.

## FV-06: OMNIPQ8 serialization (`V2` proof model)

`Bundle.lean` starts with a quantized `Catalog.Bundle`. `V2.Valid` limits the cluster count to 256, article and total row counts to `u32`, and the concatenated article arena to `u64`. Clusters may be empty; individual articles may not. A structural round trip preserves stored norms, passage fields and opaque article bytes; it does not establish that those norms are canonical, references resolve or article records are semantically valid.

`V2.Views` pins the trusted unaligned views to explicit wire layouts, including little-endian offsets and signed-byte bit patterns. `directory_roundtrip` leaves an arbitrary suffix untouched. `roundtrip` recovers the complete logical bundle. `unique` rules out two distinct valid bundles with identical encodings. `directory_sound` and `decode_sound` start with arbitrary bytes and establish structural invariants on success. `Execution.roundtrip` connects the extracted stream driver directly to both extracted parsers and the logical decoder. `Execution.end_to_end` uses this result for each slot, including fragmented files. The model uses natural-number lengths; borrowing a whole file additionally requires that its slices and counts fit the target.

`Wire.payload_spec` checks the extracted Rust full-body traversal on arbitrary slices, including overflow and truncation. `V2.rust_payload` proves it recovers each writer column and the exact arena given the directory counts and encoded body.

`Read.lean` checks both extracted parsers on arbitrary representable byte slices. `rust_directory_sound` proves that a successful `Directory::parse` consumes a structurally valid prefix with the correct header, cluster boundaries, norm count and zero padding. The suffix need not be a valid body. `rust_parse` proves that `Bundle::parse` accepts exactly the encodings of structurally valid logical bundles. On success, `Matches` relates the returned fields to a bundle whose canonical encoding reproduces the entire input. On error, no valid bundle encodes to that input. This does not classify individual errors or check article semantics. The monomorphic casts, padding predicate and boundary-table adapters have explicit external models; the generic boundary algorithm is checked separately.

`Write.lean` checks the extracted `stream::serialize` used by finalization and sharding, including initialization, traversal and the concrete `Writer::emit` callback in `output/stream.rs`. `rust_write` proves that successful output equals `encode` for any initial norm-buffer capacity. The callback proof covers checked `u32` cluster and `u64` article accumulation, little-endian counter and norm encoding, and pushing and flushing the norm buffer. The traversal proves indexed events are in range. `Sink` is now an internal lemma obligation discharged by the callback proof, not a premise of `Execution.roundtrip`.

`Source` relates the groups and document count to the logical bundle. `Adapter` specifies the remaining `BundleOutput` methods in `output.rs`: record lookups, individual lengths and norms, byte views, quantized data and successful writes. These methods are not extracted. The proof does not guarantee successful I/O, allocation or publication, or specify partial files on error. `recode` is outside this traversal.

`v2_stream_matches_independent_column_fixture` checks the packer byte-for-byte against an independent two-row fixture. `late_writer_error_does_not_publish_partial_bundle` checks that an empty article aborts finalization without publishing the output. The format tests cover all truncations of an unaligned multi-article fixture, both sentinels, empty clusters, extreme counts and streaming/full-reader agreement.

## FV-07: mounting and routing

`Mount.lean` checks the extracted slot plan against `8 + 260 * ceil(clusters / 8)` metadata bytes plus a mandatory directory, including safe narrowing when the file extent is larger than RAM. `tile_spec` checks all 128 byte positions in either direction of the production tile transform. `tile_roundtrip` checks the inverse. For complete books represented as corresponding lists of tiles, equality of the tiled data implies equality of the original books. `remove` and `publish` preserve the one-way sharing invariant in a set model of slot masks. `shared_key` uses the destination header's extracted scale, not the source bundle's exponent.

`Routing.lean` checks extracted grouping, coarse root summation, peak selection, signed truncation, normalization, ranks and span construction. `root_score` connects the scalar path to `Catalog.rootScore`. `select_roots` checks the extracted nested slot and record loops, including holes, safe ID casts and the 1,024-entry buffer bound. It derives record counts from successful cache plans and scores from root grouping, coarse vectors, norms and scalar projections. Sorting by rank, truncating once globally and then reordering for locality yields a permutation of the reference root keys. `Execution` uses those keys to look up children on the decoded card and proves incremental leaf selection agrees with global sorting. `selected_pair` locates the matching logical boundary pair. `Execution` uses the parsed prefix and extracted rank, bias and span operations to establish `SpanOf` for each retained key. `route_coverage` then connects those spans and successful storage scans to the budgeted catalog row IDs.

These are conditional guarantees, not extraction of `Index::mount` or `Index::search` as a whole. File reads, slot publication, concrete mask bits, the outer tile iteration, routing sort/heap operations and the caller's matching of slots to data still require correspondence. `partial_routing_matches_global_sort_across_cache_boundaries` checks the actual row trace and hits with restricted root/list budgets. `tiled_book_matches_every_wire_byte_and_survives_representative_removal` checks all 65,536 book bytes through both RAM paths, the high mask bit, removal and cache immutability.

## FV-08: conditional composition

`Execution.end_to_end` proves representation and parser agreement for successfully written slots, equality of the modeled two-pass result to `Catalog.search`, and the logical scan-byte bound. For any physical permutation of the chosen roots, incremental leaf selection yields the reference keys. `Execution.physical_row` proves fixed-width reads of the 32-byte code, 256-byte vector and 4-byte norm recover the intended values at the v2 column offsets. `rowsAt` uses those byte reads from the reconstructed file, with leaf identity from the decoded directory. The proof establishes that every budgeted candidate resolves to its own leaf and row, including after empty clusters. It derives LUT validity, bias and scale from extracted calls, then uses `Page.catalog_page` and worker merging to obtain the shortlist. Only retained keys need vector and norm reads. There is no caller-supplied ranking function or hypothesis equating scores to reference scores.

This is a trace theorem, not extraction of the async caller. `RootRun` requires a successful run of the extracted selector, not a caller-supplied set of winners. `RootAccess` assumes each slot exposes its planned record extent and the corresponding per-record computations; `Buffer` assumes the concrete vector implements reset, append, rank sort, truncation and permutation. The caller must supply the correct slot count and budget. `Worker` and `Merge` consume the same job log as the storage proof. Each FIFO is a stable filter by destination, and the remaining jobs are its complement. The merge proof derives coverage instead of accepting a separate permutation of row identities. It still requires successful storage transitions, faithful callback delivery, completed FIFO processing with increasing keys per worker, conforming max-queue primitives, and page and rerank reads matching the addressed file bytes. This does not verify the ESP32 channel, scheduler, page leases or DMA. `Prepared` describes scalar calls, not the cache reuse or SIMD implementation. `Mounted` specifies parser results for representable slices, not the actual RAM state. The multi-slot integration test independently computes rounded PQ scores, shortlist membership, full scores and final order for 48 query/budget/RAM combinations.

## Trust boundary

The proofs rely on Charon/Aeneas and their Rust models. `FunsExternal.lean` models the standard library's `u64::isqrt` with `Nat.sqrt` and `From<u32> for i64` with widening. It also models checked `i32::abs` and Euclidean division for positive divisors; the proof establishes that these calls stay in range and that divisors are positive. `TypesExternal.lean` represents little-endian words and offsets by decoded scalar values. The header counters use Rust's little-endian byte conversions. These definitions are reviewed assumptions about external implementations, not proofs of those libraries.

The separate floating-point `quantize` function is unverified: the pinned Aeneas release cannot translate its floating-point constant and binary operation and lacks several float and iterator models. The embedding-to-INT8 conversion is not assumed correct by the integer proofs: they accept arbitrary INT8 inputs. The asynchronous outer search loop and the implementation of the heap contract remain integration-tested rather than extracted. No claim is made about compiler correctness, hardware, or SIMD kernels.
