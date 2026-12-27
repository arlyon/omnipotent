'use client';

import { useRef, useState } from 'react';
import graph from './packages.json';
import './package-graph.css';

const roles: Record<string, [string, string, string]> = {
  web: [
    'Search app',
    'Renders the Svelte reader, search, maps and chat. Sends requests through the shared transport.',
    'web',
  ],
  panel: [
    'Browser panel',
    'Mounts the library UI and injects a volume-specific request function.',
    'browser',
  ],
  worker: [
    'Device worker',
    'Queues requests, loads device.wasm and supplies storage and registry callbacks.',
    'browser',
  ],
  transport: [
    'Transport',
    'Selects browser fetch or the injected request handler and manages navigation.',
    'web',
  ],
  kernel: [
    'Q4 kernel',
    'Compiles C projection code to SIMD WebAssembly for the query encoder.',
    'embeddings',
  ],
  linux: [
    'Linux',
    'Serves read-only files. Its examples host the library API or a file-backed flash device.',
    'linux',
  ],
  esp32s31: [
    'ESP32-S31',
    'Binds networking, display staging and optional writable NOR storage to the S31.',
    's31',
  ],
  esp32c6: ['ESP32-C6', 'Serves an embedded OPDS catalogue and sample EPUB over Wi-Fi.', 'c6'],
  browser: [
    'WASM backend',
    'Runs the Rust library and installer in WebAssembly with worker-provided storage.',
    'browser',
  ],
  pack: [
    'Packer',
    'Builds collections and registry releases and supplies desktop store management.',
    'packer',
  ],
  sync: [
    'sync',
    'Verifies releases and coordinates updates. The library feature adds the shared application and API.',
    'application',
  ],
  core: [
    'core',
    'Classifies routes and tracks job lifecycles without allocating memory or performing I/O.',
    'application',
  ],
  nanofish: [
    'nanofish',
    'Adapts route decisions and file stores to the Nanofish HTTP server.',
    'application',
  ],
  index: [
    'index',
    'Searches across installed collections using bounded scratch space and ranked candidates.',
    'ranking',
  ],
  decoder: ['decoder', 'Reads a single compressed OMNIBIN frame into caller-provided memory.', 'compression'],
  format: [
    'format',
    'Defines the OMNIBIN layout, collection metadata and record representations.',
    'omnibin',
  ],
  embed: ['embed', 'Chunks source text and runs the host encoder to build passage vectors.', 'embeddings'],
  wikipedia: [
    'wikipedia',
    'Converts local Structured Wikipedia Parquet rows to article records before packing.',
    'formats',
  ],
  microbm25: ['microbm25', 'Implements lexical retrieval by scoring matching terms with BM25.', 'bm25'],
  micropq: [
    'micropq',
    'Routes vector queries to inverted lists and scores product-quantized candidates.',
    'ranking',
  ],
  display: [
    'display',
    'Rasterizes a 296 × 128 four-colour frame and prepares panel data without driving pins.',
    'firmware',
  ],
  almanac: [
    'almanac',
    'Computes solar events and Boston tide predictions independently of the device firmware.',
    'modules',
  ],
};
const { nodes, edges } = graph;
type Component = (typeof nodes)[number];
const byKey = new Map(nodes.map((n) => [n.key, n]));
const labels: Record<string, string> = {
  normal: 'Cargo',
  optional: 'Optional',
  dev: 'Test / example',
  web: 'Web import or asset',
  build: 'Build',
};
const source = 'https://github.com/arlyon/omnipotent/blob/14aff01/';
function command(node: Component) {
  if (node.key === 'browser') return 'node web/workbench/build.mjs';
  if (node.key === 'esp32s31')
    return 'cd firmware/esp32s31 && env -u OMNIPOTENT_WIFI_SSID -u OMNIPOTENT_WIFI_PASSWORD cargo build --locked --release';
  if (node.key === 'esp32c6') return 'cd firmware/esp32c6 && cargo build --locked --release';
  if (node.source.endsWith('Cargo.toml')) return `cargo build --locked -p ${node.name}`;
  if (node.source.endsWith('package.json'))
    return `cd ${node.source.replace('/package.json', '')} && npm run build`;
}
function Details({ node }: { node: Component }) {
  const [, description, guide] = roles[node.key];
  return (
    <>
      <strong>{node.name}</strong> {node.version && <small>v{node.version}</small>}
      <p>{description}</p>
      <a href={source + node.source}>Source ↗</a> · <a href={`/docs/${guide}/`}>Guide →</a>
      {command(node) && (
        <div className="build-command">
          <code>{command(node)}</code>
        </div>
      )}
    </>
  );
}
function relation(e: (typeof edges)[number]) {
  return labels[e.kind] + (e.detail ? ` · ${e.detail}` : '');
}
export function Catalogue() {
  const [query, setQuery] = useState('');
  const results = nodes.filter((n) =>
    [n.name, n.source, ...roles[n.key]].join(' ').toLowerCase().includes(query.toLowerCase().trim()),
  );
  return (
    <div className="packages">
      <input
        type="search"
        aria-label="Filter components"
        placeholder="Filter by package, path or responsibility"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div role="status">
        {results.length} of {nodes.length} components
      </div>
      {results.map((n) => (
        <section key={n.key} id={n.key}>
          <Details node={n} />
          <div className="relations">
            {edges
              .filter((e) => e.start === n.key)
              .map((e) => (
                <span key={e.end + e.kind}>
                  {byKey.get(e.end)!.name} · {relation(e)}
                </span>
              ))}
          </div>
        </section>
      ))}
    </div>
  );
}

function closure(key: string, links: typeof edges, reverse = false) {
  const keys = new Set([key]);
  for (const k of keys)
    for (const e of links) if ((reverse ? e.end : e.start) === k) keys.add(reverse ? e.start : e.end);
  return keys;
}

export default function PackageGraph() {
  const [target, setTarget] = useState('');
  const [selected, setSelected] = useState('');
  const [dev, setDev] = useState(true);
  const [optional, setOptional] = useState(true);
  const [zoom, setZoom] = useState(0.9);
  const view = useRef<HTMLDivElement>(null);
  const active = edges.filter((e) => (dev || e.kind !== 'dev') && (optional || e.kind !== 'optional'));
  const visible = target ? closure(target, active) : new Set(byKey.keys());
  const boxes = nodes.filter((n) => visible.has(n.key));
  const links = active.filter((e) => visible.has(e.start) && visible.has(e.end));
  const down = closure(selected, links),
    up = closure(selected, links, true);
  const node = byKey.get(selected);
  const x = Math.min(...boxes.map((n) => n.x)) - 65,
    y = Math.min(...boxes.map((n) => n.y)) - 30;
  const width = Math.max(...boxes.map((n) => n.x)) + 65 - x,
    height = Math.max(...boxes.map((n) => n.y)) + 30 - y;
  function scale(delta: number) {
    const current = zoom || Math.min(1, (view.current?.clientWidth || width) / width);
    setZoom(Math.max(0.15, Math.min(2.5, current + delta)));
  }
  function reset(key: string) {
    setTarget(key);
    setSelected(key);
    setZoom(1);
    view.current?.scrollTo(0, 0);
  }
  function select(key: string) {
    setSelected(key);
    const box = view.current?.querySelector(`[data-node="${key}"]`);
    if (box && view.current) {
      const r = box.getBoundingClientRect(),
        frame = view.current.getBoundingClientRect();
      view.current.scrollBy(
        r.left + r.width / 2 - frame.left - frame.width / 2,
        r.top + r.height / 2 - frame.top - frame.height / 2,
      );
    }
  }
  return (
    <div className="dag">
      <div className="dag-tools">
        <select aria-label="Target" value={target} onChange={(e) => reset(e.target.value)}>
          <option value="">All targets</option>
          {['web', 'linux', 'esp32s31', 'esp32c6', 'browser', 'pack', 'panel'].map((k) => (
            <option key={k} value={k}>
              {roles[k][0]}
            </option>
          ))}
        </select>
        <label>
          <input
            type="checkbox"
            checked={optional}
            onChange={() => {
              setOptional(!optional);
              setSelected(target);
            }}
          />{' '}
          Optional
        </label>
        <label>
          <input
            type="checkbox"
            checked={dev}
            onChange={() => {
              setDev(!dev);
              setSelected(target);
            }}
          />{' '}
          Tests & examples
        </label>
        <div>
          <button aria-label="Zoom out" onClick={() => scale(-0.2)}>
            −
          </button>
          <button onClick={() => setZoom(0)}>Fit</button>
          <button aria-label="Zoom in" onClick={() => scale(0.2)}>
            +
          </button>
        </div>
      </div>
      <div
        ref={view}
        className="dag-view"
        tabIndex={0}
        aria-label="Dependency graph, scroll to pan"
        onPointerDown={(e) => {
          if (e.pointerType === 'mouse' && !(e.target as Element).closest('button'))
            e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId) && e.pointerType === 'mouse')
            e.currentTarget.scrollBy(-e.movementX, -e.movementY);
        }}
      >
        <div
          style={{
            width: zoom ? width * zoom : `min(100%, ${width}px)`,
            aspectRatio: `${width}/${height}`,
            position: 'relative',
            margin: 'auto',
            containerType: 'inline-size',
          }}
        >
          <svg aria-hidden="true" width="100%" height="100%" viewBox={`${x} ${y} ${width} ${height}`}>
            <defs>
              <marker id="tip" orient="auto" markerWidth="6" markerHeight="6" refX="6" refY="3">
                <path d="M0 0L6 3L0 6Z" fill="context-stroke" />
              </marker>
            </defs>
            {links.map((e) => (
              <path
                key={e.start + e.end + e.kind}
                data-kind={e.kind}
                className={`edge ${!selected ? '' : down.has(e.start) || up.has(e.end) ? 'hot' : 'dim'}`}
                d={e.path}
                markerEnd="url(#tip)"
              />
            ))}
          </svg>
          {boxes.map((n) => (
            <button
              key={n.key}
              data-node={n.key}
              aria-pressed={selected === n.key}
              className={selected && !up.has(n.key) && !down.has(n.key) ? 'dim' : ''}
              style={{
                left: `${(100 * (n.x - x)) / width}%`,
                top: `${(100 * (n.y - y)) / height}%`,
                width: `${10800 / width}%`,
                height: `${(31 / height) * 100}%`,
                fontSize: `${1200 / width}cqw`,
              }}
              onClick={() => select(n.key === selected ? '' : n.key)}
            >
              {roles[n.key][0]}
            </button>
          ))}
        </div>
      </div>
      <div className="dag-key">
        {boxes.length} components · {links.length} links <span>→ Uses</span>
        <span>– – Optional</span>
        <span>··· Development</span>
        <span>─ Web asset / import</span>
      </div>
      <div className="dag-info">
        <select aria-label="Inspect component" value={selected} onChange={(e) => select(e.target.value)}>
          <option value="">Inspect a component…</option>
          {boxes.map((n) => (
            <option key={n.key} value={n.key}>
              {n.name}
            </option>
          ))}
        </select>
        {node ? (
          <div aria-live="polite">
            <Details node={node} />
            {['Uses', 'Used by'].map((title, i) => (
              <div className="relations" key={title}>
                <b>{title}</b>
                {links
                  .filter((e) => (i ? e.end : e.start) === selected)
                  .map((e) => {
                    const k = i ? e.start : e.end;
                    return (
                      <button key={k + e.kind} onClick={() => select(k)}>
                        {roles[k][0]} · {relation(e)}
                      </button>
                    );
                  })}
              </div>
            ))}
          </div>
        ) : (
          <p>
            Drag or scroll to pan. Select a component to highlight its dependencies and callers. The list
            below the map gives the same connections by name.
          </p>
        )}
      </div>
    </div>
  );
}
