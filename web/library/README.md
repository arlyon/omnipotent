# Omnipotent Library UI

A static Svelte + TypeScript browser client for Omnipotent’s device HTTP API. feTS types the calls from `src/openapi.ts`; neither the API description nor model weights ship inside the UI. The feTS runtime ships in the initial JavaScript bundle. SvelteKit, a Node production server, and third-party requests are not needed.

The shared Rust route table in `crates/omnipotent-sync/src/routes.rs` drives dispatch and the OpenAPI 3.1 contract. Regenerate from the repository root with `cargo run --locked -p omnipotent-sync --features schema --example openapi > web/library/src/openapi.ts`. Do not edit the generated file. `cargo test --locked -p omnipotent-sync --features contract-tests` validates response bodies in the flash tests. `cargo test --locked -p omnipotent-linux --example library_preview --features omnipotent-sync/contract-tests` checks the Linux adapter over loopback. Neither feature is required by the firmware.

```sh
npm ci --ignore-scripts
npm run check
npm test
npm run build
OMNIPOTENT_DEVICE=http://127.0.0.1:8787 npm run dev
```

Point `OMNIPOTENT_DEVICE` at a local instance of the device HTTP API (for example the `flash_device` emulator). The development proxy listens on loopback and forwards only the API headers the device needs. The device HTTP parser currently accepts up to 16 headers, which ordinary browsers can exceed. For firmware asset serving, see the `https-library` instructions in `firmware/esp32s31/README.md`. Settings opens directly. Use a trusted LAN: any client that can reach the device can manage it.

Run `library_preview --registry PORT STORE` with a private store for desktop management. A new store fetches the official signed HTTPS index; use Settings → Collections → Browse to download verified releases. Removing the source persists across restarts. `library_preview BUNDLE PORT STORE` is a separate local-file testing mode. Set `OMNIPOTENT_DEVICE` to that loopback host, run `npm run build`, then `./node_modules/.bin/vite preview --host 127.0.0.1 --port 4173 --strictPort`. Use `/settings` to browse collections, add trusted source URLs, manage downloads, inspect storage and adjust preferences. Hardware sections depend on reported status. Any client that can reach the API can manage the library. The preview port is not part of the API contract.

`npm run dev` and `npm run build` require Clang with the wasm32 target and `wasm-ld`. They compile `inference/q4.c` into the worker. This is a text-only, single-query CPU runtime using WebAssembly SIMD, not a generic ONNX interpreter or a WebGPU runtime. It processes projections in 32-token tiles while attending over all tokens (up to 384).

`inference/layout.json` is generated from the exact pinned graph. To reproduce it, run `node inference/layout.mjs "$OMNIPOTENT_BROWSER_MODEL/model_q4.onnx"`. The graph and ONNX Runtime are development-only. For `npm run test:embedding`, provide that graph alongside the three pinned model files in `OMNIPOTENT_BROWSER_MODEL`. This compares embeddings and 256-coordinate quantization against the original runtime, including tile boundaries and the query limit.

Opening Search starts the embedding worker automatically. On a cache miss it checks `GET /models` for a mounted OMNIBIN matching the pinned repository and revision (see the packer README). Each installed file streams in one GET from `/models/{collection}/{generation}/{id}`. An interrupted transfer can resume with `Range: bytes=offset-`. The browser checks revision, path and length, trusting the device’s signed installation and HTTPS transport. Offline only permits these local reads. Without an installed export or cached copy, use Settings → Models → Browse models. Only the publisher-side packer downloads upstream weights. The browser caches the files and uses a dedicated worker for inference. Only query vectors go to Omnipotent. Visiting an article does not start inference or fetch model weights.

### Model selection

Settings → Models selects search embeddings and summaries/chat independently for this browser. Automatic uses the default search export and Q4_K_M chat weights. An explicit choice identifies a collection generation; on a cache miss, removing that generation will prompt you to choose another rather than silently changing sources. Identical exports share a browser cache. Save in browser caches the selected files in this browser; Clear cache does not uninstall the collection or stop a running model.

Search uses the pinned EmbeddingGemma 2 Q4 export because the projection kernel and stored vectors are model-specific. Other embedding families require a matching encoder and rebuilt index. Chat accepts single-file GGUF variants from the supported LFM2.5 snapshot; larger variants need more memory. Other installed models remain available for storage.

### Local chat

Search displays regular results immediately. When results include excerpts, **AI Overview** automatically generates a short answer from up to five distinct sources. **Ask a follow-up** starts a chat thread with the original question, answer, numbered sources and evidence. Each source opens in the reader. A new sidebar conversation retrieves evidence for its first question; additional search and reading use MCP. **Summarize** below an article title uses its opening text (up to 3,600 characters), not the full document.

The header’s **Chat** button toggles the sidebar (a full-screen drawer on phones). Resize by dragging the divider or using its arrow keys. Escape collapses the panel without interrupting inference. Navigation preserves the thread; **New thread** clears conversation state but keeps the model loaded. Follow-ups include up to two recent exchanges. Reloading clears the conversation. Overview, summary and chat share one inference slot. Model startup overlaps search. Hardware WebGPU is preferred; unavailable or software adapters fall back to WebAssembly using up to four CPU threads. Serve the app and workers with `Cross-Origin-Embedder-Policy: credentialless` and the HTML with `Cross-Origin-Opener-Policy: same-origin` for shared WASM memory. Without isolation the CPU runtime uses one thread. After 90 seconds without worker progress, Retry starts a new runtime; a stalled GPU falls back to CPU. Allow for a 731 MB first transfer plus working memory. When available, the origin private file system (OPFS) stores the chat model by immutable revision and filename. The browser checks the stored length before contacting the device on reload. Search assets use Cache Storage. Same-size cache corruption is not detected. No cloud provider or inference on the appliance is required.

Package the pinned model with the host packer, then stage and install it like any signed OMNIBIN collection:

```sh
omnipotent-pack huggingface --id lfm-chat --repo LiquidAI/LFM2.5-1.2B-Instruct-GGUF \
  --revision 8ed288026e23958ad9dfa92d53ed773a8eee7125 \
  --include LFM2.5-1.2B-Instruct-Q4_K_M.gguf --output chat.bin
```

The chat runtime checks the selected GGUF revision, filename and length. Other model collections remain valid storage but aren't automatically runnable. For offline research, install the pinned EmbeddingGemma collection as well as searchable articles. The browser sends quantized search vectors and selected article locators, not the conversation, to the local HTTP API. `POST /mcp` implements stateless JSON-RPC (`2025-06-18`, 2 KiB request limit): `initialize`, `notifications/initialized`, `tools/list` and `tools/call`. Alongside `search_library` and `read_article`, the read-only tools expose discovery, metadata, installed content, storage, updates and pack planning. See `web/docs/content/assistants.mdx`. The model receives numbered results, not authority to fetch arbitrary URLs or manage the device. Open results yourself to verify generated claims. The Linux preview budgets 16 MiB for title-based link resolution; if a complete title directory cannot fit, it leaves those links unresolved rather than guessing. Search results still link directly by document ID.

To run the real Chromium test, start the production preview as described above with both models and an English Wikipedia collection covering London and the Thames. From the repository root run `LIBRARY_URL=http://127.0.0.1:4173 node tests/chat.browser.cjs` (set `PLAYWRIGHT_PATH` and `CHROMIUM_PATH` when not using the default Playwright installation). The test blocks off-origin requests and reports the selected backend, milliseconds from search submission to first generated token, and native generation tokens per second. The same measurements are available from `performance.getEntriesByName('local-generation')` without recording queries. No weights ship in the app.

### Offline application

On trusted HTTPS or loopback, the production service worker caches the unseeded shell, static assets and inference code. The browser's install command is available on supported platforms. The app prefers current HTML and never caches live Settings data. A replacement worker activates after existing tabs close. Without the library, the home page lists up to 20 recently opened articles saved in this browser, scoped to collection, generation and document. Settings → Preferences → Clear articles removes them separately from the model. External images, search and management require connectivity. Browser storage may be evicted.

Article links are scoped to collection, installed generation, and document ID. Reloading the route reads that specific article without first having to connect, search, or load general collection metadata.

Settings → Downloads submits signed release identities, not URLs. The device persists the ordered queue in flash metadata; the desktop library saves it in `downloads.json` alongside the catalogue. Keep that file with the private store. Closing Settings does not stop the worker. Studio can only execute while its simulated device is powered and the page is open. A queue pause survives restart; resume leaves individually paused or failed items on hold.

Run `node tests/catalogue.browser.cjs` from the repository root after building the UI and `cargo build --locked -p omnipotent-linux --example library_preview` and `cargo build --locked -p omnipotent-pack --bin omnipotent-pack`. It runs temporary loopback publishers and a device store, checks read-only MCP and tests pack creation, publication and downloads in sandboxed Chromium. Set `PLAYWRIGHT_PATH` and `CHROMIUM_PATH` for local installations.

`npm run build` fails above 48 KiB gzip for the initial UI, including feTS, or 56 KiB gzip for the reader or each independently loaded Settings screen (Catalogue, Storage, Device information, Downloads, Sources, Models), including the shell and shared UI code. Fonts, model data and inference worker are separate. The MapLibre renderer, styles and worker have a separate 512 KiB gzip budget. Chat and inference glue load on demand and are capped at 64 KiB gzip plus 3 MiB gzip for llama.cpp WASM. Shared model code counts toward both the Models and Chat paths.

## Maps

Install a signed `pmtiles-v3` vector collection through Settings, then open `/map`. The local style targets Protomaps layers. For optional terrain, stage a matching PMTiles archive with `omnipotent-pack registry stage --terrarium` (512 px lossless WebP, Terrarium RGB encoding). This declares `pmtiles-v3-terrarium` in the signed release; ordinary WebP imagery is not elevation. Install both collections with identical coverage bounds to get shaded relief in 2D and elevation when tilted. The browser requires WebGL 2 and access to the library, not an internet connection. Map name search is limited to places, points of interest and streets in the visible tiles, not an archive-wide geocoder. Use `geo:43.78,11.25` in Search or `/map?at=43.78,11.25` to open a position. The location control requests permission only when used. Selecting a named feature can start a regular text search of installed collections. See `verification/geo.md` for the Florence example and attribution.
