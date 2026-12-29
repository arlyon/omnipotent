'use client';

import { useState } from 'react';
import './architecture.css';

const base = 'https://github.com/arlyon/omnipotent/blob/14aff01/';
const areas = {
  ui: [
    'Search application',
    'web',
    'web/library/src/App.svelte',
    'Search, article reader, maps, chat and collection controls.',
  ],
  query: [
    'Query inference',
    'embeddings',
    'web/library/src/embedding.worker.ts',
    'Tokenize text and encode 256 coordinates with the Q4 kernel.',
  ],
  client: [
    'Device API client',
    'protocols',
    'web/shared/device.ts',
    'Use browser fetch or a request handler supplied by the host.',
  ],
  worker: [
    'Device worker',
    'browser',
    'web/workbench/device.worker.mjs',
    'Marshal HTTP bytes into device.wasm and provide storage callbacks.',
  ],
  api: [
    'Library services',
    'application',
    'crates/omnipotent-sync/src/routes.rs',
    'Dispatch library, article, map, model and search requests.',
  ],
  index: [
    'Search engine',
    'ranking',
    'crates/omnipotent-index/src/lib.rs',
    'Rank candidates across mounted collections.',
  ],
  read: [
    'Article decoding',
    'compression',
    'crates/omnipotent-decoder/src/lib.rs',
    'Read compressed frames through a storage adapter.',
  ],
  updates: [
    'Collection lifecycle',
    'modules',
    'crates/omnipotent-sync/src/device/adapter.rs',
    'Expose installed generations while transfers write to staging.',
  ],
  flash: [
    'NOR storage',
    'device',
    'firmware/esp32s31/src/library.rs',
    'Validate the reserved partition and open the flash-backed device.',
  ],
  disk: [
    'Filesystem storage',
    'linux',
    'bins/omnipotent-linux/examples/library_preview.rs',
    'Serve bundles from disk and optionally manage a desktop registry.',
  ],
  volume: [
    'Browser storage',
    'browser',
    'web/workbench/device.worker.mjs',
    'Mount shared disk-backed browser images under an exclusive lock.',
  ],
  files: [
    'HTTP file serving',
    'protocols',
    'crates/omnipotent-nanofish/src/lib.rs',
    'Route file requests to a mounted namespace.',
  ],
  wifi: [
    'Wi-Fi and TCP',
    'c6',
    'firmware/esp32c6/src/main.rs',
    'Join a network, obtain an address and accept connections.',
  ],
  display: [
    'Display engine',
    'modules',
    'crates/omnipotent-display/src/lib.rs',
    'Compose a four-colour frame without performing panel I/O.',
  ],
  ingest: [
    'Data preparation',
    'packer',
    'crates/omnipotent-wikipedia/src/lib.rs',
    'Convert structured Wikipedia shards into articles.',
  ],
  embed: [
    'Passage inference',
    'embeddings',
    'crates/omnipotent-embed/src/lib.rs',
    'Chunk and encode article passages before distribution.',
  ],
  pack: [
    'Collection packaging',
    'omnibin',
    'bins/omnipotent-pack/src/output.rs',
    'Write indexed collection data into a release bundle.',
  ],
};

type Entry = { slug: string; name: string; source: string; scope: string; modules: (keyof typeof areas)[] };
const entries: Entry[] = [
  {
    slug: 'web',
    name: 'Search application',
    source: 'web/library/src/main.ts',
    scope: 'Browser client · searches a library through the device API. It does not run the Rust index.',
    modules: ['ui', 'query', 'client'],
  },
  {
    slug: 's31',
    name: 'ESP32-S31 firmware',
    source: 'firmware/esp32s31/src/main.rs',
    scope:
      'Writable library variants · flash-library provides the API; https-library also delivers the search application. The default build serves samples.',
    modules: ['api', 'index', 'read', 'updates', 'flash', 'display'],
  },
  {
    slug: 'c6',
    name: 'ESP32-C6 firmware',
    source: 'firmware/esp32c6/src/main.rs',
    scope: 'Sample server · one embedded OPDS feed and EPUB, without a library host.',
    modules: ['wifi', 'files'],
  },
  {
    slug: 'linux',
    name: 'Linux host',
    source: 'bins/omnipotent-linux/examples/library_preview.rs',
    scope:
      'library_preview example · filesystem-backed API. The default binary only serves files; flash_device uses a disk image.',
    modules: ['api', 'index', 'read', 'disk'],
  },
  {
    slug: 'browser',
    name: 'WASM web build',
    source: 'bins/omnipotent-browser/src/lib.rs',
    scope:
      'Browser-hosted backend · the device worker loads Rust as device.wasm. The surrounding panel mounts the same search application separately.',
    modules: ['worker', 'api', 'index', 'read', 'updates', 'volume'],
  },
  {
    slug: 'packer',
    name: 'Collection packer',
    source: 'bins/omnipotent-pack/src/main.rs',
    scope:
      'Host CLI · prepares searchable data before a library opens it. It never handles a live search request.',
    modules: ['ingest', 'embed', 'pack'],
  },
];

export function RuntimeMap() {
  return (
    <div className="runtime-map" role="group" aria-label="Search request path">
      <a className="runtime-client" href="/docs/web/">
        <small>01 · Browser client</small>
        <strong>Search application</strong>Encode the question · display results
      </a>
      <div className="runtime-wire">↓ POST /search · choose one host</div>
      <div className="runtime-hosts">
        <a href="/docs/s31/">
          <small>HTTP or HTTPS</small>
          <strong>ESP32-S31</strong>Writable NOR
        </a>
        <a href="/docs/linux/">
          <small>HTTP</small>
          <strong>Linux host</strong>library_preview
        </a>
        <a href="/docs/browser/">
          <small>Worker messages</small>
          <strong>WASM web build</strong>device.wasm
        </a>
      </div>
      <div className="runtime-wire">↓ Each host runs the same Rust code</div>
      <a href="/docs/application/">
        <small>02 · Inside the chosen host</small>
        <strong>Library application</strong>Open collections · rank passages · return hits
      </a>
    </div>
  );
}

export function EntryModules() {
  const [entry, setEntry] = useState(entries[0]);
  return (
    <div className="entry-map">
      <div role="group" aria-label="Choose an entrypoint">
        {entries.map((e) => (
          <button key={e.slug} aria-pressed={e === entry} onClick={() => setEntry(e)}>
            {e.name}
          </button>
        ))}
      </div>
      <section aria-live="polite">
        <a href={`/docs/${entry.slug}/`}>
          <strong>{entry.name} →</strong>
        </a>
        <p>{entry.scope}</p>
        <a href={base + entry.source}>
          <code>{entry.source}</code> ↗
        </a>
        {entry.modules.map((key) => {
          const [name, guide, path, role] = areas[key];
          return (
            <div key={key}>
              <a href={`/docs/${guide}/`}>{name}</a>
              <a href={base + path}>Source ↗</a>
              <p>{role}</p>
            </div>
          );
        })}
      </section>
    </div>
  );
}
