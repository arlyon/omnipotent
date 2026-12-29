# Omnipotent Central: reference deployment

**This is one way to host the main index, not the registry protocol.** The [packer documentation](../../bins/omnipotent-pack/README.md#signed-static-registry-and-firmware-sync) describes the canonical files. Serve those files directly over HTTPS with byte ranges, use the appliance's built-in registry, or implement your own hosting layer. Clients do not need to know which one they are using.

| Public registry | Implementation detail of this deployment |
|---|---|
| Signed `index.json` and any referenced `pages/<digest>.json` | Conditional S3 writes; mutable root bypasses cache |
| `objects/sha256/<prefix>/<sha256>` returns the original OMNIBIN byte stream | A descriptor and content-addressed chunks, assembled by a Cloudflare Worker |
| Existing publisher identities, signatures, generation numbers, lengths and hashes | Bucket, chunk size, caching strategy and deployment credentials |

Central also preserves the packer's `collections/<id>/releases/<generation>.json` snapshots. They let this uploader check the staging sequence. Devices need not produce or host that history. Never point a registry client at the internal bucket layout.

## Publish a registry larger than local disk

Run from the repository root. Use the existing `omnipotent-pack` binary, Python 3.11+ on Unix, `cryptography` and a recent `boto3` with `PutObject` `IfMatch` and `IfNoneMatch`. Set `AWS_PROFILE`, `AWS_DEFAULT_REGION` and `AWS_ENDPOINT_URL_S3` for the dedicated S3 bucket. Use normal SDK credential management, not credentials in the registry directory. Set `REGISTRY_BUCKET` to the bucket name and `REGISTRY_PUBLISHER` to the expected 64-character lowercase hex public key from a trusted source, not the downloaded index.

```sh
pack=target/release/omnipotent-pack
publisher=deploy/registry/publish.py
batch=$(mktemp -d)

# Only index.json and its authenticated pages. Never downloads old objects.
python3 "$publisher" pull "$batch"

# Offline, exactly the same command as for a complete static registry.
"$pack" registry stage --root "$batch" --key "$SIGNING_KEY" \
  --id france-map --input france-map.omnibin --manifest france-map.json

# Check the proposed generations and missing chunk bytes without remote writes.
python3 "$publisher" diff "$batch"
python3 "$publisher" push "$batch"
# Expect 'unchanged'. Also check the public Worker before discarding the batch.
python3 "$publisher" diff "$batch"
curl -fsS "$REGISTRY/index.json" | cmp - "$batch/index.json"
```

For an inline catalogue, downloading the current `index.json` into the fresh directory yourself is sufficient in place of `pull`. For a paged catalogue, use `pull` or fetch the referenced pages too. Only `registry stage` needs the signing key; the uploader never reads it. You can separate the offline signing machine from the publishing host.

- **New bucket:** omit `pull`, start with an empty directory and stage the first release. Once published, use the workflow above. This is not a migration tool: copying only an existing root to an empty bucket would advertise missing objects.
- **Multiple collections:** repeat `stage` before `diff`, keeping every new payload, page and history file in the batch. Each call writes a full signed catalogue referring to both new and unchanged releases. `push` reads the new history in sequence order and uploads only missing chunks. Files outside the signed changes are ignored. It never infers deletions from absent local files.
- **Disk budget:** allow for the input, the batch's new staged OMNIBINs, metadata, and one temporary chunk (up to 256 MiB) during upload. Publish one collection at a time if necessary. This removes the whole-registry disk requirement, not the requirement to fit one staged collection. After verification, archive or discard only that disposable batch and start the next one with `pull`. Keep separate backups of signing material and published data.
- **Interruption:** keep the batch and rerun `diff` and `push`. Existing chunks are checked with HEAD, not downloaded. The uploader verifies signed snapshots, page hashes and new object SHA-256 values, writes chunks and descriptors, then pages and immutable history. It commits `index.json` last with an ETag precondition. A failed request may have succeeded remotely; recheck `diff` before retrying. No remote cleanup is automatic.
- **Concurrent publication:** use one publisher at a time. A stale root, conflicting immutable history or missing intermediate snapshot stops publication. For a newer live index, pull into a new directory and restage from the original inputs. If an interrupted publisher already reserved the same immutable generation with different bytes, reconcile that batch first. Never overwrite history or roll back the sequence. Publish a corrected generation to undo a bad release.

## Hosting assumptions and checks

Use a dedicated bucket for public, redistributable data. Give the publisher least-privilege GET/HEAD and conditional PUT access, including the ability to distinguish a missing key from access denied. The storage adapter expects strong read-after-write consistency, single-part PUTs with `Content-MD5`, MD5 ETags on chunks, and working conditional writes. MD5 here checks S3 transport, not publisher identity. Confirm the provider enforces stale `If-Match` and duplicate `If-None-Match: *` with HTTP 412 before production. Do not use an endpoint that silently ignores these headers.

The checked-in `wrangler.jsonc` targets Central's production custom domain `registry.omnipotent.arlyon.dev` and binds `BUCKET` to the `omnipotent` R2 bucket. **Do not deploy this configuration unchanged for your own registry.** The Worker reads R2 directly, avoiding the rate-limited development hostname. Central's original full objects remain available to existing clients; the Worker uses the chunk descriptors, not the old payloads.

To use a different S3-compatible store, populate and verify the same storage layout first. Replace the R2 binding with `ORIGIN`, a fixed HTTPS read base under a separate CDN hostname, **not** S3 credentials. Do not set both. The origin must support GET, byte ranges, exact `Content-Length`/`Content-Range` and identity encoding. Do not enable public writes or bucket listing. The internal layout is not an access-control mechanism. Test on an isolated hostname before changing the live Worker. The public registry address and signed files do not change.

The publisher currently chooses 256 MiB chunks for headroom below Cloudflare's [512 MB cacheable object limit](https://developers.cloudflare.com/workers/platform/limits/). Each storage descriptor records its own geometry. The Worker streams only the relevant chunks, one at a time, with backpressure. It serves GET/HEAD, conditional reads, single object ranges and CORS; an upstream failure after response headers aborts the stream. Clients must still verify the signed object digest. A digest mismatch is not a successful install. The supported transfer size also depends on the Worker plan's subrequest and memory limits.

Before switching traffic, compare the public index and object hashes with the staging output, check `206` across a chunk boundary, resume a device install, and measure cache hits, Worker CPU and billed origin traffic. Keep the previous public origin available until verified. **No entitlement to unlimited egress is assumed.** Confirm [Cloudflare's large-file terms](https://www.cloudflare.com/service-specific-terms-application-services/) and [IDrive's CDN egress arrangement](https://www.idrive.com/s3-storage-e2/cloudflare-cdn-free-egress) for this exact path before bulk deployment.

## Local checks

```sh
cargo build --locked -p omnipotent-pack
python3 -B -m unittest discover -s deploy/registry -v
node --test deploy/registry/worker.test.mjs
```

`PACK` can point to an existing binary. Worker tests use Miniflare 5 with `convertV4MiniflareOptions` (set `MINIFLARE` to its absolute module path if supplied by Wrangler). Tests use disposable keys, simulated S3 operations and local workerd. The missing-chunk test intentionally aborts a response and logs an upstream error. No cloud account is needed.
