# Atlas operations and verification

## Release gates

Use a private worktree, a scratch volume with measured free space, and one publishing coordinator. A signed staging directory is neither a deployed release nor a backup of every payload. Do not put credentials, private keys, native extracts or the range cache under a public root. Central's [hosting implementation](../deploy/registry/README.md) is separate from the [OMNIBIN protocol](../bins/omnipotent-pack/README.md). Other registries can serve the same ordinary files over HTTPS.

1. Resolve and pin the expected public key out of band. Pull the remote root and referenced pages into an empty directory with the sparse publisher. Compare that root byte for byte with the public domain. Authenticate each publisher proof before using a mirrored claim. Preserve the raw old root and immutable history.
2. For a schema change, build and verify every replacement object from the original payload plus reviewed embedded manifest. Do not derive encoder names from a short tag. Verify Wikipedia article source URLs, revisions and licence fields with `cargo run --locked --no-default-features -p omnipotent-pack --example audit_articles -- FILE`; compare the grouped index against the indexing worker's actual encoder profile. The model file repository revision is not the index profile revision. Keep model licence resources and usage restrictions intact. For tides use only the named TICON-4 representation and keep the station-source attribution.
3. Rehearse with a disposable test publisher representing both sides of the transition in an isolated prefix. Every changed release increments its generation once. The complete replacement index advances one sequence, with the same signed root saved in each changed generation's history. Verify the candidate against the old root, not against an empty registry. A changed root needs a fresh valid signature, as do all changed publisher proofs. Do not publish the rehearsal identity.
4. Before live cutover, recheck the remote root, account, capacity and costs. Use only the existing Central signing identity; abort if unavailable or mismatched. Verify clean builds of browser, Workbench, CLI, MCP, OpenAPI and firmware against the candidate. Keep old files available until the coordinated rollout has been verified. A deployment failure after root publication requires deploying the matching reader or publishing a corrected higher sequence, never undoing the floor or editing old JSON.
5. For subsequent atlas batches follow [extraction and rights review](atlas-extraction.md). Use `registry stage --batch` with reviewed leaves and ready selections. Resolve every referenced identity in the signed catalogue. Diff before uploading. Push in one writer, with conditional root replacement last. On interruption pull the current state, compare to the expected candidate, and resume only if the original basis is still current. Do not overwrite an immutable generation with different bytes.
6. Read the public root and pages back, validate lengths, digests, signatures, member expansion and every advertised object over the public endpoint. Check byte ranges spanning storage chunks, invalid ranges, CORS, real installation, offline reboot, peer-only relay and both domains. A successful metadata-only comparison does not prove the objects are retrievable. Record the measured transfer and requests separately from storage estimates. Obtain separate permission before reclaiming remote or local recovery copies.

## Studio demo registry

The three local quick guides are an independent fixture, never a Central release. Their original one-off generator did not retain its key. The new demo publisher signs the same unchanged OMNIBIN payloads using the standard packer. Its public key is pinned in `guides.test.mjs`. Keep its private signing document in 1Password, separate from Central. Never generate a replacement during builds or tests.

To reproduce the initial signed demo from the repository root, select the authorised 1Password account and run:

```sh
set -eo pipefail
guides=studies/sections/device/next
demo=$(mktemp -d target/demo.XXXXXXXX)
op document get 'Omnipotent — Studio demo registry signing key (Ed25519)' --vault Personal |
  target/debug/omnipotent-pack registry stage --root "$demo" --key - --batch "$guides/batch.json"
cmp "$demo/index.json" "$guides/index.json"
mise exec node@24 -- node --test "$guides/guides.test.mjs"
```

For later updates, start from the last authenticated demo snapshot instead of an empty directory. Retain the old history and stage only the changed guides. Ship the resulting signed index beside the matching OMNIBIN files. Never replace a Central release, key, or public registry path with demo output.

## Independent public readback

From the coordinator checkout, with `REGISTRY_PUBLISHER` set to the provisioned key and a fresh private audit log:

```sh
python3 -B deploy/registry/verify_public.py https://registry.omnipotent.arlyon.dev \
  "$batch/index.json" "$private/readback.jsonl"
```

The verifier compares the staged root against the public root before and after, verifies page hashes and portable proofs, and hashes every unique object in a streaming GET. It checks the public HEAD, CORS, invalid ranges, and exact bytes at the first 256 MiB seam. An interrupted stream continues with a digest-pinned `If-Range`. An interrupted process can reuse completed records for the same origin and signed root. The log is trusted local evidence, **not** a signed publisher document. Never reuse another operator's log or use one for a fresh independent readback. A changed root requires a separate log. Require one proof per migrated release before accepting the new catalogue; the historical baseline had only two proofs. Reconcile all expected leaves with the native ledger and signed summaries as a separate gate.

A baseline sequence 9 public readback verified all 4,359,035,233 payload bytes in 34 requests, 4,359,043,196 response body bytes including probes and metadata. Timed object checks totalled 85.427 seconds (48.66 MiB/s effective payload rate on the test connection). These are client-side measurements, not billed origin traffic or Worker CPU.

## Coverage reconciliation

Keep the frozen `leaves.geojson`, `regions.geojson` and `coverage-ledger.json` in `$areas`. After a complete public readback use the same origin, publisher pin and readback log. List the native receipt directories and the sparse public roots holding the signed atlas objects, including earlier batches. Do not mix alternate transforms or unpublished rehearsals into this evidence set.

```sh
python3 -B verification/atlas_ledger.py https://registry.omnipotent.arlyon.dev \
  "$areas" "$batch" "$private/readback.jsonl" "$private/ledger.json" \
  "$pilot_native" "$pilot_root" "$vector_native" "$terrain_native" "$batch"
```

The verifier checks each signed metadata page and proof, readback coverage, expected selection expansion, manifest, source identity, geometry, zoom, bounds, layer capability, and the full and native-tail hashes of staged OMNIBINs. It relies on the extractor’s independently verified completion receipts, not a substitute for native validation. Missing layers or selections produce a partial report and exit 1. A partial report never passes the release gate. Signed archives include boundary tiles beyond the recorded polygons. The ledger distinguishes known source gaps, administrative overlap caveats and absent publications.

## Flash recovery

The first eight 4 KiB sectors remain the atomic metadata area. Small snapshots stay inline (`OMF1`). When the JSON no longer fits, the next bank records a checksummed pointer (`OMF2`) to an alternating pair of sector-rounded copies in the allocation area. The allocator excludes both slots. Growth requires an extent free in both epochs. Shrinking reuses the existing stride until the metadata fits inline, so removal does not require an extra extent. Mount checks the bank header and the selected copy's digest, verifies extents, then chooses the newest intact epoch. A torn switch must leave the last committed epoch readable. Never manually move extents or clear a damaged header; preserve the entire image and recover from a verified backup. Retain a reader that understands external metadata when rolling back application code.

A long queue needs space for metadata as well as objects; a replacement also needs separate space until activation. Digest-pinned partial downloads are not installed content. Resume with the same verified target or cancel explicitly and replan. No implicit model installation, firmware activation or destructive cleanup follows from an update.

## Production checkpoints

- The sequence 9 baseline was preserved. Commit `051275d` shipped the sequence 10 reader and seed before the registry switch. The public Studio WASM, Workbench bundle and tutorial index matched the deployed commit. Both GitHub workflows and Vercel succeeded.
- Sequence 10 (`65011e87517e16413801443fbbba6154643fce51e01ff96dab191e715c96f66f`) migrated all eight releases under the original key. The diff required 1,055,847,989 new chunk bytes. Interrupted staging left sequence 9 intact. Resume reused verified chunks and immutable descriptors. The last attempt promoted just 19,994,294 bytes, then eight history entries and the conditional root. All eight objects and proofs passed public readback: 4,359,035,233 payload bytes, 34 requests, 4,359,063,434 response bytes. The Studio worker installed tides and rebooted offline. A fresh direct HTTPS flash replay after a local `/jobs` timeout installed Wikipedia generation 3, opened the resource, preserved search hits across reboot and did not redownload it. The subsequent R2 diff was empty.
- Sequence 11 (`2823b0ce478a950680cb39a5ef432574784cf7b4ac4a1b6fc70d6ece19267cb5`) added four Saint Martin/Sint Maarten layers plus three island selections. The sparse update transferred 4,766,130 new chunk bytes, two pages and seven history entries. All 15 objects and proofs passed independent public readback: 4,363,801,363 payload bytes, 64 requests, 4,363,828,572 response bytes. Repeat diff was empty. `python3 -B verification/atlas_pilot.py --device target/release/examples/flash_device` installed the four layers from Central, reduced the remaining download from 4,752,384 to 2,676,662 bytes after one layer, and checked every installed hash and licence after reboot with the upstream absent. Two independent peer installs preserved the original proofs; opt-out returned 404. Both 1280 px and 390 px offline browser runs crossed the border on one canvas with native z15 vectors and matching z12 terrain bytes under a 1,536 MiB limit with swap disabled. This is a neighbouring pilot, not continental availability.

- Sequence 12 (`ef44de9da96c7d6e9d2b4185fa8000e4b3380641ed455d6d121b209080ec04f2`) added 120 layers and 37 packs, 201,911,448 new chunk bytes and 179 metadata files. All 172 public objects and proofs passed readback (22 pages, 4,565,712,811 payload bytes in 712 requests). The subsequent diff was empty. The coverage verifier matched all 62 published pairs and 40 packs, correctly returning incomplete with 1,994 atlas objects outstanding.
- A separate 32 MiB image was initialized by the pre-migration `74ee9bc` emulator from the original signed sequence 9 and TICON-4 generation 1. The current binary reopened the same image, checked the old extent digest, refreshed to live sequence 11 and activated the verified generation 2 replacement. A real Edinburgh map download was cancelled at 20,480 bytes; its partial was reclaimed. A second download paused at 20,480 bytes, survived reboot, and was interrupted by terminating the process at 31,421 reported bytes. The next boot resumed from 20,480 durable bytes and completed the signed map. Both releases were present after an offline reboot. This exercises process loss, not a physical power fault.
- Cloudflare adaptive analytics for 2026-12-30 00:50–01:46 UTC reported 948 registry Worker requests, zero errors, CPU quantiles `cpuTimeP50=751` and `cpuTimeP99=2325` (raw API values). Across the whole bucket, including rehearsals and staging, there were 1,865 GetObject operations returning 18,809,154,867 bytes, 523 HeadObject, 15 HeadBucket and 907 PutObject operations. The storage sample peaked at 14,285,015,967 payload bytes. These are aggregated telemetry samples, not an invoice or an attribution of every request to one user.

- Sequence 13 (`3189aa183ae2550ca91c8a48888b56f32ccc65951f8b9fdc534214c4b8166e4c`) added 89 pairs and seven packs. The initial diff required 801,057,701 new bytes. After an interrupted preview upload, the standard private-slot publisher reused the completed chunk and transferred the remaining 795,135,201 bytes. Readback verified 357 objects and proofs, 48 pages, 5,366,770,512 payload bytes and 1,478 requests. The repeat diff was empty. The ledger matched 151 pairs and 47 packs with 1,809 releases not yet published. With a 1,450 MiB hard cap and swap disabled the deployed Studio worker resolved overlapping Malta selections and two London-area maps to four layers, 17,988,734 bytes to transfer and 17,993,728 bytes to allocate. An offline restart preserved all four hashes and the repeat plan required zero transfer.
- A separate local test installed six signed layers for western Alaska, Haiti and the Dominican Republic, stopped the upstream, and reopened the desktop registry. In isolated Chromium profiles (1,536 MiB, no swap) at 1280 and 390 pixels, probes at (51.9527855, 179.637093), (51.76148, −177.8741), (19.549, −71.728) and (19.548, −71.704) retained one canvas and matched the selected polygon’s native z15 vector and z12 terrain tile bytes. Shared boundary tiles may be served from either archive. This is not a claim that the six layers were part of sequence 13.

## Publishing additional atlas batches from a clean checkout

Use `deploy/registry/atlas_publish.py` for **additions** to a signed Central snapshot. It coordinates the existing packer, sparse R2 publisher, public verifier and coverage ledger. It does not update existing IDs, decide licences, delete data, or require a second checkout. Use the migration process above for replacements. The only persistent inputs outside Git are operator configuration, reviewed data and release evidence, not executable scripts.

1. Build `cargo build --locked --release -p omnipotent-pack --no-default-features` or set `PACK` to the approved binary. Use the [extraction dependencies](atlas-extraction.md), Python 3.11+, `cryptography`, `requests`, `boto3`, `op` and authenticated Wrangler on PATH (or `WRANGLER` as an absolute executable). Keep the workspace private, outside the public site. Do not depend on Cargo's disposable build directory to store releases.
2. Set `CLOUDFLARE_ACCOUNT_ID` from the approved Cloudflare account in the operator environment. Check `wrangler r2 bucket info omnipotent --profile arlyon` before starting. Unlock the existing 1Password account with CLI integration, setting `OP_ACCOUNT` if ambiguous. Never export the private key. The document is retrieved in memory, checked against the pinned Ed25519 public key and sent to the packer on stdin. If an unattended session cannot access the vault, rerun interactively; do not disable verification or store a local key.
3. In `$work`, keep `leaves.geojson`, `regions.geojson`, `coverage-ledger.json`, `map-plan.json`, `terrain-plan.json` and the native archives with matching JSON receipts in `map/` and `terrain/`. Put the signed basis at `$work/<sequence>/registry/` (a metadata-only `r2_publish.py pull` is sufficient). Pass `--evidence` for every earlier sparse registry containing atlas objects and any additional native receipt directories. Do not supply duplicate native receipts. Use one writer and retain the entire workspace between runs.
4. Write a private `queue.json` using the authenticated basis sequence and SHA-256, the SHA-256 of the exact GeoJSON file, and an ordered array of batches. Each batch maps layer IDs to **reviewed** decisions from the [release preparation](atlas-extraction.md) workflow. For example (placeholders are not approvals):

```json
{"sequence":14,"root_sha256":"<basis digest>","boundaries_sha256":"<leaves digest>","batches":[{"example-map":{"native_sha256":"<verified archive digest>","evidence":"<applicable terms and attribution review>","redistributable":false}}]}
```

```sh
export REGISTRY_BUCKET=omnipotent
export REGISTRY_PUBLISHER=e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe
export REGISTRY_SIGNING_VAULT=Personal
export REGISTRY_SIGNING_DOCUMENT='Omnipotent — R2 test registry signing key (Ed25519)'
python3 -Bu deploy/registry/atlas_publish.py "$work" "$work/queue.json" \
  --origin https://registry.omnipotent.arlyon.dev --profile arlyon --prefix '' \
  --reserve-bytes 51539607552 --evidence "$prior_registry" --evidence "$pilot_receipts"
```

This command **publishes** the reviewed queue. Account for concurrent extraction when setting the free-space reserve. It derives ready packs in dependency order, validates signed changes and sparse history, checks the remote basis, publishes the root last, reads back all advertised objects and requires an empty repeat diff. Each completed batch gets `<sequence>/verified.json` only after reconciliation. An incomplete atlas ledger is expected between batches. Rerun the same command after interruption; the signed root and readback receipt allow upload or verification to resume without signing again. A changed basis, wrong key, invalid archive, ambiguous account, failed conditional commit or changed completed decision stops the queue. Investigate rather than editing signed history. Never run a separate publisher against the same workspace concurrently.

For an offline clean-checkout rehearsal, `cargo build --locked -p omnipotent-pack --no-default-features` then `python3 -B -m unittest discover -s deploy/registry -p 'test_atlas_publish.py'` exercises two sequential batches, generated packs, interruption, wrong credentials and stale inputs using disposable keys and simulated storage. This is not a production upload.

## Capacity controls

The 949-area partition yields 1,898 physical layers and 260 selection documents. A local signed control used the actual membership graph, descriptions marked as test data, and synthetic 512-byte PMTiles inputs. It did not exercise the cost of storing real tiles. The release flash emulator consumed a 12,094-byte root and 74 pages (4,717,604 bytes; largest 65,521). Refresh allocated 4,829,184 bytes in 4.12 seconds. Searching all pages took 0.275 seconds. Single-layer, Saint Martin, EU-27 and atlas plans resolved 1, 4, 724 and 1,898 leaves in 6, 9, 101 and 217 ms. Enqueuing all 1,898 targets paused took 0.86 seconds, brought total allocated metadata to 5,853,184 bytes and survived reboot. Peak child RSS was 49,008 KiB. This is a loopback control, not a board or public-network measurement.

The directory study estimates 221,345,998,897 upstream bytes before cache reuse and retries, and 217,568,586,128 tile bytes before PMTiles directories, wrappers and packs. At [R2 standard pricing](https://developers.cloudflare.com/r2/pricing/) of $0.0185/GB-month that is $4.02/month for one generation of tiles, excluding retained generations, staging, requests, Workers and free allowances. The initial 12.7 GB bucket plus the 1.06 GB migration delta add about $0.25/month before allowances. At least 2,312 layer chunks plus pack objects, descriptors and history are needed before deduplication. Class A and B operations are $4.50 and $0.36 per million beyond the respective shared monthly allowances of one and ten million. Never assume free capacity is unused. Keep the native outputs and signed objects within the available scratch volume by limiting the lifetime of disposable range caches; retaining all three complete copies would exceed 650 GB.

## Local evidence, not a production release

- The baseline checkout matched the pinned public sequence 9 root. The disposable sequence 10 migration contained eight replacements and 4,359,035,233 payload bytes. The final source dates were read from `Last-Modified` on exact partial responses with the pinned ETags. These are archive modification dates, not individual survey dates.
- In an isolated R2 prefix a four-release checkout was updated with four new generations and three nested selections in one signed sequence. The diff reported 4,766,132 new chunk bytes and seven history entries. The post-publication diff was empty. Separate tests forced interruption, stale writers and a duplicate create. A 268,435,456-byte scratch upload was read back with matching SHA-256 and promoted conditionally by the remote binding; a duplicate promotion returned 412. Raw REST PUT ignored stale write conditions, so it must never commit the registry root or an immutable registry key.
- `cargo build --locked -p omnipotent-linux --example flash_device` then `python3 -B verification/atlas_pilot.py PATH_TO_SIGNED_PILOT` exercises Saint Martin/Sint Maarten using a fresh emulator image. After correcting the EU label and recording source modification dates, selecting the combined pack and its map pack together required four distinct leaves, 4,752,384 download bytes and 4,755,456 allocated bytes. One installed leaf reduced the download to 2,676,662 bytes. The emulator rebooted with the upstream absent. Each installed extent matched its signed digest. A separate relay test transferred all four releases through two independent peer stores with original proofs and notices intact. Disabling sharing suppressed the peer root. These are disposable trial measurements, not public release digests.
- Real renders at 1280 and 390 pixels used a 1,536 MiB browser scope with swap disabled. Probes at 18.08, −63.08 and 18.025, −63.05 used vector z15 and terrain z12 without replacing the map canvas. Overlapping terrain bytes at 12/1330/1839 matched both archives. Synthetic tests separately cover wrapped coordinates, missing-tile fallback and corrupt responses. Neither emulation nor a cross-compile establishes physical board performance.
