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

## Flash recovery

The first eight 4 KiB sectors remain the atomic metadata area. Small snapshots stay inline (`OMF1`). When the JSON no longer fits, the next bank records a checksummed pointer (`OMF2`) to an alternating pair of sector-rounded copies in the allocation area. The allocator excludes both slots. Growth requires an extent free in both epochs. Shrinking reuses the existing stride until the metadata fits inline, so removal does not require an extra extent. Mount checks the bank header and the selected copy's digest, verifies extents, then chooses the newest intact epoch. A torn switch must leave the last committed epoch readable. Never manually move extents or clear a damaged header; preserve the entire image and recover from a verified backup. Retain a reader that understands external metadata when rolling back application code.

A long queue needs space for metadata as well as objects; a replacement also needs separate space until activation. Digest-pinned partial downloads are not installed content. Resume with the same verified target or cancel explicitly and replan. No implicit model installation, firmware activation or destructive cleanup follows from an update.

## Local evidence, not a production release

- The baseline checkout matched the pinned public sequence 9 root. The disposable sequence 10 migration contained eight replacements and 4,359,035,233 payload bytes. The final source dates were read from `Last-Modified` on exact partial responses with the pinned ETags. These are archive modification dates, not individual survey dates.
- In an isolated R2 prefix a four-release checkout was updated with four new generations and three nested selections in one signed sequence. The diff reported 4,766,132 new chunk bytes and seven history entries. The post-publication diff was empty. Separate tests forced interruption, stale writers and a duplicate create. A 268,435,456-byte scratch upload was read back with matching SHA-256 and promoted conditionally by the remote binding; a duplicate promotion returned 412. Raw REST PUT ignored stale write conditions, so it must never commit the registry root or an immutable registry key.
- `cargo build --locked -p omnipotent-linux --example flash_device` then `python3 -B verification/atlas_pilot.py PATH_TO_SIGNED_PILOT` exercises Saint Martin/Sint Maarten using a fresh emulator image. After correcting the EU label and recording source modification dates, selecting the combined pack and its map pack together required four distinct leaves, 4,752,384 download bytes and 4,755,456 allocated bytes. One installed leaf reduced the download to 2,676,662 bytes. The emulator rebooted with the upstream absent. Each installed extent matched its signed digest. A separate relay test transferred all four releases through two independent peer stores with original proofs and notices intact. Disabling sharing suppressed the peer root. These are disposable trial measurements, not public release digests.
- Real renders at 1280 and 390 pixels used a 1,536 MiB browser scope with swap disabled. Probes at 18.08, −63.08 and 18.025, −63.05 used vector z15 and terrain z12 without replacing the map canvas. Overlapping terrain bytes at 12/1330/1839 matched both archives. Synthetic tests separately cover wrapped coordinates, missing-tile fallback and corrupt responses. Neither emulation nor a cross-compile establishes physical board performance.
