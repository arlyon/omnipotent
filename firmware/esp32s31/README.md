# ESP32-S31 bring-up

This firmware serves the built-in OPDS 2.0 catalog and sample EPUB over HTTP on a local Wi-Fi network. It does not read an SD card or serve a user library. The ESP32-C6 firmware is a separate target and is not interchangeable with this image.

Use the repo's Rust toolchain (`1.99.1`) and an S31-aware `espflash` (`4.6.0` was used for offline image generation). The manifest pins an esp-rs revision with early S31 Wi-Fi support. The build and image can be checked without a board; boot and Wi-Fi still need a hardware smoke test.

## 1. Check boot and serial

From the repository root:

```sh
rustup target add riscv32imafc-unknown-none-elf
cd firmware/esp32s31
env -u OMNIPOTENT_WIFI_SSID -u OMNIPOTENT_WIFI_PASSWORD cargo build --locked --release
espflash flash --chip esp32s31 --monitor target/riscv32imafc-unknown-none-elf/release/omnipotent-esp32s31
```

Run Cargo from this directory so it picks up the target and linker config. Select the board's serial port if prompted. Expect `Omnipotent S31: booted`, then `Wi-Fi disabled`. If flashing works but the boot log is missing, check the board's USB/serial console and reset it with the monitor open.

## Search execution

Use `catalog` for S31 search benchmarks. Core 1 always uses PIE gather for local scoring, including shared mappings, borrowed slices and owned pages. Dual-core measurements trade queue and copy costs for extra scalar throughput on core 0, which lacks PIE. The Wi-Fi search example keeps gather but cannot take exclusive control of cache preloading while the radio is active. The writable `flash-library` server runs on core 0 because high-bank flash writes require core 1 to remain stopped. Do not extrapolate a kernel scan rate to that server, storage bandwidth or full-query latency.

## Optional cross-core cancellation benchmark

From `firmware/esp32s31`, build the `catalog` example for the [full-bundle flash fixture](../../verification/README.md#s31-full-bundle-flash-benchmark):

```sh
CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo build --offline --locked --release --example catalog --features cancel-bench
```

This does not flash the board. At 256 KiB and 8 MiB, core 0 drops the request during routing, table preparation, scanning and reranking. Core 1 must return `Error::Cancelled`, release the worker guard and successfully replay the same query on the same workspace after each injection. `ack_us` measures from just before drop through guard release, not network latency. `phases` records where cancellation was observed (0–3 in the order above); `time` contains unchecked, checked, checked, unchecked search times in microseconds. Require both `cancel PASS` markers and the final `S31 flash PASS`.

The portable scan ceiling is eight 8 KiB windows. PIE checks every window because two windows exceeded 1 ms under concurrent HTTP traffic. For cancellable NOR reads, pass the same worker token to the flash reader and `search_cancellable`; the reader checks between 2 KiB bursts. These are work bounds, not hard real-time guarantees.

## Optional HTTP cancellation benchmark

```sh
CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo build --offline --locked --release --example catalog --features http-bench
```

Use the same standalone OMNIPQ8 fixture and enable this mode separately from `cancel-bench`. Two Embassy TCP stacks on core 0 exchange Ethernet frames in memory; there is no live radio, external listener, or Wi-Fi credential. The fixture-only `/search` handler submits the current manifest vector to core 1 and owns its job until completion or cancellation. The worker checks all ten hits and scores on successful searches. The test runs 32 sequences of reset (0), replay (3), deadline (1), and client write-half-close (2), sharing one job slot and one search workspace. Require `S31 HTTP PASS`. Times are microseconds: `stop` is the interval from the server driver returning to worker acknowledgement, `reset` includes TCP reset propagation from the client's abort. Neither measures Wi-Fi latency.

A TCP FIN alone is not proof the peer has gone away: a client can still receive the response. The server treats loss of the send side and total deadline expiry as cancellation. To run the corresponding Linux socket tests from the repository root, use `cargo test --offline --locked -p omnipotent-linux --test cancellation`.

## Live vector search example

`cargo build --offline --locked --release --example catalog --features wifi-search` selects the live server **instead of** the in-memory HTTP benchmark. Use the full OMNIPQ8 flash fixture and query manifest above, not the ten-slot image. The entire search prefix must fit the 8 MiB tier; passage references use an additional 16 bytes per row in PSRAM. The example stages these before starting Wi-Fi and disables ROM cache preloading. It never writes the library.

On a trusted 2.4 GHz WPA2 LAN, use a USB serial client that does not echo or log secrets. At `READY USB` send `WIFI` followed by LF, then at `SSID READY` send the SSID followed by LF. Only after `MATCH` send the password followed by LF. Credentials are volatile. Read the DHCP address from `IP`. Reset to start over. Before `WIFI`, a single line of query JSON also runs the same search over USB.

```sh
curl --fail -H 'Content-Type: application/json' --data-binary @query.json "http://$IP/search"
```

`query.json` contains only `{"embedding":[…]}`: exactly 256 integers from −127 to 127, not all zero. Use the bundle's model and query template, then quantize its first 256 dimensions with `omnipotent_format::bundle::quantize`. Send a Content-Length of at most 2048 bytes. Unknown fields, including text queries, are rejected. The response contains `us` (device search time) and ten ranked `hits` with `row`, `score`, `document`, `node`, `start` and `end` from the mounted bundle. This unauthenticated example has one listener; wait for it to reopen between requests. Do not expose it to the internet.

## Shared library application

`sh decoder/build.sh flash-library --offline` builds the same `omnipotent_sync::library::App` as `library_preview` and the NOR emulator. Run it from this directory so the freestanding Zstd headers and floating-point ABI are set. The decoder is shared at `crates/omnipotent-decoder`. The library feature replaces the sample HTTP server. Only the Wi-Fi settings below are needed for LAN mirrors. No source addresses or publisher keys need provisioning. Never put real credentials into source control.

For the HTTPS variant, run `python3 pack_ui.py /path/to/web/library/dist /private/build/ui` after the UI production build (Python Brotli required). Set `OMNIPOTENT_UI_ASSETS` to the absolute path of the emitted `assets.rs`, `OMNIPOTENT_CERT_DER` to a device certificate with a matching SAN, and `OMNIPOTENT_KEY_DER` to its private DER key. Set `OMNIPOTENT_CA_PEM` to an absolute path to an up-to-date public TLS CA bundle in PEM format (e.g. the Mozilla roots distributed by certifi). The board needs DHCP DNS and outbound SNTP (UDP 123) to check certificate validity; a missing clock fails closed. Build with `sh decoder/build.sh flash-library --offline --features https-library` and use `https.csv` instead of `library.csv`. This layout reserves the first 2 MiB for system and firmware, leaving 30 MiB for the library, including 32 KiB of metadata. The HTTPS driver requires the tested GD25Q256 and dedicated four-byte commands for the entire volume. For expansion from the 14 MiB HTTPS layout only, keep the same 0x200000 base and preserve both metadata banks; do not format the volume. Other layout changes can destroy data. The firmware contains secrets: protect the build directory and image. Browser trust is separate from serving HTTPS and must be established before using the app. The UI includes its own WASM kernel, not model weights. The current search and chat OMNIBINs exceed this partition. Use a larger host for model installation; the browser no longer downloads missing weights from upstream.

This is **not a deployment image**. The HTTPS build accepts signed indexes over HTTPS with IPv4 DNS and bounded Content-Length responses. It verifies the first index with its declared key, then pins that key for refreshes. Private IPv4 HTTP mirrors remain available for LAN testing, but do not authenticate the initial publisher. Anyone with network access can manage the device. Use a trusted LAN and do not forward its ports. `library.csv` is a development layout, not a migration. Its 15 MiB writable volume cannot install the public 20 MB release. The host NOR emulator has a larger simulated partition and can test reads across the 16 MiB boundary without touching hardware.

## Optional read-only grouped OMNIBIN benchmark

From `firmware/esp32s31`, with Clang and `llvm-ar` on PATH:

```sh
(cd ../.. && cargo test --locked -p omnipotent-decoder)
OMNIPOTENT_V1_BYTES=871428 sh decoder/build.sh
```

Set `OMNIPOTENT_V1_BYTES` to the **exact byte length** of the OMNIBIN v1 file (871428 is the 100-article test file, not a universal value). The build enables `article-bench` for the `catalog` example only. It does not flash anything. On a board with an OMNIBIN v1 bundle at `0x100000`, the example reads at most 64 articles from alternating ends of the file. The file must fit the 31 MiB benchmark partition. Existing OMNIPQ8 and ten-slot fixtures still select their original benchmarks. This measures onboard NOR, not SDMMC.

The decoder uses a caller-owned PSRAM arena (`OMNIPOTENT_ARENA_BYTES`, default 2097152, maximum 8388608). The dictionary, static Zstd contexts, compressed input and decoded output share this limit. Oversized articles are reported separately, never truncated. Mount includes dictionary SHA-256 validation. Per-article `io_us` covers the boundary pair and compressed frame; `decode_parse_us` covers the remaining time, including validation. The Zstd implementation is an external codec, not part of the Lean proofs.

## 2. Join Wi-Fi and download the sample

Use a WPA2-Personal test network with DHCP. The HTTP server is unauthenticated, so use a trusted LAN and do not forward its port. From the same directory, enter the network details without putting them in shell history (Bash):

```bash
(
  read -r -p 'Wi-Fi SSID: ' OMNIPOTENT_WIFI_SSID
  read -rs -p 'Wi-Fi password: ' OMNIPOTENT_WIFI_PASSWORD
  printf '\n'
  export OMNIPOTENT_WIFI_SSID OMNIPOTENT_WIFI_PASSWORD
  cargo build --locked --release
)
```

After a successful build, rerun the flash command above. Credentials are embedded in the firmware: don't distribute the resulting ELF, flash image, or build artifacts. Expect `Wi-Fi connected`, then `OPDS ready: http://<address>/opds`. From another device on the same LAN, substitute the printed address:

```sh
base=http://192.0.2.1
curl --fail --show-error --max-time 10 --include "$base/opds"
curl --fail --show-error --max-time 30 --output connection-check.epub "$base/books/connection-check.epub"
cmp connection-check.epub ../../crates/omnipotent-nanofish/sample/connection-check.epub
```

The feed should return `200 OK` with media type `application/opds+json`; `cmp` should exit successfully with no output. To check recovery, disconnect and restore the test access point, wait for a fresh `OPDS ready` line, and repeat the requests.
